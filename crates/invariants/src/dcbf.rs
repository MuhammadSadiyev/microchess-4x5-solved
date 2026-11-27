use anatomy::{solve_retrograde, RetroOutcome, StateGraph};
use board_core::types::{file_of, rank_of};
use board_core::{Board, Color, Move, PieceKind};
use proof_core::{
    trim_certificate, verify_certificate, ProofCertificate, ProofEdgeTarget, ProofNode, SolveGoal,
    TerminalReason,
};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct DcbfReport {
    pub total_states: usize,
    pub true_safe_states: usize,
    pub initial_violations: usize,
    pub final_violations_at_zero: usize,
    pub certified_safe_states: usize,
    pub best_tau: f64,
    pub coverage: f64,
    pub root_certified: bool,
    pub dag_nodes: usize,
    pub verifier_ok: bool,
    pub verifier_error: Option<String>,
    pub weights: [f64; 8],
    pub bias: f64,
    pub wall_ms: f64,
}

/// 8-dimensional interpretable chess feature map `phi(s)` from `defender`'s perspective.
pub fn extract_features(board: &Board, defender: Color) -> [f64; 8] {
    let cfg = board.config();
    let attacker = defender.opposite();
    let w = cfg.width as f64;
    let h = cfg.height as f64;
    let max_dim = w.max(h);

    // f0: material balance (defender - attacker) / 10
    let piece_val = |c: Color| -> f64 {
        let mut s = 0.0;
        let p = &board.pieces[c.index()];
        s += p[PieceKind::Pawn.index()].count_ones() as f64 * 1.0;
        s += p[PieceKind::Knight.index()].count_ones() as f64 * 3.0;
        s += p[PieceKind::Bishop.index()].count_ones() as f64 * 3.0;
        s += p[PieceKind::Rook.index()].count_ones() as f64 * 5.0;
        s += p[PieceKind::Queen.index()].count_ones() as f64 * 9.0;
        s
    };
    let f0 = (piece_val(defender) - piece_val(attacker)) / 10.0;

    let dk = board.king_sq(defender).unwrap_or(0);
    let ak = board.king_sq(attacker).unwrap_or(0);
    let dk_f = file_of(dk) as f64;
    let dk_r = rank_of(dk) as f64;
    let ak_f = file_of(ak) as f64;
    let ak_r = rank_of(ak) as f64;

    // f1: defender king proximity to attacker's most advanced pawn (or promo corner)
    let mut max_adv = 0.0f64;
    let mut target_f = dk_f;
    let mut target_r = if attacker == Color::White { h - 1.0 } else { 0.0 };
    let mut ap = board.pieces[attacker.index()][PieceKind::Pawn.index()];
    while ap != 0 {
        let sq = ap.trailing_zeros() as u8;
        ap &= ap - 1;
        let pr = rank_of(sq) as f64;
        let adv = if attacker == Color::White {
            pr / (h - 1.0).max(1.0)
        } else {
            ((h - 1.0) - pr) / (h - 1.0).max(1.0)
        };
        if adv >= max_adv {
            max_adv = adv;
            target_f = file_of(sq) as f64;
            target_r = if attacker == Color::White { h - 1.0 } else { 0.0 };
        }
    }
    let dist_to_target = (dk_f - target_f).abs().max((dk_r - target_r).abs());
    let f1 = 1.0 - dist_to_target / max_dim;
    let f2 = -max_adv;

    // f3: frontal block / opposition indicator
    let mut f3 = 0.0f64;
    if (dk_f - target_f).abs() <= 0.5 && (dk_r - target_r).abs() <= 1.5 {
        f3 += 1.0;
    }
    let king_dist = (dk_f - ak_f).abs().max((dk_r - ak_r).abs());
    if (king_dist - 2.0).abs() < 0.1 {
        f3 += 0.5;
    }

    // f4: pawn wall lock fraction across files
    let a_pawns = board.pieces[attacker.index()][PieceKind::Pawn.index()];
    let d_pawns = board.pieces[defender.index()][PieceKind::Pawn.index()];
    let mut locked_files = 0.0;
    if a_pawns != 0 && d_pawns != 0 {
        for f in 0..cfg.width {
            let file_mask = 0x0101_0101_0101_0101u64 << f;
            if (a_pawns & file_mask) != 0 && (d_pawns & file_mask) != 0 {
                locked_files += 1.0;
            }
        }
    }
    let f4 = locked_files / w;

    // f5: king safety away from edge / corner cage
    let corner_dist = dk_f.min(w - 1.0 - dk_f) + dk_r.min(h - 1.0 - dk_r);
    let f5 = corner_dist / (w + h);

    // f6: turn indicator (+1 if defender to move, -1 if attacker to move — captures opposition!)
    let f6 = if board.side == defender { 1.0 } else { -1.0 };

    // f7: defender in check penalty
    let f7 = if board.is_in_check(defender) { -1.0 } else { 0.0 };

    [f0, f1, f2, f3, f4, f5, f6, f7]
}

