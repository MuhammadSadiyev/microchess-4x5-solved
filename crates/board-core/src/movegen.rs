use crate::board::{Board, CASTLE_BK, CASTLE_BQ, CASTLE_WK, CASTLE_WQ};
use crate::types::{file_of, rank_of, sq_of, Color, Move, MoveFlags, PieceKind};

const KNIGHT_DELTAS: [(i8, i8); 8] = [
    (-2, -1),
    (-2, 1),
    (-1, -2),
    (-1, 2),
    (1, -2),
    (1, 2),
    (2, -1),
    (2, 1),
];

const KING_DELTAS: [(i8, i8); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

const BISHOP_DIRS: [(i8, i8); 4] = [(-1, -1), (-1, 1), (1, -1), (1, 1)];
const ROOK_DIRS: [(i8, i8); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

impl Board {
    pub fn is_square_attacked(&self, sq: u8, by_color: Color) -> bool {
        let cfg = self.config();
        let f = file_of(sq) as i8;
        let r = rank_of(sq) as i8;
        let w = cfg.width as i8;
        let h = cfg.height as i8;
        let their_pieces = &self.pieces[by_color.index()];
        let occ = self.all_occ();

        // Pawn attacks (look backward from `sq` toward attacker's pawn origin)
        let pawn_attack_rank = match by_color {
            Color::White => r - 1,
            Color::Black => r + 1,
        };
        if pawn_attack_rank >= 0 && pawn_attack_rank < h {
            let pawns = their_pieces[PieceKind::Pawn.index()];
            for df in [-1i8, 1i8] {
                let pf = f + df;
                if pf >= 0 && pf < w {
                    let psq = sq_of(pf as u8, pawn_attack_rank as u8);
                    if (pawns & (1u64 << psq)) != 0 {
                        return true;
                    }
                }
            }
        }

        // Knight attacks
        let knights = their_pieces[PieceKind::Knight.index()];
        if knights != 0 {
            for (df, dr) in KNIGHT_DELTAS {
                let nf = f + df;
                let nr = r + dr;
                if nf >= 0 && nf < w && nr >= 0 && nr < h {
                    let nsq = sq_of(nf as u8, nr as u8);
                    if (knights & (1u64 << nsq)) != 0 {
                        return true;
                    }
                }
            }
        }

        // King attacks
        let kings = their_pieces[PieceKind::King.index()];
        if kings != 0 {
            for (df, dr) in KING_DELTAS {
                let kf = f + df;
                let kr = r + dr;
                if kf >= 0 && kf < w && kr >= 0 && kr < h {
                    let ksq = sq_of(kf as u8, kr as u8);
                    if (kings & (1u64 << ksq)) != 0 {
                        return true;
                    }
                }
            }
        }

        // Diagonal sliders (Bishop + Queen)
        let diag_attackers =
            their_pieces[PieceKind::Bishop.index()] | their_pieces[PieceKind::Queen.index()];
        if diag_attackers != 0 {
            for (df, dr) in BISHOP_DIRS {
                let mut cf = f + df;
                let mut cr = r + dr;
                while cf >= 0 && cf < w && cr >= 0 && cr < h {
                    let csq = sq_of(cf as u8, cr as u8);
                    let bit = 1u64 << csq;
                    if (occ & bit) != 0 {
                        if (diag_attackers & bit) != 0 {
                            return true;
                        }
                        break;
                    }
                    cf += df;
                    cr += dr;
                }
            }
        }

        // Orthogonal sliders (Rook + Queen)
        let ortho_attackers =
            their_pieces[PieceKind::Rook.index()] | their_pieces[PieceKind::Queen.index()];
        if ortho_attackers != 0 {
            for (df, dr) in ROOK_DIRS {
                let mut cf = f + df;
                let mut cr = r + dr;
                while cf >= 0 && cf < w && cr >= 0 && cr < h {
                    let csq = sq_of(cf as u8, cr as u8);
                    let bit = 1u64 << csq;
                    if (occ & bit) != 0 {
                        if (ortho_attackers & bit) != 0 {
                            return true;
                        }
                        break;
                    }
                    cf += df;
                    cr += dr;
                }
            }
        }

        false
    }

    #[inline]
    pub fn is_in_check(&self, color: Color) -> bool {
        if let Some(ksq) = self.king_sq(color) {
            self.is_square_attacked(ksq, color.opposite())
        } else {
            false
        }
    }

    pub fn generate_legal_moves(&mut self, out: &mut Vec<Move>) {
        out.clear();
        let mut pseudo = Vec::with_capacity(64);
        self.generate_pseudo_legal_moves(&mut pseudo);

        let us = self.side;
        for mv in pseudo {
            let undo = self.make_move(mv);
            let legal = !self.is_in_check(us);
            self.unmake_move(mv, undo);
            if legal {
                out.push(mv);
            }
        }
    }

    pub fn has_legal_moves(&mut self) -> bool {
        let mut pseudo = Vec::with_capacity(64);
        self.generate_pseudo_legal_moves(&mut pseudo);
        let us = self.side;
        for mv in pseudo {
            let undo = self.make_move(mv);
            let legal = !self.is_in_check(us);
            self.unmake_move(mv, undo);
            if legal {
                return true;
            }
        }
        false
    }

    pub fn generate_pseudo_legal_moves(&self, out: &mut Vec<Move>) {
        out.clear();
        let cfg = self.config();
        let us = self.side;
        let them = us.opposite();
        let our_occ = self.occ[us.index()];
        let their_occ = self.occ[them.index()];
        let all_occ = our_occ | their_occ;
        let w = cfg.width as i8;
        let h = cfg.height as i8;

        // 1. Pawns
        let (dir, start_rank, promo_rank) = match us {
            Color::White => (1i8, 1u8, cfg.height - 1),
            Color::Black => (-1i8, cfg.height - 2, 0u8),
        };
        let mut pawns = self.pieces[us.index()][PieceKind::Pawn.index()];
        while pawns != 0 {
            let sq = pawns.trailing_zeros() as u8;
            pawns &= pawns - 1;
            let f = file_of(sq) as i8;
            let r = rank_of(sq) as i8;
            let nr = r + dir;
            if nr < 0 || nr >= h {
                continue;
            }
            let nr_u8 = nr as u8;

            // Forward single push
            let push_sq = sq_of(f as u8, nr_u8);
            if (all_occ & (1u64 << push_sq)) == 0 {
                if nr_u8 == promo_rank {
                    for &pk in cfg.promotions {
                        out.push(Move::new(sq, push_sq, Some(pk), MoveFlags::QUIET));
                    }
                } else {
                    out.push(Move::new(sq, push_sq, None, MoveFlags::QUIET));
                    // Double push (Standard 8x8)
                    if cfg.allow_double_push && (r as u8) == start_rank {
                        let d_rank = (r + 2 * dir) as u8;
                        let d_sq = sq_of(f as u8, d_rank);
                        if (all_occ & (1u64 << d_sq)) == 0 {
                            out.push(Move::new(sq, d_sq, None, MoveFlags::DOUBLE_PUSH));
                        }
                    }
                }
            }

            // Captures + En Passant
            for df in [-1i8, 1i8] {
                let nf = f + df;
                if nf < 0 || nf >= w {
                    continue;
                }
                let cap_sq = sq_of(nf as u8, nr_u8);
                let bit = 1u64 << cap_sq;
                if (their_occ & bit) != 0 {
                    if nr_u8 == promo_rank {
                        for &pk in cfg.promotions {
                            out.push(Move::new(sq, cap_sq, Some(pk), MoveFlags::CAPTURE));
                        }
                    } else {
                        out.push(Move::new(sq, cap_sq, None, MoveFlags::CAPTURE));
                    }
                } else if Some(cap_sq) == self.ep_sq {
                    out.push(Move::new(sq, cap_sq, None, MoveFlags::EN_PASSANT));
                }
            }
        }

        // 2. Knights
        let mut knights = self.pieces[us.index()][PieceKind::Knight.index()];
        while knights != 0 {
            let sq = knights.trailing_zeros() as u8;
            knights &= knights - 1;
            let f = file_of(sq) as i8;
            let r = rank_of(sq) as i8;
            for (df, dr) in KNIGHT_DELTAS {
                let nf = f + df;
                let nr = r + dr;
                if nf >= 0 && nf < w && nr >= 0 && nr < h {
                    let to = sq_of(nf as u8, nr as u8);
                    let bit = 1u64 << to;
                    if (our_occ & bit) == 0 {
                        let flag = if (their_occ & bit) != 0 {
                            MoveFlags::CAPTURE
                        } else {
                            MoveFlags::QUIET
                        };
                        out.push(Move::new(sq, to, None, flag));
                    }
                }
            }
        }

        // 3. Bishops, Rooks, Queens
        for (pk, dirs) in [
            (PieceKind::Bishop, &BISHOP_DIRS[..]),
            (PieceKind::Rook, &ROOK_DIRS[..]),
        ] {
            let mut bb = self.pieces[us.index()][pk.index()];
            while bb != 0 {
                let sq = bb.trailing_zeros() as u8;
                bb &= bb - 1;
                Self::gen_slider(sq, w, h, our_occ, their_occ, dirs, out);
            }
        }
        let mut queens = self.pieces[us.index()][PieceKind::Queen.index()];
        while queens != 0 {
            let sq = queens.trailing_zeros() as u8;
            queens &= queens - 1;
            Self::gen_slider(sq, w, h, our_occ, their_occ, &BISHOP_DIRS, out);
            Self::gen_slider(sq, w, h, our_occ, their_occ, &ROOK_DIRS, out);
        }

        // 4. King & Castling
        let mut kings = self.pieces[us.index()][PieceKind::King.index()];
        while kings != 0 {
            let sq = kings.trailing_zeros() as u8;
            kings &= kings - 1;
            let f = file_of(sq) as i8;
            let r = rank_of(sq) as i8;
            for (df, dr) in KING_DELTAS {
                let nf = f + df;
                let nr = r + dr;
                if nf >= 0 && nf < w && nr >= 0 && nr < h {
                    let to = sq_of(nf as u8, nr as u8);
                    let bit = 1u64 << to;
                    if (our_occ & bit) == 0 {
                        let flag = if (their_occ & bit) != 0 {
                            MoveFlags::CAPTURE
                        } else {
                            MoveFlags::QUIET
                        };
                        out.push(Move::new(sq, to, None, flag));
                    }
                }
            }

            if cfg.allow_castling {
                if cfg.width == 8 && cfg.height == 8 {
                    match us {
                        Color::White if sq == 4 => {
                            if (self.castling & CASTLE_WK) != 0
                                && (all_occ & ((1u64 << 5) | (1u64 << 6))) == 0
                                && !self.is_square_attacked(4, Color::Black)
                                && !self.is_square_attacked(5, Color::Black)
                                && !self.is_square_attacked(6, Color::Black)
                            {
                                out.push(Move::new(4, 6, None, MoveFlags::CASTLE_K));
                            }
                            if (self.castling & CASTLE_WQ) != 0
                                && (all_occ & ((1u64 << 1) | (1u64 << 2) | (1u64 << 3))) == 0
                                && !self.is_square_attacked(4, Color::Black)
                                && !self.is_square_attacked(3, Color::Black)
                                && !self.is_square_attacked(2, Color::Black)
                            {
                                out.push(Move::new(4, 2, None, MoveFlags::CASTLE_Q));
                            }
                        }
                        Color::Black if sq == 60 => {
                            if (self.castling & CASTLE_BK) != 0
                                && (all_occ & ((1u64 << 61) | (1u64 << 62))) == 0
                                && !self.is_square_attacked(60, Color::White)
                                && !self.is_square_attacked(61, Color::White)
                                && !self.is_square_attacked(62, Color::White)
                            {
                                out.push(Move::new(60, 62, None, MoveFlags::CASTLE_K));
                            }
                            if (self.castling & CASTLE_BQ) != 0
                                && (all_occ & ((1u64 << 57) | (1u64 << 58) | (1u64 << 59))) == 0
                                && !self.is_square_attacked(60, Color::White)
                                && !self.is_square_attacked(59, Color::White)
                                && !self.is_square_attacked(58, Color::White)
                            {
                                out.push(Move::new(60, 58, None, MoveFlags::CASTLE_Q));
                            }
                        }
                        _ => {}
                    }
                } else if cfg.width == 4 && cfg.height == 5 {
                    match us {
                        Color::White if sq == 3 => {
                            // d1 -> b1 (rook a1 -> c1)
                            if (self.castling & CASTLE_WQ) != 0
                                && (all_occ & ((1u64 << 1) | (1u64 << 2))) == 0
                                && !self.is_square_attacked(3, Color::Black)
                                && !self.is_square_attacked(2, Color::Black)
                                && !self.is_square_attacked(1, Color::Black)
                            {
                                out.push(Move::new(3, 1, None, MoveFlags::CASTLE_Q));
                            }
                        }
                        Color::Black if sq == 32 => {
                            // knbr: a5 -> c5 (rook d5 -> b5)
                            if (self.castling & CASTLE_BK) != 0
                                && (all_occ & ((1u64 << 33) | (1u64 << 34))) == 0
                                && !self.is_square_attacked(32, Color::White)
                                && !self.is_square_attacked(33, Color::White)
                                && !self.is_square_attacked(34, Color::White)
                            {
                                out.push(Move::new(32, 34, None, MoveFlags::CASTLE_K));
                            }
                        }
                        Color::Black if sq == 35 => {
                            // rbnk: d5 -> b5 (rook a5 -> c5)
                            if (self.castling & CASTLE_BQ) != 0
                                && (all_occ & ((1u64 << 33) | (1u64 << 34))) == 0
                                && !self.is_square_attacked(35, Color::White)
                                && !self.is_square_attacked(34, Color::White)
                                && !self.is_square_attacked(33, Color::White)
                            {
                                out.push(Move::new(35, 33, None, MoveFlags::CASTLE_Q));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn gen_slider(
        sq: u8,
        w: i8,
        h: i8,
        our_occ: u64,
        their_occ: u64,
        dirs: &[(i8, i8)],
        out: &mut Vec<Move>,
    ) {
        let f = file_of(sq) as i8;
        let r = rank_of(sq) as i8;
        for &(df, dr) in dirs {
            let mut cf = f + df;
            let mut cr = r + dr;
            while cf >= 0 && cf < w && cr >= 0 && cr < h {
                let to = sq_of(cf as u8, cr as u8);
                let bit = 1u64 << to;
                if (our_occ & bit) != 0 {
                    break;
                }
                if (their_occ & bit) != 0 {
                    out.push(Move::new(sq, to, None, MoveFlags::CAPTURE));
                    break;
                }
                out.push(Move::new(sq, to, None, MoveFlags::QUIET));
                cf += df;
                cr += dr;
            }
        }
    }
}
