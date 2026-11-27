use crate::certificate::{ProofCertificate, ProofEdgeTarget, TerminalReason};
use crate::goal::SolveGoal;
use board_core::{Board, Move};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct VerifyReport {
    pub ok: bool,
    pub error: Option<String>,
    pub dag_nodes: usize,
    pub dag_edges: usize,
    pub max_depth: usize,
    pub cert_bytes: usize,
}

/// Removes unreachable nodes from `ProofCertificate`, canonicalizes node indices,
/// and computes compact DAG telemetry (`M8` trimmer).
pub fn trim_certificate(cert: &ProofCertificate) -> ProofCertificate {
    if cert.root_terminal.is_some() || cert.nodes.is_empty() {
        return ProofCertificate {
            variant: cert.variant,
            root_fen: cert.root_fen.clone(),
            goal: cert.goal,
            max_ply: cert.max_ply,
            proven: cert.proven,
            root_idx: 0,
            nodes: Vec::new(),
            root_terminal: cert.root_terminal,
        };
    }

    let mut reachable = vec![false; cert.nodes.len()];
    let mut stack = vec![cert.root_idx];
    while let Some(idx) = stack.pop() {
        if idx >= cert.nodes.len() || reachable[idx] {
            continue;
        }
        reachable[idx] = true;
        for &(_, target) in &cert.nodes[idx].edges {
            if let ProofEdgeTarget::Node(child_idx) = target {
                stack.push(child_idx);
            }
        }
    }

    let mut remap = vec![usize::MAX; cert.nodes.len()];
    let mut new_nodes = Vec::new();
    for (old_idx, node) in cert.nodes.iter().enumerate() {
        if reachable[old_idx] {
            remap[old_idx] = new_nodes.len();
            new_nodes.push(node.clone());
        }
    }

    for node in &mut new_nodes {
        for (_, target) in &mut node.edges {
            if let ProofEdgeTarget::Node(ref mut child_idx) = target {
                *child_idx = remap[*child_idx];
            }
        }
    }

    ProofCertificate {
        variant: cert.variant,
        root_fen: cert.root_fen.clone(),
        goal: cert.goal,
        max_ply: cert.max_ply,
        proven: cert.proven,
        root_idx: remap[cert.root_idx],
        nodes: new_nodes,
        root_terminal: cert.root_terminal,
    }
}

