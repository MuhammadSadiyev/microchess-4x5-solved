use anatomy::BoardKey;
use board_core::{Board, Color, Move, Variant};
use proof_core::{DfpnConfig, DfpnSolver, ProofPrior, SolveGoal, SolveResult};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct FirstMoveFunnel {
    pub mv_uci: String,
    pub unique_states: usize,
    pub tree_leaves: u64,
    pub transposition_ratio: f64,
    pub w_funnel: u64,
}

#[derive(Debug, Clone)]
pub struct OpeningFunnelReport {
    pub variant: Variant,
    pub horizon_ply: u8,
    pub first_moves: Vec<FirstMoveFunnel>,
    pub narrowest_move: String,
    pub min_funnel: u64,
    pub widest_move: String,
    pub max_funnel: u64,
    pub mean_funnel: f64,
    pub bottleneck_ratio: f64,
    pub mean_to_min_ratio: f64,
    pub total_unique_states: usize,
    pub wall_ms: f64,
}

#[allow(clippy::too_many_arguments)]
fn funnel_dfs(
    board: &mut Board,
    rem_ply: u8,
    root_or_color: Color,
    memo: &mut HashMap<(BoardKey, u8), (u64, u64)>,
    unique_states: &mut HashSet<BoardKey>,
) -> (u64, u64) {
    let key = BoardKey::from_board(board);
    unique_states.insert(key);

    if rem_ply == 0 || board.is_insufficient_material() {
        return (1, 1);
    }
    if let Some(&cached) = memo.get(&(key, rem_ply)) {
        return cached;
    }

    let mut legal = Vec::with_capacity(64);
    board.generate_legal_moves(&mut legal);
    if legal.is_empty() {
        memo.insert((key, rem_ply), (1, 1));
        return (1, 1);
    }

    let is_or = board.side == root_or_color;
    let mut sum_leaves = 0u64;
    let mut agg_funnel = if is_or { u64::MAX } else { 0u64 };

    for &mv in &legal {
        let undo = board.make_move(mv);
        let (c_leaves, c_funnel) = funnel_dfs(board, rem_ply - 1, root_or_color, memo, unique_states);
        board.unmake_move(mv, undo);

        sum_leaves = sum_leaves.saturating_add(c_leaves);
        if is_or {
            if c_funnel < agg_funnel {
                agg_funnel = c_funnel;
            }
        } else {
            agg_funnel = agg_funnel.saturating_add(c_funnel);
        }
    }

    let res = (sum_leaves, agg_funnel.max(1));
    memo.insert((key, rem_ply), res);
    res
}

/// Analyze the bounded-horizon OR/AND opening funnel across all legal first moves (`G9`).
pub fn analyze_opening_funnel(variant: Variant, horizon_ply: u8) -> Result<OpeningFunnelReport, String> {
    let t0 = Instant::now();
    let cfg = variant.config();
    let mut board = Board::from_fen(variant, cfg.start_fen)?;
    let root_color = board.side;

    let mut first_legal = Vec::with_capacity(32);
    board.generate_legal_moves(&mut first_legal);

    let mut memo: HashMap<(BoardKey, u8), (u64, u64)> = HashMap::with_capacity(1 << 14);
    let mut global_unique: HashSet<BoardKey> = HashSet::with_capacity(1 << 14);
    let mut first_moves = Vec::with_capacity(first_legal.len());

    let rem = horizon_ply.saturating_sub(1);
    for &mv in &first_legal {
        let mut branch_unique: HashSet<BoardKey> = HashSet::new();
        let undo = board.make_move(mv);
        let (leaves, w_funnel) = funnel_dfs(&mut board, rem, root_color, &mut memo, &mut branch_unique);
        board.unmake_move(mv, undo);

        let u_cnt = branch_unique.len().max(1);
        for k in branch_unique {
            global_unique.insert(k);
        }

        first_moves.push(FirstMoveFunnel {
            mv_uci: mv.to_uci(),
            unique_states: u_cnt,
            tree_leaves: leaves,
            transposition_ratio: leaves as f64 / u_cnt as f64,
            w_funnel,
        });
    }

    let mut min_entry = &first_moves[0];
    let mut max_entry = &first_moves[0];
    let mut sum_funnel = 0.0f64;
    for entry in &first_moves {
        if entry.w_funnel < min_entry.w_funnel {
            min_entry = entry;
        }
        if entry.w_funnel > max_entry.w_funnel {
            max_entry = entry;
        }
        sum_funnel += entry.w_funnel as f64;
    }
    let mean_funnel = sum_funnel / (first_moves.len().max(1) as f64);
    let bottleneck_ratio = max_entry.w_funnel as f64 / (min_entry.w_funnel.max(1) as f64);
    let mean_to_min_ratio = mean_funnel / (min_entry.w_funnel.max(1) as f64);

    Ok(OpeningFunnelReport {
        variant,
        horizon_ply,
        narrowest_move: min_entry.mv_uci.clone(),
        min_funnel: min_entry.w_funnel,
        widest_move: max_entry.mv_uci.clone(),
        max_funnel: max_entry.w_funnel,
        mean_funnel,
        bottleneck_ratio,
        mean_to_min_ratio,
        total_unique_states: global_unique.len(),
        wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
        first_moves,
    })
}

