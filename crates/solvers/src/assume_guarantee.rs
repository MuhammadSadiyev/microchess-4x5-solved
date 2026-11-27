use crate::proof_patcher::patch_proof;
use board_core::types::{file_of, rank_of, sq_of};
use board_core::{Board, Color, PieceKind};
use proof_core::{
    trim_certificate, verify_certificate, DfpnConfig, DfpnSolver, ProofCertificate, SolveGoal,
    SolveStatus,
};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct CausalCone {
    pub cone_mask: u64,
    pub active_pieces: u32,
    pub external_pieces: u32,
    pub contract_held: bool,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AgReport {
    pub cone: CausalCone,
    pub status: SolveStatus,
    pub local_nodes: u64,
    pub lift_patch_nodes: u64,
    pub total_nodes: u64,
    pub dag_nodes: usize,
    pub verifier_ok: bool,
    pub verifier_error: Option<String>,
    pub wall_ms: f64,
    pub certificate: ProofCertificate,
}

fn king_neighborhood(sq: u8, w: u8, h: u8, radius: i8) -> u64 {
    let f = file_of(sq) as i8;
    let r = rank_of(sq) as i8;
    let mut mask = 0u64;
    for dr in -radius..=radius {
        for df in -radius..=radius {
            let nf = f + df;
            let nr = r + dr;
            if nf >= 0 && nf < (w as i8) && nr >= 0 && nr < (h as i8) {
                mask |= 1u64 << sq_of(nf as u8, nr as u8);
            }
        }
    }
    mask
}

/// Computes the causal influence cone `Z` and checks whether the static Assume-Guarantee
/// decoupling contract `A(E)` holds for pieces outside `Z`.
pub fn compute_causal_cone(board: &Board, goal: SolveGoal, max_ply: u16) -> CausalCone {
    let cfg = board.config();
    let target_color = match goal {
        SolveGoal::ForceWin { attacker } => attacker.opposite(),
        SolveGoal::ForceAtLeastDraw { defender } => defender,
    };
    let attacker_color = target_color.opposite();

    let Some(t_ksq) = board.king_sq(target_color) else {
        return CausalCone {
            cone_mask: cfg.board_mask,
            active_pieces: board.total_pieces(),
            external_pieces: 0,
            contract_held: false,
            failure_reason: Some("Missing target king".to_string()),
        };
    };

    // 1. Seed Z with radius-2 box around defending king + radius-1 shelter around attacker king
    let mut cone_mask = king_neighborhood(t_ksq, cfg.width, cfg.height, 2);
    if let Some(a_ksq) = board.king_sq(attacker_color) {
        cone_mask |= king_neighborhood(a_ksq, cfg.width, cfg.height, 1);
    }

    // 2. Include pieces whose current legal moves touch `cone_mask`
    let mut b_copy = board.clone();
    for side in [Color::White, Color::Black] {
        b_copy.side = side;
        let mut legal = Vec::new();
        b_copy.generate_legal_moves(&mut legal);
        for mv in legal {
            if ((1u64 << mv.to_sq()) & cone_mask) != 0 {
                cone_mask |= 1u64 << mv.from_sq();
            }
        }
    }

    // 3. Check all external pieces against defender's actual move horizon `opp_moves = (max_ply - 1) / 2`
    let opp_moves = ((max_ply.saturating_sub(1) / 2).max(1)) as i8;
    let mut active_pieces = 0u32;
    let mut external_pieces = 0u32;
    let mut failure_reason = None;

    for c in [Color::White, Color::Black] {
        for pk in PieceKind::ALL {
            let mut bb = board.pieces[c.index()][pk.index()];
            while bb != 0 {
                let sq = bb.trailing_zeros() as u8;
                bb &= bb - 1;
                if ((1u64 << sq) & cone_mask) != 0 {
                    active_pieces += 1;
                } else {
                    external_pieces += 1;
                    // Check exact minimum distance from `sq` to any square in `cone_mask`
                    let f = file_of(sq) as i8;
                    let r = rank_of(sq) as i8;
                    let mut min_cheb = 99i8;
                    let mut min_pawn_dist = 99i8;
                    let push_dir = if c == Color::White { 1i8 } else { -1i8 };

                    let mut z_tmp = cone_mask;
                    while z_tmp != 0 {
                        let zsq = z_tmp.trailing_zeros() as u8;
                        z_tmp &= z_tmp - 1;
                        let zf = file_of(zsq) as i8;
                        let zr = rank_of(zsq) as i8;
                        let df = (zf - f).abs();
                        let dr = (zr - r).abs();
                        let cheb = df.max(dr);
                        if cheb < min_cheb {
                            min_cheb = cheb;
                        }
                        if pk == PieceKind::Pawn && df <= 1 {
                            let fwd = (zr - r) * push_dir;
                            if fwd >= 0 && fwd < min_pawn_dist {
                                min_pawn_dist = fwd;
                            }
                        }
                    }

                    let can_interfere = match pk {
                        PieceKind::King => min_cheb <= opp_moves,
                        PieceKind::Pawn => min_pawn_dist <= opp_moves + 1,
                        PieceKind::Knight => min_cheb <= opp_moves * 2,
                        PieceKind::Bishop | PieceKind::Rook | PieceKind::Queen => {
                            if opp_moves >= 2 {
                                true
                            } else {
                                let mut aligned = false;
                                let mut z_tmp = cone_mask;
                                while z_tmp != 0 {
                                    let zsq = z_tmp.trailing_zeros() as u8;
                                    z_tmp &= z_tmp - 1;
                                    let zf = file_of(zsq) as i8;
                                    let zr = rank_of(zsq) as i8;
                                    let dx = (zf - f).abs();
                                    let dy = (zr - r).abs();
                                    let ray_match = match pk {
                                        PieceKind::Rook => dx == 0 || dy == 0,
                                        PieceKind::Bishop => dx == dy,
                                        PieceKind::Queen => dx == 0 || dy == 0 || dx == dy,
                                        _ => false,
                                    };
                                    if ray_match {
                                        aligned = true;
                                        break;
                                    }
                                }
                                aligned
                            }
                        }
                    };

                    if can_interfere && failure_reason.is_none() {
                        failure_reason = Some(format!(
                            "External {:?} {:?} at sq {} may reach Z in {} moves",
                            c, pk, sq, opp_moves
                        ));
                    }
                }
            }
        }
    }

    CausalCone {
        cone_mask,
        active_pieces,
        external_pieces,
        contract_held: failure_reason.is_none() && external_pieces > 0,
        failure_reason,
    }
}

/// Builds reduced board containing only pieces inside `cone_mask` (plus both Kings).
fn build_reduced_board(board: &Board, cone_mask: u64) -> Board {
    let mut reduced = Board::empty(board.variant);
    for c in [Color::White, Color::Black] {
        for pk in PieceKind::ALL {
            let mut bb = board.pieces[c.index()][pk.index()];
            while bb != 0 {
                let sq = bb.trailing_zeros() as u8;
                bb &= bb - 1;
                if pk == PieceKind::King || ((1u64 << sq) & cone_mask) != 0 {
                    reduced.put_piece(c, pk, sq);
                }
            }
        }
    }
    reduced.side = board.side;
    reduced.recompute_hash();
    reduced
}

/// `N4` Assume-Guarantee Solver:
/// 1. Partitions board into causal cone `Z` + external pieces `E`.
/// 2. When contract `A(E)` holds, solves `reduced_board` (`Z`) and lifts/patches the
///    proof onto the full board, verifying 100% via `M8`.
/// 3. When `A(E)` fails (coupled), falls back cleanly to standard `DfpnSolver`.
pub fn solve_assume_guarantee(board: &Board, cfg: DfpnConfig) -> AgReport {
    let t0 = Instant::now();
    let max_ply = cfg.max_ply.unwrap_or(6);
    let cone = compute_causal_cone(board, cfg.goal, max_ply);

    if !cone.contract_held {
        let mut solver = DfpnSolver::new(cfg);
        let res = solver.solve(board);
        let cert = trim_certificate(res.certificate.as_ref().expect("ag fallback must solve"));
        let rep = verify_certificate(&cert);
        return AgReport {
            cone,
            status: res.status,
            local_nodes: res.stats.nodes_expanded,
            lift_patch_nodes: 0,
            total_nodes: res.stats.nodes_expanded,
            dag_nodes: rep.dag_nodes,
            verifier_ok: rep.ok,
            verifier_error: rep.error,
            wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
            certificate: cert,
        };
    }

    let reduced = build_reduced_board(board, cone.cone_mask);
    let mut local_solver = DfpnSolver::new(cfg);
    let local_res = local_solver.solve(&reduced);
    let local_nodes = local_res.stats.nodes_expanded;

    if let Some(local_cert) = local_res.certificate {
        let trimmed_local = trim_certificate(&local_cert);
        // Lift reduced proof onto full board using Proof-Patcher (which handles all external moves soundly!)
        let patched = patch_proof(&trimmed_local, board, cfg);
        let status = if patched.certificate.proven {
            SolveStatus::Proven
        } else {
            SolveStatus::Disproven
        };
        return AgReport {
            cone,
            status,
            local_nodes,
            lift_patch_nodes: patched.patch_search_nodes,
            total_nodes: local_nodes + patched.patch_search_nodes,
            dag_nodes: patched.dag_nodes,
            verifier_ok: patched.verifier_ok,
            verifier_error: patched.verifier_error,
            wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
            certificate: patched.certificate,
        };
    }

    // Timeout fallback
    let mut full_solver = DfpnSolver::new(cfg);
    let res = full_solver.solve(board);
    let cert = trim_certificate(res.certificate.as_ref().expect("ag timeout fallback"));
    let rep = verify_certificate(&cert);
    AgReport {
        cone,
        status: res.status,
        local_nodes,
        lift_patch_nodes: res.stats.nodes_expanded,
        total_nodes: local_nodes + res.stats.nodes_expanded,
        dag_nodes: rep.dag_nodes,
        verifier_ok: rep.ok,
        verifier_error: rep.error,
        wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
        certificate: cert,
    }
}
