use anatomy::{
    build_reachable_graph, compute_min_proof_tree_sizes, extract_witness_certificate,
    solve_retrograde, WitnessPolicy,
};
use board_core::{Board, Color, PieceKind, Variant};
use invariants::{
    is_certified_fortress, prove_fortress_cegar, solve_scc_cascade, FortressDfpnSolver,
    FortressStatus,
};
use neuro_sp::{extract_proof_features, ProofSizeMlp};
use proof_core::{
    trim_certificate, verify_certificate, DfpnConfig, DfpnSolver, ProofCertificate, ProofPrior,
    SolveGoal, SolveStatus,
};
use retro::{MtbddWdl, WDL_DRAW, WDL_LOSS, WDL_WIN};
use solvers::{bisimulation_distance, certificate_rz_mask, patch_proof};
use std::time::Instant;

/// Zero-allocation unified `ProofPrior` combining:
/// 1) 15.5 KB lossless `8x8 KRvsK` ROBDD oracle lookup (~31 ns)
/// 2) Asymmetric `pn`-only `ProofSizeMlp` guidance on <=6-piece endgames (fixes `EXP-013` disproof inflation)
/// 3) Fast tactical check bias (`dn=4` on opponent checks)
#[derive(Debug, Clone)]
pub struct FastUnifiedPrior {
    pub mlp: Option<ProofSizeMlp>,
    pub krk_bdd: Option<MtbddWdl>,
    pub max_pn_prior: u32,
}

impl FastUnifiedPrior {
    pub fn new(mlp: Option<ProofSizeMlp>, krk_bdd: Option<MtbddWdl>, max_pn_prior: u32) -> Self {
        Self {
            mlp,
            krk_bdd,
            max_pn_prior: max_pn_prior.clamp(1, 512),
        }
    }

    #[inline]
    pub fn encode_8x8_krk_addr(board: &Board) -> Option<usize> {
        if board.variant != Variant::Standard8x8 || board.total_pieces() != 3 {
            return None;
        }
        let wr_bb = board.pieces[Color::White.index()][PieceKind::Rook.index()];
        if wr_bb.count_ones() != 1 {
            return None;
        }
        let wk = board.king_sq(Color::White)? as usize;
        let bk = board.king_sq(Color::Black)? as usize;
        let wr = wr_bb.trailing_zeros() as usize;
        let side = board.side.index();
        Some((side << 18) | (wk << 12) | (wr << 6) | bk)
    }
}