/// 100% independent soundness verifier (`M8`).
/// Replays the strategy from `root_fen` using `board-core` legal move generation
/// and verifies every witness edge, universal defense coverage, terminal rule, and cycle rule.
pub fn verify_certificate(cert: &ProofCertificate) -> VerifyReport {
    let mut board = match Board::from_fen(cert.variant, &cert.root_fen) {
        Ok(b) => b,
        Err(e) => {
            return VerifyReport {
                ok: false,
                error: Some(format!("Invalid root FEN: {e}")),
                dag_nodes: cert.nodes.len(),
                dag_edges: cert.edge_count(),
                max_depth: 0,
                cert_bytes: cert.estimated_bytes(),
            }
        }
    };

    let witness_is_strict_win = cert.goal.witness_is_strict_win(cert.proven);

    if let Some(reason) = cert.root_terminal {
        let mut legal = Vec::new();
        board.generate_legal_moves(&mut legal);
        match check_terminal(&board, cert.goal, cert.proven, 0, cert.max_ply, &legal, 0, reason) {
            Ok(()) => {
                return VerifyReport {
                    ok: true,
                    error: None,
                    dag_nodes: 0,
                    dag_edges: 0,
                    max_depth: 0,
                    cert_bytes: cert.estimated_bytes(),
                }
            }
            Err(err) => {
                return VerifyReport {
                    ok: false,
                    error: Some(err),
                    dag_nodes: 0,
                    dag_edges: 0,
                    max_depth: 0,
                    cert_bytes: cert.estimated_bytes(),
                }
            }
        }
    }

    if cert.root_idx >= cert.nodes.len() {
        return VerifyReport {
            ok: false,
            error: Some("Root index out of bounds".to_string()),
            dag_nodes: cert.nodes.len(),
            dag_edges: cert.edge_count(),
            max_depth: 0,
            cert_bytes: cert.estimated_bytes(),
        };
    }

    let mut path_counts: HashMap<u64, u8> = HashMap::new();
    let mut active_nodes: HashSet<usize> = HashSet::new();
    let mut verified_cache: HashSet<(usize, u16, u16)> = HashSet::new();
    let mut max_depth = 0usize;

    let res = verify_dfs(
        cert,
        cert.root_idx,
        &mut board,
        0,
        witness_is_strict_win,
        &mut path_counts,
        &mut active_nodes,
        &mut verified_cache,
        &mut max_depth,
    );

    match res {
        Ok(()) => VerifyReport {
            ok: true,
            error: None,
            dag_nodes: cert.nodes.len(),
            dag_edges: cert.edge_count(),
            max_depth,
            cert_bytes: cert.estimated_bytes(),
        },
        Err(err) => VerifyReport {
            ok: false,
            error: Some(err),
            dag_nodes: cert.nodes.len(),
            dag_edges: cert.edge_count(),
            max_depth,
            cert_bytes: cert.estimated_bytes(),
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn verify_dfs(
    cert: &ProofCertificate,
    node_idx: usize,
    board: &mut Board,
    ply: u16,
    witness_is_strict_win: bool,
    path_counts: &mut HashMap<u64, u8>,
    active_nodes: &mut HashSet<usize>,
    verified_cache: &mut HashSet<(usize, u16, u16)>,
    max_depth: &mut usize,
) -> Result<(), String> {
    if (ply as usize) > *max_depth {
        *max_depth = ply as usize;
    }

    if node_idx >= cert.nodes.len() {
        return Err(format!("Node index {node_idx} out of bounds"));
    }

    let node = &cert.nodes[node_idx];
    if node.state_hash != board.pos_hash {
        return Err(format!(
            "State hash mismatch at node {node_idx}: cert={:#x}, board={:#x}",
            node.state_hash, board.pos_hash
        ));
    }

    // Active cycle check in proof graph
    if !active_nodes.insert(node_idx) {
        if witness_is_strict_win {
            return Err(format!(
                "Cycle encountered at node {node_idx} in strict win witness"
            ));
        } else {
            return Ok(());
        }
    }

    let prev_count = *path_counts.get(&board.pos_hash).unwrap_or(&0);
    if prev_count >= 1 && !witness_is_strict_win {
        // Revisiting an identical reversible chess position in a draw/non-loss witness
        // guarantees the defender can repeat indefinitely if opponent follows the cycle.
        active_nodes.remove(&node_idx);
        return Ok(());
    }

    // Cache check only when path has no repetition history reliance
    let cache_key = (node_idx, board.halfmove_clock, ply);
    if prev_count == 0 && verified_cache.contains(&cache_key) {
        active_nodes.remove(&node_idx);
        return Ok(());
    }

    *path_counts.entry(board.pos_hash).or_insert(0) += 1;

    let mut legal = Vec::with_capacity(64);
    board.generate_legal_moves(&mut legal);

    // Witness role:
    // If `proven == true`, witness plays OR nodes and covers all AND nodes.
    // If `proven == false` (disproof), witness plays AND nodes (choosing 1 refuting move)
    // and must cover ALL moves at OR nodes!
    let witness_chooses_one = if cert.proven {
        cert.goal.is_or_node(board.side)
    } else {
        !cert.goal.is_or_node(board.side)
    };

    let result = (|| -> Result<(), String> {
        if witness_chooses_one {
            if node.edges.len() != 1 {
                return Err(format!(
                    "Choice node {node_idx} must have exactly 1 witness edge, found {}",
                    node.edges.len()
                ));
            }
            let (mv, target) = node.edges[0];
            if !legal.contains(&mv) {
                return Err(format!(
                    "Choice node {node_idx} plays illegal move {} on {}",
                    mv,
                    board.to_fen()
                ));
            }
            verify_edge(
                cert,
                board,
                mv,
                target,
                ply,
                witness_is_strict_win,
                path_counts,
                active_nodes,
                verified_cache,
                max_depth,
            )?;
        } else {
            // Universal node: MUST cover 100% of legal moves
            if node.edges.len() != legal.len() {
                return Err(format!(
                    "Universal node {node_idx} covers {} edges but board has {} legal moves ({})",
                    node.edges.len(),
                    legal.len(),
                    board.to_fen()
                ));
            }
            let mut seen: HashSet<Move> = HashSet::with_capacity(legal.len());
            for &(mv, target) in &node.edges {
                if !legal.contains(&mv) {
                    return Err(format!(
                        "Universal node {node_idx} contains illegal move {}",
                        mv
                    ));
                }
                if !seen.insert(mv) {
                    return Err(format!(
                        "Universal node {node_idx} has duplicate edge for move {}",
                        mv
                    ));
                }
                verify_edge(
                    cert,
                    board,
                    mv,
                    target,
                    ply,
                    witness_is_strict_win,
                    path_counts,
                    active_nodes,
                    verified_cache,
                    max_depth,
                )?;
            }
        }
        Ok(())
    })();

    if let Some(c) = path_counts.get_mut(&board.pos_hash) {
        *c -= 1;
        if *c == 0 {
            path_counts.remove(&board.pos_hash);
        }
    }
    active_nodes.remove(&node_idx);

    if result.is_ok() && prev_count == 0 {
        verified_cache.insert(cache_key);
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn verify_edge(
    cert: &ProofCertificate,
    board: &mut Board,
    mv: Move,
    target: ProofEdgeTarget,
    ply: u16,
    witness_is_strict_win: bool,
    path_counts: &mut HashMap<u64, u8>,
    active_nodes: &mut HashSet<usize>,
    verified_cache: &mut HashSet<(usize, u16, u16)>,
    max_depth: &mut usize,
) -> Result<(), String> {
    let undo = board.make_move(mv);
    let next_ply = ply + 1;
    let res = match target {
        ProofEdgeTarget::Node(child_idx) => verify_dfs(
            cert,
            child_idx,
            board,
            next_ply,
            witness_is_strict_win,
            path_counts,
            active_nodes,
            verified_cache,
            max_depth,
        ),
        ProofEdgeTarget::Terminal(reason) => {
            let rep_count = *path_counts.get(&board.pos_hash).unwrap_or(&0);
            let mut legal = Vec::new();
            board.generate_legal_moves(&mut legal);
            check_terminal(
                board,
                cert.goal,
                cert.proven,
                next_ply,
                cert.max_ply,
                &legal,
                rep_count,
                reason,
            )
        }
    };
    board.unmake_move(mv, undo);
    res
}

#[allow(clippy::too_many_arguments)]
fn check_terminal(
    board: &Board,
    goal: SolveGoal,
    proven: bool,
    ply: u16,
    max_ply: Option<u16>,
    legal: &[Move],
    rep_count: u8,
    reason: TerminalReason,
) -> Result<(), String> {
    let actual_outcome_for_prover: Option<bool> = match reason {
        TerminalReason::Checkmate => {
            if !legal.is_empty() || !board.is_in_check(board.side) {
                return Err(format!("False checkmate claim on {}", board.to_fen()));
            }
            let winner = board.side.opposite();
            Some(match goal {
                SolveGoal::ForceWin { attacker } => winner == attacker,
                SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
            })
        }
        TerminalReason::Stalemate => {
            if !legal.is_empty() || board.is_in_check(board.side) {
                return Err(format!("False stalemate claim on {}", board.to_fen()));
            }
            Some(matches!(goal, SolveGoal::ForceAtLeastDraw { .. }))
        }
        TerminalReason::InsufficientMaterial => {
            if !board.is_insufficient_material() {
                return Err(format!(
                    "False insufficient material claim on {}",
                    board.to_fen()
                ));
            }
            Some(matches!(goal, SolveGoal::ForceAtLeastDraw { .. }))
        }
        TerminalReason::FiftyMoveRule => {
            if board.halfmove_clock < 100 || (legal.is_empty() && board.is_in_check(board.side)) {
                return Err(format!("False 50-move claim on {}", board.to_fen()));
            }
            Some(matches!(goal, SolveGoal::ForceAtLeastDraw { .. }))
        }
        TerminalReason::ThreefoldRepetition => {
            if rep_count < 2 {
                return Err(format!(
                    "False 3-fold repetition claim (count={rep_count}) on {}",
                    board.to_fen()
                ));
            }
            Some(matches!(goal, SolveGoal::ForceAtLeastDraw { .. }))
        }
        TerminalReason::HorizonLimit => {
            if max_ply.map_or(true, |lim| ply < lim) {
                return Err(format!(
                    "False horizon claim at ply {ply} (limit {:?})",
                    max_ply
                ));
            }
            Some(matches!(goal, SolveGoal::ForceAtLeastDraw { .. }))
        }
        TerminalReason::CycleDraw => {
            if rep_count < 1 {
                return Err(format!(
                    "False cycle draw claim (hash not on active path) on {}",
                    board.to_fen()
                ));
            }
            Some(matches!(goal, SolveGoal::ForceAtLeastDraw { .. }))
        }
    };

    match actual_outcome_for_prover {
        Some(prover_won) if prover_won == proven => Ok(()),
        Some(prover_won) => Err(format!(
            "Terminal outcome mismatch: expected proven={proven}, actual prover_won={prover_won} ({reason:?})"
        )),
        None => Err("Unhandled terminal reason".to_string()),
    }
}
