use crate::types::{file_of, rank_of, sq_of, Color, Move, PieceKind};
use crate::variant::{Variant, VariantConfig};
use crate::zobrist::ZOBRIST;

pub const CASTLE_WK: u8 = 1 << 0;
pub const CASTLE_WQ: u8 = 1 << 1;
pub const CASTLE_BK: u8 = 1 << 2;
pub const CASTLE_BQ: u8 = 1 << 3;

const CASTLING_MASK: [u8; 64] = build_castling_mask();
const MICRO4X5_CASTLING_MASK: [u8; 64] = build_micro4x5_castling_mask();

const fn build_castling_mask() -> [u8; 64] {
    let mut m = [0x0Fu8; 64];
    // White rooks & king
    m[0] &= !CASTLE_WQ; // a1
    m[4] &= !(CASTLE_WK | CASTLE_WQ); // e1
    m[7] &= !CASTLE_WK; // h1
    // Black rooks & king
    m[56] &= !CASTLE_BQ; // a8
    m[60] &= !(CASTLE_BK | CASTLE_BQ); // e8
    m[63] &= !CASTLE_BK; // h8
    m
}

const fn build_micro4x5_castling_mask() -> [u8; 64] {
    let mut m = [0x0Fu8; 64];
    // White rook a1=0, White king d1=3
    m[0] &= !CASTLE_WQ;
    m[3] &= !CASTLE_WQ;
    // Black corners a5=32, d5=35 (covers both knbr [k on a5..d5] and rbnk [q on d5..a5])
    m[32] &= !(CASTLE_BK | CASTLE_BQ);
    m[35] &= !(CASTLE_BK | CASTLE_BQ);
    m
}

#[derive(Debug, Clone)]
pub struct Board {
    pub pieces: [[u64; 6]; 2],
    pub occ: [u64; 2],
    pub side: Color,
    pub castling: u8,
    pub ep_sq: Option<u8>,
    pub halfmove_clock: u16,
    pub fullmove_number: u16,
    pub pos_hash: u64,
    pub variant: Variant,
}

#[derive(Debug, Clone, Copy)]
pub struct UndoState {
    pub captured: Option<PieceKind>,
    pub castling: u8,
    pub ep_sq: Option<u8>,
    pub halfmove_clock: u16,
    pub fullmove_number: u16,
    pub pos_hash: u64,
}

impl Board {
    pub fn empty(variant: Variant) -> Self {
        Self {
            pieces: [[0; 6]; 2],
            occ: [0; 2],
            side: Color::White,
            castling: 0,
            ep_sq: None,
            halfmove_clock: 0,
            fullmove_number: 1,
            pos_hash: 0,
            variant,
        }
    }

    pub fn startpos(variant: Variant) -> Self {
        Self::from_fen(variant, variant.config().start_fen)
            .expect("built-in start FEN must be valid")
    }

    #[inline]
    pub fn config(&self) -> VariantConfig {
        self.variant.config()
    }

    #[inline]
    pub fn all_occ(&self) -> u64 {
        self.occ[0] | self.occ[1]
    }

    #[inline]
    pub fn piece_at(&self, sq: u8) -> Option<(Color, PieceKind)> {
        let bit = 1u64 << sq;
        let color = if (self.occ[0] & bit) != 0 {
            Color::White
        } else if (self.occ[1] & bit) != 0 {
            Color::Black
        } else {
            return None;
        };
        let c_idx = color.index();
        for pk in PieceKind::ALL {
            if (self.pieces[c_idx][pk.index()] & bit) != 0 {
                return Some((color, pk));
            }
        }
        None
    }

    #[inline]
    pub fn king_sq(&self, color: Color) -> Option<u8> {
        let bb = self.pieces[color.index()][PieceKind::King.index()];
        if bb == 0 {
            None
        } else {
            Some(bb.trailing_zeros() as u8)
        }
    }

