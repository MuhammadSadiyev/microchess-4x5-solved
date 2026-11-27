use crate::board::{Board, CASTLE_BK, CASTLE_BQ, CASTLE_WK, CASTLE_WQ};
use crate::types::{sq_of, Color, PieceKind};
use crate::variant::Variant;

impl Board {
    pub fn from_fen(variant: Variant, fen: &str) -> Result<Self, String> {
        let cfg = variant.config();
        let parts: Vec<&str> = fen.split_whitespace().collect();
        if parts.len() < 4 {
            return Err(format!("FEN has fewer than 4 fields: {fen}"));
        }

        let ranks: Vec<&str> = parts[0].split('/').collect();
        if ranks.len() != cfg.height as usize {
            return Err(format!(
                "Expected {} ranks for {}, got {}",
                cfg.height,
                cfg.name,
                ranks.len()
            ));
        }

        let mut board = Board::empty(variant);
        for (ri, rank_str) in ranks.iter().enumerate() {
            let rank = cfg.height - 1 - (ri as u8);
            let mut file = 0u8;
            for ch in rank_str.chars() {
                if let Some(d) = ch.to_digit(10) {
                    file += d as u8;
                } else if let Some((color, kind)) = PieceKind::from_fen_char(ch) {
                    if file >= cfg.width {
                        return Err(format!("Rank overflow in FEN: {rank_str}"));
                    }
                    if !cfg.has_bishops && kind == PieceKind::Bishop {
                        return Err(format!("{} does not allow bishops", cfg.name));
                    }
                    board.put_piece(color, kind, sq_of(file, rank));
                    file += 1;
                } else {
                    return Err(format!("Invalid FEN char '{ch}' in {rank_str}"));
                }
            }
            if file != cfg.width {
                return Err(format!(
                    "Rank '{rank_str}' has width {file}, expected {}",
                    cfg.width
                ));
            }
        }

        board.side = match parts[1] {
            "w" => Color::White,
            "b" => Color::Black,
            other => return Err(format!("Invalid side to move: {other}")),
        };

        let mut castling = 0u8;
        if parts[2] != "-" {
            for ch in parts[2].chars() {
                match ch {
                    'K' => castling |= CASTLE_WK,
                    'Q' => castling |= CASTLE_WQ,
                    'k' => castling |= CASTLE_BK,
                    'q' => castling |= CASTLE_BQ,
                    other => return Err(format!("Invalid castling char: {other}")),
                }
            }
        }
        board.castling = if cfg.allow_castling { castling } else { 0 };

        board.ep_sq = if parts[3] == "-" {
            None
        } else {
            let bytes = parts[3].as_bytes();
            if bytes.len() != 2 {
                return Err(format!("Invalid ep square: {}", parts[3]));
            }
            let f = bytes[0].wrapping_sub(b'a');
            let r = bytes[1].wrapping_sub(b'1');
            if f >= cfg.width || r >= cfg.height {
                return Err(format!("EP square out of bounds: {}", parts[3]));
            }
            Some(sq_of(f, r))
        };

        board.halfmove_clock = if parts.len() > 4 {
            parts[4]
                .parse::<u16>()
                .map_err(|e| format!("Invalid halfmove clock: {e}"))?
        } else {
            0
        };

        board.fullmove_number = if parts.len() > 5 {
            parts[5]
                .parse::<u16>()
                .map_err(|e| format!("Invalid fullmove number: {e}"))?
        } else {
            1
        };

        board.recompute_hash();
        Ok(board)
    }

    pub fn to_fen(&self) -> String {
        let cfg = self.config();
        let mut s = String::with_capacity(64);
        for ri in 0..cfg.height {
            let rank = cfg.height - 1 - ri;
            let mut empty = 0u8;
            for file in 0..cfg.width {
                let sq = sq_of(file, rank);
                if let Some((color, kind)) = self.piece_at(sq) {
                    if empty > 0 {
                        s.push((b'0' + empty) as char);
                        empty = 0;
                    }
                    s.push(kind.to_fen_char(color));
                } else {
                    empty += 1;
                }
            }
            if empty > 0 {
                s.push((b'0' + empty) as char);
            }
            if ri + 1 < cfg.height {
                s.push('/');
            }
        }

        s.push(' ');
        s.push(match self.side {
            Color::White => 'w',
            Color::Black => 'b',
        });

        s.push(' ');
        if self.castling == 0 {
            s.push('-');
        } else {
            if (self.castling & CASTLE_WK) != 0 {
                s.push('K');
            }
            if (self.castling & CASTLE_WQ) != 0 {
                s.push('Q');
            }
            if (self.castling & CASTLE_BK) != 0 {
                s.push('k');
            }
            if (self.castling & CASTLE_BQ) != 0 {
                s.push('q');
            }
        }

        s.push(' ');
        match self.ep_sq {
            None => s.push('-'),
            Some(ep) => {
                s.push((b'a' + (ep % 8)) as char);
                s.push((b'1' + (ep / 8)) as char);
            }
        }

        s.push_str(&format!(" {} {}", self.halfmove_clock, self.fullmove_number));
        s
    }
}
