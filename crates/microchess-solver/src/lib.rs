pub mod dfpn_tb;
pub mod scout;
pub mod tablebase;

pub use dfpn_tb::{
    trim_tb_dag, ExportedDag, MicroDfpnConfig, MicroDfpnSolver, MicroSolveResult, TbDagNode,
    TbDagTarget,
};
pub use scout::{OpeningScoutRow, ScoutEngine, ScoutReport};
pub use tablebase::{MatSig, MicroTablebase, SideMat, StratumTable, TbBuildStats};

#[cfg(test)]
mod tests {
    use super::*;
    use anatomy::RetroOutcome;
    use board_core::{perft, Board, Color, Variant};
    use proof_core::SolveGoal;
    use proof_core::SolveStatus;

    #[test]
    fn test_microchess_perft_and_rules() {
        let mut b = Board::from_fen(Variant::Microchess4x5, Variant::Microchess4x5.config().start_fen)
            .unwrap();
        let mut legal = Vec::new();
        b.generate_legal_moves(&mut legal);
        assert_eq!(legal.len(), 11, "Microchess 4x5 startpos must have 11 legal moves");
        let p2 = perft(&mut b, 2);
        assert!(p2 > 50 && p2 < 200);
    }

    #[test]
    fn test_micro_tablebase_3_piece_zero_errors() {
        let (tb, stats) = MicroTablebase::build_up_to(3);
        assert_eq!(stats.consistency_errors, 0, "3-piece TB had consistency errors!");
        assert_eq!(stats.strata_count, 5, "Expected 5 canonical 3-piece strata (P,N,B,R,Q)");

        let krk = Board::from_fen(Variant::Microchess4x5, "3k/4/4/1R2/2K1 w - - 0 1").unwrap();
        let out = tb.probe(&krk).unwrap();
        assert!(matches!(out, RetroOutcome::Win(_)), "Expected KRK win, got {:?}", out);

        // Color-flipped (K vs KR) must symmetrically probe as Loss for White!
        let kkr = Board::from_fen(Variant::Microchess4x5, "2k1/1r2/4/4/3K w - - 0 1").unwrap();
        let out_flip = tb.probe(&kkr).unwrap();
        assert!(matches!(out_flip, RetroOutcome::Loss(_)), "Expected symmetric Loss, got {:?}", out_flip);
    }

    #[test]
    fn test_micro_dfpn_tb_expansion_verifies_m8() {
        let (tb, stats) = MicroTablebase::build_up_to(3);
        assert_eq!(stats.consistency_errors, 0);

        // 4-piece endgame (White K+R+P vs Black K) solved via 3-piece TB cutoff + standalone M8 check
        let pos = Board::from_fen(Variant::Microchess4x5, "3k/4/4/R2P/2K1 w - - 0 1").unwrap();
        let mut solver = MicroDfpnSolver::new(
            &tb,
            MicroDfpnConfig::new(
                SolveGoal::ForceWin {
                    attacker: Color::White,
                },
                100_000,
                4000,
            ),
        );
        let res = solver.solve(&pos);
        assert_eq!(res.status, SolveStatus::Proven);
        let vr = res.verify_report.expect("M8 verification report expected");
        assert!(vr.ok, "M8 rejected TB-expanded certificate: {:?}", vr.error);
    }

    #[test]
    fn test_micro_dfpn_disproof_1_a1a4_verifies_m8() {
        let (tb, _) = MicroTablebase::build_up_to(3);
        let mut b = Board::from_fen(Variant::Microchess4x5, Variant::Microchess4x5.config().start_fen)
            .unwrap();
        let mut legal = Vec::new();
        b.generate_legal_moves(&mut legal);
        let a1a4 = legal.into_iter().find(|m| m.to_uci() == "a1a4").unwrap();
        b.make_move(a1a4);

        let mut solver = MicroDfpnSolver::new(
            &tb,
            MicroDfpnConfig::new(
                SolveGoal::ForceWin {
                    attacker: Color::White,
                },
                200_000,
                4000,
            ),
        );
        let res = solver.solve(&b);
        assert_eq!(
            res.status,
            SolveStatus::Disproven,
            "1. a1a4 must be disproved for White (nodes={}, tb_cut={}, tt_hits={}, ghi={}, ms={:.1})",
            res.nodes_expanded,
            res.tb_cutoffs,
            res.tt_hits,
            res.ghi_skips,
            res.wall_ms
        );
        let vr = res.verify_report.expect("M8 verification report expected for 1. a1a4 disproof");
        assert!(vr.ok, "M8 rejected 1. a1a4 disproof certificate: {:?}", vr.error);
        assert!(res.tb_dag_verified, "TB-DAG verification must also succeed for 1. a1a4");
    }

    #[test]
    fn test_5pc_dense_pack_roundtrip() {
        let sig = MatSig {
            w: SideMat([0, 0, 1, 1, 0]),
            b: SideMat([0, 0, 0, 1, 0]),
        };
        let st = StratumTable {
            sig,
            slots: sig.extra_slots(),
            dup01: false,
            dup12: false,
            data: Vec::new(),
            legal_count: 0,
            win_count: 0,
            draw_count: 0,
            loss_count: 0,
            max_dtm: 0,
            consistency_errors: 0,
        };
        let b = Board::from_fen(Variant::Microchess4x5, "r2k/4/4/1B2/R2K w - - 0 1").unwrap();
        let d_idx = st.encode_board(&b, false);
        let decoded = st.decode_board(d_idx);
        assert_eq!(decoded.to_fen(), b.to_fen());
    }

