use crate::certificate::{ProofCertificate, ProofEdgeTarget, ProofNode, TerminalReason};
use crate::goal::{SolveGoal, SolveStatus};
use board_core::{Board, Move};
use std::collections::HashMap;
use std::time::Instant;

pub const INF: u32 = 1_000_000_000;

/// Domain-agnostic heuristic prior trait for initializing `(pn, dn)` on unvisited children
/// and optionally adjusting move ordering without compromising df-pn soundness.
pub trait ProofPrior {
    /// Return bounded heuristic initial `(pn, dn)` for an unvisited non-terminal child.
    /// Values are clamped into `1..=512` by the caller so priors can never forge `0` or `INF`.
    fn init_pn_dn(&self, board: &Board, goal: SolveGoal, ply: u16) -> (u32, u32);

    /// Optional move-ordering bonus (lower sorts earlier). Default is `0`.
    fn move_order_bonus(&self, _board: &Board, _mv: Move, _ply: u16) -> i32 {
        0
    }
}

/// Default unit prior (`pn=1, dn=1`, zero move-order bonus), matching classic df-pn.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnitPrior;

impl ProofPrior for UnitPrior {
    #[inline]
    fn init_pn_dn(&self, _board: &Board, _goal: SolveGoal, _ply: u16) -> (u32, u32) {
        (1, 1)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DfpnConfig {
    pub goal: SolveGoal,
    pub max_ply: Option<u16>,
    pub node_limit: u64,
    pub time_limit_ms: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SearchStats {
    pub nodes_expanded: u64,
    pub leaves: u64,
    pub tt_probes: u64,
    pub tt_hits: u64,
    pub ghi_skips: u64,
    pub max_depth_reached: u16,
    pub wall_ms: f64,
}

impl SearchStats {
    pub fn tt_hit_rate(&self) -> f64 {
        if self.tt_probes == 0 {
            0.0
        } else {
            self.tt_hits as f64 / self.tt_probes as f64
        }
    }

    pub fn nodes_per_sec(&self) -> f64 {
        if self.wall_ms <= 0.0 {
            0.0
        } else {
            (self.nodes_expanded as f64) / (self.wall_ms / 1000.0)
        }
    }

    pub fn ns_per_node(&self) -> f64 {
        if self.nodes_expanded == 0 {
            0.0
        } else {
            (self.wall_ms * 1_000_000.0) / (self.nodes_expanded as f64)
        }
    }
}

#[derive(Debug, Clone)]
pub struct SolveResult {
    pub status: SolveStatus,
    pub stats: SearchStats,
    pub certificate: Option<ProofCertificate>,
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

pub struct DfpnSolver {
    config: DfpnConfig,
    tt: HashMap<u64, TtEntry>,
    /// Path-specific witness moves for nodes solved with cycle reliance (`GHI`-safe).
    cycle_witnesses: HashMap<(u64, u64), Move>,
    path_counts: HashMap<u64, u8>,
    stats: SearchStats,
    start_time: Instant,
    aborted: bool,
}

impl DfpnSolver {
    pub fn new(config: DfpnConfig) -> Self {
        Self {
            config,
            tt: HashMap::with_capacity(1 << 16),
            cycle_witnesses: HashMap::new(),
            path_counts: HashMap::with_capacity(256),
            stats: SearchStats::default(),
            start_time: Instant::now(),
            aborted: false,
        }
    }

    pub fn solve(&mut self, root: &Board) -> SolveResult {
        let unit = UnitPrior;
        self.solve_with_prior(root, &unit)
    }

    pub fn solve_with_prior<P: ProofPrior>(&mut self, root: &Board, prior: &P) -> SolveResult {
        self.tt.clear();
        self.cycle_witnesses.clear();
        self.path_counts.clear();
        self.stats = SearchStats::default();
        self.start_time = Instant::now();
        self.aborted = false;

        let mut board = root.clone();
        let root_fen = board.to_fen();

        let res = self.mid_with_prior(&mut board, 0, INF, INF, 0, prior);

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

        SolveResult {
            status,
            stats: self.stats.clone(),
            certificate,
        }
    }

    #[inline]
    fn make_tt_key(&self, board: &Board, ply: u16) -> u64 {
        let mut h = board.pos_hash;
        // Include halfmove_clock (50-move rule) and remaining ply if bounded
        let hmc_mix = (board.halfmove_clock as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= hmc_mix.rotate_left(17);
        if self.config.max_ply.is_some() {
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
        if self.stats.nodes_expanded >= self.config.node_limit {
            self.aborted = true;
            return true;
        }
        if (self.stats.nodes_expanded & 1023) == 0
            && self.start_time.elapsed().as_millis() as u64 >= self.config.time_limit_ms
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
            let (pn, dn) = match self.config.goal {
                SolveGoal::ForceWin { .. } => (INF, 0),
                SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
            };
            return Some((pn, dn, true, TerminalReason::ThreefoldRepetition));
        }

        if let Some(limit) = self.config.max_ply {
            if ply >= limit {
                if board.is_in_check(board.side) && !board.has_legal_moves() {
                    let winner = board.side.opposite();
                    let prover_wins = match self.config.goal {
                        SolveGoal::ForceWin { attacker } => winner == attacker,
                        SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
                    };
                    let (pn, dn) = if prover_wins { (0, INF) } else { (INF, 0) };
                    return Some((pn, dn, false, TerminalReason::Checkmate));
                }
                let (pn, dn) = match self.config.goal {
                    SolveGoal::ForceWin { .. } => (INF, 0),
                    SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
                };
                return Some((pn, dn, false, TerminalReason::HorizonLimit));
            }
        }

        if board.is_insufficient_material() {
            let (pn, dn) = match self.config.goal {
                SolveGoal::ForceWin { .. } => (INF, 0),
                SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
            };
            return Some((pn, dn, false, TerminalReason::InsufficientMaterial));
        }

        board.generate_legal_moves(legal);
        if legal.is_empty() {
            if board.is_in_check(board.side) {
                let winner = board.side.opposite();
                let prover_wins = match self.config.goal {
                    SolveGoal::ForceWin { attacker } => winner == attacker,
                    SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
                };
                let (pn, dn) = if prover_wins { (0, INF) } else { (INF, 0) };
                return Some((pn, dn, false, TerminalReason::Checkmate));
            } else {
                let (pn, dn) = match self.config.goal {
                    SolveGoal::ForceWin { .. } => (INF, 0),
                    SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
                };
                return Some((pn, dn, false, TerminalReason::Stalemate));
            }
        }

        if board.halfmove_clock >= 100 {
            let (pn, dn) = match self.config.goal {
                SolveGoal::ForceWin { .. } => (INF, 0),
                SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
            };
            return Some((pn, dn, false, TerminalReason::FiftyMoveRule));
        }

        None
    }

    fn order_moves_with_prior<P: ProofPrior>(board: &Board, moves: &mut [Move], ply: u16, prior: &P) {
        moves.sort_by_key(|&mv| {
            let mut score = prior.move_order_bonus(board, mv, ply);
            if mv.promo().is_some() {
                score -= 1000;
            }
            if mv.is_capture() {
                score -= 500;
            }
            if mv.is_castle_k() || mv.is_castle_q() {
                score -= 50;
            }
            // Slight bias toward center moves on non-captures
            let to_f = (mv.to_sq() % 8) as i32;
            let to_r = (mv.to_sq() / 8) as i32;
            let cfg = board.config();
            let cx = (cfg.width as i32) / 2;
            let cy = (cfg.height as i32) / 2;
            score += (to_f - cx).abs() + (to_r - cy).abs();
            score
        });
    }

    fn mid_with_prior<P: ProofPrior>(
        &mut self,
        board: &mut Board,
        ply: u16,
        th_pn: u32,
        th_dn: u32,
        path_sig: u64,
        prior: &P,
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

        // If this position is already on the active stack once, reading/writing TT is unsafe (GHI).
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
        if let Some((pn, dn, relied, _reason)) =
            self.evaluate_terminal(board, ply, rep_count, &mut legal)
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

        Self::order_moves_with_prior(board, &mut legal, ply, prior);
        let is_or = self.config.goal.is_or_node(board.side);
        let next_sig = Self::advance_path_sig(path_sig, board.pos_hash);

        *self.path_counts.entry(board.pos_hash).or_insert(0) += 1;

        // Child state cache for this MID invocation
        let n_children = legal.len();
        let mut child_pn = vec![1u32; n_children];
        let mut child_dn = vec![1u32; n_children];
        let mut child_relied = vec![false; n_children];
        let mut child_best_move: Vec<Option<Move>> = vec![None; n_children];

        // Seed children from TT first (O(1)) before terminal checks
        let mut sub_legal = Vec::with_capacity(64);
        for (i, &mv) in legal.iter().enumerate() {
            let undo = board.make_move(mv);
            let c_rep = *self.path_counts.get(&board.pos_hash).unwrap_or(&0);
            if c_rep == 0 {
                let c_key = self.make_tt_key(board, ply + 1);
                self.stats.tt_probes += 1;
                if let Some(&entry) = self.tt.get(&c_key) {
                    self.stats.tt_hits += 1;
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
            } else {
                let (p0, d0) = prior.init_pn_dn(board, self.config.goal, ply + 1);
                child_pn[i] = p0.clamp(1, 512);
                child_dn[i] = d0.clamp(1, 512);
            }
            board.unmake_move(mv, undo);
        }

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
            let undo = board.make_move(mv);
            let c_res = self.mid_with_prior(board, ply + 1, c_th_pn, c_th_dn, next_sig, prior);
            board.unmake_move(mv, undo);

            child_pn[best_idx] = c_res.pn;
            child_dn[best_idx] = c_res.dn;
            child_relied[best_idx] = c_res.relied_on_cycle;
            if c_res.best_move.is_some() {
                child_best_move[best_idx] = c_res.best_move;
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
            // Intermediate bounds update (without cycle pollution)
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

        // Check if root itself is already terminal
        let mut legal = Vec::new();
        if let Some((_, _, _, reason)) = self.evaluate_terminal(&mut board, 0, 0, &mut legal) {
            return ProofCertificate {
                variant: root.variant,
                root_fen: root_fen.to_string(),
                goal: self.config.goal,
                max_ply: self.config.max_ply,
                proven,
                root_idx: 0,
                nodes: Vec::new(),
                root_terminal: Some(reason),
            };
        }

        let root_idx = self
            .build_cert_node(
                &mut board,
                0,
                0,
                proven,
                &mut nodes,
                &mut dag_cache,
                &mut active_nodes,
                &mut path_counts,
            )
            .expect("root cannot be terminal");

        ProofCertificate {
            variant: root.variant,
            root_fen: root_fen.to_string(),
            goal: self.config.goal,
            max_ply: self.config.max_ply,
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
    ) -> Option<usize> {
        let rep_count = *path_counts.get(&board.pos_hash).unwrap_or(&0);
        let tt_key = self.make_tt_key(board, ply);
        let next_sig = Self::advance_path_sig(path_sig, board.pos_hash);

        if rep_count == 0 {
            if let Some(&existing_idx) = dag_cache.get(&tt_key) {
                return Some(existing_idx);
            }
        }

        let node_idx = nodes.len();
        let is_or = self.config.goal.is_or_node(board.side);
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
            let chosen_mv = self.find_witness_move(
                board,
                ply,
                tt_key,
                path_sig,
                next_sig,
                proven,
                &legal,
                path_counts,
            );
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

        Some(node_idx)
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
            } else if c_rep >= 1 && !self.config.goal.witness_is_strict_win(proven) {
                ProofEdgeTarget::Terminal(TerminalReason::CycleDraw)
            } else {
                let child_idx = self
                    .build_cert_node(
                        board,
                        child_ply,
                        next_sig,
                        proven,
                        nodes,
                        dag_cache,
                        active_nodes,
                        path_counts,
                    )
                    .expect("non-terminal child must build");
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
        path_sig: u64,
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

        // Check direct terminal or TT-solved child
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

        // Fallback: locally solve this subtree with current ancestor path_counts (excluding current node's +1)
        let mut sub_counts = path_counts.clone();
        if let Some(c) = sub_counts.get_mut(&board.pos_hash) {
            if *c > 1 {
                *c -= 1;
            } else {
                sub_counts.remove(&board.pos_hash);
            }
        }
        let mut sub = DfpnSolver::new(DfpnConfig {
            goal: self.config.goal,
            max_ply: self.config.max_ply,
            node_limit: self.config.node_limit,
            time_limit_ms: self.config.time_limit_ms,
        });
        sub.path_counts = sub_counts;
        let mut b_clone = board.clone();
        let unit = UnitPrior;
        let res = sub.mid_with_prior(&mut b_clone, ply, INF, INF, path_sig, &unit);
        if let Some(mv) = res.best_move {
            if legal.contains(&mv) {
                return mv;
            }
        }

        legal[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::certificate::ProofEdgeTarget;
    use crate::verifier::{trim_certificate, verify_certificate};
    use board_core::{Color, Variant};

    #[test]
    fn test_mate_in_1_and_2_verified() {
        // Mate in 1: White Qf7# (or Qa8#): 6k1/5ppp/8/8/8/8/5PPP/4Q1K1 w - - 0 1 -> Qe8#
        let b1 = Board::from_fen(
            Variant::Standard8x8,
            "6k1/5ppp/8/8/8/8/5PPP/4Q1K1 w - - 0 1",
        )
        .unwrap();
        let mut solver1 = DfpnSolver::new(DfpnConfig {
            goal: SolveGoal::ForceWin {
                attacker: Color::White,
            },
            max_ply: Some(2),
            node_limit: 100_000,
            time_limit_ms: 5_000,
        });
        let res1 = solver1.solve(&b1);
        assert_eq!(res1.status, SolveStatus::Proven);
        let trimmed1 = trim_certificate(res1.certificate.as_ref().unwrap());
        let rep1 = verify_certificate(&trimmed1);
        assert!(rep1.ok, "verify failed: {:?}", rep1.error);

        // Mate in 2 (3 plies): 1. Qe8+ Rxe8 2. Rxe8#
        let b2 = Board::from_fen(
            Variant::Standard8x8,
            "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1",
        )
        .unwrap();
        let mut solver2 = DfpnSolver::new(DfpnConfig {
            goal: SolveGoal::ForceWin {
                attacker: Color::White,
            },
            max_ply: Some(4),
            node_limit: 500_000,
            time_limit_ms: 5_000,
        });
        let res2 = solver2.solve(&b2);
        assert_eq!(res2.status, SolveStatus::Proven);
        let trimmed2 = trim_certificate(res2.certificate.as_ref().unwrap());
        let rep2 = verify_certificate(&trimmed2);
        assert!(rep2.ok, "verify failed: {:?}", rep2.error);
    }

    #[test]
    fn test_mate_in_3_and_draw_verified() {
        // Mate in 3 (5 plies): 1. Qe8+ Rxe8 2. Rxe8+ Rxe8 3. Rxe8#
        let b3 = Board::from_fen(
            Variant::Standard8x8,
            "2rr2k1/5ppp/8/8/8/4Q3/4RPPP/4R1K1 w - - 0 1",
        )
        .unwrap();
        let mut solver3 = DfpnSolver::new(DfpnConfig {
            goal: SolveGoal::ForceWin {
                attacker: Color::White,
            },
            max_ply: Some(6),
            node_limit: 500_000,
            time_limit_ms: 5_000,
        });
        let res3 = solver3.solve(&b3);
        assert_eq!(res3.status, SolveStatus::Proven);
        let trimmed3 = trim_certificate(res3.certificate.as_ref().unwrap());
        let rep3 = verify_certificate(&trimmed3);
        assert!(rep3.ok, "verify failed: {:?}", rep3.error);

        // Drawn KPK opposition: White Ke4, Pe5; Black Ke6 (Black to move -> 1...Ke7/Kf7 draws, White cannot win!)
        // Wait: with White to move, 1. Kd4! wins; with Black to move, 1...Ke7! draws? Wait: White Ke5, Pe4; Black Ke7 -> White to move: 1. Kd5 Kd7! draws.
        let b_draw = Board::from_fen(Variant::Standard8x8, "8/4k3/8/4K3/4P3/8/8/8 w - - 0 1").unwrap();
        let mut s_win = DfpnSolver::new(DfpnConfig {
            goal: SolveGoal::ForceWin {
                attacker: Color::White,
            },
            max_ply: Some(8),
            node_limit: 500_000,
            time_limit_ms: 5_000,
        });
        let res_w = s_win.solve(&b_draw);
        assert_eq!(res_w.status, SolveStatus::Disproven);
        let rep_w = verify_certificate(&trim_certificate(res_w.certificate.as_ref().unwrap()));
        assert!(rep_w.ok, "disproof verify failed: {:?}", rep_w.error);

        let mut s_draw = DfpnSolver::new(DfpnConfig {
            goal: SolveGoal::ForceAtLeastDraw {
                defender: Color::Black,
            },
            max_ply: Some(8),
            node_limit: 500_000,
            time_limit_ms: 5_000,
        });
        let res_d = s_draw.solve(&b_draw);
        assert_eq!(res_d.status, SolveStatus::Proven);
        let rep_d = verify_certificate(&trim_certificate(res_d.certificate.as_ref().unwrap()));
        assert!(rep_d.ok, "draw verify failed: {:?}", rep_d.error);
    }

    #[test]
    fn test_verifier_rejects_corrupted_certificate() {
        // Mate in 2 where Black has multiple responses (1. Qa7 Kf8/Kh8 2. Qg7#/Qa8#);
        // corrupt an AND-node by dropping a response, and corrupt a strict win by introducing a self-cycle.
        let b2 = Board::from_fen(
            Variant::Standard8x8,
            "6k1/8/5K2/8/8/8/8/Q7 w - - 0 1",
        )
        .unwrap();
        let mut solver = DfpnSolver::new(DfpnConfig {
            goal: SolveGoal::ForceWin {
                attacker: Color::White,
            },
            max_ply: Some(4),
            node_limit: 500_000,
            time_limit_ms: 5_000,
        });
        let res = solver.solve(&b2);
        assert_eq!(res.status, SolveStatus::Proven);
        let orig = trim_certificate(res.certificate.as_ref().unwrap());
        assert!(verify_certificate(&orig).ok);

        // 1. Drop a legal reply at the first AND-node
        let mut missing_edge = orig.clone();
        let and_idx = missing_edge
            .nodes
            .iter()
            .position(|n| !n.is_or_node && !n.edges.is_empty())
            .expect("should have an AND node with edges");
        missing_edge.nodes[and_idx].edges.pop();
        let rep_missing = verify_certificate(&missing_edge);
        assert!(!rep_missing.ok, "Verifier failed to catch dropped AND edge!");

        // 2. Introduce a cycle into a strict win witness
        let mut cyclic = orig.clone();
        let root = cyclic.root_idx;
        cyclic.nodes[root].edges[0].1 = ProofEdgeTarget::Node(root);
        let rep_cycle = verify_certificate(&cyclic);
        assert!(!rep_cycle.ok, "Verifier failed to catch cycle in win proof!");
    }
}