    pub fn put_piece(&mut self, color: Color, kind: PieceKind, sq: u8) {
        let bit = 1u64 << sq;
        self.pieces[color.index()][kind.index()] |= bit;
        self.occ[color.index()] |= bit;
    }

    pub fn remove_piece(&mut self, color: Color, kind: PieceKind, sq: u8) {
        let bit = 1u64 << sq;
        self.pieces[color.index()][kind.index()] &= !bit;
        self.occ[color.index()] &= !bit;
    }

    pub fn recompute_hash(&mut self) {
        let mut h = 0u64;
        for c in [Color::White, Color::Black] {
            for pk in PieceKind::ALL {
                let mut bb = self.pieces[c.index()][pk.index()];
                while bb != 0 {
                    let sq = bb.trailing_zeros() as usize;
                    bb &= bb - 1;
                    h ^= ZOBRIST.pieces[c.index()][pk.index()][sq];
                }
            }
        }
        if self.side == Color::Black {
            h ^= ZOBRIST.side;
        }
        h ^= ZOBRIST.castling[(self.castling & 0x0F) as usize];
        if let Some(ep) = self.effective_ep_sq() {
            h ^= ZOBRIST.ep_sq[ep as usize];
        }
        self.pos_hash = h;
    }

    /// Returns `ep_sq` only if an enemy pawn is positioned to potentially capture onto it.
    /// Ensures FIDE-consistent 3-fold repetition hashing.
    pub fn effective_ep_sq(&self) -> Option<u8> {
        let ep = self.ep_sq?;
        let ep_f = file_of(ep);
        let ep_r = rank_of(ep);
        let pawn_r = match self.side {
            Color::White => ep_r.checked_sub(1)?,
            Color::Black => ep_r + 1,
        };
        let cfg = self.config();
        if pawn_r >= cfg.height {
            return None;
        }
        let pawns = self.pieces[self.side.index()][PieceKind::Pawn.index()];
        if ep_f > 0 && (pawns & (1u64 << sq_of(ep_f - 1, pawn_r))) != 0 {
            return Some(ep);
        }
        if ep_f + 1 < cfg.width && (pawns & (1u64 << sq_of(ep_f + 1, pawn_r))) != 0 {
            return Some(ep);
        }
        None
    }

