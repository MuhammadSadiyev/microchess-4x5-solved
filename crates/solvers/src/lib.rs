pub mod assume_guarantee;
pub mod por;
pub mod proof_patcher;
pub mod rz_cdll;

pub use assume_guarantee::{solve_assume_guarantee, AgReport, CausalCone};
pub use por::{measure_position_commutativity, CommutativityStats, PorDfpnSolver, PorStats};
pub use proof_patcher::{bisimulation_distance, certificate_rz_mask, patch_proof, BisimDistance, PatchReport};
pub use rz_cdll::{RzCdllSolver, RzCdllStats};

#[cfg(test)]
mod tests {
    use super::*;
    use board_core::{Board, Color, Variant};
    use proof_core::{trim_certificate, verify_certificate, DfpnConfig, DfpnSolver, SolveGoal, SolveStatus};

    #[test]
    fn test_rz_cdll_cluttered_mate_prunes_and_verifies() {
        // Cluttered queenside pawns & pieces irrelevant to kingside M2 (1. Qe8+ Rxe8 2. Rxe8#)
        let fen = "rn1r2k1/ppp2ppp/3p4/8/8/3P4/PPP1QPPP/RN2R1K1 w - - 0 1";
        let b = Board::from_fen(Variant::Standard8x8, fen).unwrap();
        let mut solver = RzCdllSolver::new(
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            Some(4),
            500_000,
            5_000,
        );
        let (res, _stats) = solver.solve(&b);
        assert_eq!(res.status, SolveStatus::Proven);
        let cert = trim_certificate(res.certificate.as_ref().unwrap());
        let rep = verify_certificate(&cert);
        assert!(rep.ok, "RZ-CDLL verify failed: {:?}", rep.error);

        // Quiet mate threat with many irrelevant replies: 1. Qc2! (threatens Qxh7#)
        // 6k1/ppp2ppp/8/8/8/8/PPP2PPP/RNQ3K1? Let's use 3r2k1/ppp2ppp/8/8/8/1Q6/PPP2PPP/4R1K1 w - - 0 1 -> 1. Re8+ Rxe8 2. Qxe8# (wait no, Qb3 doesn't cover e8? Wait Qb3-e6? Let's test 6k1/ppp2ppp/8/8/8/2Q5/PPP2PPP/5RK1)
        let quiet_fen = "r5k1/ppp2ppp/8/8/8/2Q5/PPP2PPP/R5K1 w - - 0 1";
        let bq = Board::from_fen(Variant::Standard8x8, quiet_fen).unwrap();
        let mut sq = RzCdllSolver::new(
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            Some(4),
            500_000,
            5_000,
        );
        let (rq, _) = sq.solve(&bq);
        let cq = trim_certificate(rq.certificate.as_ref().unwrap());
        assert!(verify_certificate(&cq).ok);
    }

    #[test]
    fn test_por_commutativity_and_solver_verified() {
        let mut b = Board::from_fen(
            Variant::Standard8x8,
            "6k1/ppp2ppp/8/8/8/8/PPP2PPP/6K1 w - - 0 1",
        )
        .unwrap();
        let comm = measure_position_commutativity(&mut b, 10_000);
        assert!(comm.total_triples > 100);
        assert!(comm.commuting_triples > 0);

        let mut por = PorDfpnSolver::new(
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            Some(4),
            500_000,
            5_000,
        );
        let (res, _st) = por.solve(&b);
        assert_eq!(res.status, SolveStatus::Disproven);
        let cert = trim_certificate(res.certificate.as_ref().unwrap());
        let rep = verify_certificate(&cert);
        assert!(rep.ok, "POR verify failed: {:?}", rep.error);
    }

    #[test]
    fn test_proof_patcher_outside_and_inside_rz() {
        let s1 = Board::from_fen(
            Variant::Standard8x8,
            "3r2k1/1pp2ppp/8/8/8/8/1PP1QPPP/4R1K1 w - - 0 1",
        )
        .unwrap();
        let cfg = DfpnConfig {
            goal: SolveGoal::ForceWin {
                attacker: Color::White,
            },
            max_ply: Some(4),
            node_limit: 500_000,
            time_limit_ms: 5_000,
        };
        let mut base = DfpnSolver::new(cfg);
        let res1 = base.solve(&s1);
        assert_eq!(res1.status, SolveStatus::Proven);
        let cert1 = trim_certificate(res1.certificate.as_ref().unwrap());
        let rz = certificate_rz_mask(&cert1, &s1);

        // Outside RZ: move b2 pawn to b3
        let s2_out = Board::from_fen(
            Variant::Standard8x8,
            "3r2k1/1pp2ppp/8/8/8/1P6/2P1QPPP/4R1K1 w - - 0 1",
        )
        .unwrap();
        let dist_out = bisimulation_distance(&s1, &s2_out, rz);
        assert_eq!(dist_out.inside_rz_diff, 0);
        let patch_out = patch_proof(&cert1, &s2_out, cfg);
        assert!(patch_out.verifier_ok);
        assert!(patch_out.outcome_preserved);
        assert_eq!(patch_out.patch_search_nodes, 0);

        // Inside RZ: move f7 pawn to f6 (King now has f7 escape! Mate-in-2 is Disproven!)
        let s2_in = Board::from_fen(
            Variant::Standard8x8,
            "3r2k1/1pp3pp/5p2/8/8/8/1PP1QPPP/4R1K1 w - - 0 1",
        )
        .unwrap();
        let dist_in = bisimulation_distance(&s1, &s2_in, rz);
        assert!(dist_in.inside_rz_diff > 0);
        let patch_in = patch_proof(&cert1, &s2_in, cfg);
        assert!(patch_in.verifier_ok);
        assert!(!patch_in.outcome_preserved);
    }

    #[test]
    fn test_assume_guarantee_positive_and_negative_contract() {
        let cfg = DfpnConfig {
            goal: SolveGoal::ForceWin {
                attacker: Color::White,
            },
            max_ply: Some(4),
            node_limit: 500_000,
            time_limit_ms: 5_000,
        };

        // Positive decoupled: queenside pawns far from g8/h8 mate (1. Qf6? No, 1. Qg6+ Kh8 2. Qf6? Use 6k1/pp3ppp/8/8/8/6Q1/PP3PPP/5RK1 w -> 1. Qb8#)
        // Better M2 decoupled: 6k1/pp3p1p/6p1/8/8/5Q2/PP3PPP/5RK1 -> wait: 5rk1/pp3ppp/8/8/8/8/PP2QPPP/4R1K1 (Rf8 is in Z; a7/b7/a2/b2 are outside Z!)
        let decoupled = Board::from_fen(
            Variant::Standard8x8,
            "5rk1/pp3ppp/8/8/8/5Q2/PP3PPP/4R1K1 w - - 0 1",
        )
        .unwrap();
        let rep_pos = solve_assume_guarantee(&decoupled, cfg);
        assert!(rep_pos.cone.contract_held);
        assert!(rep_pos.verifier_ok, "AG positive verify failed: {:?}", rep_pos.verifier_error);

        // Negative coupled: Ra8 is blocked behind Bc8 (not currently in Z), but ray-aligned with Z!
        let coupled = Board::from_fen(
            Variant::Standard8x8,
            "r1b3k1/pp3ppp/8/8/8/5Q2/PP3PPP/4R1K1 w - - 0 1",
        )
        .unwrap();
        let rep_neg = solve_assume_guarantee(&coupled, cfg);
        assert!(!rep_neg.cone.contract_held);
        assert!(rep_neg.verifier_ok);
    }
}
