use board_core::types::{file_of, rank_of, sq_of};
use board_core::{Board, Move, PieceKind};
use proof_core::dfpn::INF;
use proof_core::{
    ProofCertificate, ProofEdgeTarget, ProofNode, SolveGoal, SolveResult, SolveStatus,
    TerminalReason,
};
use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Clone, Default)]
pub struct CommutativityStats {
    pub total_triples: u64,
    pub commuting_triples: u64,
    pub independent_triples: u64,
}

impl CommutativityStats {
    pub fn commuting_frac(&self) -> f64 {
        if self.total_triples == 0 {
            0.0
        } else {
            self.commuting_triples as f64 / self.total_triples as f64
        }
    }

    pub fn independent_frac(&self) -> f64 {
        if self.total_triples == 0 {
            0.0
        } else {
            self.independent_triples as f64 / self.total_triples as f64
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SimpleKey {
    pieces: [[u64; 6]; 2],
    side: u8,
    castling: u8,
    ep: u8,
}

impl SimpleKey {
    fn from_board(b: &Board) -> Self {
        Self {
            pieces: b.pieces,
            side: b.side as u8,
            castling: b.castling,
            ep: b.effective_ep_sq().unwrap_or(255),
        }
    }
}

#[inline]
pub fn move_footprint(board: &Board, mv: Move) -> u64 {
    let from = mv.from_sq();
    let to = mv.to_sq();
    let mut fp = (1u64 << from) | (1u64 << to);
    if let Some((_, pk)) = board.piece_at(from) {
        if matches!(pk, PieceKind::Bishop | PieceKind::Rook | PieceKind::Queen) {
            let f1 = file_of(from) as i8;
            let r1 = rank_of(from) as i8;
            let f2 = file_of(to) as i8;
            let r2 = rank_of(to) as i8;
            let df = (f2 - f1).signum();
            let dr = (r2 - r1).signum();
            let mut cf = f1 + df;
            let mut cr = r1 + dr;
            while cf != f2 || cr != r2 {
                fp |= 1u64 << sq_of(cf as u8, cr as u8);
                cf += df;
                cr += dr;
            }
        }
    }
    fp
}

#[inline]
fn is_simple_quiet(mv: Move) -> bool {
    !mv.is_capture()
        && !mv.is_ep()
        && !mv.is_castle_k()
        && !mv.is_castle_q()
        && mv.promo().is_none()
        && !mv.is_double_push()
}

pub fn measure_position_commutativity(board: &mut Board, max_triples: u64) -> CommutativityStats {
    let mut stats = CommutativityStats::default();
    let mut w_moves = Vec::with_capacity(64);
    board.generate_legal_moves(&mut w_moves);

    let mut b_moves = Vec::with_capacity(64);
    let mut w2_moves = Vec::with_capacity(64);

    for &w1 in &w_moves {
        let fp_w1 = move_footprint(board, w1);
        let u1 = board.make_move(w1);
        board.generate_legal_moves(&mut b_moves);
        for &b1 in &b_moves {
            let fp_b1 = move_footprint(board, b1);
            let u2 = board.make_move(b1);
            board.generate_legal_moves(&mut w2_moves);
            for &w2 in &w2_moves {
                if stats.total_triples >= max_triples {
                    board.unmake_move(b1, u2);
                    board.unmake_move(w1, u1);
                    return stats;
                }
                stats.total_triples += 1;

                let fp_w2 = move_footprint(board, w2);
                let indep = is_simple_quiet(w1)
                    && is_simple_quiet(b1)
                    && is_simple_quiet(w2)
                    && (fp_w1 & fp_w2) == 0
                    && (fp_w1 & fp_b1) == 0
                    && (fp_b1 & fp_w2) == 0;
                if indep {
                    stats.independent_triples += 1;
                }

                let u3 = board.make_move(w2);
                let k12 = SimpleKey::from_board(board);
                board.unmake_move(w2, u3);

                // Undo to root and try w2 -> b1 -> w1
                board.unmake_move(b1, u2);
                board.unmake_move(w1, u1);

                let mut root_legal = Vec::new();
                board.generate_legal_moves(&mut root_legal);
                if root_legal.contains(&w2) {
                    let v1 = board.make_move(w2);
                    let mut l2 = Vec::new();
                    board.generate_legal_moves(&mut l2);
                    if l2.contains(&b1) {
                        let v2 = board.make_move(b1);
                        let mut l3 = Vec::new();
                        board.generate_legal_moves(&mut l3);
                        if l3.contains(&w1) {
                            let v3 = board.make_move(w1);
                            let k21 = SimpleKey::from_board(board);
                            if k12 == k21 {
                                stats.commuting_triples += 1;
                            }
                            board.unmake_move(w1, v3);
                        }
                        board.unmake_move(b1, v2);
                    }
                    board.unmake_move(w2, v1);
                }

                // Restore state for loop continuation
                let _ = board.make_move(w1);
                let _ = board.make_move(b1);
            }
            board.unmake_move(b1, u2);
        }
        board.unmake_move(w1, u1);
    }

    stats
}

#[derive(Debug, Clone, Default)]
pub struct PorStats {
    pub nodes_expanded: u64,
    pub leaves: u64,
    pub tt_probes: u64,
    pub tt_hits: u64,
    pub ghi_skips: u64,
    pub max_depth_reached: u16,
    pub por_killer_injections: u64,
    pub por_killer_hits: u64,
    pub por_commuted_tt_hits: u64,
    pub wall_ms: f64,
}

#[derive(Debug, Clone, Copy)]
struct TtEntry {
    pn: u32,
    dn: u32,
    best_move: Option<Move>,
}

#[derive(Debug, Clone, Copy)]
struct EvalResult {
    pn: u32,
    dn: u32,
    relied_on_cycle: bool,
    best_move: Option<Move>,
}

pub struct PorDfpnSolver {
    goal: SolveGoal,
    max_ply: Option<u16>,
    node_limit: u64,
    time_limit_ms: u64,
    tt: HashMap<u64, TtEntry>,
    cycle_witnesses: HashMap<(u64, u64), Move>,
    path_counts: HashMap<u64, u8>,
    stats: PorStats,
    start_time: Instant,
    aborted: bool,
}

impl PorDfpnSolver {
    pub fn new(goal: SolveGoal, max_ply: Option<u16>, node_limit: u64, time_limit_ms: u64) -> Self {
        Self {
            goal,
            max_ply,
            node_limit,
            time_limit_ms,
            tt: HashMap::with_capacity(1 << 16),
            cycle_witnesses: HashMap::new(),
            path_counts: HashMap::with_capacity(256),
            stats: PorStats::default(),
            start_time: Instant::now(),
            aborted: false,
        }
    }

    pub fn solve(&mut self, root: &Board) -> (SolveResult, PorStats) {
        self.tt.clear();
        self.cycle_witnesses.clear();
        self.path_counts.clear();
        self.stats = PorStats::default();
        self.start_time = Instant::now();
        self.aborted = false;

        let mut board = root.clone();
        let root_fen = board.to_fen();

        let res = self.mid(&mut board, 0, INF, INF, 0, None);
        self.stats.wall_ms = self.start_time.elapsed().as_secs_f64() * 1000.0;

        let status = if self.aborted {
            SolveStatus::UnknownTimeout
        } else if res.pn == 0 {
            SolveStatus::Proven
        } else if res.dn == 0 {
            SolveStatus::Disproven
        } else {
            SolveStatus::UnknownTimeout
        };

        let certificate = match status {
            SolveStatus::Proven => Some(self.extract_certificate(root, &root_fen, true)),
            SolveStatus::Disproven => Some(self.extract_certificate(root, &root_fen, false)),
            SolveStatus::UnknownTimeout => None,
        };

        let base = proof_core::SearchStats {
            nodes_expanded: self.stats.nodes_expanded,
            leaves: self.stats.leaves,
            tt_probes: self.stats.tt_probes,
            tt_hits: self.stats.tt_hits,
            ghi_skips: self.stats.ghi_skips,
            max_depth_reached: self.stats.max_depth_reached,
            wall_ms: self.stats.wall_ms,
        };

        (
            SolveResult {
                status,
                stats: base,
                certificate,
            },
            self.stats.clone(),
        )
    }

    #[inline]
    fn make_tt_key(&self, board: &Board, ply: u16) -> u64 {
        let mut h = board.pos_hash;
        let hmc_mix = (board.halfmove_clock as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= hmc_mix.rotate_left(17);
        if self.max_ply.is_some() {
            let ply_mix = (ply as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            h ^= ply_mix.rotate_left(31);
        }
        h
    }

    #[inline]
    fn advance_path_sig(sig: u64, pos_hash: u64) -> u64 {
        sig.rotate_left(13) ^ pos_hash.wrapping_mul(0x94D0_49BB_1331_11EB)
    }

    fn check_limits(&mut self) -> bool {
        if self.aborted {
            return true;
        }
        if self.stats.nodes_expanded >= self.node_limit {
            self.aborted = true;
            return true;
        }
        if (self.stats.nodes_expanded & 1023) == 0
            && self.start_time.elapsed().as_millis() as u64 >= self.time_limit_ms
        {
            self.aborted = true;
            return true;
        }
        false
    }

    fn evaluate_terminal(
        &self,
        board: &mut Board,
        ply: u16,
        rep_count: u8,
        legal: &mut Vec<Move>,
    ) -> Option<(u32, u32, bool, TerminalReason)> {
        if rep_count >= 2 {
            let (pn, dn) = match self.goal {
                SolveGoal::ForceWin { .. } => (INF, 0),
                SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
            };
            return Some((pn, dn, true, TerminalReason::ThreefoldRepetition));
        }
        if let Some(limit) = self.max_ply {
            if ply >= limit {
                if board.is_in_check(board.side) && !board.has_legal_moves() {
                    let winner = board.side.opposite();
                    let prover_wins = match self.goal {
                        SolveGoal::ForceWin { attacker } => winner == attacker,
                        SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
                    };
                    let (pn, dn) = if prover_wins { (0, INF) } else { (INF, 0) };
                    return Some((pn, dn, false, TerminalReason::Checkmate));
                }
                let (pn, dn) = match self.goal {
                    SolveGoal::ForceWin { .. } => (INF, 0),
                    SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
                };
                return Some((pn, dn, false, TerminalReason::HorizonLimit));
            }
        }
        if board.is_insufficient_material() {
            let (pn, dn) = match self.goal {
                SolveGoal::ForceWin { .. } => (INF, 0),
                SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
            };
            return Some((pn, dn, false, TerminalReason::InsufficientMaterial));
        }
        board.generate_legal_moves(legal);
        if legal.is_empty() {
            if board.is_in_check(board.side) {
                let winner = board.side.opposite();
                let prover_wins = match self.goal {
                    SolveGoal::ForceWin { attacker } => winner == attacker,
                    SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
                };
                let (pn, dn) = if prover_wins { (0, INF) } else { (INF, 0) };
                return Some((pn, dn, false, TerminalReason::Checkmate));
            } else {
                let (pn, dn) = match self.goal {
                    SolveGoal::ForceWin { .. } => (INF, 0),
                    SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
                };
                return Some((pn, dn, false, TerminalReason::Stalemate));
            }
        }
        if board.halfmove_clock >= 100 {
            let (pn, dn) = match self.goal {
                SolveGoal::ForceWin { .. } => (INF, 0),
                SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
            };
            return Some((pn, dn, false, TerminalReason::FiftyMoveRule));
        }
        None
    }

    fn order_moves(board: &Board, moves: &mut [Move], killer: Option<Move>) {
        moves.sort_by_key(|&mv| {
            if Some(mv) == killer {
                return -10_000i32;
            }
            let mut score = 0i32;
            if mv.promo().is_some() {
                score -= 1000;
            }
            if mv.is_capture() {
                score -= 500;
            }
            if mv.is_castle_k() || mv.is_castle_q() {
                score -= 50;
            }
            let to_f = (mv.to_sq() % 8) as i32;
            let to_r = (mv.to_sq() / 8) as i32;
            let cfg = board.config();
            let cx = (cfg.width as i32) / 2;
            let cy = (cfg.height as i32) / 2;
            score += (to_f - cx).abs() + (to_r - cy).abs();
            score
        });
    }

    fn mid(
        &mut self,
        board: &mut Board,
        ply: u16,
        th_pn: u32,
        th_dn: u32,
        path_sig: u64,
        por_killer: Option<Move>,
    ) -> EvalResult {
        if ply > self.stats.max_depth_reached {
            self.stats.max_depth_reached = ply;
        }
        if self.check_limits() {
            return EvalResult {
                pn: 1,
                dn: 1,
                relied_on_cycle: false,
                best_move: None,
            };
        }

        self.stats.nodes_expanded += 1;

        let rep_count = *self.path_counts.get(&board.pos_hash).unwrap_or(&0);
        let tt_key = self.make_tt_key(board, ply);
        let on_active_path = rep_count >= 1;

        if !on_active_path {
            self.stats.tt_probes += 1;
            if let Some(&entry) = self.tt.get(&tt_key) {
                self.stats.tt_hits += 1;
                if entry.pn == 0 || entry.dn == 0 || entry.pn >= th_pn || entry.dn >= th_dn {
                    return EvalResult {
                        pn: entry.pn,
                        dn: entry.dn,
                        relied_on_cycle: false,
                        best_move: entry.best_move,
                    };
                }
            }
        } else {
            self.stats.ghi_skips += 1;
        }

        let mut legal = Vec::with_capacity(64);
        if let Some((pn, dn, relied, _)) = self.evaluate_terminal(board, ply, rep_count, &mut legal)
        {
            self.stats.leaves += 1;
            if !relied && !on_active_path {
                self.tt.insert(
                    tt_key,
                    TtEntry {
                        pn,
                        dn,
                        best_move: None,
                    },
                );
            }
            return EvalResult {
                pn,
                dn,
                relied_on_cycle: relied,
                best_move: None,
            };
        }

        Self::order_moves(board, &mut legal, por_killer);
        let is_or = self.goal.is_or_node(board.side);
        let next_sig = Self::advance_path_sig(path_sig, board.pos_hash);

        *self.path_counts.entry(board.pos_hash).or_insert(0) += 1;

        let n_children = legal.len();
        let mut child_pn = vec![1u32; n_children];
        let mut child_dn = vec![1u32; n_children];
        let mut child_relied = vec![false; n_children];
        let mut child_best_move: Vec<Option<Move>> = vec![None; n_children];
        let mut child_fp = Vec::with_capacity(n_children);
        for &mv in &legal {
            child_fp.push(move_footprint(board, mv));
        }

        let mut sub_legal = Vec::with_capacity(64);
        for (i, &mv) in legal.iter().enumerate() {
            let undo = board.make_move(mv);
            let c_rep = *self.path_counts.get(&board.pos_hash).unwrap_or(&0);
            if c_rep == 0 {
                let c_key = self.make_tt_key(board, ply + 1);
                self.stats.tt_probes += 1;
                if let Some(&entry) = self.tt.get(&c_key) {
                    self.stats.tt_hits += 1;
                    if por_killer.is_some() && (entry.pn == 0 || entry.dn == 0) {
                        self.stats.por_commuted_tt_hits += 1;
                    }
                    child_pn[i] = entry.pn;
                    child_dn[i] = entry.dn;
                    child_best_move[i] = entry.best_move;
                    board.unmake_move(mv, undo);
                    continue;
                }
            } else {
                self.stats.ghi_skips += 1;
            }
            if let Some((pn, dn, relied, _)) =
                self.evaluate_terminal(board, ply + 1, c_rep, &mut sub_legal)
            {
                child_pn[i] = pn;
                child_dn[i] = dn;
                child_relied[i] = relied;
            }
            board.unmake_move(mv, undo);
        }

        // Track solved siblings (w1, fp(w1), refutation_b1) for commutative killer injection
        let mut solved_siblings: Vec<(u64, Move)> = Vec::new();

        let final_relied;
        let mut best_move = None;

        let (cur_pn, cur_dn) = loop {
            let (pn, dn, best_idx, second_val) = if is_or {
                let mut min_pn = INF;
                let mut second_pn = INF;
                let mut min_idx = 0usize;
                let mut sum_dn = 0u32;
                for i in 0..n_children {
                    let p = child_pn[i];
                    if p < min_pn {
                        second_pn = min_pn;
                        min_pn = p;
                        min_idx = i;
                    } else if p < second_pn {
                        second_pn = p;
                    }
                    sum_dn = sum_dn.saturating_add(child_dn[i]).min(INF);
                }
                (min_pn, sum_dn, min_idx, second_pn)
            } else {
                let mut min_dn = INF;
                let mut second_dn = INF;
                let mut min_idx = 0usize;
                let mut sum_pn = 0u32;
                for i in 0..n_children {
                    let d = child_dn[i];
                    if d < min_dn {
                        second_dn = min_dn;
                        min_dn = d;
                        min_idx = i;
                    } else if d < second_dn {
                        second_dn = d;
                    }
                    sum_pn = sum_pn.saturating_add(child_pn[i]).min(INF);
                }
                (sum_pn, min_dn, min_idx, second_dn)
            };

            if pn == 0 {
                if is_or {
                    best_move = Some(legal[best_idx]);
                    final_relied = child_relied[best_idx];
                } else {
                    final_relied = child_relied.iter().any(|&r| r);
                }
                break (pn, dn);
            }
            if dn == 0 {
                if !is_or {
                    best_move = Some(legal[best_idx]);
                    final_relied = child_relied[best_idx];
                } else {
                    final_relied = child_relied.iter().any(|&r| r);
                }
                break (pn, dn);
            }

            if pn >= th_pn || dn >= th_dn || self.aborted {
                final_relied = child_relied.iter().any(|&r| r);
                break (pn, dn);
            }

            let (c_th_pn, c_th_dn) = if is_or {
                let c_pn = th_pn.min(second_val.saturating_add(1)).min(INF);
                let c_dn = if th_dn >= INF {
                    INF
                } else {
                    (th_dn - dn).saturating_add(child_dn[best_idx]).min(INF)
                };
                (c_pn, c_dn)
            } else {
                let c_pn = if th_pn >= INF {
                    INF
                } else {
                    (th_pn - pn).saturating_add(child_pn[best_idx]).min(INF)
                };
                let c_dn = th_dn.min(second_val.saturating_add(1)).min(INF);
                (c_pn, c_dn)
            };

            let mv = legal[best_idx];
            let fp_mv = child_fp[best_idx];

            // Find commutative POR killer from independent solved sibling
            let mut injected_killer = None;
            if is_simple_quiet(mv) {
                for &(sib_fp, sib_killer) in &solved_siblings {
                    if (fp_mv & sib_fp) == 0 {
                        injected_killer = Some(sib_killer);
                        self.stats.por_killer_injections += 1;
                        break;
                    }
                }
            }

            let undo = board.make_move(mv);
            let c_res = self.mid(board, ply + 1, c_th_pn, c_th_dn, next_sig, injected_killer);
            board.unmake_move(mv, undo);

            if injected_killer.is_some() && c_res.best_move == injected_killer {
                self.stats.por_killer_hits += 1;
            }

            child_pn[best_idx] = c_res.pn;
            child_dn[best_idx] = c_res.dn;
            child_relied[best_idx] = c_res.relied_on_cycle;
            if c_res.best_move.is_some() {
                child_best_move[best_idx] = c_res.best_move;
            }

            if (c_res.pn == 0 || c_res.dn == 0) && is_simple_quiet(mv) {
                if let Some(bm) = c_res.best_move {
                    if is_simple_quiet(bm) {
                        solved_siblings.push((fp_mv, bm));
                    }
                }
            }
        };

        if let Some(c) = self.path_counts.get_mut(&board.pos_hash) {
            *c -= 1;
            if *c == 0 {
                self.path_counts.remove(&board.pos_hash);
            }
        }

        if (cur_pn == 0 || cur_dn == 0) && !final_relied && !on_active_path {
            self.tt.insert(
                tt_key,
                TtEntry {
                    pn: cur_pn,
                    dn: cur_dn,
                    best_move,
                },
            );
        } else if !final_relied && !on_active_path && !self.aborted {
            self.tt.insert(
                tt_key,
                TtEntry {
                    pn: cur_pn,
                    dn: cur_dn,
                    best_move,
                },
            );
        } else if (cur_pn == 0 || cur_dn == 0) && (final_relied || on_active_path) {
            if let Some(mv) = best_move {
                self.cycle_witnesses.insert((next_sig, tt_key), mv);
            }
        }

        EvalResult {
            pn: cur_pn,
            dn: cur_dn,
            relied_on_cycle: final_relied,
            best_move,
        }
    }

    fn extract_certificate(&mut self, root: &Board, root_fen: &str, proven: bool) -> ProofCertificate {
        let mut board = root.clone();
        let mut nodes: Vec<ProofNode> = Vec::new();
        let mut dag_cache: HashMap<u64, usize> = HashMap::new();
        let mut active_nodes: HashMap<u64, usize> = HashMap::new();
        let mut path_counts: HashMap<u64, u8> = HashMap::new();

        let mut legal = Vec::new();
        if let Some((_, _, _, reason)) = self.evaluate_terminal(&mut board, 0, 0, &mut legal) {
            return ProofCertificate {
                variant: root.variant,
                root_fen: root_fen.to_string(),
                goal: self.goal,
                max_ply: self.max_ply,
                proven,
                root_idx: 0,
                nodes: Vec::new(),
                root_terminal: Some(reason),
            };
        }

        let root_idx = self.build_cert_node(
            &mut board,
            0,
            0,
            proven,
            &mut nodes,
            &mut dag_cache,
            &mut active_nodes,
            &mut path_counts,
        );

        ProofCertificate {
            variant: root.variant,
            root_fen: root_fen.to_string(),
            goal: self.goal,
            max_ply: self.max_ply,
            proven,
            root_idx,
            nodes,
            root_terminal: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_cert_node(
        &mut self,
        board: &mut Board,
        ply: u16,
        path_sig: u64,
        proven: bool,
        nodes: &mut Vec<ProofNode>,
        dag_cache: &mut HashMap<u64, usize>,
        active_nodes: &mut HashMap<u64, usize>,
        path_counts: &mut HashMap<u64, u8>,
    ) -> usize {
        let rep_count = *path_counts.get(&board.pos_hash).unwrap_or(&0);
        let tt_key = self.make_tt_key(board, ply);
        let next_sig = Self::advance_path_sig(path_sig, board.pos_hash);

        if rep_count == 0 {
            if let Some(&existing_idx) = dag_cache.get(&tt_key) {
                return existing_idx;
            }
        }

        let node_idx = nodes.len();
        let is_or = self.goal.is_or_node(board.side);
        nodes.push(ProofNode {
            state_hash: board.pos_hash,
            halfmove_clock: board.halfmove_clock,
            ply,
            is_or_node: is_or,
            edges: Vec::new(),
        });

        if rep_count == 0 {
            dag_cache.insert(tt_key, node_idx);
        }
        active_nodes.insert(tt_key, node_idx);
        *path_counts.entry(board.pos_hash).or_insert(0) += 1;

        let witness_chooses_one = if proven { is_or } else { !is_or };

        let mut legal = Vec::with_capacity(64);
        board.generate_legal_moves(&mut legal);

        let mut edges = Vec::new();
        if witness_chooses_one {
            let chosen_mv =
                self.find_witness_move(board, ply, tt_key, next_sig, proven, &legal, path_counts);
            let target = self.expand_child(
                board,
                chosen_mv,
                ply,
                next_sig,
                proven,
                nodes,
                dag_cache,
                active_nodes,
                path_counts,
            );
            edges.push((chosen_mv, target));
        } else {
            for &mv in &legal {
                let target = self.expand_child(
                    board,
                    mv,
                    ply,
                    next_sig,
                    proven,
                    nodes,
                    dag_cache,
                    active_nodes,
                    path_counts,
                );
                edges.push((mv, target));
            }
        }

        nodes[node_idx].edges = edges;

        if let Some(c) = path_counts.get_mut(&board.pos_hash) {
            *c -= 1;
            if *c == 0 {
                path_counts.remove(&board.pos_hash);
            }
        }
        active_nodes.remove(&tt_key);

        node_idx
    }

    #[allow(clippy::too_many_arguments)]
    fn expand_child(
        &mut self,
        board: &mut Board,
        mv: Move,
        ply: u16,
        next_sig: u64,
        proven: bool,
        nodes: &mut Vec<ProofNode>,
        dag_cache: &mut HashMap<u64, usize>,
        active_nodes: &mut HashMap<u64, usize>,
        path_counts: &mut HashMap<u64, u8>,
    ) -> ProofEdgeTarget {
        let undo = board.make_move(mv);
        let child_ply = ply + 1;
        let c_rep = *path_counts.get(&board.pos_hash).unwrap_or(&0);
        let mut sub_legal = Vec::new();
        let target = if let Some((_, _, _, reason)) =
            self.evaluate_terminal(board, child_ply, c_rep, &mut sub_legal)
        {
            ProofEdgeTarget::Terminal(reason)
        } else {
            let c_tt_key = self.make_tt_key(board, child_ply);
            if let Some(&ancestor_idx) = active_nodes.get(&c_tt_key) {
                ProofEdgeTarget::Node(ancestor_idx)
            } else if c_rep >= 1 && !self.goal.witness_is_strict_win(proven) {
                ProofEdgeTarget::Terminal(TerminalReason::CycleDraw)
            } else {
                let child_idx = self.build_cert_node(
                    board,
                    child_ply,
                    next_sig,
                    proven,
                    nodes,
                    dag_cache,
                    active_nodes,
                    path_counts,
                );
                ProofEdgeTarget::Node(child_idx)
            }
        };
        board.unmake_move(mv, undo);
        target
    }

    #[allow(clippy::too_many_arguments)]
    fn find_witness_move(
        &mut self,
        board: &mut Board,
        ply: u16,
        tt_key: u64,
        next_sig: u64,
        proven: bool,
        legal: &[Move],
        path_counts: &HashMap<u64, u8>,
    ) -> Move {
        if let Some(&mv) = self.cycle_witnesses.get(&(next_sig, tt_key)) {
            if legal.contains(&mv) {
                return mv;
            }
        }
        if let Some(entry) = self.tt.get(&tt_key) {
            if let Some(mv) = entry.best_move {
                let ok = if proven { entry.pn == 0 } else { entry.dn == 0 };
                if ok && legal.contains(&mv) {
                    return mv;
                }
            }
        }

        let mut sub_legal = Vec::new();
        for &mv in legal {
            let undo = board.make_move(mv);
            let c_rep = *path_counts.get(&board.pos_hash).unwrap_or(&0);
            if let Some((pn, dn, _, _)) =
                self.evaluate_terminal(board, ply + 1, c_rep, &mut sub_legal)
            {
                let match_goal = if proven { pn == 0 } else { dn == 0 };
                board.unmake_move(mv, undo);
                if match_goal {
                    return mv;
                }
                continue;
            }
            if c_rep == 0 {
                let c_key = self.make_tt_key(board, ply + 1);
                if let Some(entry) = self.tt.get(&c_key) {
                    let match_goal = if proven {
                        entry.pn == 0
                    } else {
                        entry.dn == 0
                    };
                    if match_goal {
                        board.unmake_move(mv, undo);
                        return mv;
                    }
                }
            }
            board.unmake_move(mv, undo);
        }

        let rem_ply = self.max_ply.map(|m| m.saturating_sub(ply));
        let mut sub_rel = proof_core::DfpnSolver::new(proof_core::DfpnConfig {
            goal: self.goal,
            max_ply: rem_ply,
            node_limit: self.node_limit,
            time_limit_ms: self.time_limit_ms,
        });
        let res = sub_rel.solve(board);
        if let Some(cert) = res.certificate {
            if let Some(node) = cert.nodes.get(cert.root_idx) {
                if let Some(&(mv, _)) = node.edges.first() {
                    if legal.contains(&mv) {
                        return mv;
                    }
                }
            }
        }
        legal[0]
    }
}
