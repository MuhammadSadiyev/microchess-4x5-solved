use crate::types::PieceKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Variant {
    Micro3x3,
    Micro3x4,
    Mini4x4,
    Mini4x5,
    Microchess4x5,
    Microchess4x5Rot,
    Microchess4x5Castle,
    Microchess4x5RbnkCastle,
    Gardner5x5,
    LosAlamos6x6,
    Standard8x8,
}

#[derive(Debug, Clone, Copy)]
pub struct VariantConfig {
    pub variant: Variant,
    pub name: &'static str,
    pub width: u8,
    pub height: u8,
    pub board_mask: u64,
    pub start_fen: &'static str,
    pub allow_castling: bool,
    pub allow_double_push: bool,
    pub has_bishops: bool,
    pub promotions: &'static [PieceKind],
}

const PROMO_ALL: &[PieceKind] = &[
    PieceKind::Queen,
    PieceKind::Rook,
    PieceKind::Bishop,
    PieceKind::Knight,
];

const PROMO_NO_BISHOP: &[PieceKind] = &[PieceKind::Queen, PieceKind::Rook, PieceKind::Knight];

const fn make_board_mask(width: u8, height: u8) -> u64 {
    let mut mask = 0u64;
    let mut r = 0u8;
    while r < height {
        let mut f = 0u8;
        while f < width {
            mask |= 1u64 << (r * 8 + f);
            f += 1;
        }
        r += 1;
    }
    mask
}

impl Variant {
    pub const ALL: [Variant; 11] = [
        Variant::Micro3x3,
        Variant::Micro3x4,
        Variant::Mini4x4,
        Variant::Mini4x5,
        Variant::Microchess4x5,
        Variant::Microchess4x5Rot,
        Variant::Microchess4x5Castle,
        Variant::Microchess4x5RbnkCastle,
        Variant::Gardner5x5,
        Variant::LosAlamos6x6,
        Variant::Standard8x8,
    ];