#[inline]
fn eval_h(w: &[f64; 8], b: f64, feat: &[f64; 8]) -> f64 {
    let mut s = b;
    for i in 0..8 {
        s += w[i] * feat[i];
    }
    s
}

/// Checks forward invariance of the superlevel set `in_set = { u : h(u) >= tau || is_terminal_draw(u) }`,
/// returning indices of states in `in_set` that violate the barrier condition.
fn find_violations(
    graph: &StateGraph,
    defender: Color,
    is_checkmate_against_def: &[bool],
    in_set: &[bool],
) -> Vec<usize> {
    let mut viols = Vec::new();
    for u in 0..graph.states.len() {
        if !in_set[u] {
            continue;
        }
        if is_checkmate_against_def[u] {
            viols.push(u);
            continue;
        }
        if graph.terminal_insufficient[u] || graph.edges[u].is_empty() {
            continue;
        }
        if graph.states[u].side == defender {
            // At least ONE move must stay in `in_set`
            if !graph.edges[u].iter().any(|&(_, v)| in_set[v]) {
                viols.push(u);
            }
        } else {
            // ALL attacker moves must stay in `in_set`
            if graph.edges[u].iter().any(|&(_, v)| !in_set[v]) {
                viols.push(u);
            }
        }
    }
    viols
}

fn count_violations_at_tau(
    graph: &StateGraph,
    defender: Color,
    is_checkmate_against_def: &[bool],
    is_terminal_draw: &[bool],
    scores: &[f64],
    tau: f64,
) -> (usize, Vec<bool>) {
    let in_set: Vec<bool> = scores
        .iter()
        .enumerate()
        .map(|(i, &s)| is_terminal_draw[i] || s >= tau)
        .collect();
    let v = find_violations(graph, defender, is_checkmate_against_def, &in_set);
    (v.len(), in_set)
}

