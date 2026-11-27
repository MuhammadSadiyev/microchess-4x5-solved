use anatomy::{solve_retrograde, BoardKey, RetroOutcome, StateGraph};
use board_core::{Board, Move};
use proof_core::{ProofPrior, SolveGoal};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct TropicalSpReport {
    pub total_states: usize,
    pub terminal_win_states: usize,
    pub terminal_loss_states: usize,
    pub iters: usize,
    pub converged: bool,
    pub max_delta: f64,
    pub wdl_acc: f64,
    pub joker_frac: f64,
    pub true_draw_frac: f64,
    pub frozen_nodes: usize,
    pub frozen_correct: usize,
    pub frozen_precision: f64,
    pub wall_ms: f64,
}

#[inline]
fn is_node_good_child(goal: SolveGoal, child_outcome: RetroOutcome, parent_outcome: RetroOutcome, graph: &StateGraph, child_idx: usize) -> bool {
    let cb = &graph.states[child_idx];
    match goal {
        SolveGoal::ForceWin { attacker } => {
            let child_attacker_wins = match child_outcome {
                RetroOutcome::Win(_) => cb.side == attacker,
                RetroOutcome::Loss(_) => cb.side != attacker,
                RetroOutcome::Draw => false,
            };
            if !child_attacker_wins {
                return false;
            }
            // Prefer non-regressing / strictly progressing DTM when parent is winning
            match (parent_outcome, child_outcome) {
                (RetroOutcome::Win(du), RetroOutcome::Loss(dv)) => dv < du,
                _ => true,
            }
        }
        SolveGoal::ForceAtLeastDraw { defender } => match child_outcome {
            RetroOutcome::Draw => true,
            RetroOutcome::Win(_) => cb.side == defender,
            RetroOutcome::Loss(_) => cb.side != defender,
        },
    }
}