    pub fn make_move(&mut self, mv: Move) -> UndoState {
        let us = self.side;
        let them = us.opposite();
        let from = mv.from_sq();
        let to = mv.to_sq();

        let undo = UndoState {
            captured: None,
            castling: self.castling,
            ep_sq: self.ep_sq,
            halfmove_clock: self.halfmove_clock,
            fullmove_number: self.fullmove_number,
            pos_hash: self.pos_hash,
        };

        // Determine moving piece kind
        let moved_kind = self
            .piece_at(from)
            .expect("make_move: no piece on from_sq")
            .1;

        // XOR out old ep & castling
        if let Some(ep) = self.effective_ep_sq() {
            self.pos_hash ^= ZOBRIST.ep_sq[ep as usize];
        }
        self.pos_hash ^= ZOBRIST.castling[(self.castling & 0x0F) as usize];

        let mut captured_kind = None;
        if mv.is_ep() {
            let cap_sq = match us {
                Color::White => to - 8,
                Color::Black => to + 8,
            };
            self.remove_piece(them, PieceKind::Pawn, cap_sq);
            self.pos_hash ^= ZOBRIST.pieces[them.index()][PieceKind::Pawn.index()][cap_sq as usize];
            captured_kind = Some(PieceKind::Pawn);
        } else if mv.is_capture() {
            let (_, cap_pk) = self
                .piece_at(to)
                .expect("make_move: capture flag set but target empty");
            self.remove_piece(them, cap_pk, to);
            self.pos_hash ^= ZOBRIST.pieces[them.index()][cap_pk.index()][to as usize];
            captured_kind = Some(cap_pk);
        }

        // Move the piece
        self.remove_piece(us, moved_kind, from);
        self.pos_hash ^= ZOBRIST.pieces[us.index()][moved_kind.index()][from as usize];

        let placed_kind = mv.promo().unwrap_or(moved_kind);
        self.put_piece(us, placed_kind, to);
        self.pos_hash ^= ZOBRIST.pieces[us.index()][placed_kind.index()][to as usize];

        // Handle castling rook shift
        if mv.is_castle_k() {
            let (r_from, r_to) = if self.variant == Variant::Standard8x8 {
                match us {
                    Color::White => (7u8, 5u8),
                    Color::Black => (63u8, 61u8),
                }
            } else {
                // Microchess 4x5: Black knbr king a5(32)->c5(34), rook d5(35)->b5(33)
                match us {
                    Color::White => (7u8, 5u8),
                    Color::Black => (35u8, 33u8),
                }
            };
            self.remove_piece(us, PieceKind::Rook, r_from);
            self.put_piece(us, PieceKind::Rook, r_to);
            self.pos_hash ^= ZOBRIST.pieces[us.index()][PieceKind::Rook.index()][r_from as usize];
            self.pos_hash ^= ZOBRIST.pieces[us.index()][PieceKind::Rook.index()][r_to as usize];
        } else if mv.is_castle_q() {
            let (r_from, r_to) = if self.variant == Variant::Standard8x8 {
                match us {
                    Color::White => (0u8, 3u8),
                    Color::Black => (56u8, 59u8),
                }
            } else {
                // Microchess 4x5: White d1(3)->b1(1) rook a1(0)->c1(2); Black rbnk d5(35)->b5(33) rook a5(32)->c5(34)
                match us {
                    Color::White => (0u8, 2u8),
                    Color::Black => (32u8, 34u8),
                }
            };
            self.remove_piece(us, PieceKind::Rook, r_from);
            self.put_piece(us, PieceKind::Rook, r_to);
            self.pos_hash ^= ZOBRIST.pieces[us.index()][PieceKind::Rook.index()][r_from as usize];
            self.pos_hash ^= ZOBRIST.pieces[us.index()][PieceKind::Rook.index()][r_to as usize];
        }

        // Update castling rights
        if self.castling != 0 {
            let mask = if self.variant == Variant::Standard8x8 {
                &CASTLING_MASK
            } else {
                &MICRO4X5_CASTLING_MASK
            };
            self.castling &= mask[from as usize] & mask[to as usize];
        }

        // Update en passant square
        self.ep_sq = if mv.is_double_push() {
            Some(match us {
                Color::White => from + 8,
                Color::Black => from - 8,
            })
        } else {
            None
        };

        // Update clocks
        if moved_kind == PieceKind::Pawn || captured_kind.is_some() {
            self.halfmove_clock = 0;
        } else {
            self.halfmove_clock = self.halfmove_clock.saturating_add(1);
        }
        if us == Color::Black {
            self.fullmove_number = self.fullmove_number.saturating_add(1);
        }

        // Switch side and XOR in new state
        self.side = them;
        self.pos_hash ^= ZOBRIST.side;
        self.pos_hash ^= ZOBRIST.castling[(self.castling & 0x0F) as usize];
        if let Some(ep) = self.effective_ep_sq() {
            self.pos_hash ^= ZOBRIST.ep_sq[ep as usize];
        }

        UndoState {
            captured: captured_kind,
            ..undo
        }
    }

