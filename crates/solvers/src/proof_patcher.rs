use board_core::types::{file_of, rank_of, sq_of};
use board_core::{Board, Color, Move, PieceKind};
use proof_core::{
    trim_certificate, verify_certificate, DfpnConfig, DfpnSolver, ProofCertificate,
    ProofEdgeTarget, ProofNode, SolveStatus, TerminalReason,
};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone, Copy)]
pub struct BisimDistance {
    pub hamming_squares: u32,
    pub inside_rz_diff: u32,
    pub outside_rz_diff: u32,
    pub attack_divergence: u32,
    pub d_b: f64,
}

#[derive(Debug, Clone)]
pub struct PatchReport {
    pub outcome_preserved: bool,
    pub reused_nodes: u64,
    pub patched_subtrees: u64,
    pub patch_search_nodes: u64,
    pub full_fallback: bool,
    pub dag_nodes: usize,
    pub dag_edges: usize,
    pub verifier_ok: bool,
    pub verifier_error: Option<String>,
    pub wall_ms: f64,
    pub certificate: ProofCertificate,
}

#[inline]
fn ray_squares(from: u8, to: u8) -> u64 {
    let f1 = file_of(from) as i8;
    let r1 = rank_of(from) as i8;
    let f2 = file_of(to) as i8;
    let r2 = rank_of(to) as i8;
    let df = (f2 - f1).signum();
    let dr = (r2 - r1).signum();
    if df == 0 && dr == 0 {
        return 0;
    }
    if df != 0 && dr != 0 && (f2 - f1).abs() != (r2 - r1).abs() {
        return 0;
    }
    let mut mask = 0u64;
    let mut cf = f1 + df;
    let mut cr = r1 + dr;
    while cf != f2 || cr != r2 {
        mask |= 1u64 << sq_of(cf as u8, cr as u8);
        cf += df;
        cr += dr;
    }
    mask
}

/// Computes the exact Relevance-Zone bitmask (`rz_mask`) touched by a `ProofCertificate`
/// when replayed from `root`.
pub fn certificate_rz_mask(cert: &ProofCertificate, root: &Board) -> u64 {
    if cert.root_terminal.is_some() || cert.nodes.is_empty() {
        let mut m = 0u64;
        if let Some(k) = root.king_sq(Color::White) {
            m |= 1u64 << k;
        }
        if let Some(k) = root.king_sq(Color::Black) {
            m |= 1u64 << k;
        }
        return m;
    }
    let mut mask = 0u64;
    let mut board = root.clone();
    let mut visited = HashSet::new();
    collect_rz_dfs(cert, cert.root_idx, &mut board, &mut mask, &mut visited);
    mask
}

fn collect_rz_dfs(
    cert: &ProofCertificate,
    idx: usize,
    board: &mut Board,
    mask: &mut u64,
    visited: &mut HashSet<usize>,
) {
    let cfg = board.config();
    let target_color = match cert.goal {
        proof_core::SolveGoal::ForceWin { attacker } => attacker.opposite(),
        proof_core::SolveGoal::ForceAtLeastDraw { defender } => defender,
    };
    if let Some(k) = board.king_sq(Color::White) {
        *mask |= 1u64 << k;
    }
    if let Some(k) = board.king_sq(Color::Black) {
        *mask |= 1u64 << k;
    }
    // Include 3x3 escape ring around the target king (blocks/escapes directly affect mate/draw)
    if let Some(tk) = board.king_sq(target_color) {
        let kf = file_of(tk) as i8;
        let kr = rank_of(tk) as i8;
        for dr in -1i8..=1 {
            for df in -1i8..=1 {
                let nf = kf + df;
                let nr = kr + dr;
                if nf >= 0 && nf < (cfg.width as i8) && nr >= 0 && nr < (cfg.height as i8) {
                    *mask |= 1u64 << sq_of(nf as u8, nr as u8);
                }
            }
        }
    }
    if !visited.insert(idx) || idx >= cert.nodes.len() {
        return;
    }
    let node = &cert.nodes[idx];
    let witness_chooses_one = if cert.proven {
        node.is_or_node
    } else {
        !node.is_or_node
    };

    for &(mv, target) in &node.edges {
        let from = mv.from_sq();
        let to = mv.to_sq();
        if witness_chooses_one || mv.is_capture() {
            *mask |= (1u64 << from) | (1u64 << to);
            if let Some((_, pk)) = board.piece_at(from) {
                if matches!(pk, PieceKind::Bishop | PieceKind::Rook | PieceKind::Queen) {
                    *mask |= ray_squares(from, to);
                }
            }
        }
        if let ProofEdgeTarget::Node(child_idx) = target {
            let undo = board.make_move(mv);
            collect_rz_dfs(cert, child_idx, board, mask, visited);
            board.unmake_move(mv, undo);
        }
    }
}