/// Run Tropical Survey Propagation (`A8`, `M7`) blindly on `graph` topology (only inspecting
/// terminal leaves, never reading retrograde outcomes) and audit its predictions and frozen
/// move backbone against exact `solve_retrograde(graph)`.
pub fn run_tropical_sp(
    graph: &StateGraph,
    goal: SolveGoal,
    max_iters: usize,
    freeze_thresh: f64,
) -> TropicalSpReport {
    let t0 = Instant::now();
    let n = graph.states.len();

    let mut is_or = vec![false; n];
    let mut is_terminal = vec![false; n];
    let mut eta_w = vec![0.0f64; n];
    let mut eta_l = vec![0.0f64; n];
    let mut eta_u = vec![1.0f64; n];
    let mut h_w = vec![0.0f64; n];
    let mut h_l = vec![0.0f64; n];

    let mut term_win_cnt = 0usize;
    let mut term_loss_cnt = 0usize;

    for u in 0..n {
        let b = graph.states[u].clone();
        is_or[u] = goal.is_or_node(b.side);

        if graph.terminal_insufficient[u] {
            is_terminal[u] = true;
            match goal {
                SolveGoal::ForceWin { .. } => {
                    // Terminal Draw: neither Win nor Loss under ForceWin -> Joker/Draw (0, 0, 1)
                    eta_w[u] = 0.0;
                    eta_l[u] = 0.0;
                    eta_u[u] = 1.0;
                }
                SolveGoal::ForceAtLeastDraw { .. } => {
                    eta_w[u] = 1.0;
                    eta_l[u] = 0.0;
                    eta_u[u] = 0.0;
                    h_w[u] = 1.0;
                    term_win_cnt += 1;
                }
            }
        } else if graph.edges[u].is_empty() {
            is_terminal[u] = true;
            if b.is_in_check(b.side) {
                let winner = b.side.opposite();
                let prover_wins = match goal {
                    SolveGoal::ForceWin { attacker } => winner == attacker,
                    SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
                };
                if prover_wins {
                    eta_w[u] = 1.0;
                    eta_l[u] = 0.0;
                    eta_u[u] = 0.0;
                    h_w[u] = 1.0;
                    term_win_cnt += 1;
                } else {
                    eta_w[u] = 0.0;
                    eta_l[u] = 1.0;
                    eta_u[u] = 0.0;
                    h_l[u] = 1.0;
                    term_loss_cnt += 1;
                }
            } else {
                // Stalemate (Draw)
                match goal {
                    SolveGoal::ForceWin { .. } => {
                        eta_w[u] = 0.0;
                        eta_l[u] = 0.0;
                        eta_u[u] = 1.0;
                    }
                    SolveGoal::ForceAtLeastDraw { .. } => {
                        eta_w[u] = 1.0;
                        eta_l[u] = 0.0;
                        eta_u[u] = 0.0;
                        h_w[u] = 1.0;
                        term_win_cnt += 1;
                    }
                }
            }
        }
    }

    let mut next_w = eta_w.clone();
    let mut next_l = eta_l.clone();
    let mut next_u = eta_u.clone();
    let mut next_hw = h_w.clone();
    let mut next_hl = h_l.clone();

    let alpha = 1.0f64;
    let gamma = 0.95f64;
    let mut iters = 0usize;
    let mut max_delta = 0.0f64;
    let mut converged = false;

    for iter in 1..=max_iters {
        iters = iter;
        max_delta = 0.0;

        for u in 0..n {
            if is_terminal[u] || graph.edges[u].is_empty() {
                continue;
            }
            let edges = &graph.edges[u];
            let (raw_w, raw_l, raw_hw, raw_hl) = if is_or[u] {
                let mut prod_not_w = 1.0f64;
                let mut prod_l = 1.0f64;
                let mut max_chw = 0.0f64;
                let mut min_chl = 1.0f64;
                for &(_, v) in edges {
                    prod_not_w *= (1.0 - eta_w[v]).clamp(0.0, 1.0);
                    prod_l *= eta_l[v].clamp(0.0, 1.0);
                    if h_w[v] > max_chw {
                        max_chw = h_w[v];
                    }
                    if h_l[v] < min_chl {
                        min_chl = h_l[v];
                    }
                }
                (1.0 - prod_not_w, prod_l, gamma * max_chw, gamma * min_chl)
            } else {
                let mut prod_not_l = 1.0f64;
                let mut prod_w = 1.0f64;
                let mut min_chw = 1.0f64;
                let mut max_chl = 0.0f64;
                for &(_, v) in edges {
                    prod_not_l *= (1.0 - eta_l[v]).clamp(0.0, 1.0);
                    prod_w *= eta_w[v].clamp(0.0, 1.0);
                    if h_w[v] < min_chw {
                        min_chw = h_w[v];
                    }
                    if h_l[v] > max_chl {
                        max_chl = h_l[v];
                    }
                }
                (prod_w, 1.0 - prod_not_l, gamma * min_chw, gamma * max_chl)
            };

            let raw_u = (1.0 - raw_w - raw_l).clamp(0.0, 1.0);
            let nw = (1.0 - alpha) * eta_w[u] + alpha * raw_w;
            let nl = (1.0 - alpha) * eta_l[u] + alpha * raw_l;
            let nu = (1.0 - alpha) * eta_u[u] + alpha * raw_u;
            let nhw = (1.0 - alpha) * h_w[u] + alpha * raw_hw;
            let nhl = (1.0 - alpha) * h_l[u] + alpha * raw_hl;

            let d = (nw - eta_w[u])
                .abs()
                .max((nl - eta_l[u]).abs())
                .max((nu - eta_u[u]).abs())
                .max((nhw - h_w[u]).abs())
                .max((nhl - h_l[u]).abs());
            if d > max_delta {
                max_delta = d;
            }

            next_w[u] = nw;
            next_l[u] = nl;
            next_u[u] = nu;
            next_hw[u] = nhw;
            next_hl[u] = nhl;
        }

        eta_w.copy_from_slice(&next_w);
        eta_l.copy_from_slice(&next_l);
        eta_u.copy_from_slice(&next_u);
        h_w.copy_from_slice(&next_hw);
        h_l.copy_from_slice(&next_hl);

        if max_delta < 1e-6 {
            converged = true;
            break;
        }
    }

    let sp_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // Ground-truth audit via exact retrograde solver
    let retro = solve_retrograde(graph);
    let mut wdl_matches = 0usize;
    let mut joker_cnt = 0usize;
    let mut true_draw_cnt = 0usize;
    let mut frozen_nodes = 0usize;
    let mut frozen_correct = 0usize;

    for u in 0..n {
        let side = graph.states[u].side;
        // Ground-truth prover WDL: 2 = prover wins / ForceAtLeastDraw succeeds, 1 = Draw, 0 = prover loses
        let true_prover_cls: u8 = match goal {
            SolveGoal::ForceWin { attacker } => match retro[u] {
                RetroOutcome::Win(_) if side == attacker => 2,
                RetroOutcome::Loss(_) if side != attacker => 2,
                RetroOutcome::Draw => {
                    true_draw_cnt += 1;
                    1
                }
                _ => 0,
            },
            SolveGoal::ForceAtLeastDraw { defender } => match retro[u] {
                RetroOutcome::Draw => {
                    true_draw_cnt += 1;
                    2 // goal satisfied
                }
                RetroOutcome::Win(_) if side == defender => 2,
                RetroOutcome::Loss(_) if side != defender => 2,
                _ => 0,
            },
        };

        let pred_prover_cls: u8 = if eta_w[u] >= 0.5 {
            2
        } else if eta_l[u] >= 0.5 {
            0
        } else {
            joker_cnt += 1;
            1
        };

        if pred_prover_cls == true_prover_cls {
            wdl_matches += 1;
        }

        // Backbone ("frozen move") evaluation at solvable OR-nodes with >=2 moves
        if is_or[u] && !is_terminal[u] && graph.edges[u].len() >= 2 && eta_w[u] >= 0.5 {
            let mut best_v = graph.edges[u][0].1;
            let mut best_s = f64::NEG_INFINITY;
            let mut second_s = f64::NEG_INFINITY;
            for &(_, v) in &graph.edges[u] {
                let s = (eta_w[v] - eta_l[v]) + 0.5 * (h_w[v] - h_l[v]);
                if s > best_s {
                    second_s = best_s;
                    best_s = s;
                    best_v = v;
                } else if s > second_s {
                    second_s = s;
                }
            }
            if eta_w[best_v] >= 0.85 && (best_s - second_s) >= freeze_thresh {
                frozen_nodes += 1;
                if is_node_good_child(goal, retro[best_v], retro[u], graph, best_v) {
                    frozen_correct += 1;
                }
            }
        }
    }

    TropicalSpReport {
        total_states: n,
        terminal_win_states: term_win_cnt,
        terminal_loss_states: term_loss_cnt,
        iters,
        converged,
        max_delta,
        wdl_acc: if n > 0 { wdl_matches as f64 / n as f64 } else { 1.0 },
        joker_frac: if n > 0 { joker_cnt as f64 / n as f64 } else { 0.0 },
        true_draw_frac: if n > 0 { true_draw_cnt as f64 / n as f64 } else { 0.0 },
        frozen_nodes,
        frozen_correct,
        frozen_precision: if frozen_nodes > 0 {
            frozen_correct as f64 / frozen_nodes as f64
        } else {
            1.0
        },
        wall_ms: sp_ms,
    }
}