    #[test]
    fn test_5pc_duplicate_pack_roundtrip() {
        // Canonical KRR vs KR has dup01 = true (two white rooks at slots 0,1)
        let sig = MatSig {
            w: SideMat([0, 0, 0, 2, 0]),
            b: SideMat([0, 0, 0, 1, 0]),
        };
        let slots = sig.extra_slots();
        let st = StratumTable {
            sig,
            dup01: slots.len() >= 2 && slots[0] == slots[1],
            dup12: slots.len() == 3 && slots[1] == slots[2],
            slots,
            data: Vec::new(),
            legal_count: 0,
            win_count: 0,
            draw_count: 0,
            loss_count: 0,
            max_dtm: 0,
            consistency_errors: 0,
        };
        assert!(st.dup01 && !st.dup12);
        let b1 = Board::from_fen(Variant::Microchess4x5, "r2k/4/4/1R2/R2K w - - 0 1").unwrap();
        let idx1 = st.encode_board(&b1, false);
        let dec1 = st.decode_board(idx1);
        assert_eq!(dec1.to_fen(), b1.to_fen());

        // Color-flipped (K + R vs K + RR) must encode deterministically with flipped = true
        let b2 = Board::from_fen(Variant::Microchess4x5, "r2k/1r2/4/4/R2K b - - 0 1").unwrap();
        let (canon, flipped) = MatSig::from_board(&b2).canonical();
        assert_eq!(canon, sig);
        assert!(flipped);
        let idx2 = st.encode_board(&b2, true);
        let dec2 = st.decode_board(idx2);
        assert_ne!(idx2, 0);
        assert_eq!(dec2.pieces[0][3].count_ones(), 2);
        assert_eq!(dec2.pieces[1][3].count_ones(), 1);
    }

    #[test]
    fn test_5pc_dup12_pack_roundtrip() {
        // KN vs KRR has w=[0,1,0,0,0], b=[0,0,0,2,0], canonical since w[1]=1 > b[1]=0.
        // extra_slots = [(W, N), (B, R), (B, R)] -> dup01 = false, dup12 = true.
        let sig = MatSig {
            w: SideMat([0, 1, 0, 0, 0]),
            b: SideMat([0, 0, 0, 2, 0]),
        };
        assert_eq!(sig.canonical(), (sig, false));
        let slots = sig.extra_slots();
        let st = StratumTable {
            sig,
            dup01: slots.len() >= 2 && slots[0] == slots[1],
            dup12: slots.len() == 3 && slots[1] == slots[2],
            slots,
            data: Vec::new(),
            legal_count: 0,
            win_count: 0,
            draw_count: 0,
            loss_count: 0,
            max_dtm: 0,
            consistency_errors: 0,
        };
        assert!(!st.dup01 && st.dup12);
        let b = Board::from_fen(Variant::Microchess4x5, "r2k/1r2/4/1N2/3K w - - 0 1").unwrap();
        let d_idx = st.encode_board(&b, false);
        let dec = st.decode_board(d_idx);
        assert_eq!(dec.to_fen(), b.to_fen());
    }

    #[test]
    fn test_5pc_complete_microchess_signature_count() {
        use std::collections::HashSet;
        let (l0, l1, l2) = tablebase::enumerate_reachable_microchess_5pc_layers();
        assert_eq!(l0.len(), 46);
        assert_eq!(l1.len(), 24);
        assert_eq!(l2.len(), 3);
        assert_eq!(l0.len() + l1.len() + l2.len(), 73);

        let set0: HashSet<MatSig> = l0.iter().copied().collect();
        let set1: HashSet<MatSig> = l1.iter().copied().collect();
        for &sig in l0.iter().chain(l1.iter()).chain(l2.iter()) {
            assert_eq!(sig.canonical().0, sig, "Stratum {} not canonical", sig.label());
        }
        let check_promos = |sig: MatSig, target_set: &HashSet<MatSig>| {
            if sig.w.0[0] > 0 {
                for p in 1..=4 {
                    let mut nw = sig.w.0;
                    nw[0] -= 1;
                    nw[p] += 1;
                    let (c, _) = (MatSig { w: SideMat(nw), b: sig.b }).canonical();
                    assert!(target_set.contains(&c), "Missing W promo target {} from {}", c.label(), sig.label());
                }
            }
            if sig.b.0[0] > 0 {
                for p in 1..=4 {
                    let mut nb = sig.b.0;
                    nb[0] -= 1;
                    nb[p] += 1;
                    let (c, _) = (MatSig { w: sig.w, b: SideMat(nb) }).canonical();
                    assert!(target_set.contains(&c), "Missing B promo target {} from {}", c.label(), sig.label());
                }
            }
        };
        for &s in &l1 {
            check_promos(s, &set0);
        }
        for &s in &l2 {
            check_promos(s, &set1);
        }
    }

    #[test]
    fn test_tb_probe_skips_when_castling_rights_present() {
        let (tb, _) = MicroTablebase::build_up_to(3);
        let b_cast = Board::from_fen(
            Variant::Microchess4x5RbnkCastle,
            "3k/4/4/4/R2K w Q - 0 1",
        )
        .unwrap();
        assert_ne!(b_cast.castling, 0);
        assert!(tb.probe(&b_cast).is_none());

        let b_no = Board::from_fen(
            Variant::Microchess4x5RbnkCastle,
            "3k/4/4/4/R2K w - - 0 1",
        )
        .unwrap();
        assert_eq!(b_no.castling, 0);
        assert!(tb.probe(&b_no).is_some());
    }
}