    pub fn unmake_move(&mut self, mv: Move, undo: UndoState) {
        let them = self.side;
        let us = them.opposite();
        self.side = us;

        let from = mv.from_sq();
        let to = mv.to_sq();

        let placed_kind = self
            .piece_at(to)
            .expect("unmake_move: no piece on to_sq")
            .1;
        let orig_kind = if mv.promo().is_some() {
            PieceKind::Pawn
        } else {
            placed_kind
        };

        self.remove_piece(us, placed_kind, to);
        self.put_piece(us, orig_kind, from);

        if mv.is_ep() {
            let cap_sq = match us {
                Color::White => to - 8,
                Color::Black => to + 8,
            };
            self.put_piece(them, PieceKind::Pawn, cap_sq);
        } else if let Some(cap_pk) = undo.captured {
            self.put_piece(them, cap_pk, to);
        }

        if mv.is_castle_k() {
            let (r_from, r_to) = if self.variant == Variant::Standard8x8 {
                match us {
                    Color::White => (7u8, 5u8),
                    Color::Black => (63u8, 61u8),
                }
            } else {
                match us {
                    Color::White => (7u8, 5u8),
                    Color::Black => (35u8, 33u8),
                }
            };
            self.remove_piece(us, PieceKind::Rook, r_to);
            self.put_piece(us, PieceKind::Rook, r_from);
        } else if mv.is_castle_q() {
            let (r_from, r_to) = if self.variant == Variant::Standard8x8 {
                match us {
                    Color::White => (0u8, 3u8),
                    Color::Black => (56u8, 59u8),
                }
            } else {
                match us {
                    Color::White => (0u8, 2u8),
                    Color::Black => (32u8, 34u8),
                }
            };
            self.remove_piece(us, PieceKind::Rook, r_to);
            self.put_piece(us, PieceKind::Rook, r_from);
        }

        self.castling = undo.castling;
        self.ep_sq = undo.ep_sq;
        self.halfmove_clock = undo.halfmove_clock;
        self.fullmove_number = undo.fullmove_number;
        self.pos_hash = undo.pos_hash;
    }

    pub fn total_pieces(&self) -> u32 {
        self.all_occ().count_ones()
    }

    /// Irreversible material + pawn-placement signature (`N1`).
    /// Any capture or pawn push/promotion changes this signature strictly irreversibly.
    pub fn material_pawn_signature(&self) -> u64 {
        #[inline]
        fn mix(mut x: u64) -> u64 {
            x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            x ^ (x >> 31)
        }

        let wp = self.pieces[0][PieceKind::Pawn.index()];
        let bp = self.pieces[1][PieceKind::Pawn.index()];

        let mut counts = 0u64;
        for c in 0..2 {
            for pk in 0..6 {
                let cnt = self.pieces[c][pk].count_ones() as u64;
                counts = (counts << 5) | (cnt & 0x1F);
            }
        }

        let mut h = mix(counts ^ 0x9E37_79B9_7F4A_7C15);
        h = mix(h ^ wp.wrapping_mul(0x517C_C1B7_2722_0A95));
        h = mix(h ^ bp.wrapping_mul(0xD6E8_FEB8_6659_FD93));
        h
    }

    pub fn is_insufficient_material(&self) -> bool {
        let w = self.pieces[0];
        let b = self.pieces[1];

        // Any pawns, rooks, or queens -> sufficient
        if (w[PieceKind::Pawn.index()]
            | b[PieceKind::Pawn.index()]
            | w[PieceKind::Rook.index()]
            | b[PieceKind::Rook.index()]
            | w[PieceKind::Queen.index()]
            | b[PieceKind::Queen.index()])
            != 0
        {
            return false;
        }

        let wn = w[PieceKind::Knight.index()].count_ones();
        let wb = w[PieceKind::Bishop.index()].count_ones();
        let bn = b[PieceKind::Knight.index()].count_ones();
        let bb = b[PieceKind::Bishop.index()].count_ones();

        let w_minor = wn + wb;
        let b_minor = bn + bb;

        // K vs K, K+N vs K, K+B vs K
        if w_minor + b_minor <= 1 {
            return true;
        }

        // K+B vs K+B on same-colored squares
        if wn == 0 && bn == 0 && wb == 1 && bb == 1 {
            let w_sq = w[PieceKind::Bishop.index()].trailing_zeros() as u8;
            let b_sq = b[PieceKind::Bishop.index()].trailing_zeros() as u8;
            let w_col = (file_of(w_sq) + rank_of(w_sq)) & 1;
            let b_col = (file_of(b_sq) + rank_of(b_sq)) & 1;
            return w_col == b_col;
        }

        false
    }
}