/// Bounded local Tropical-SP prior for live `df-pn` (`A8` online).
#[derive(Debug, Clone, Copy)]
pub struct LocalSpPrior {
    pub max_sp_ply: u16,
    pub max_local_nodes: usize,
    pub local_depth: u8,
}

impl Default for LocalSpPrior {
    fn default() -> Self {
        Self {
            max_sp_ply: 4,
            max_local_nodes: 64,
            local_depth: 2,
        }
    }
}

impl LocalSpPrior {
    fn eval_local_cavity(&self, root: &Board, goal: SolveGoal) -> (f64, f64, f64, f64) {
        let mut states: Vec<Board> = Vec::with_capacity(self.max_local_nodes);
        let mut depths: Vec<u8> = Vec::with_capacity(self.max_local_nodes);
        let mut edges: Vec<Vec<usize>> = Vec::with_capacity(self.max_local_nodes);
        let mut map: HashMap<BoardKey, usize> = HashMap::with_capacity(self.max_local_nodes);
        let mut queue: VecDeque<usize> = VecDeque::new();

        let rk = BoardKey::from_board(root);
        map.insert(rk, 0);
        states.push(root.clone());
        depths.push(0);
        edges.push(Vec::new());
        queue.push_back(0);

        let mut legal = Vec::with_capacity(40);
        while let Some(u) = queue.pop_front() {
            if depths[u] >= self.local_depth || states[u].is_insufficient_material() {
                continue;
            }
            let mut b = states[u].clone();
            b.generate_legal_moves(&mut legal);
            let mut u_edges = Vec::with_capacity(legal.len());
            for &mv in &legal {
                let undo = b.make_move(mv);
                let ck = BoardKey::from_board(&b);
                let v = if let Some(&idx) = map.get(&ck) {
                    idx
                } else if states.len() < self.max_local_nodes {
                    let idx = states.len();
                    map.insert(ck, idx);
                    states.push(b.clone());
                    depths.push(depths[u] + 1);
                    edges.push(Vec::new());
                    queue.push_back(idx);
                    idx
                } else {
                    b.unmake_move(mv, undo);
                    continue;
                };
                u_edges.push(v);
                b.unmake_move(mv, undo);
            }
            edges[u] = u_edges;
        }

        let n = states.len();
        let mut eta_w = vec![0.0f64; n];
        let mut eta_l = vec![0.0f64; n];
        let mut hw = vec![0.0f64; n];
        let mut hl = vec![0.0f64; n];
        let mut is_or = vec![false; n];
        let mut term = vec![false; n];

        let mut tmp_legal = Vec::with_capacity(32);
        for u in 0..n {
            is_or[u] = goal.is_or_node(states[u].side);
            let mut b = states[u].clone();
            if b.is_insufficient_material() {
                term[u] = true;
                match goal {
                    SolveGoal::ForceWin { .. } => {
                        eta_l[u] = 1.0;
                        hl[u] = 1.0;
                    }
                    SolveGoal::ForceAtLeastDraw { .. } => {
                        eta_w[u] = 1.0;
                        hw[u] = 1.0;
                    }
                }
            } else {
                b.generate_legal_moves(&mut tmp_legal);
                if tmp_legal.is_empty() {
                    term[u] = true;
                    if b.is_in_check(b.side) {
                        let winner = b.side.opposite();
                        let win = match goal {
                            SolveGoal::ForceWin { attacker } => winner == attacker,
                            SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
                        };
                        if win {
                            eta_w[u] = 1.0;
                            hw[u] = 1.0;
                        } else {
                            eta_l[u] = 1.0;
                            hl[u] = 1.0;
                        }
                    } else {
                        match goal {
                            SolveGoal::ForceWin { .. } => {
                                eta_l[u] = 1.0;
                                hl[u] = 1.0;
                            }
                            SolveGoal::ForceAtLeastDraw { .. } => {
                                eta_w[u] = 1.0;
                                hw[u] = 1.0;
                            }
                        }
                    }
                } else if edges[u].is_empty() {
                    // Unexpanded frontier leaf heuristic bias
                    let mob_s = 1.0 / ((tmp_legal.len() as f64) + 1.0);
                    let in_chk = b.is_in_check(b.side);
                    if in_chk && !is_or[u] {
                        hw[u] = 0.45;
                        eta_w[u] = 0.20;
                    } else if !is_or[u] {
                        hw[u] = 0.30 * mob_s;
                        eta_w[u] = 0.08 * mob_s;
                    }
                }
            }
        }

        // 4 fast bottom-up cavity sweeps
        let gamma = 0.90f64;
        for _ in 0..4 {
            for u in (0..n).rev() {
                if term[u] || edges[u].is_empty() {
                    continue;
                }
                if is_or[u] {
                    let mut pnw = 1.0f64;
                    let mut pl = 1.0f64;
                    let mut mhw = 0.0f64;
                    let mut mhl = 1.0f64;
                    for &v in &edges[u] {
                        pnw *= 1.0 - eta_w[v];
                        pl *= eta_l[v];
                        mhw = mhw.max(hw[v]);
                        mhl = mhl.min(hl[v]);
                    }
                    eta_w[u] = 1.0 - pnw;
                    eta_l[u] = pl;
                    hw[u] = gamma * mhw;
                    hl[u] = gamma * mhl;
                } else {
                    let mut pnl = 1.0f64;
                    let mut pw = 1.0f64;
                    let mut mhw = 1.0f64;
                    let mut mhl = 0.0f64;
                    for &v in &edges[u] {
                        pnl *= 1.0 - eta_l[v];
                        pw *= eta_w[v];
                        mhw = mhw.min(hw[v]);
                        mhl = mhl.max(hl[v]);
                    }
                    eta_w[u] = pw;
                    eta_l[u] = 1.0 - pnl;
                    hw[u] = gamma * mhw;
                    hl[u] = gamma * mhl;
                }
            }
        }

        (eta_w[0], eta_l[0], hw[0], hl[0])
    }
}