/// `M4`: Automated CEGIS synthesis of a Discrete Control Barrier Function `h(s) = w · phi(s) + b`
/// on a closed chess `StateGraph`, extracting an `M8`-verified controller certificate.
pub fn synthesize_dcbf(graph: &StateGraph, defender: Color, max_iters: usize) -> DcbfReport {
    let t0 = Instant::now();
    let n = graph.states.len();
    let retro = solve_retrograde(graph);

    let mut is_true_safe = vec![false; n];
    let mut is_mate_def = vec![false; n];
    let mut is_terminal_draw = vec![false; n];
    let mut true_safe_states = 0usize;
    for u in 0..n {
        let mate_def = graph.edges[u].is_empty()
            && !graph.terminal_insufficient[u]
            && graph.states[u].is_in_check(graph.states[u].side)
            && graph.states[u].side == defender;
        is_mate_def[u] = mate_def;
        is_terminal_draw[u] =
            graph.terminal_insufficient[u] || (graph.edges[u].is_empty() && !mate_def);

        let safe = match retro[u] {
            RetroOutcome::Draw => true,
            RetroOutcome::Win(_) => graph.states[u].side == defender,
            RetroOutcome::Loss(_) => graph.states[u].side != defender,
        };
        is_true_safe[u] = safe;
        if safe {
            true_safe_states += 1;
        }
    }

    let feats: Vec<[f64; 8]> = graph
        .states
        .iter()
        .map(|b| extract_features(b, defender))
        .collect();

    // Initialize weights with material + pawn safety prior
    let mut w = [2.0f64, 0.5, 0.5, 0.5, 0.5, 0.2, 0.2, 1.0];
    let mut bias = 0.0f64;

    let init_scores: Vec<f64> = feats.iter().map(|f| eval_h(&w, bias, f)).collect();
    let (initial_violations, _) =
        count_violations_at_tau(graph, defender, &is_mate_def, &is_terminal_draw, &init_scores, 0.0);

    // CEGIS loop: push unsafe/violating states below 0 and true-safe states above +0.25
    let lr = 0.1f64;
    for _iter in 0..max_iters {
        let scores: Vec<f64> = feats.iter().map(|f| eval_h(&w, bias, f)).collect();
        let in_set: Vec<bool> = scores
            .iter()
            .enumerate()
            .map(|(i, &s)| is_terminal_draw[i] || s >= 0.0)
            .collect();
        let viols = find_violations(graph, defender, &is_mate_def, &in_set);

        let mut updated = false;
        let viol_scale = 1.0 / (viols.len().max(1) as f64);
        for &u in &viols {
            for j in 0..8 {
                w[j] -= lr * viol_scale * feats[u][j];
            }
            bias -= lr * viol_scale;
            updated = true;
        }
        // Push unsafe states with positive score down, pull safe states with low score up
        let n_f = (n.max(1)) as f64;
        for u in 0..n {
            if !is_true_safe[u] && scores[u] > -0.25 {
                for j in 0..8 {
                    w[j] -= (lr * 2.0 / n_f) * feats[u][j];
                }
                bias -= lr * 2.0 / n_f;
                updated = true;
            } else if is_true_safe[u] && scores[u] < 0.25 {
                for j in 0..8 {
                    w[j] += (lr * 0.5 / n_f) * feats[u][j];
                }
                bias += lr * 0.5 / n_f;
                updated = true;
            }
        }
        if !updated || viols.is_empty() {
            break;
        }
    }

    let final_scores: Vec<f64> = feats.iter().map(|f| eval_h(&w, bias, f)).collect();
    let (final_violations_at_zero, _) = count_violations_at_tau(
        graph,
        defender,
        &is_mate_def,
        &is_terminal_draw,
        &final_scores,
        0.0,
    );

    // Sweep threshold tau over candidate score values to find the LARGEST 0-violation superlevel set `C*(tau*)`
    let mut sorted_scores = final_scores.clone();
    sorted_scores.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    sorted_scores.dedup_by(|a, b| (*a - *b).abs() < 1e-6);

    let mut best_tau = f64::INFINITY;
    let mut best_certified_count = 0usize;
    let mut best_set = vec![false; n];

    let step = (sorted_scores.len() / 120).max(1);
    for (idx, &tau) in sorted_scores.iter().enumerate() {
        if idx % step != 0 && idx + 1 != sorted_scores.len() {
            continue;
        }
        let (viols, set) = count_violations_at_tau(
            graph,
            defender,
            &is_mate_def,
            &is_terminal_draw,
            &final_scores,
            tau,
        );
        if viols == 0 {
            let cnt = set.iter().filter(|&&b| b).count();
            if cnt >= best_certified_count {
                best_certified_count = cnt;
                best_tau = tau;
                best_set = set;
            }
        }
    }

    let root_certified = best_set[0];
    let mut dag_nodes = 0usize;
    let mut verifier_ok = true;
    let mut verifier_error = None;

    if root_certified {
        // Extract pure DCBF controller certificate: defender picks `argmax h(v)` inside `best_set`!
        let cert = extract_dcbf_controller_cert(graph, &best_set, &final_scores, defender);
        let trimmed = trim_certificate(&cert);
        let rep = verify_certificate(&trimmed);
        dag_nodes = rep.dag_nodes;
        verifier_ok = rep.ok;
        verifier_error = rep.error;
    }

    let coverage = if true_safe_states > 0 {
        best_certified_count as f64 / true_safe_states as f64
    } else {
        1.0
    };

    DcbfReport {
        total_states: n,
        true_safe_states,
        initial_violations,
        final_violations_at_zero,
        certified_safe_states: best_certified_count,
        best_tau,
        coverage,
        root_certified,
        dag_nodes,
        verifier_ok,
        verifier_error,
        weights: w,
        bias,
        wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
    }
}

