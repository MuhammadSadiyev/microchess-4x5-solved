pub mod funnel;
pub mod ps_mlp;
pub mod tropical_sp;

pub use funnel::{analyze_opening_funnel, FirstMoveFunnel, FunnelPrior, FunnelSolver, OpeningFunnelReport};
pub use ps_mlp::{
    benchmark_mlp_ns_per_call, build_training_samples_from_graph, evaluate_mlp, extract_proof_features,
    MlpEvalMetrics, MlpProofPrior, ProofSample, ProofSizeMlp, FEAT_DIM,
};
pub use tropical_sp::{run_tropical_sp, LocalSpPrior, TropicalSpReport};

#[cfg(test)]
mod tests {
    use super::*;
    use anatomy::{build_reachable_graph, compute_min_proof_tree_sizes, solve_retrograde};
    use board_core::{Board, Color, Variant};
    use proof_core::{verify_certificate, DfpnConfig, DfpnSolver, SolveGoal, SolveStatus};

    #[test]
    fn test_ps_mlp_learns_and_verifies_dfpn() {
        let root_train = Board::from_fen(Variant::Mini4x4, "3k/4/R3/K3 w - - 0 1").unwrap();
        let graph = build_reachable_graph(&root_train, 20_000).unwrap();
        let retro = solve_retrograde(&graph);
        let c_tree = compute_min_proof_tree_sizes(&graph, &retro);
        let goal = SolveGoal::ForceWin {
            attacker: Color::White,
        };
        let samples = build_training_samples_from_graph(&graph, &retro, &c_tree, goal, 1200);
        let mlp = ProofSizeMlp::train(&samples, 60, 1e-2, 42);
        let eval = evaluate_mlp(&mlp, &samples);
        assert!(eval.mse < 2.0, "MLP MSE too high: {}", eval.mse);

        let mate_pos = Board::from_fen(Variant::Mini4x4, "2k1/4/R1K1/4 w - - 0 1").unwrap();
        let prior = MlpProofPrior::new(mlp, 16, None);
        let mut solver = DfpnSolver::new(DfpnConfig {
            goal,
            max_ply: Some(12),
            node_limit: 50_000,
            time_limit_ms: 5000,
        });
        let res = solver.solve_with_prior(&mate_pos, &prior);
        assert_eq!(res.status, SolveStatus::Proven);
        let cert = res.certificate.expect("certificate required");
        let vr = verify_certificate(&cert);
        assert!(vr.ok, "M8 failed for PS-dfpn: {:?}", vr.error);
    }

    #[test]
    fn test_opening_funnel_metrics_and_solver() {
        let report = analyze_opening_funnel(Variant::Mini4x4, 4).unwrap();
        assert!(report.min_funnel <= report.max_funnel);
        assert!(report.total_unique_states > 0);
        assert!(!report.first_moves.is_empty());

        let tac = Board::from_fen(Variant::Mini4x4, "2k1/4/Q1K1/4 w - - 0 1").unwrap();
        let goal = SolveGoal::ForceWin {
            attacker: Color::White,
        };
        let unit = proof_core::UnitPrior;
        let res = FunnelSolver::solve(
            &tac,
            DfpnConfig {
                goal,
                max_ply: Some(10),
                node_limit: 50_000,
                time_limit_ms: 5000,
            },
            &unit,
            2,
        );
        assert_eq!(res.status, SolveStatus::Proven);
        let vr = verify_certificate(&res.certificate.unwrap());
        assert!(vr.ok, "M8 failed for FunnelSolver: {:?}", vr.error);
    }

    #[test]
    fn test_tropical_sp_backbone_precision_and_local_dfpn() {
        let root = Board::from_fen(Variant::Mini4x4, "3k/4/R3/K3 w - - 0 1").unwrap();
        let graph = build_reachable_graph(&root, 20_000).unwrap();
        let goal = SolveGoal::ForceWin {
            attacker: Color::White,
        };
        let sp = run_tropical_sp(&graph, goal, 80, 0.20);
        assert!(
            sp.wdl_acc >= 0.85,
            "Tropical-SP WDL accuracy too low: {}",
            sp.wdl_acc
        );
        assert!(
            sp.frozen_precision >= 0.90,
            "Frozen precision too low: {} ({}/{})",
            sp.frozen_precision,
            sp.frozen_correct,
            sp.frozen_nodes
        );

        let sp_prior = LocalSpPrior::default();
        let mate_pos = Board::from_fen(Variant::Mini4x4, "2k1/4/R1K1/4 w - - 0 1").unwrap();
        let mut solver = DfpnSolver::new(DfpnConfig {
            goal,
            max_ply: Some(12),
            node_limit: 50_000,
            time_limit_ms: 5000,
        });
        let res = solver.solve_with_prior(&mate_pos, &sp_prior);
        assert_eq!(res.status, SolveStatus::Proven);
        let vr = verify_certificate(&res.certificate.unwrap());
        assert!(vr.ok, "M8 failed for LocalSpPrior: {:?}", vr.error);
    }
}