/// `N8`: Quantitative bisimulation distance between `s1` and `s2` relative to `rz_mask`.
pub fn bisimulation_distance(s1: &Board, s2: &Board, rz_mask: u64) -> BisimDistance {
    let cfg = s1.config();
    let mut hamming_squares = 0u32;
    let mut inside_rz_diff = 0u32;
    let mut outside_rz_diff = 0u32;
    let mut attack_divergence = 0u32;

    for r in 0..cfg.height {
        for f in 0..cfg.width {
            let sq = sq_of(f, r);
            let bit = 1u64 << sq;
            if s1.piece_at(sq) != s2.piece_at(sq) {
                hamming_squares += 1;
                if (rz_mask & bit) != 0 {
                    inside_rz_diff += 1;
                } else {
                    outside_rz_diff += 1;
                }
            }
            if (rz_mask & bit) != 0 {
                let a1w = s1.is_square_attacked(sq, Color::White);
                let a2w = s2.is_square_attacked(sq, Color::White);
                let a1b = s1.is_square_attacked(sq, Color::Black);
                let a2b = s2.is_square_attacked(sq, Color::Black);
                if a1w != a2w || a1b != a2b {
                    attack_divergence += 1;
                }
            }
        }
    }

    let d_b = (inside_rz_diff as f64) * 3.0
        + (attack_divergence as f64) * 1.5
        + (outside_rz_diff as f64) * 0.25;

    BisimDistance {
        hamming_squares,
        inside_rz_diff,
        outside_rz_diff,
        attack_divergence,
        d_b,
    }
}

/// `A7` Proof-Patcher: repairs an existing verified `ProofCertificate` (`cert1`) for a
/// perturbed position `s2`, re-solving only broken subtrees locally and verifying via `M8`.
pub fn patch_proof(
    cert1: &ProofCertificate,
    s2: &Board,
    base_cfg: DfpnConfig,
) -> PatchReport {
    let t0 = Instant::now();
    let s2_fen = s2.to_fen();

    let mut nodes: Vec<ProofNode> = Vec::new();
    let mut reused_nodes = 0u64;
    let mut patched_subtrees = 0u64;
    let mut patch_search_nodes = 0u64;

    let mut board = s2.clone();
    let mut path_counts: HashMap<u64, u8> = HashMap::new();
    let mut active_nodes: HashMap<u64, usize> = HashMap::new();

    if cert1.root_terminal.is_none() && !cert1.nodes.is_empty() {
        if let Ok(root_target) = patch_rec(
            cert1,
            Some(cert1.root_idx),
            &mut board,
            0,
            base_cfg,
            &mut nodes,
            &mut path_counts,
            &mut active_nodes,
            &mut reused_nodes,
            &mut patched_subtrees,
            &mut patch_search_nodes,
        ) {
            if let ProofEdgeTarget::Node(root_idx) = root_target {
                let raw_cert = ProofCertificate {
                    variant: s2.variant,
                    root_fen: s2_fen,
                    goal: base_cfg.goal,
                    max_ply: base_cfg.max_ply,
                    proven: cert1.proven,
                    root_idx,
                    nodes,
                    root_terminal: None,
                };
                let trimmed = trim_certificate(&raw_cert);
                let rep = verify_certificate(&trimmed);
                if rep.ok {
                    return PatchReport {
                        outcome_preserved: true,
                        reused_nodes,
                        patched_subtrees,
                        patch_search_nodes,
                        full_fallback: false,
                        dag_nodes: rep.dag_nodes,
                        dag_edges: rep.dag_edges,
                        verifier_ok: true,
                        verifier_error: None,
                        wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
                        certificate: trimmed,
                    };
                }
            }
        }
    }

    // Fallback: outcome flipped or structural patch failed -> full local solve on `s2`
    let mut solver = DfpnSolver::new(base_cfg);
    let res = solver.solve(s2);
    patch_search_nodes += res.stats.nodes_expanded;
    let expected_status = if cert1.proven {
        SolveStatus::Proven
    } else {
        SolveStatus::Disproven
    };
    let outcome_preserved = res.status == expected_status;
    let cert = trim_certificate(res.certificate.as_ref().expect("fallback must solve"));
    let rep = verify_certificate(&cert);

    PatchReport {
        outcome_preserved,
        reused_nodes: 0,
        patched_subtrees: 1,
        patch_search_nodes,
        full_fallback: true,
        dag_nodes: rep.dag_nodes,
        dag_edges: rep.dag_edges,
        verifier_ok: rep.ok,
        verifier_error: rep.error,
        wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
        certificate: cert,
    }
}

