use crate::tablebase::MicroTablebase;
use anatomy::RetroOutcome;
use board_core::types::{file_of, rank_of};
use board_core::{Board, Move, PieceKind};
use std::collections::HashMap;
use std::time::Instant;

const INF_SCORE: i32 = 1_000_000;
const MATE_SCORE: i32 = 30_000;
const TB_WIN_SCORE: i32 = 20_000;
const TT_SIZE: usize = 1 << 20; // 1M slots (~16 MB)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bound {
    Exact,
    Lower,
    Upper,
}

#[derive(Debug, Clone, Copy)]
struct TtSlot {
    key: u64,
    depth: i8,
    score: i32,
    bound: Bound,
    best_move: Option<Move>,
}

impl Default for TtSlot {
    fn default() -> Self {
        Self {
            key: 0,
            depth: -1,
            score: 0,
            bound: Bound::Exact,
            best_move: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScoutReport {
    pub best_move: Option<Move>,
    pub score: i32,
    pub depth_reached: u8,
    pub pv: Vec<String>,
    pub nodes: u64,
    pub tb_hits: u64,
    pub wall_ms: f64,
}

#[derive(Debug, Clone)]
pub struct OpeningScoutRow {
    pub move_uci: String,
    pub score: i32,
    pub depth: u8,
    pub nodes: u64,
    pub tb_hits: u64,
    pub pv: String,
    pub wall_ms: f64,
}

pub struct ScoutEngine<'a> {
    tb: &'a MicroTablebase,
    tt: Vec<TtSlot>,
    killers: [[Option<Move>; 2]; 128],
    path_counts: HashMap<u64, u8>,
    nodes: u64,
    tb_hits: u64,
    start: Instant,
    time_limit_ms: u64,
    aborted: bool,
}

impl<'a> ScoutEngine<'a> {
    pub fn new(tb: &'a MicroTablebase) -> Self {
        Self {
            tb,
            tt: vec![TtSlot::default(); TT_SIZE],
            killers: [[None; 2]; 128],
            path_counts: HashMap::with_capacity(256),
            nodes: 0,
            tb_hits: 0,
            start: Instant::now(),
            time_limit_ms: 5000,
            aborted: false,
        }
    }

    #[inline]
    fn piece_val(pk: PieceKind) -> i32 {
        match pk {
            PieceKind::Pawn => 100,
            PieceKind::Knight => 310,
            PieceKind::Bishop => 330,
            PieceKind::Rook => 500,
            PieceKind::Queen => 900,
            PieceKind::King => 0,
        }
    }

    fn eval_static(&self, board: &Board) -> i32 {
        let mut score = 0i32;
        let us = board.side;
        let them = us.opposite();
        for pk in [
            PieceKind::Pawn,
            PieceKind::Knight,
            PieceKind::Bishop,
            PieceKind::Rook,
            PieceKind::Queen,
        ] {
            let v = Self::piece_val(pk);
            score += (board.pieces[us.index()][pk.index()].count_ones() as i32) * v;
            score -= (board.pieces[them.index()][pk.index()].count_ones() as i32) * v;
        }
        // Centralization + pawn advancement heuristic for 4x5
        let mut wp = board.pieces[us.index()][PieceKind::Pawn.index()];
        while wp != 0 {
            let sq = wp.trailing_zeros() as u8;
            wp &= wp - 1;
            let r = rank_of(sq) as i32;
            let adv = if us == board_core::Color::White { r } else { 4 - r };
            score += adv * 22;
        }
        let mut bp = board.pieces[them.index()][PieceKind::Pawn.index()];
        while bp != 0 {
            let sq = bp.trailing_zeros() as u8;
            bp &= bp - 1;
            let r = rank_of(sq) as i32;
            let adv = if them == board_core::Color::White { r } else { 4 - r };
            score -= adv * 22;
        }
        if board.is_in_check(us) {
            score -= 25;
        }
        score
    }

    fn order_moves(&self, board: &Board, moves: &mut [Move], tt_mv: Option<Move>, ply: usize) {
        let k0 = self.killers[ply.min(127)][0];
        let k1 = self.killers[ply.min(127)][1];
        moves.sort_by_key(|&mv| {
            if Some(mv) == tt_mv {
                return -1_000_000;
            }
            let mut key = 0i32;
            if let Some(p) = mv.promo() {
                key -= 100_000 + Self::piece_val(p);
            }
            if mv.is_capture() {
                let victim = board
                    .piece_at(mv.to_sq())
                    .map(|(_, pk)| Self::piece_val(pk))
                    .unwrap_or(100);
                let attacker = board
                    .piece_at(mv.from_sq())
                    .map(|(_, pk)| Self::piece_val(pk))
                    .unwrap_or(100);
                key -= 50_000 + victim * 10 - attacker;
            } else if Some(mv) == k0 {
                key -= 20_000;
            } else if Some(mv) == k1 {
                key -= 10_000;
            }
            let f = file_of(mv.to_sq()) as i32;
            let r = rank_of(mv.to_sq()) as i32;
            key += (f * 2 - 3).abs() + (r - 2).abs();
            key
        });
    }

    fn qsearch(&mut self, board: &mut Board, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        self.nodes += 1;
        if (self.nodes & 4095) == 0 && self.start.elapsed().as_millis() as u64 >= self.time_limit_ms
        {
            self.aborted = true;
            return 0;
        }
        if board.is_insufficient_material() {
            return 0;
        }
        if board.total_pieces() <= 5 && board.halfmove_clock < 80 {
            if let Some(out) = self.tb.probe(board) {
                self.tb_hits += 1;
                return match out {
                    RetroOutcome::Win(d) => TB_WIN_SCORE - (d as i32) - (ply as i32),
                    RetroOutcome::Loss(d) => -TB_WIN_SCORE + (d as i32) + (ply as i32),
                    RetroOutcome::Draw => 0,
                };
            }
        }

        let stand = self.eval_static(board);
        if stand >= beta {
            return beta;
        }
        if stand > alpha {
            alpha = stand;
        }

        let mut legal = Vec::with_capacity(40);
        board.generate_legal_moves(&mut legal);
        if legal.is_empty() {
            return if board.is_in_check(board.side) {
                -MATE_SCORE + (ply as i32)
            } else {
                0
            };
        }

        let mut tactical: Vec<Move> = legal
            .into_iter()
            .filter(|mv| mv.is_capture() || mv.promo().is_some())
            .collect();
        self.order_moves(board, &mut tactical, None, ply);

        for mv in tactical {
            let undo = board.make_move(mv);
            let sc = -self.qsearch(board, -beta, -alpha, ply + 1);
            board.unmake_move(mv, undo);
            if self.aborted {
                return 0;
            }
            if sc >= beta {
                return beta;
            }
            if sc > alpha {
                alpha = sc;
            }
        }
        alpha
    }

    fn alphabeta(
        &mut self,
        board: &mut Board,
        depth: i8,
        mut alpha: i32,
        beta: i32,
        ply: usize,
    ) -> i32 {
        self.nodes += 1;
        if (self.nodes & 4095) == 0 && self.start.elapsed().as_millis() as u64 >= self.time_limit_ms
        {
            self.aborted = true;
            return 0;
        }

        if ply > 0 {
            let rep = *self.path_counts.get(&board.pos_hash).unwrap_or(&0);
            if rep >= 1 {
                return 0;
            }
            if board.is_insufficient_material() || board.halfmove_clock >= 100 {
                return 0;
            }
            if board.total_pieces() <= 5 && board.halfmove_clock < 80 {
                if let Some(out) = self.tb.probe(board) {
                    self.tb_hits += 1;
                    return match out {
                        RetroOutcome::Win(d) => TB_WIN_SCORE - (d as i32) - (ply as i32),
                        RetroOutcome::Loss(d) => -TB_WIN_SCORE + (d as i32) + (ply as i32),
                        RetroOutcome::Draw => 0,
                    };
                }
            }
        }

        let in_check = board.is_in_check(board.side);
        let eff_depth = if in_check && depth == 0 { 1 } else { depth };
        if eff_depth <= 0 {
            return self.qsearch(board, alpha, beta, ply);
        }

        let tt_idx = (board.pos_hash as usize) & (TT_SIZE - 1);
        let slot = self.tt[tt_idx];
        let mut tt_mv = None;
        if slot.key == board.pos_hash && slot.key != 0 {
            tt_mv = slot.best_move;
            if slot.depth >= eff_depth && ply > 0 {
                let adj = slot.score;
                match slot.bound {
                    Bound::Exact => return adj,
                    Bound::Lower if adj >= beta => return adj,
                    Bound::Upper if adj <= alpha => return adj,
                    _ => {}
                }
            }
        }

        let mut legal = Vec::with_capacity(48);
        board.generate_legal_moves(&mut legal);
        if legal.is_empty() {
            return if in_check {
                -MATE_SCORE + (ply as i32)
            } else {
                0
            };
        }

        self.order_moves(board, &mut legal, tt_mv, ply);
        *self.path_counts.entry(board.pos_hash).or_insert(0) += 1;

        let orig_alpha = alpha;
        let mut best_score = -INF_SCORE;
        let mut best_mv = Some(legal[0]);

        for (i, &mv) in legal.iter().enumerate() {
            let undo = board.make_move(mv);
            let sc = if i == 0 {
                -self.alphabeta(board, eff_depth - 1, -beta, -alpha, ply + 1)
            } else {
                let mut s = -self.alphabeta(board, eff_depth - 1, -alpha - 1, -alpha, ply + 1);
                if s > alpha && s < beta && !self.aborted {
                    s = -self.alphabeta(board, eff_depth - 1, -beta, -alpha, ply + 1);
                }
                s
            };
            board.unmake_move(mv, undo);

            if self.aborted {
                break;
            }
            if sc > best_score {
                best_score = sc;
                best_mv = Some(mv);
            }
            if sc > alpha {
                alpha = sc;
            }
            if alpha >= beta {
                if !mv.is_capture() && mv.promo().is_none() {
                    let p = ply.min(127);
                    if self.killers[p][0] != Some(mv) {
                        self.killers[p][1] = self.killers[p][0];
                        self.killers[p][0] = Some(mv);
                    }
                }
                break;
            }
        }

        if let Some(c) = self.path_counts.get_mut(&board.pos_hash) {
            *c -= 1;
            if *c == 0 {
                self.path_counts.remove(&board.pos_hash);
            }
        }

        if !self.aborted && best_score > -INF_SCORE {
            let bound = if best_score <= orig_alpha {
                Bound::Upper
            } else if best_score >= beta {
                Bound::Lower
            } else {
                Bound::Exact
            };
            self.tt[tt_idx] = TtSlot {
                key: board.pos_hash,
                depth: eff_depth,
                score: best_score,
                bound,
                best_move: best_mv,
            };
        }
        best_score
    }

    fn extract_pv(&self, root: &Board, max_len: usize) -> Vec<String> {
        let mut b = root.clone();
        let mut pv = Vec::new();
        let mut seen = Vec::new();
        let mut legal = Vec::new();
        for _ in 0..max_len {
            if seen.contains(&b.pos_hash) {
                break;
            }
            seen.push(b.pos_hash);
            let slot = self.tt[(b.pos_hash as usize) & (TT_SIZE - 1)];
            if slot.key != b.pos_hash {
                break;
            }
            let Some(mv) = slot.best_move else {
                break;
            };
            b.generate_legal_moves(&mut legal);
            if !legal.contains(&mv) {
                break;
            }
            pv.push(mv.to_uci());
            b.make_move(mv);
        }
        pv
    }

    pub fn scout_root(&mut self, root: &Board, max_depth: u8, time_limit_ms: u64) -> ScoutReport {
        self.nodes = 0;
        self.tb_hits = 0;
        self.path_counts.clear();
        self.start = Instant::now();
        self.time_limit_ms = time_limit_ms;
        self.aborted = false;

        let mut b = root.clone();
        let mut best_mv = None;
        let mut best_score = 0i32;
        let mut depth_reached = 0u8;
        let mut pv = Vec::new();

        for d in 1..=max_depth {
            let sc = self.alphabeta(&mut b, d as i8, -INF_SCORE, INF_SCORE, 0);
            if self.aborted {
                break;
            }
            depth_reached = d;
            best_score = sc;
            let slot = self.tt[(b.pos_hash as usize) & (TT_SIZE - 1)];
            if slot.key == b.pos_hash {
                best_mv = slot.best_move;
            }
            pv = self.extract_pv(root, 12);
            if best_score.abs() >= TB_WIN_SCORE - 500 {
                break;
            }
        }

        ScoutReport {
            best_move: best_mv,
            score: best_score,
            depth_reached,
            pv,
            nodes: self.nodes,
            tb_hits: self.tb_hits,
            wall_ms: self.start.elapsed().as_secs_f64() * 1000.0,
        }
    }

    pub fn scout_all_first_moves(
        &mut self,
        root: &Board,
        max_depth: u8,
        ms_per_move: u64,
    ) -> Vec<OpeningScoutRow> {
        let mut b = root.clone();
        let mut legal = Vec::new();
        b.generate_legal_moves(&mut legal);
        let mut rows = Vec::with_capacity(legal.len());
        for mv in legal {
            let undo = b.make_move(mv);
            let rep = self.scout_root(&b, max_depth, ms_per_move);
            let mut pv_list = vec![mv.to_uci()];
            pv_list.extend(rep.pv);
            rows.push(OpeningScoutRow {
                move_uci: mv.to_uci(),
                score: -rep.score, // White's perspective
                depth: rep.depth_reached + 1,
                nodes: rep.nodes,
                tb_hits: rep.tb_hits,
                pv: pv_list.join(" "),
                wall_ms: rep.wall_ms,
            });
            b.unmake_move(mv, undo);
        }
        rows.sort_by(|a, b| b.score.cmp(&a.score));
        rows
    }
}