/// Two-layer `FUNNEL-Solver` prior (`A4`):
/// - At top `<= top_plies`, estimates narrow 2-ply OR/AND corridor width (`opp_mob`) and combines
///   with an inner `ProofPrior` (such as `MlpProofPrior`).
/// - Deeper down, delegates zero-overhead to `inner`.
pub struct FunnelPrior<'a, P: ProofPrior> {
    pub inner: &'a P,
    pub top_plies: u16,
}

impl<'a, P: ProofPrior> FunnelPrior<'a, P> {
    pub fn new(inner: &'a P, top_plies: u16) -> Self {
        Self { inner, top_plies }
    }
}

impl<'a, P: ProofPrior> ProofPrior for FunnelPrior<'a, P> {
    fn init_pn_dn(&self, board: &Board, goal: SolveGoal, ply: u16) -> (u32, u32) {
        let (base_pn, base_dn) = self.inner.init_pn_dn(board, goal, ply);
        if ply > self.top_plies {
            return (base_pn, base_dn);
        }

        let mut b = board.clone();
        let mut legal = Vec::with_capacity(40);
        b.generate_legal_moves(&mut legal);
        let mob = (legal.len() as u32).max(1);

        if !goal.is_or_node(b.side) {
            // Child is an AND-node: narrower opponent mobility = smaller proof corridor!
            let narrow = mob.clamp(1, 32);
            let pn = ((base_pn + narrow) / 2).clamp(1, 64);
            (pn, base_dn)
        } else {
            // Child is an OR-node: compute minimum reply-branching across our candidate moves
            let mut min_reply = 64u32;
            let mut sub_legal = Vec::with_capacity(40);
            for &mv in legal.iter().take(12) {
                let undo = b.make_move(mv);
                b.generate_legal_moves(&mut sub_legal);
                let r = (sub_legal.len() as u32).max(1);
                if r < min_reply {
                    min_reply = r;
                }
                b.unmake_move(mv, undo);
            }
            let pn = ((base_pn + min_reply) / 2).clamp(1, 64);
            (pn, base_dn)
        }
    }

    fn move_order_bonus(&self, board: &Board, mv: Move, ply: u16) -> i32 {
        let inner_b = self.inner.move_order_bonus(board, mv, ply);
        if ply >= self.top_plies {
            return inner_b;
        }
        let mut b = board.clone();
        let undo = b.make_move(mv);
        let mut legal = Vec::with_capacity(40);
        b.generate_legal_moves(&mut legal);
        let mob = legal.len() as i32;
        b.unmake_move(mv, undo);
        // Smaller opponent mobility gives negative bonus (sorts earlier)
        inner_b + mob * 4
    }
}

pub struct FunnelSolver;

impl FunnelSolver {
    pub fn solve<P: ProofPrior>(
        root: &Board,
        config: DfpnConfig,
        inner: &P,
        top_plies: u16,
    ) -> SolveResult {
        let prior = FunnelPrior::new(inner, top_plies);
        let mut solver = DfpnSolver::new(config);
        solver.solve_with_prior(root, &prior)
    }
}