fn check_terminal_status(
    board: &mut Board,
    ply: u16,
    rep_count: u8,
    base_cfg: DfpnConfig,
    legal: &mut Vec<Move>,
) -> Option<(bool, TerminalReason)> {
    if rep_count >= 2 {
        let prover_wins = matches!(base_cfg.goal, proof_core::SolveGoal::ForceAtLeastDraw { .. });
        return Some((prover_wins, TerminalReason::ThreefoldRepetition));
    }
    if let Some(limit) = base_cfg.max_ply {
        if ply >= limit {
            if board.is_in_check(board.side) && !board.has_legal_moves() {
                let winner = board.side.opposite();
                let prover_wins = match base_cfg.goal {
                    proof_core::SolveGoal::ForceWin { attacker } => winner == attacker,
                    proof_core::SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
                };
                return Some((prover_wins, TerminalReason::Checkmate));
            }
            let prover_wins = matches!(base_cfg.goal, proof_core::SolveGoal::ForceAtLeastDraw { .. });
            return Some((prover_wins, TerminalReason::HorizonLimit));
        }
    }
    if board.is_insufficient_material() {
        let prover_wins = matches!(base_cfg.goal, proof_core::SolveGoal::ForceAtLeastDraw { .. });
        return Some((prover_wins, TerminalReason::InsufficientMaterial));
    }
    board.generate_legal_moves(legal);
    if legal.is_empty() {
        if board.is_in_check(board.side) {
            let winner = board.side.opposite();
            let prover_wins = match base_cfg.goal {
                proof_core::SolveGoal::ForceWin { attacker } => winner == attacker,
                proof_core::SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
            };
            return Some((prover_wins, TerminalReason::Checkmate));
        } else {
            let prover_wins = matches!(base_cfg.goal, proof_core::SolveGoal::ForceAtLeastDraw { .. });
            return Some((prover_wins, TerminalReason::Stalemate));
        }
    }
    if board.halfmove_clock >= 100 {
        let prover_wins = matches!(base_cfg.goal, proof_core::SolveGoal::ForceAtLeastDraw { .. });
        return Some((prover_wins, TerminalReason::FiftyMoveRule));
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn patch_rec(
    cert1: &ProofCertificate,
    template_idx: Option<usize>,
    board: &mut Board,
    ply: u16,
    base_cfg: DfpnConfig,
    nodes: &mut Vec<ProofNode>,
    path_counts: &mut HashMap<u64, u8>,
    active_nodes: &mut HashMap<u64, usize>,
    reused_nodes: &mut u64,
    patched_subtrees: &mut u64,
    patch_search_nodes: &mut u64,
) -> Result<ProofEdgeTarget, ()> {
    let rep_count = *path_counts.get(&board.pos_hash).unwrap_or(&0);
    let mut legal = Vec::with_capacity(64);
    if let Some((prover_wins, reason)) =
        check_terminal_status(board, ply, rep_count, base_cfg, &mut legal)
    {
        return if prover_wins == cert1.proven {
            Ok(ProofEdgeTarget::Terminal(reason))
        } else {
            Err(())
        };
    }

    if rep_count >= 1 {
        return if !base_cfg.goal.witness_is_strict_win(cert1.proven) {
            Ok(ProofEdgeTarget::Terminal(TerminalReason::CycleDraw))
        } else {
            Err(())
        };
    }

    let t_idx = match template_idx {
        Some(idx) if idx < cert1.nodes.len() => idx,
        _ => {
            return local_dfpn_patch(
                board,
                ply,
                cert1.proven,
                base_cfg,
                nodes,
                patched_subtrees,
                patch_search_nodes,
            );
        }
    };

    let t_node = &cert1.nodes[t_idx];
    let is_or = base_cfg.goal.is_or_node(board.side);
    let witness_chooses_one = if cert1.proven { is_or } else { !is_or };

    // If node role flipped (impossible in valid chess at same ply parity), patch locally
    if t_node.is_or_node != is_or {
        return local_dfpn_patch(
            board,
            ply,
            cert1.proven,
            base_cfg,
            nodes,
            patched_subtrees,
            patch_search_nodes,
        );
    }

    let node_idx = nodes.len();
    nodes.push(ProofNode {
        state_hash: board.pos_hash,
        halfmove_clock: board.halfmove_clock,
        ply,
        is_or_node: is_or,
        edges: Vec::new(),
    });
    active_nodes.insert(board.pos_hash, node_idx);
    *path_counts.entry(board.pos_hash).or_insert(0) += 1;

    let res = if witness_chooses_one {
        let mut chosen = None;
        if let Some(&(mv1, target1)) = t_node.edges.first() {
            if legal.contains(&mv1) {
                let child_t = match target1 {
                    ProofEdgeTarget::Node(ci) => Some(ci),
                    ProofEdgeTarget::Terminal(_) => None,
                };
                let undo = board.make_move(mv1);
                let attempt = patch_rec(
                    cert1,
                    child_t,
                    board,
                    ply + 1,
                    base_cfg,
                    nodes,
                    path_counts,
                    active_nodes,
                    reused_nodes,
                    patched_subtrees,
                    patch_search_nodes,
                );
                board.unmake_move(mv1, undo);
                if let Ok(tgt) = attempt {
                    *reused_nodes += 1;
                    chosen = Some(vec![(mv1, tgt)]);
                }
            }
        }
        if let Some(edges) = chosen {
            nodes[node_idx].edges = edges;
            Ok(ProofEdgeTarget::Node(node_idx))
        } else {
            // Template witness failed on s2: patch this node locally via df-pn
            active_nodes.remove(&board.pos_hash);
            if let Some(c) = path_counts.get_mut(&board.pos_hash) {
                *c -= 1;
                if *c == 0 {
                    path_counts.remove(&board.pos_hash);
                }
            }
            return local_dfpn_patch(
                board,
                ply,
                cert1.proven,
                base_cfg,
                nodes,
                patched_subtrees,
                patch_search_nodes,
            );
        }
    } else {
        // Universal node: must cover ALL legal moves on `s2`
        let default_target = t_node.edges.first().and_then(|&(_, t)| match t {
            ProofEdgeTarget::Node(ci) => Some(ci),
            ProofEdgeTarget::Terminal(_) => None,
        });
        let mut edges = Vec::with_capacity(legal.len());
        let mut failed = false;
        for &mv in &legal {
            let child_t = t_node
                .edges
                .iter()
                .find(|&&(m, _)| m == mv)
                .and_then(|&(_, t)| match t {
                    ProofEdgeTarget::Node(ci) => Some(ci),
                    ProofEdgeTarget::Terminal(_) => None,
                })
                .or(default_target);

            let undo = board.make_move(mv);
            let attempt = patch_rec(
                cert1,
                child_t,
                board,
                ply + 1,
                base_cfg,
                nodes,
                path_counts,
                active_nodes,
                reused_nodes,
                patched_subtrees,
                patch_search_nodes,
            );
            board.unmake_move(mv, undo);
            match attempt {
                Ok(tgt) => edges.push((mv, tgt)),
                Err(()) => {
                    failed = true;
                    break;
                }
            }
        }
        if failed {
            Err(())
        } else {
            *reused_nodes += 1;
            nodes[node_idx].edges = edges;
            Ok(ProofEdgeTarget::Node(node_idx))
        }
    };

    active_nodes.remove(&board.pos_hash);
    if let Some(c) = path_counts.get_mut(&board.pos_hash) {
        *c -= 1;
        if *c == 0 {
            path_counts.remove(&board.pos_hash);
        }
    }
    res
}

fn local_dfpn_patch(
    board: &Board,
    ply: u16,
    expected_proven: bool,
    base_cfg: DfpnConfig,
    nodes: &mut Vec<ProofNode>,
    patched_subtrees: &mut u64,
    patch_search_nodes: &mut u64,
) -> Result<ProofEdgeTarget, ()> {
    let rem_ply = base_cfg.max_ply.map(|m| m.saturating_sub(ply));
    let mut solver = DfpnSolver::new(DfpnConfig {
        goal: base_cfg.goal,
        max_ply: rem_ply,
        node_limit: base_cfg.node_limit,
        time_limit_ms: base_cfg.time_limit_ms,
    });
    let res = solver.solve(board);
    *patch_search_nodes += res.stats.nodes_expanded;
    *patched_subtrees += 1;

    let expected_status = if expected_proven {
        SolveStatus::Proven
    } else {
        SolveStatus::Disproven
    };
    if res.status != expected_status {
        return Err(());
    }

    let sub = trim_certificate(res.certificate.as_ref().ok_or(())?);
    if let Some(reason) = sub.root_terminal {
        return Ok(ProofEdgeTarget::Terminal(reason));
    }

    let offset = nodes.len();
    for mut n in sub.nodes {
        n.ply = n.ply.saturating_add(ply);
        for (_, target) in &mut n.edges {
            if let ProofEdgeTarget::Node(ref mut idx) = target {
                *idx += offset;
            }
        }
        nodes.push(n);
    }
    Ok(ProofEdgeTarget::Node(sub.root_idx + offset))
}
