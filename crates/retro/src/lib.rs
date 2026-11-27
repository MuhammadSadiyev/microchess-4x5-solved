pub mod bdd;
pub mod sygus;
pub mod tensor_retro;

pub use bdd::{
    compress_wdl_bdd, BddCompressionReport, BddNode, MtbddWdl, WDL_DONT_CARE, WDL_DRAW, WDL_LOSS,
    WDL_WIN,
};
pub use sygus::{
    extract_features, synthesize_strategy, MoveFeature, PolicyRule, StrategyProgram, SygusResult,
};
pub use tensor_retro::{
    build_dense_wdl_pawnless, classify_tt_scalar, compress_wdl_tt_retro, eval_tt_with_exceptions,
    jacobi_eigen_sym, DenseWdlTable, QuantizedTtCore, TtCompressionReport, TtRankResult,
};

#[cfg(test)]
mod tests {
    use super::*;
    use anatomy::{build_reachable_graph, solve_retrograde, PawnlessSig, SolvedTable};
    use board_core::{Board, Color, PieceKind, Variant};
    use proof_core::SolveGoal;
    use std::collections::HashMap;

    #[test]
    fn test_bdd_lossless_3x3_and_4x4() {
        let mut cache: HashMap<PawnlessSig, SolvedTable> = HashMap::new();
        for &(var, extra) in &[
            (Variant::Micro3x3, &[PieceKind::Rook][..]),
            (Variant::Mini4x4, &[PieceKind::Queen][..]),
        ] {
            let dense = build_dense_wdl_pawnless(var, extra, &[], &mut cache);
            let (_bdd, rep) = compress_wdl_bdd(dense.bdd_num_bits, &dense.bdd_dense);
            assert_eq!(rep.lossless_errors, 0, "ROBDD must have 0 errors on {:?}", var);
            assert_eq!(rep.legal_states_checked, dense.legal_states);
            assert!(rep.node_count > 0);
        }
    }

    #[test]
    fn test_tn_retro_lossless_3x3_and_4x4() {
        let mut cache: HashMap<PawnlessSig, SolvedTable> = HashMap::new();
        for &(var, extra) in &[
            (Variant::Micro3x3, &[PieceKind::Rook][..]),
            (Variant::Mini4x4, &[PieceKind::Rook][..]),
        ] {
            let dense = build_dense_wdl_pawnless(var, extra, &[], &mut cache);
            let rep = compress_wdl_tt_retro(&dense, &[2, 4, 8]);
            assert_eq!(
                rep.best.lossless_errors, 0,
                "TT-Retro must have 0 lossless errors on {:?}",
                var
            );
            assert!(rep.best.total_bytes > 0);
        }
    }

    #[test]
    fn test_sygus_synthesizes_verified_krk_program() {
        let root = Board::from_fen(Variant::Mini4x4, "3k/4/R3/K3 w - - 0 1").unwrap();
        let graph = build_reachable_graph(&root, 40_000).unwrap();
        let outcomes = solve_retrograde(&graph);
        let mut oracle = HashMap::with_capacity(graph.states.len());
        for (idx, &k) in graph.keys.iter().enumerate() {
            oracle.insert(k, outcomes[idx]);
        }
        let res = synthesize_strategy(
            "Mini4x4_KRvsK",
            &root,
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            &oracle,
            &graph.states,
            8,
            10,
        );
        assert!(
            res.weak_solved,
            "SyGuS should weak-solve Mini4x4 KRvsK (rounds={}, ce={}, strong_acc={:.4}, n={}, dsl={})",
            res.cegis_rounds, res.counterexamples_left, res.strong_acc, res.strong_sample_n, res.dsl_text
        );
        let vr = res.verified_report.expect("Verified report expected");
        assert!(vr.ok, "M8 verify_certificate must pass: {:?}", vr.error);
        assert!(res.prog_bytes < res.raw_2bit_bytes);
    }
}