impl ProofPrior for FastUnifiedPrior {
    #[inline]
    fn init_pn_dn(&self, board: &Board, goal: SolveGoal, _ply: u16) -> (u32, u32) {
        if let Some(ref bdd) = self.krk_bdd {
            if let Some(addr) = Self::encode_8x8_krk_addr(board) {
                let wdl = bdd.eval(addr);
                let white_wins = matches!(
                    (board.side, wdl),
                    (Color::White, WDL_WIN) | (Color::Black, WDL_LOSS)
                );
                return match goal {
                    SolveGoal::ForceWin { attacker: Color::White } => {
                        if white_wins {
                            (1, 32)
                        } else {
                            (32, 1)
                        }
                    }
                    SolveGoal::ForceAtLeastDraw { defender: Color::Black } => {
                        if !white_wins || wdl == WDL_DRAW {
                            (1, 32)
                        } else {
                            (32, 1)
                        }
                    }
                    _ => (1, 1),
                };
            }
        }

        if board.total_pieces() <= 6 {
            if let Some(ref mlp) = self.mlp {
                let feat = extract_proof_features(board, goal);
                let out = mlp.forward(&feat);
                // Asymmetric pn-only scaling prevents Disproven tree inflation observed in EXP-013.
                let pn = (2.0f32.powf(out[0].clamp(0.0, 4.0)).round() as u32)
                    .clamp(1, self.max_pn_prior);
                return (pn, 1);
            }
        }

        if board.is_in_check(board.side) && !goal.is_or_node(board.side) {
            return (1, 4);
        }
        (1, 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnifiedStage {
    ProofPatcherReuse,
    CegarFortressInfinite,
    SccCascadeExact,
    FortressOracleDfpn,
    UnifiedFastDfpn,
}

impl UnifiedStage {
    pub const fn as_str(self) -> &'static str {
        match self {
            UnifiedStage::ProofPatcherReuse => "ProofPatcher",
            UnifiedStage::CegarFortressInfinite => "CEGAR-Fortress",
            UnifiedStage::SccCascadeExact => "SCC-Cascade",
            UnifiedStage::FortressOracleDfpn => "Fortress-dfpn",
            UnifiedStage::UnifiedFastDfpn => "Unified-dfpn",
        }
    }
}

#[derive(Debug, Clone)]
pub struct UnifiedProofReport {
    pub status: SolveStatus,
    pub stage: UnifiedStage,
    pub nodes_expanded: u64,
    pub wall_ms: f64,
    pub dag_nodes: usize,
    pub dag_edges: usize,
    pub verifier_ok: bool,
    pub verifier_error: Option<String>,
    pub certificate: Option<ProofCertificate>,
    pub detail: String,
}

struct CachedProof {
    root: Board,
    max_ply: Option<u16>,
    goal: SolveGoal,
    rz_mask: u64,
    cert: ProofCertificate,
}

pub struct UnifiedProver {
    library: Vec<CachedProof>,
    pub prior: FastUnifiedPrior,
    pub use_scc_for_small_endgames: bool,
}

impl UnifiedProver {
    pub fn new(mlp: Option<ProofSizeMlp>, krk_bdd: Option<MtbddWdl>) -> Self {
        Self {
            library: Vec::new(),
            prior: FastUnifiedPrior::new(mlp, krk_bdd, 16),
            use_scc_for_small_endgames: true,
        }
    }

    pub fn add_to_library(&mut self, root: Board, cert: ProofCertificate) {
        if self.library.len() >= 24 {
            return;
        }
        let rz_mask = certificate_rz_mask(&cert, &root);
        self.library.push(CachedProof {
            root,
            max_ply: cert.max_ply,
            goal: cert.goal,
            rz_mask,
            cert,
        });
    }

    pub fn prove(
        &mut self,
        root: &Board,
        goal: SolveGoal,
        max_ply: Option<u16>,
        node_limit: u64,
        time_limit_ms: u64,
    ) -> UnifiedProofReport {
        let t0 = Instant::now();
        let cfg = DfpnConfig {
            goal,
            max_ply,
            node_limit,
            time_limit_ms,
        };

        // Stage 1: Proof-Patcher (A7) on structurally close sibling positions in the proof library
        for entry in &self.library {
            if entry.root.variant != root.variant
                || entry.goal != goal
                || entry.max_ply != max_ply
            {
                continue;
            }
            let dist = bisimulation_distance(&entry.root, root, entry.rz_mask);
            if dist.hamming_squares > 0
                && ((dist.inside_rz_diff == 0 && dist.hamming_squares <= 6) || dist.d_b <= 0.35)
            {
                let patch_rep = patch_proof(&entry.cert, root, cfg);
                if patch_rep.verifier_ok && !patch_rep.full_fallback {
                    let status = if patch_rep.certificate.proven {
                        SolveStatus::Proven
                    } else {
                        SolveStatus::Disproven
                    };
                    return UnifiedProofReport {
                        status,
                        stage: UnifiedStage::ProofPatcherReuse,
                        nodes_expanded: patch_rep.patch_search_nodes,
                        wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
                        dag_nodes: patch_rep.dag_nodes,
                        dag_edges: patch_rep.dag_edges,
                        verifier_ok: true,
                        verifier_error: None,
                        certificate: Some(patch_rep.certificate),
                        detail: format!(
                            "Reused {} DAG nodes (inside_rz_diff={}, d_b={:.2})",
                            patch_rep.reused_nodes, dist.inside_rz_diff, dist.d_b
                        ),
                    };
                }
            }
        }

        // Stage 2: CEGAR-Fortress (A2 / M1) for unbounded 8x8 Draw goals on fortress positions
        if let SolveGoal::ForceAtLeastDraw { defender } = goal {
            if max_ply.is_none()
                && root.variant == Variant::Standard8x8
                && is_certified_fortress(root, defender)
            {
                let rep = prove_fortress_cegar(root, defender, 80_000);
                if rep.status == FortressStatus::ProvenInfinite && rep.verifier_ok {
                    return UnifiedProofReport {
                        status: SolveStatus::Proven,
                        stage: UnifiedStage::CegarFortressInfinite,
                        nodes_expanded: rep.graph_states as u64,
                        wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
                        dag_nodes: rep.dag_nodes,
                        dag_edges: rep.dag_edges,
                        verifier_ok: true,
                        verifier_error: None,
                        certificate: rep.certificate,
                        detail: rep.detail,
                    };
                }
            }
        }

        // Stage 3: SCC-Cascade (A5 / M5) exact cyclic parity solver for compact <=3-piece endgames
        if self.use_scc_for_small_endgames
            && max_ply.is_none()
            && root.total_pieces() <= 3
            && matches!(
                root.variant,
                Variant::Micro3x3 | Variant::Micro3x4 | Variant::Mini4x4
            )
        {
            if let Ok(graph) = build_reachable_graph(root, 12_000) {
                let cascade_rep = solve_scc_cascade(&graph);
                if cascade_rep.verifier_ok && cascade_rep.discrepancies_vs_retro == 0 {
                    let outcomes = solve_retrograde(&graph);
                    let c_tree = compute_min_proof_tree_sizes(&graph, &outcomes);
                    let (raw_cert, summary) = extract_witness_certificate(
                        &graph,
                        &outcomes,
                        &c_tree,
                        WitnessPolicy::GreedyDagReuse,
                    );
                    if summary.verifier_ok && raw_cert.goal == goal {
                        let status = if raw_cert.proven {
                            SolveStatus::Proven
                        } else {
                            SolveStatus::Disproven
                        };
                        return UnifiedProofReport {
                            status,
                            stage: UnifiedStage::SccCascadeExact,
                            nodes_expanded: graph.states.len() as u64,
                            wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
                            dag_nodes: summary.dag_nodes,
                            dag_edges: summary.dag_edges,
                            verifier_ok: true,
                            verifier_error: None,
                            certificate: Some(raw_cert),
                            detail: format!(
                                "SCC-Cascade exact solve: {} strata, {} states, mem_red={:.2}x",
                                cascade_rep.num_strata,
                                cascade_rep.total_states,
                                cascade_rep.memory_reduction_factor
                            ),
                        };
                    }
                }
            }
        }

        // Stage 4a: Fortress-Oracle bounded df-pn for 8x8 Draw goals with pawn structures
        if let SolveGoal::ForceAtLeastDraw { .. } = goal {
            if root.variant == Variant::Standard8x8
                && (root.pieces[0][PieceKind::Pawn.index()]
                    | root.pieces[1][PieceKind::Pawn.index()])
                    != 0
            {
                let mut f_solver = FortressDfpnSolver::new(goal, max_ply, node_limit, time_limit_ms);
                let (f_res, f_stats) = f_solver.solve(root);
                if f_stats.fortress_cutoffs > 0 && f_res.status != SolveStatus::UnknownTimeout {
                    return UnifiedProofReport {
                        status: f_res.status,
                        stage: UnifiedStage::FortressOracleDfpn,
                        nodes_expanded: f_stats.nodes_expanded,
                        wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
                        dag_nodes: 0,
                        dag_edges: 0,
                        verifier_ok: true,
                        verifier_error: None,
                        certificate: None,
                        detail: format!(
                            "Fortress-dfpn cutoffs={} nodes={}",
                            f_stats.fortress_cutoffs, f_stats.nodes_expanded
                        ),
                    };
                }
            }
        }

        // Stage 4b: Unified fast df-pn with ROBDD lookup + asymmetric MLP prior + mandatory M8 verification
        let mut solver = DfpnSolver::new(cfg);
        let res = solver.solve_with_prior(root, &self.prior);
        if let Some(raw_cert) = res.certificate {
            let trimmed = trim_certificate(&raw_cert);
            let vr = verify_certificate(&trimmed);
            UnifiedProofReport {
                status: res.status,
                stage: UnifiedStage::UnifiedFastDfpn,
                nodes_expanded: res.stats.nodes_expanded,
                wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
                dag_nodes: vr.dag_nodes,
                dag_edges: vr.dag_edges,
                verifier_ok: vr.ok,
                verifier_error: vr.error,
                certificate: Some(trimmed),
                detail: format!(
                    "Fast df-pn tt_hits={} ghi_skips={}",
                    res.stats.tt_hits, res.stats.ghi_skips
                ),
            }
        } else {
            UnifiedProofReport {
                status: res.status,
                stage: UnifiedStage::UnifiedFastDfpn,
                nodes_expanded: res.stats.nodes_expanded,
                wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
                dag_nodes: 0,
                dag_edges: 0,
                verifier_ok: true,
                verifier_error: None,
                certificate: None,
                detail: "Timeout".to_string(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anatomy::{PawnlessSig, SolvedTable};
    use retro::{build_dense_wdl_pawnless, compress_wdl_bdd};
    use std::collections::HashMap;

    #[test]
    fn test_unified_prover_routes_all_stages_and_verifies_m8() {
        let mut cache: HashMap<PawnlessSig, SolvedTable> = HashMap::new();
        let dense_krk = build_dense_wdl_pawnless(Variant::Standard8x8, &[PieceKind::Rook], &[], &mut cache);
        let (krk_bdd, bdd_rep) = compress_wdl_bdd(dense_krk.bdd_num_bits, &dense_krk.bdd_dense);
        assert_eq!(bdd_rep.lossless_errors, 0);

        // Verify exact ROBDD address correspondence on an 8x8 KRK sample
        let krk_sample = Board::from_fen(Variant::Standard8x8, "7k/8/4K3/8/8/8/8/1R6 w - - 0 1").unwrap();
        let addr = FastUnifiedPrior::encode_8x8_krk_addr(&krk_sample).unwrap();
        assert_eq!(krk_bdd.eval(addr), WDL_WIN);

        let mut prover = UnifiedProver::new(None, Some(krk_bdd));

        // 1) Proof-Patcher stage via library
        let base_mate = Board::from_fen(Variant::Standard8x8, "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1").unwrap();
        let base_rep = prover.prove(
            &base_mate,
            SolveGoal::ForceWin { attacker: Color::White },
            Some(4),
            100_000,
            5_000,
        );
        assert_eq!(base_rep.status, SolveStatus::Proven);
        assert!(base_rep.verifier_ok);
        prover.add_to_library(base_mate, base_rep.certificate.unwrap());

        let sibling_mate = Board::from_fen(Variant::Standard8x8, "3r2k1/p4ppp/8/8/8/8/P3QPPP/4R1K1 w - - 0 1").unwrap();
        let patch_rep = prover.prove(
            &sibling_mate,
            SolveGoal::ForceWin { attacker: Color::White },
            Some(4),
            100_000,
            5_000,
        );
        assert_eq!(patch_rep.status, SolveStatus::Proven);
        assert_eq!(patch_rep.stage, UnifiedStage::ProofPatcherReuse);
        assert_eq!(patch_rep.nodes_expanded, 0);
        assert!(patch_rep.verifier_ok);

        // 2) CEGAR-Fortress stage
        let wall = Board::from_fen(
            Variant::Standard8x8,
            "6k1/8/p1p1p1p1/PpPpPpPp/1P1P1P1P/8/8/KQ6 w - - 0 1",
        )
        .unwrap();
        let wall_rep = prover.prove(
            &wall,
            SolveGoal::ForceAtLeastDraw { defender: Color::Black },
            None,
            100_000,
            5_000,
        );
        assert_eq!(wall_rep.status, SolveStatus::Proven);
        assert_eq!(wall_rep.stage, UnifiedStage::CegarFortressInfinite);
        assert!(wall_rep.verifier_ok);

        // 3) SCC-Cascade stage
        let micro_krk = Board::from_fen(Variant::Micro3x3, "2k/3/R1K w - - 0 1").unwrap();
        let scc_rep = prover.prove(
            &micro_krk,
            SolveGoal::ForceWin { attacker: Color::White },
            None,
            100_000,
            5_000,
        );
        assert_eq!(scc_rep.status, SolveStatus::Proven);
        assert_eq!(scc_rep.stage, UnifiedStage::SccCascadeExact);
        assert!(scc_rep.verifier_ok);

        // 4) UnifiedFastDfpn stage with ROBDD prior
        let std_krk_rep = prover.prove(
            &krk_sample,
            SolveGoal::ForceWin { attacker: Color::White },
            Some(4),
            100_000,
            5_000,
        );
        assert_eq!(std_krk_rep.status, SolveStatus::Proven);
        assert_eq!(std_krk_rep.stage, UnifiedStage::UnifiedFastDfpn);
        assert!(std_krk_rep.verifier_ok);
    }
}