    pub const fn config(self) -> VariantConfig {
        match self {
            Variant::Micro3x3 => VariantConfig {
                variant: Variant::Micro3x3,
                name: "Micro3x3",
                width: 3,
                height: 3,
                board_mask: make_board_mask(3, 3),
                start_fen: "k1n/3/N1K w - - 0 1",
                allow_castling: false,
                allow_double_push: false,
                has_bishops: true,
                promotions: PROMO_ALL,
            },
            Variant::Micro3x4 => VariantConfig {
                variant: Variant::Micro3x4,
                name: "Micro3x4",
                width: 3,
                height: 4,
                board_mask: make_board_mask(3, 4),
                start_fen: "kbn/ppp/PPP/NBK w - - 0 1",
                allow_castling: false,
                allow_double_push: false,
                has_bishops: true,
                promotions: PROMO_ALL,
            },
            Variant::Mini4x4 => VariantConfig {
                variant: Variant::Mini4x4,
                name: "Mini4x4",
                width: 4,
                height: 4,
                board_mask: make_board_mask(4, 4),
                start_fen: "rqkr/pppp/PPPP/RQKR w - - 0 1",
                allow_castling: false,
                allow_double_push: false,
                has_bishops: true,
                promotions: PROMO_ALL,
            },
            Variant::Mini4x5 => VariantConfig {
                variant: Variant::Mini4x5,
                name: "Mini4x5",
                width: 4,
                height: 5,
                board_mask: make_board_mask(4, 5),
                start_fen: "rnqk/pppp/4/PPPP/RNQK w - - 0 1",
                allow_castling: false,
                allow_double_push: false,
                has_bishops: true,
                promotions: PROMO_ALL,
            },
            Variant::Microchess4x5 => VariantConfig {
                variant: Variant::Microchess4x5,
                name: "Microchess4x5",
                width: 4,
                height: 5,
                board_mask: make_board_mask(4, 5),
                start_fen: "rbnk/p3/4/3P/RBNK w - - 0 1",
                allow_castling: false,
                allow_double_push: false,
                has_bishops: true,
                promotions: PROMO_ALL,
            },
            Variant::Microchess4x5Rot => VariantConfig {
                variant: Variant::Microchess4x5Rot,
                name: "Microchess4x5Rot",
                width: 4,
                height: 5,
                board_mask: make_board_mask(4, 5),
                start_fen: "knbr/p3/4/3P/RBNK w - - 0 1",
                allow_castling: false,
                allow_double_push: false,
                has_bishops: true,
                promotions: PROMO_ALL,
            },
            Variant::Microchess4x5Castle => VariantConfig {
                variant: Variant::Microchess4x5Castle,
                name: "Microchess4x5Castle",
                width: 4,
                height: 5,
                board_mask: make_board_mask(4, 5),
                start_fen: "knbr/p3/4/3P/RBNK w Qk - 0 1",
                allow_castling: true,
                allow_double_push: false,
                has_bishops: true,
                promotions: PROMO_ALL,
            },
            Variant::Microchess4x5RbnkCastle => VariantConfig {
                variant: Variant::Microchess4x5RbnkCastle,
                name: "Microchess4x5RbnkCastle",
                width: 4,
                height: 5,
                board_mask: make_board_mask(4, 5),
                start_fen: "rbnk/p3/4/3P/RBNK w Qq - 0 1",
                allow_castling: true,
                allow_double_push: false,
                has_bishops: true,
                promotions: PROMO_ALL,
            },
            Variant::Gardner5x5 => VariantConfig {
                variant: Variant::Gardner5x5,
                name: "Gardner5x5",
                width: 5,
                height: 5,
                board_mask: make_board_mask(5, 5),
                start_fen: "rnbqk/ppppp/5/PPPPP/RNBQK w - - 0 1",
                allow_castling: false,
                allow_double_push: false,
                has_bishops: true,
                promotions: PROMO_ALL,
            },
            Variant::LosAlamos6x6 => VariantConfig {
                variant: Variant::LosAlamos6x6,
                name: "LosAlamos6x6",
                width: 6,
                height: 6,
                board_mask: make_board_mask(6, 6),
                start_fen: "rnqknr/pppppp/6/6/PPPPPP/RNQKNR w - - 0 1",
                allow_castling: false,
                allow_double_push: false,
                has_bishops: false,
                promotions: PROMO_NO_BISHOP,
            },
            Variant::Standard8x8 => VariantConfig {
                variant: Variant::Standard8x8,
                name: "Standard8x8",
                width: 8,
                height: 8,
                board_mask: !0u64,
                start_fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                allow_castling: true,
                allow_double_push: true,
                has_bishops: true,
                promotions: PROMO_ALL,
            },
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "Micro3x3" | "micro3x3" | "3x3" => Some(Variant::Micro3x3),
            "Micro3x4" | "micro3x4" | "3x4" => Some(Variant::Micro3x4),
            "Mini4x4" | "mini4x4" | "4x4" => Some(Variant::Mini4x4),
            "Mini4x5" | "mini4x5" | "4x5" => Some(Variant::Mini4x5),
            "Microchess4x5" | "microchess4x5" | "microchess" => Some(Variant::Microchess4x5),
            "Microchess4x5Rot" | "microchess4x5rot" | "knbr_nocastle" => {
                Some(Variant::Microchess4x5Rot)
            }
            "Microchess4x5Castle" | "microchess4x5castle" | "knbr_castle" => {
                Some(Variant::Microchess4x5Castle)
            }
            "Microchess4x5RbnkCastle" | "microchess4x5rbnkcastle" | "rbnk_castle" => {
                Some(Variant::Microchess4x5RbnkCastle)
            }
            "Gardner5x5" | "gardner5x5" | "5x5" => Some(Variant::Gardner5x5),
            "LosAlamos6x6" | "losalamos6x6" | "6x6" => Some(Variant::LosAlamos6x6),
            "Standard8x8" | "standard8x8" | "8x8" => Some(Variant::Standard8x8),
            _ => None,
        }
    }
}
