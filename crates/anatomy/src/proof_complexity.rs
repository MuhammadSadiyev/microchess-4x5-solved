use crate::graph::{RetroOutcome, StateGraph};
use board_core::Move;
use proof_core::{
    trim_certificate, verify_certificate, ProofCertificate, ProofEdgeTarget, ProofNode, SolveGoal,
    TerminalReason,
};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WitnessPolicy {
    FastestDtm,
    MinProofTree,
    GreedyDagReuse,
}

#[derive(Debug, Clone)]
pub struct WitnessSummary {
    pub policy: WitnessPolicy,
    pub dag_nodes: usize,
    pub dag_edges: usize,
    pub max_depth: usize,
    pub cert_bytes: usize,
    pub verifier_ok: bool,
    pub verifier_error: Option<String>,
}

/// `N2`: Computes the exact minimum proof-tree size `C_tree(u)` in O(|V| + |E|)
/// by sweeping `Win(d)` / `Loss(d)` states in strictly increasing DTM order.
pub fn compute_min_proof_tree_sizes(graph: &StateGraph, retro: &[RetroOutcome]) -> Vec<u64> {
    let n = graph.states.len();
    let mut c_tree = vec![u64::MAX; n];
    let mut max_d = 0u16;
    for &o in retro {
        match o {
            RetroOutcome::Win(d) | RetroOutcome::Loss(d) if d > max_d => max_d = d,
            _ => {}
        }
    }

    let mut by_d: Vec<Vec<usize>> = vec![Vec::new(); (max_d as usize) + 1];
    for (u, &o) in retro.iter().enumerate() {
        match o {
            RetroOutcome::Win(d) | RetroOutcome::Loss(d) => by_d[d as usize].push(u),
            RetroOutcome::Draw => {}
        }
    }

    for d in 0..=(max_d as usize) {
        for &u in &by_d[d] {
            match retro[u] {
                RetroOutcome::Loss(0) => {
                    c_tree[u] = 1;
                }
                RetroOutcome::Win(du) => {
                    let mut best = u64::MAX;
                    for &(_, v) in &graph.edges[u] {
                        if let RetroOutcome::Loss(dv) = retro[v] {
                            if dv < du {
                                let cand = c_tree[v].saturating_add(1);
                                if cand < best {
                                    best = cand;
                                }
                            }
                        }
                    }
                    c_tree[u] = best;
                }
                RetroOutcome::Loss(du) => {
                    let mut sum = 1u64;
                    for &(_, v) in &graph.edges[u] {
                        if let RetroOutcome::Win(dv) = retro[v] {
                            if dv < du {
                                sum = sum.saturating_add(c_tree[v]);
                            }
                        }
                    }
                    c_tree[u] = sum;
                }
                RetroOutcome::Draw => {}
            }
        }
    }

    c_tree
}

pub fn extract_witness_certificate(
    graph: &StateGraph,
    retro: &[RetroOutcome],
    c_tree: &[u64],
    policy: WitnessPolicy,
) -> (ProofCertificate, WitnessSummary) {
    let root = graph.root_idx;
    let root_board = &graph.states[root];
    let root_fen = root_board.to_fen();
    let root_side = root_board.side;

    let (goal, proven, is_draw_witness) = match retro[root] {
        RetroOutcome::Win(_) => (
            SolveGoal::ForceWin {
                attacker: root_side,
            },
            true,
            false,
        ),
        RetroOutcome::Loss(_) => (
            SolveGoal::ForceWin {
                attacker: root_side,
            },
            false,
            false,
        ),
        RetroOutcome::Draw => (
            SolveGoal::ForceAtLeastDraw {
                defender: root_side,
            },
            true,
            true,
        ),
    };

    let mut nodes: Vec<ProofNode> = Vec::new();
    let mut dag_map: HashMap<usize, usize> = HashMap::new();
    let mut active_set: HashSet<usize> = HashSet::new();

    if let Some(reason) = immediate_terminal_reason(graph, root) {
        let cert = ProofCertificate {
            variant: graph.variant,
            root_fen,
            goal,
            max_ply: None,
            proven,
            root_idx: 0,
            nodes: Vec::new(),
            root_terminal: Some(reason),
        };
        let trimmed = trim_certificate(&cert);
        let rep = verify_certificate(&trimmed);
        return (
            trimmed,
            WitnessSummary {
                policy,
                dag_nodes: rep.dag_nodes,
                dag_edges: rep.dag_edges,
                max_depth: rep.max_depth,
                cert_bytes: rep.cert_bytes,
                verifier_ok: rep.ok,
                verifier_error: rep.error,
            },
        );
    }

    let root_idx = build_node(
        graph,
        retro,
        c_tree,
        policy,
        goal,
        proven,
        is_draw_witness,
        root,
        0,
        &mut nodes,
        &mut dag_map,
        &mut active_set,
    );

    let cert = ProofCertificate {
        variant: graph.variant,
        root_fen,
        goal,
        max_ply: None,
        proven,
        root_idx,
        nodes,
        root_terminal: None,
    };
    let trimmed = trim_certificate(&cert);
    let rep = verify_certificate(&trimmed);
    let summary = WitnessSummary {
        policy,
        dag_nodes: rep.dag_nodes,
        dag_edges: rep.dag_edges,
        max_depth: rep.max_depth,
        cert_bytes: rep.cert_bytes,
        verifier_ok: rep.ok,
        verifier_error: rep.error,
    };
    (trimmed, summary)
}