impl ProofPrior for LocalSpPrior {
    fn init_pn_dn(&self, board: &Board, goal: SolveGoal, ply: u16) -> (u32, u32) {
        if ply > self.max_sp_ply {
            let b = board.clone();
            let in_chk = b.is_in_check(b.side);
            let is_or = goal.is_or_node(b.side);
            if in_chk && !is_or {
                return (1, 4);
            }
            return (1, 1);
        }

        let (ew, el, hw, hl) = self.eval_local_cavity(board, goal);
        let pn = if ew > 0.75 {
            1
        } else {
            (1.0 + (1.0 - hw).clamp(0.0, 1.0) * 10.0 + el * 16.0).round() as u32
        };
        let dn = if el > 0.75 {
            1
        } else {
            (1.0 + (1.0 - hl).clamp(0.0, 1.0) * 10.0 + ew * 16.0).round() as u32
        };
        (pn.clamp(1, 64), dn.clamp(1, 64))
    }

    fn move_order_bonus(&self, board: &Board, mv: Move, ply: u16) -> i32 {
        if ply >= self.max_sp_ply {
            return 0;
        }
        let mut b = board.clone();
        let undo = b.make_move(mv);
        let in_chk = b.is_in_check(b.side);
        b.unmake_move(mv, undo);
        if in_chk {
            -120
        } else {
            0
        }
    }
}

/// Silence unused import warning if HashSet not needed in caller-only path.
#[allow(dead_code)]
fn _keep_hashset(_: HashSet<usize>) {}
