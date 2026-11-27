use crate::board::Board;

pub fn perft(board: &mut Board, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let mut moves = Vec::with_capacity(64);
    board.generate_legal_moves(&mut moves);
    if depth == 1 {
        return moves.len() as u64;
    }
    let mut nodes = 0u64;
    for mv in moves {
        let undo = board.make_move(mv);
        nodes += perft(board, depth - 1);
        board.unmake_move(mv, undo);
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::variant::Variant;

    #[test]
    fn test_standard_perft_startpos() {
        let mut b = Board::startpos(Variant::Standard8x8);
        assert_eq!(perft(&mut b, 1), 20);
        assert_eq!(perft(&mut b, 2), 400);
        assert_eq!(perft(&mut b, 3), 8902);
        assert_eq!(perft(&mut b, 4), 197281);
    }

    #[test]
    fn test_standard_perft_kiwipete() {
        let mut b = Board::from_fen(
            Variant::Standard8x8,
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        )
        .unwrap();
        assert_eq!(perft(&mut b, 1), 48);
        assert_eq!(perft(&mut b, 2), 2039);
        assert_eq!(perft(&mut b, 3), 97862);
    }

    #[test]
    fn test_standard_perft_pos3_ep_pins() {
        let mut b = Board::from_fen(
            Variant::Standard8x8,
            "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        )
        .unwrap();
        assert_eq!(perft(&mut b, 1), 14);
        assert_eq!(perft(&mut b, 2), 191);
        assert_eq!(perft(&mut b, 3), 2812);
        assert_eq!(perft(&mut b, 4), 43238);
    }

    #[test]
    fn test_variant_startpos_and_hashes() {
        // Mini 4x4: a2..d2 pawns can only capture diagonally on b3/c3/a3/d3 -> 6 captures!
        let mut mini = Board::startpos(Variant::Mini4x4);
        assert_eq!(perft(&mut mini, 1), 6);

        // Gardner 5x5: 5 pawn pushes + 2 knight moves (b1-a3, b1-c3) = 7
        let mut gardner = Board::startpos(Variant::Gardner5x5);
        assert_eq!(perft(&mut gardner, 1), 7);

        // Los Alamos 6x6: 6 pawn pushes + 4 knight moves = 10
        let mut la = Board::startpos(Variant::LosAlamos6x6);
        assert_eq!(perft(&mut la, 1), 10);

        // Make/unmake Zobrist & FEN roundtrip across all variants
        for variant in Variant::ALL {
            let mut b = Board::startpos(variant);
            let orig_hash = b.pos_hash;
            let orig_fen = b.to_fen();
            let mut moves = Vec::new();
            b.generate_legal_moves(&mut moves);
            for mv in moves {
                let undo = b.make_move(mv);
                let expected = {
                    let mut clone = b.clone();
                    clone.recompute_hash();
                    clone.pos_hash
                };
                assert_eq!(b.pos_hash, expected, "incremental hash mismatch on {variant:?} {mv}");
                b.unmake_move(mv, undo);
                assert_eq!(b.pos_hash, orig_hash);
                assert_eq!(b.to_fen(), orig_fen);
            }
        }
    }

    #[test]
    fn test_microchess_4x5_castling_rules() {
        use crate::types::{Color, PieceKind};

        // 1. White castling d1b1 moves rook a1->c1 and clears Q (p on d4 shields d1, P on c3 shields c5)
        let mut b_w = Board::from_fen(
            Variant::Microchess4x5Castle,
            "k2r/p2p/2P1/3P/R2K w Qk - 0 1",
        )
        .unwrap();
        let mut moves = Vec::new();
        b_w.generate_legal_moves(&mut moves);
        let castle_w = moves
            .iter()
            .copied()
            .find(|m| m.to_uci() == "d1b1")
            .expect("White d1b1 castling must be legal");
        assert!(castle_w.is_castle_q());
        let orig_fen = b_w.to_fen();
        let orig_hash = b_w.pos_hash;
        let undo = b_w.make_move(castle_w);
        assert_eq!(b_w.piece_at(1), Some((Color::White, PieceKind::King)));
        assert_eq!(b_w.piece_at(2), Some((Color::White, PieceKind::Rook)));
        assert_eq!(b_w.piece_at(0), None);
        assert_eq!(b_w.piece_at(3), None);
        assert_eq!(b_w.castling, crate::board::CASTLE_BK);

        // 2. Black knbr castling a5c5 moves rook d5->b5 and clears k
        let mut bm = Vec::new();
        b_w.generate_legal_moves(&mut bm);
        let castle_bk = bm
            .iter()
            .copied()
            .find(|m| m.to_uci() == "a5c5")
            .expect("Black a5c5 castling must be legal");
        assert!(castle_bk.is_castle_k());
        let u2 = b_w.make_move(castle_bk);
        assert_eq!(b_w.piece_at(34), Some((Color::Black, PieceKind::King)));
        assert_eq!(b_w.piece_at(33), Some((Color::Black, PieceKind::Rook)));
        assert_eq!(b_w.castling, 0);
        b_w.unmake_move(castle_bk, u2);
        b_w.unmake_move(castle_w, undo);
        assert_eq!(b_w.to_fen(), orig_fen);
        assert_eq!(b_w.pos_hash, orig_hash);

        // 3. Black rbnk castling d5b5 moves rook a5->c5 and clears q
        let mut b_rq = Board::from_fen(
            Variant::Microchess4x5RbnkCastle,
            "r2k/4/4/4/3K b q - 0 1",
        )
        .unwrap();
        let mut rqm = Vec::new();
        b_rq.generate_legal_moves(&mut rqm);
        let castle_bq = rqm
            .iter()
            .copied()
            .find(|m| m.to_uci() == "d5b5")
            .expect("Black d5b5 castling must be legal");
        assert!(castle_bq.is_castle_q());
        b_rq.make_move(castle_bq);
        assert_eq!(b_rq.piece_at(33), Some((Color::Black, PieceKind::King)));
        assert_eq!(b_rq.piece_at(34), Some((Color::Black, PieceKind::Rook)));
        assert_eq!(b_rq.castling, 0);

        // 4. Blocked by attack through c1 or occupied b1
        let mut b_atk = Board::from_fen(
            Variant::Microchess4x5Castle,
            "k1r1/4/4/4/R2K w Q - 0 1",
        )
        .unwrap();
        let mut am = Vec::new();
        b_atk.generate_legal_moves(&mut am);
        assert!(!am.iter().any(|m| m.to_uci() == "d1b1"));

        let mut b_occ = Board::from_fen(
            Variant::Microchess4x5Castle,
            "k3/4/4/4/RN1K w Q - 0 1",
        )
        .unwrap();
        let mut om = Vec::new();
        b_occ.generate_legal_moves(&mut om);
        assert!(!om.iter().any(|m| m.to_uci() == "d1b1"));
    }
}