fn immediate_terminal_reason(graph: &StateGraph, u: usize) -> Option<TerminalReason> {
    if graph.terminal_insufficient[u] {
        return Some(TerminalReason::InsufficientMaterial);
    }
    if graph.edges[u].is_empty() {
        let b = &graph.states[u];
        if b.is_in_check(b.side) {
            return Some(TerminalReason::Checkmate);
        } else {
            return Some(TerminalReason::Stalemate);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn build_node(
    graph: &StateGraph,
    retro: &[RetroOutcome],
    c_tree: &[u64],
    policy: WitnessPolicy,
    goal: SolveGoal,
    proven: bool,
    is_draw_witness: bool,
    u: usize,
    ply: u16,
    nodes: &mut Vec<ProofNode>,
    dag_map: &mut HashMap<usize, usize>,
    active_set: &mut HashSet<usize>,
) -> usize {
    if let Some(&existing) = dag_map.get(&u) {
        return existing;
    }

    let cert_idx = nodes.len();
    let side = graph.states[u].side;
    let is_or = goal.is_or_node(side);
    nodes.push(ProofNode {
        state_hash: graph.states[u].pos_hash,
        halfmove_clock: 0,
        ply,
        is_or_node: is_or,
        edges: Vec::new(),
    });
    dag_map.insert(u, cert_idx);
    active_set.insert(u);

    let witness_chooses_one = if proven { is_or } else { !is_or };
    let mut out_edges: Vec<(Move, ProofEdgeTarget)> = Vec::new();

    if witness_chooses_one {
        let (mv, v) = select_witness_edge(
            graph,
            retro,
            c_tree,
            policy,
            is_draw_witness,
            u,
            dag_map,
            active_set,
        );
        let target = resolve_child_target(
            graph,
            retro,
            c_tree,
            policy,
            goal,
            proven,
            is_draw_witness,
            v,
            ply + 1,
            nodes,
            dag_map,
            active_set,
        );
        out_edges.push((mv, target));
    } else {
        for &(mv, v) in &graph.edges[u] {
            let target = resolve_child_target(
                graph,
                retro,
                c_tree,
                policy,
                goal,
                proven,
                is_draw_witness,
                v,
                ply + 1,
                nodes,
                dag_map,
                active_set,
            );
            out_edges.push((mv, target));
        }
    }

    nodes[cert_idx].edges = out_edges;
    active_set.remove(&u);
    cert_idx
}

#[allow(clippy::too_many_arguments)]
fn resolve_child_target(
    graph: &StateGraph,
    retro: &[RetroOutcome],
    c_tree: &[u64],
    policy: WitnessPolicy,
    goal: SolveGoal,
    proven: bool,
    is_draw_witness: bool,
    v: usize,
    next_ply: u16,
    nodes: &mut Vec<ProofNode>,
    dag_map: &mut HashMap<usize, usize>,
    active_set: &mut HashSet<usize>,
) -> ProofEdgeTarget {
    if let Some(reason) = immediate_terminal_reason(graph, v) {
        return ProofEdgeTarget::Terminal(reason);
    }
    if active_set.contains(&v) {
        debug_assert!(is_draw_witness, "Cycle in strict win witness!");
        return ProofEdgeTarget::Node(dag_map[&v]);
    }
    if let Some(&existing) = dag_map.get(&v) {
        return ProofEdgeTarget::Node(existing);
    }
    let child_idx = build_node(
        graph,
        retro,
        c_tree,
        policy,
        goal,
        proven,
        is_draw_witness,
        v,
        next_ply,
        nodes,
        dag_map,
        active_set,
    );
    ProofEdgeTarget::Node(child_idx)
}

#[allow(clippy::too_many_arguments)]
fn select_witness_edge(
    graph: &StateGraph,
    retro: &[RetroOutcome],
    c_tree: &[u64],
    policy: WitnessPolicy,
    is_draw_witness: bool,
    u: usize,
    dag_map: &HashMap<usize, usize>,
    active_set: &HashSet<usize>,
) -> (Move, usize) {
    if !is_draw_witness {
        // Strict win witness: u must be Win(du), select child v with Loss(dv) and dv < du
        let du = match retro[u] {
            RetroOutcome::Win(d) => d,
            _ => unreachable!("strict witness choice node must be Win"),
        };
        let mut best: Option<(Move, usize, (u64, u16))> = None;
        for &(mv, v) in &graph.edges[u] {
            if let RetroOutcome::Loss(dv) = retro[v] {
                if dv < du {
                    let score = match policy {
                        WitnessPolicy::FastestDtm => (dv as u64, c_tree[v] as u16),
                        WitnessPolicy::MinProofTree => (c_tree[v], dv),
                        WitnessPolicy::GreedyDagReuse => {
                            let cost = if dag_map.contains_key(&v) || immediate_terminal_reason(graph, v).is_some() {
                                0
                            } else {
                                c_tree[v]
                            };
                            (cost, dv)
                        }
                    };
                    if best.map_or(true, |b| score < b.2) {
                        best = Some((mv, v, score));
                    }
                }
            }
        }
        let b = best.expect("Win(d) must have a Loss(<d) child");
        return (b.0, b.1);
    }

    // Draw / Non-loss witness: defender can pick any child that is Draw or Loss (opponent loses -> defender wins!).
    let mut best: Option<(Move, usize, (u8, u64, usize))> = None;
    for &(mv, v) in &graph.edges[u] {
        // Opponent cannot have Win from v
        if matches!(retro[v], RetroOutcome::Win(_)) {
            continue;
        }
        let is_term = immediate_terminal_reason(graph, v).is_some();
        let in_active = active_set.contains(&v);
        let in_dag = dag_map.contains_key(&v);
        let is_def_win = matches!(retro[v], RetroOutcome::Loss(_));

        let score = match policy {
            WitnessPolicy::FastestDtm => {
                // Baseline: immediate terminal first, else preserve order / opponent win-loss
                let tier = if is_term { 0 } else if is_def_win { 1 } else { 2 };
                (tier, 0u64, graph.edges[v].len())
            }
            WitnessPolicy::MinProofTree => {
                let tier = if is_term { 0 } else if is_def_win { 1 } else { 2 };
                let cost = if is_def_win { c_tree[v] } else { graph.edges[v].len() as u64 };
                (tier, cost, graph.edges[v].len())
            }
            WitnessPolicy::GreedyDagReuse => {
                let tier = if is_term {
                    0
                } else if in_active || in_dag {
                    1
                } else if is_def_win {
                    2
                } else {
                    3
                };
                let cost = if is_def_win { c_tree[v] } else { graph.edges[v].len() as u64 };
                (tier, cost, graph.edges[v].len())
            }
        };

        if best.map_or(true, |b| score < b.2) {
            best = Some((mv, v, score));
        }
    }

    let b = best.expect("Draw state must have at least one non-losing move");
    (b.0, b.1)
}

/// Ordinary Least Squares linear fit `y = slope * x + intercept`, returning `(slope, intercept, r2)`.
pub fn ols_log_fit(xs: &[f64], ys: &[f64]) -> (f64, f64, f64) {
    let n = xs.len().min(ys.len());
    if n < 2 {
        return (0.0, 0.0, 0.0);
    }
    let nf = n as f64;
    let mx = xs[..n].iter().sum::<f64>() / nf;
    let my = ys[..n].iter().sum::<f64>() / nf;
    let mut sxx = 0.0;
    let mut sxy = 0.0;
    let mut syy = 0.0;
    for i in 0..n {
        let dx = xs[i] - mx;
        let dy = ys[i] - my;
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
    }
    if sxx <= 1e-15 {
        return (0.0, my, 0.0);
    }
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let r2 = if syy > 1e-15 {
        (sxy * sxy) / (sxx * syy)
    } else {
        1.0
    };
    (slope, intercept, r2)
}
