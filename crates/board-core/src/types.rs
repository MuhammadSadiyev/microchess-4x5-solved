use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Color {
    White = 0,
    Black = 1,
}

impl Color {
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PieceKind {
    Pawn = 0,
    Knight = 1,
    Bishop = 2,
    Rook = 3,
    Queen = 4,
    King = 5,
}

impl PieceKind {
    pub const ALL: [PieceKind; 6] = [
        PieceKind::Pawn,
        PieceKind::Knight,
        PieceKind::Bishop,
        PieceKind::Rook,
        PieceKind::Queen,
        PieceKind::King,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Self {
        match idx {
            0 => PieceKind::Pawn,
            1 => PieceKind::Knight,
            2 => PieceKind::Bishop,
            3 => PieceKind::Rook,
            4 => PieceKind::Queen,
            5 => PieceKind::King,
            _ => unreachable!(),
        }
    }

    pub const fn to_fen_char(self, color: Color) -> char {
        let c = match self {
            PieceKind::Pawn => 'p',
            PieceKind::Knight => 'n',
            PieceKind::Bishop => 'b',
            PieceKind::Rook => 'r',
            PieceKind::Queen => 'q',
            PieceKind::King => 'k',
        };
        match color {
            Color::White => c.to_ascii_uppercase(),
            Color::Black => c,
        }
    }

    pub const fn from_fen_char(ch: char) -> Option<(Color, PieceKind)> {
        let color = if ch.is_ascii_uppercase() {
            Color::White
        } else {
            Color::Black
        };
        let kind = match ch.to_ascii_lowercase() {
            'p' => PieceKind::Pawn,
            'n' => PieceKind::Knight,
            'b' => PieceKind::Bishop,
            'r' => PieceKind::Rook,
            'q' => PieceKind::Queen,
            'k' => PieceKind::King,
            _ => return None,
        };
        Some((color, kind))
    }

    pub const fn promo_char(self) -> char {
        match self {
            PieceKind::Knight => 'n',
            PieceKind::Bishop => 'b',
            PieceKind::Rook => 'r',
            PieceKind::Queen => 'q',
            _ => '?',
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveFlags;

impl MoveFlags {
    pub const QUIET: u8 = 0;
    pub const CAPTURE: u8 = 1 << 0;
    pub const DOUBLE_PUSH: u8 = 1 << 1;
    pub const EN_PASSANT: u8 = 1 << 2;
    pub const CASTLE_K: u8 = 1 << 3;
    pub const CASTLE_Q: u8 = 1 << 4;
}

/// Compact 32-bit move representation:
/// bits 0..6: from square (0..63)
/// bits 6..12: to square (0..63)
/// bits 12..15: promotion piece index + 1 (0 = none, 1..6 = PieceKind)
/// bits 16..24: flags
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Move(pub u32);

impl Move {
    pub const NULL: Move = Move(0);

    #[inline]
    pub const fn new(from: u8, to: u8, promo: Option<PieceKind>, flags: u8) -> Self {
        let p = match promo {
            Some(pk) => (pk as u32) + 1,
            None => 0,
        };
        Move((from as u32) | ((to as u32) << 6) | (p << 12) | ((flags as u32) << 16))
    }

    #[inline]
    pub const fn from_sq(self) -> u8 {
        (self.0 & 0x3F) as u8
    }

    #[inline]
    pub const fn to_sq(self) -> u8 {
        ((self.0 >> 6) & 0x3F) as u8
    }

    #[inline]
    pub const fn promo(self) -> Option<PieceKind> {
        let p = (self.0 >> 12) & 0x7;
        if p == 0 {
            None
        } else {
            Some(PieceKind::from_index((p - 1) as usize))
        }
    }

    #[inline]
    pub const fn flags(self) -> u8 {
        ((self.0 >> 16) & 0xFF) as u8
    }

    #[inline]
    pub const fn is_capture(self) -> bool {
        (self.flags() & (MoveFlags::CAPTURE | MoveFlags::EN_PASSANT)) != 0
    }

    #[inline]
    pub const fn is_double_push(self) -> bool {
        (self.flags() & MoveFlags::DOUBLE_PUSH) != 0
    }

    #[inline]
    pub const fn is_ep(self) -> bool {
        (self.flags() & MoveFlags::EN_PASSANT) != 0
    }

    #[inline]
    pub const fn is_castle_k(self) -> bool {
        (self.flags() & MoveFlags::CASTLE_K) != 0
    }

    #[inline]
    pub const fn is_castle_q(self) -> bool {
        (self.flags() & MoveFlags::CASTLE_Q) != 0
    }

    pub fn to_uci(self) -> String {
        let f_file = (b'a' + (self.from_sq() % 8)) as char;
        let f_rank = (b'1' + (self.from_sq() / 8)) as char;
        let t_file = (b'a' + (self.to_sq() % 8)) as char;
        let t_rank = (b'1' + (self.to_sq() / 8)) as char;
        let mut s = format!("{f_file}{f_rank}{t_file}{t_rank}");
        if let Some(p) = self.promo() {
            s.push(p.promo_char());
        }
        s
    }
}

impl fmt::Debug for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Move({})", self.to_uci())
    }
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_uci())
    }
}

#[inline]
pub const fn sq_of(file: u8, rank: u8) -> u8 {
    rank * 8 + file
}

#[inline]
pub const fn file_of(sq: u8) -> u8 {
    sq & 7
}

#[inline]
pub const fn rank_of(sq: u8) -> u8 {
    sq >> 3
}