fn extract_dcbf_controller_cert(
    graph: &StateGraph,
    safe_set: &[bool],
    scores: &[f64],
    defender: Color,
) -> ProofCertificate {
    let goal = SolveGoal::ForceAtLeastDraw { defender };
    let root_fen = graph.states[0].to_fen();

    if graph.terminal_insufficient[0] {
        return ProofCertificate {
            variant: graph.variant,
            root_fen,
            goal,
            max_ply: None,
            proven: true,
            root_idx: 0,
            nodes: Vec::new(),
            root_terminal: Some(TerminalReason::InsufficientMaterial),
        };
    }

    let mut nodes: Vec<ProofNode> = Vec::new();
    let mut dag_map: HashMap<usize, usize> = HashMap::new();
    let mut active_set: HashSet<usize> = HashSet::new();

    fn build(
        u: usize,
        ply: u16,
        graph: &StateGraph,
        safe_set: &[bool],
        scores: &[f64],
        goal: SolveGoal,
        nodes: &mut Vec<ProofNode>,
        dag_map: &mut HashMap<usize, usize>,
        active_set: &mut HashSet<usize>,
    ) -> usize {
        if let Some(&idx) = dag_map.get(&u) {
            return idx;
        }
        let cid = nodes.len();
        let is_or = goal.is_or_node(graph.states[u].side);
        nodes.push(ProofNode {
            state_hash: graph.states[u].pos_hash,
            halfmove_clock: 0,
            ply,
            is_or_node: is_or,
            edges: Vec::new(),
        });
        dag_map.insert(u, cid);
        active_set.insert(u);

        let mut out_edges = Vec::new();
        if is_or {
            // Greedy DCBF controller: prefer terminal draw or active cycle, else max `h(v)` inside `safe_set`
            let mut best: Option<(Move, usize, (u8, i64))> = None;
            for &(mv, v) in &graph.edges[u] {
                if !safe_set[v] {
                    continue;
                }
                let is_term = graph.terminal_insufficient[v] || graph.edges[v].is_empty();
                let in_cyc = active_set.contains(&v) || dag_map.contains_key(&v);
                let tier = if is_term { 0 } else if in_cyc { 1 } else { 2 };
                let neg_score = -(scores[v] * 1_000_000.0) as i64;
                let key = (tier, neg_score);
                if best.map_or(true, |b| key < b.2) {
                    best = Some((mv, v, key));
                }
            }
            let (mv, v, _) = best.expect("certified safe_set guarantees safe move");
            out_edges.push(target_of(mv, v, ply, graph, safe_set, scores, goal, nodes, dag_map, active_set));
        } else {
            for &(mv, v) in &graph.edges[u] {
                out_edges.push(target_of(mv, v, ply, graph, safe_set, scores, goal, nodes, dag_map, active_set));
            }
        }
        nodes[cid].edges = out_edges;
        active_set.remove(&u);
        cid
    }

    #[allow(clippy::too_many_arguments)]
    fn target_of(
        mv: Move,
        v: usize,
        ply: u16,
        graph: &StateGraph,
        safe_set: &[bool],
        scores: &[f64],
        goal: SolveGoal,
        nodes: &mut Vec<ProofNode>,
        dag_map: &mut HashMap<usize, usize>,
        active_set: &mut HashSet<usize>,
    ) -> (Move, ProofEdgeTarget) {
        if graph.terminal_insufficient[v] {
            return (mv, ProofEdgeTarget::Terminal(TerminalReason::InsufficientMaterial));
        }
        if graph.edges[v].is_empty() {
            let reason = if graph.states[v].is_in_check(graph.states[v].side) {
                TerminalReason::Checkmate
            } else {
                TerminalReason::Stalemate
            };
            return (mv, ProofEdgeTarget::Terminal(reason));
        }
        if active_set.contains(&v) {
            return (mv, ProofEdgeTarget::Node(dag_map[&v]));
        }
        if let Some(&idx) = dag_map.get(&v) {
            return (mv, ProofEdgeTarget::Node(idx));
        }
        let cid = build(v, ply + 1, graph, safe_set, scores, goal, nodes, dag_map, active_set);
        (mv, ProofEdgeTarget::Node(cid))
    }

    let root_idx = build(0, 0, graph, safe_set, scores, goal, &mut nodes, &mut dag_map, &mut active_set);
    ProofCertificate {
        variant: graph.variant,
        root_fen,
        goal,
        max_ply: None,
        proven: true,
        root_idx,
        nodes,
        root_terminal: None,
    }
}
