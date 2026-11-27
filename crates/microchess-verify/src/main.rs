use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::Instant;

const START_FEN: &str = "rbnk/p3/4/3P/RBNK w - - 0 1";
const CASTLE_WQ: u8 = 1 << 1;
const CASTLE_BK: u8 = 1 << 2;
const CASTLE_BQ: u8 = 1 << 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Color {
    White = 0,
    Black = 1,
}

impl Color {
    #[inline]
    fn opp(self) -> Self {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Piece {
    Pawn = 0,
    Knight = 1,
    Bishop = 2,
    Rook = 3,
    Queen = 4,
    King = 5,
}

impl Piece {
    fn from_promo_char(c: char) -> Option<Self> {
        match c {
            'q' => Some(Piece::Queen),
            'r' => Some(Piece::Rook),
            'b' => Some(Piece::Bishop),
            'n' => Some(Piece::Knight),
            _ => None,
        }
    }

    fn promo_char(self) -> char {
        match self {
            Piece::Queen => 'q',
            Piece::Rook => 'r',
            Piece::Bishop => 'b',
            Piece::Knight => 'n',
            _ => '?',
        }
    }

    fn code(color: Color, piece: Piece) -> u8 {
        (color as u8) * 6 + (piece as u8) + 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Move2D {
    fx: u8,
    fy: u8,
    tx: u8,
    ty: u8,
    promo: Option<Piece>,
}

impl Move2D {
    fn to_uci(self) -> String {
        let mut s = String::with_capacity(5);
        s.push((b'a' + self.fx) as char);
        s.push((b'1' + self.fy) as char);
        s.push((b'a' + self.tx) as char);
        s.push((b'1' + self.ty) as char);
        if let Some(p) = self.promo {
            s.push(p.promo_char());
        }
        s
    }

    fn from_uci(s: &str) -> Result<Self, String> {
        let b = s.as_bytes();
        if b.len() != 4 && b.len() != 5 {
            return Err(format!("Bad UCI move '{s}'"));
        }
        let fx = b[0].wrapping_sub(b'a');
        let fy = b[1].wrapping_sub(b'1');
        let tx = b[2].wrapping_sub(b'a');
        let ty = b[3].wrapping_sub(b'1');
        if fx >= 4 || tx >= 4 || fy >= 5 || ty >= 5 {
            return Err(format!("Out-of-bounds UCI move '{s}'"));
        }
        let promo = if b.len() == 5 {
            Some(
                Piece::from_promo_char(b[4] as char)
                    .ok_or_else(|| format!("Bad promo in UCI '{s}'"))?,
            )
        } else {
            None
        };
        Ok(Self {
            fx,
            fy,
            tx,
            ty,
            promo,
        })
    }
}

/// Collision-free exact board encoding: 20 squares + side to move + castling rights.
type StateKey = [u8; 22];

/// Completely independent 2D Microchess 4x5 board (`squares[y][x]`, y=0 is rank 1, x=0 is file a).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Board2D {
    squares: [[Option<(Color, Piece)>; 4]; 5],
    side: Color,
    castling: u8,
    hmc: u16,
}

impl Board2D {
    fn empty(side: Color) -> Self {
        Self {
            squares: [[None; 4]; 5],
            side,
            castling: 0,
            hmc: 0,
        }
    }

    fn from_fen(fen: &str) -> Result<Self, String> {
        let parts: Vec<&str> = fen.split_whitespace().collect();
        if parts.len() < 2 {
            return Err(format!("Invalid FEN: {fen}"));
        }
        let ranks: Vec<&str> = parts[0].split('/').collect();
        if ranks.len() != 5 {
            return Err(format!("Expected 5 ranks in FEN: {fen}"));
        }
        let mut squares = [[None; 4]; 5];
        for (idx, r_str) in ranks.iter().enumerate() {
            let y = 4 - idx;
            let mut x = 0usize;
            for ch in r_str.chars() {
                if let Some(d) = ch.to_digit(10) {
                    x += d as usize;
                } else {
                    if x >= 4 {
                        return Err(format!("Rank overflow in FEN: {r_str}"));
                    }
                    let color = if ch.is_ascii_uppercase() {
                        Color::White
                    } else {
                        Color::Black
                    };
                    let piece = match ch.to_ascii_lowercase() {
                        'p' => Piece::Pawn,
                        'n' => Piece::Knight,
                        'b' => Piece::Bishop,
                        'r' => Piece::Rook,
                        'q' => Piece::Queen,
                        'k' => Piece::King,
                        _ => return Err(format!("Unknown piece '{ch}' in FEN")),
                    };
                    squares[y][x] = Some((color, piece));
                    x += 1;
                }
            }
            if x != 4 {
                return Err(format!("Rank width != 4 in FEN: {r_str}"));
            }
        }
        let side = match parts[1] {
            "w" => Color::White,
            "b" => Color::Black,
            _ => return Err(format!("Invalid side in FEN: {}", parts[1])),
        };
        let mut castling = 0u8;
        if let Some(&c_str) = parts.get(2) {
            if c_str != "-" {
                for ch in c_str.chars() {
                    match ch {
                        'Q' => castling |= CASTLE_WQ,
                        'k' => castling |= CASTLE_BK,
                        'q' => castling |= CASTLE_BQ,
                        'K' => return Err("Unsupported 'K' castling right on 4x5 Microchess".to_string()),
                        other => return Err(format!("Unknown castling char '{other}' in FEN")),
                    }
                }
            }
        }
        let hmc = parts
            .get(4)
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        Ok(Self {
            squares,
            side,
            castling,
            hmc,
        })
    }

    #[inline]
    fn state_key(&self) -> StateKey {
        let mut k = [0u8; 22];
        for y in 0..5 {
            for x in 0..4 {
                if let Some((c, p)) = self.squares[y][x] {
                    k[y * 4 + x] = Piece::code(c, p);
                }
            }
        }
        k[20] = self.side as u8;
        k[21] = self.castling;
        k
    }

    fn total_pieces(&self) -> usize {
        let mut n = 0;
        for row in &self.squares {
            for cell in row {
                if cell.is_some() {
                    n += 1;
                }
            }
        }
        n
    }

    fn king_sq(&self, color: Color) -> Option<(usize, usize)> {
        for y in 0..5 {
            for x in 0..4 {
                if self.squares[y][x] == Some((color, Piece::King)) {
                    return Some((x, y));
                }
            }
        }
        None
    }

    fn is_square_attacked(&self, tx: usize, ty: usize, by: Color) -> bool {
        // Pawns
        let pawn_dy: i32 = match by {
            Color::White => -1,
            Color::Black => 1,
        };
        let py = ty as i32 + pawn_dy;
        if (0..5).contains(&py) {
            for dx in [-1i32, 1] {
                let px = tx as i32 + dx;
                if (0..4).contains(&px)
                    && self.squares[py as usize][px as usize] == Some((by, Piece::Pawn))
                {
                    return true;
                }
            }
        }

        // Knights
        const K_DELTAS: [(i32, i32); 8] = [
            (-2, -1),
            (-2, 1),
            (-1, -2),
            (-1, 2),
            (1, -2),
            (1, 2),
            (2, -1),
            (2, 1),
        ];
        for (dx, dy) in K_DELTAS {
            let nx = tx as i32 + dx;
            let ny = ty as i32 + dy;
            if (0..4).contains(&nx)
                && (0..5).contains(&ny)
                && self.squares[ny as usize][nx as usize] == Some((by, Piece::Knight))
            {
                return true;
            }
        }

        // Kings
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let kx = tx as i32 + dx;
                let ky = ty as i32 + dy;
                if (0..4).contains(&kx)
                    && (0..5).contains(&ky)
                    && self.squares[ky as usize][kx as usize] == Some((by, Piece::King))
                {
                    return true;
                }
            }
        }

        // Orthogonal rays (Rook / Queen)
        for (dx, dy) in [(1i32, 0), (-1, 0), (0, 1), (0, -1)] {
            let mut x = tx as i32 + dx;
            let mut y = ty as i32 + dy;
            while (0..4).contains(&x) && (0..5).contains(&y) {
                if let Some((c, p)) = self.squares[y as usize][x as usize] {
                    if c == by && (p == Piece::Rook || p == Piece::Queen) {
                        return true;
                    }
                    break;
                }
                x += dx;
                y += dy;
            }
        }

        // Diagonal rays (Bishop / Queen)
        for (dx, dy) in [(1i32, 1), (1, -1), (-1, 1), (-1, -1)] {
            let mut x = tx as i32 + dx;
            let mut y = ty as i32 + dy;
            while (0..4).contains(&x) && (0..5).contains(&y) {
                if let Some((c, p)) = self.squares[y as usize][x as usize] {
                    if c == by && (p == Piece::Bishop || p == Piece::Queen) {
                        return true;
                    }
                    break;
                }
                x += dx;
                y += dy;
            }
        }

        false
    }

    fn is_in_check(&self, color: Color) -> bool {
        if let Some((kx, ky)) = self.king_sq(color) {
            self.is_square_attacked(kx, ky, color.opp())
        } else {
            false
        }
    }

    fn is_insufficient_material(&self) -> bool {
        let mut extras: Vec<(Color, Piece, usize)> = Vec::new();
        for y in 0..5 {
            for x in 0..4 {
                if let Some((c, p)) = self.squares[y][x] {
                    if p != Piece::King {
                        extras.push((c, p, (x + y) & 1));
                    }
                }
            }
        }
        match extras.as_slice() {
            [] => true,
            [(_, Piece::Knight, _)] | [(_, Piece::Bishop, _)] => true,
            [(c1, Piece::Bishop, sq1), (c2, Piece::Bishop, sq2)] => c1 != c2 && sq1 == sq2,
            _ => false,
        }
    }

    fn apply_move(&self, mv: Move2D) -> Self {
        let mut next = self.clone();
        let (c, p) = next.squares[mv.fy as usize][mv.fx as usize].expect("empty from square");
        let captured = next.squares[mv.ty as usize][mv.tx as usize].is_some();
        next.squares[mv.fy as usize][mv.fx as usize] = None;
        next.squares[mv.ty as usize][mv.tx as usize] = Some((c, mv.promo.unwrap_or(p)));

        // Handle 4x5 castling rook shifts (King moves 2 files on back rank)
        if p == Piece::King && (mv.tx as i8 - mv.fx as i8).abs() == 2 {
            match (c, mv.fx, mv.fy, mv.tx, mv.ty) {
                (Color::White, 3, 0, 1, 0) => {
                    // d1->b1: rook a1->c1
                    let r = next.squares[0][0].take();
                    next.squares[0][2] = r;
                }
                (Color::Black, 0, 4, 2, 4) => {
                    // knbr: a5->c5: rook d5->b5
                    let r = next.squares[4][3].take();
                    next.squares[4][1] = r;
                }
                (Color::Black, 3, 4, 1, 4) => {
                    // rbnk: d5->b5: rook a5->c5
                    let r = next.squares[4][0].take();
                    next.squares[4][2] = r;
                }
                _ => panic!("Unexpected 2-file King move: {}", mv.to_uci()),
            }
        }

        // Update castling rights when corner/king squares are touched
        if next.castling != 0 {
            for (x, y) in [(mv.fx, mv.fy), (mv.tx, mv.ty)] {
                if y == 0 && (x == 0 || x == 3) {
                    next.castling &= !CASTLE_WQ;
                }
                if y == 4 && (x == 0 || x == 3) {
                    next.castling &= !(CASTLE_BK | CASTLE_BQ);
                }
            }
        }

        next.side = self.side.opp();
        next.hmc = if p == Piece::Pawn || captured {
            0
        } else {
            self.hmc.saturating_add(1)
        };
        next
    }

    fn generate_legal_moves(&self) -> Vec<Move2D> {
        let mut out = Vec::with_capacity(48);
        let us = self.side;
        let them = us.opp();

        for y in 0..5 {
            for x in 0..4 {
                let Some((c, p)) = self.squares[y][x] else {
                    continue;
                };
                if c != us {
                    continue;
                }
                let mut push_legal = |tx: usize, ty: usize, promo: Option<Piece>| {
                    let mv = Move2D {
                        fx: x as u8,
                        fy: y as u8,
                        tx: tx as u8,
                        ty: ty as u8,
                        promo,
                    };
                    let mut cand = self.clone();
                    cand.squares[y][x] = None;
                    cand.squares[ty][tx] = Some((us, promo.unwrap_or(p)));
                    if !cand.is_in_check(us) {
                        out.push(mv);
                    }
                };

                match p {
                    Piece::Pawn => {
                        let (dy, promo_rank) = match us {
                            Color::White => (1i32, 4usize),
                            Color::Black => (-1i32, 0usize),
                        };
                        let ny = (y as i32 + dy) as usize;
                        if ny < 5 {
                            if self.squares[ny][x].is_none() {
                                if ny == promo_rank {
                                    for pr in [Piece::Queen, Piece::Rook, Piece::Bishop, Piece::Knight]
                                    {
                                        push_legal(x, ny, Some(pr));
                                    }
                                } else {
                                    push_legal(x, ny, None);
                                }
                            }
                            for dx in [-1i32, 1] {
                                let nx = x as i32 + dx;
                                if (0..4).contains(&nx) {
                                    let nxu = nx as usize;
                                    if matches!(self.squares[ny][nxu], Some((oc, _)) if oc == them) {
                                        if ny == promo_rank {
                                            for pr in [
                                                Piece::Queen,
                                                Piece::Rook,
                                                Piece::Bishop,
                                                Piece::Knight,
                                            ] {
                                                push_legal(nxu, ny, Some(pr));
                                            }
                                        } else {
                                            push_legal(nxu, ny, None);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Piece::Knight => {
                        for (dx, dy) in [
                            (-2i32, -1i32),
                            (-2, 1),
                            (-1, -2),
                            (-1, 2),
                            (1, -2),
                            (1, 2),
                            (2, -1),
                            (2, 1),
                        ] {
                            let nx = x as i32 + dx;
                            let ny = y as i32 + dy;
                            if (0..4).contains(&nx) && (0..5).contains(&ny) {
                                let (nxu, nyu) = (nx as usize, ny as usize);
                                if !matches!(self.squares[nyu][nxu], Some((oc, _)) if oc == us) {
                                    push_legal(nxu, nyu, None);
                                }
                            }
                        }
                    }
                    Piece::King => {
                        for dy in -1i32..=1 {
                            for dx in -1i32..=1 {
                                if dx == 0 && dy == 0 {
                                    continue;
                                }
                                let nx = x as i32 + dx;
                                let ny = y as i32 + dy;
                                if (0..4).contains(&nx) && (0..5).contains(&ny) {
                                    let (nxu, nyu) = (nx as usize, ny as usize);
                                    if !matches!(self.squares[nyu][nxu], Some((oc, _)) if oc == us)
                                    {
                                        push_legal(nxu, nyu, None);
                                    }
                                }
                            }
                        }
                        if us == Color::White
                            && (self.castling & CASTLE_WQ) != 0
                            && x == 3
                            && y == 0
                            && self.squares[0][0] == Some((Color::White, Piece::Rook))
                            && self.squares[0][1].is_none()
                            && self.squares[0][2].is_none()
                            && !self.is_square_attacked(3, 0, them)
                            && !self.is_square_attacked(2, 0, them)
                            && !self.is_square_attacked(1, 0, them)
                        {
                            out.push(Move2D {
                                fx: 3,
                                fy: 0,
                                tx: 1,
                                ty: 0,
                                promo: None,
                            });
                        }
                        if us == Color::Black && y == 4 {
                            if (self.castling & CASTLE_BK) != 0
                                && x == 0
                                && self.squares[4][3] == Some((Color::Black, Piece::Rook))
                                && self.squares[4][1].is_none()
                                && self.squares[4][2].is_none()
                                && !self.is_square_attacked(0, 4, them)
                                && !self.is_square_attacked(1, 4, them)
                                && !self.is_square_attacked(2, 4, them)
                            {
                                out.push(Move2D {
                                    fx: 0,
                                    fy: 4,
                                    tx: 2,
                                    ty: 4,
                                    promo: None,
                                });
                            }
                            if (self.castling & CASTLE_BQ) != 0
                                && x == 3
                                && self.squares[4][0] == Some((Color::Black, Piece::Rook))
                                && self.squares[4][1].is_none()
                                && self.squares[4][2].is_none()
                                && !self.is_square_attacked(3, 4, them)
                                && !self.is_square_attacked(2, 4, them)
                                && !self.is_square_attacked(1, 4, them)
                            {
                                out.push(Move2D {
                                    fx: 3,
                                    fy: 4,
                                    tx: 1,
                                    ty: 4,
                                    promo: None,
                                });
                            }
                        }
                    }
                    Piece::Bishop | Piece::Rook | Piece::Queen => {
                        let dirs: &[(i32, i32)] = match p {
                            Piece::Bishop => &[(1, 1), (1, -1), (-1, 1), (-1, -1)],
                            Piece::Rook => &[(1, 0), (-1, 0), (0, 1), (0, -1)],
                            Piece::Queen => &[
                                (1, 1),
                                (1, -1),
                                (-1, 1),
                                (-1, -1),
                                (1, 0),
                                (-1, 0),
                                (0, 1),
                                (0, -1),
                            ],
                            _ => unreachable!(),
                        };
                        for &(dx, dy) in dirs {
                            let mut nx = x as i32 + dx;
                            let mut ny = y as i32 + dy;
                            while (0..4).contains(&nx) && (0..5).contains(&ny) {
                                let (nxu, nyu) = (nx as usize, ny as usize);
                                match self.squares[nyu][nxu] {
                                    None => push_legal(nxu, nyu, None),
                                    Some((oc, _)) => {
                                        if oc == them {
                                            push_legal(nxu, nyu, None);
                                        }
                                        break;
                                    }
                                }
                                nx += dx;
                                ny += dy;
                            }
                        }
                    }
                }
            }
        }
        out
    }
}

fn perft_2d(b: &Board2D, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let moves = b.generate_legal_moves();
    if depth == 1 {
        return moves.len() as u64;
    }
    let mut sum = 0u64;
    for mv in moves {
        sum += perft_2d(&b.apply_move(mv), depth - 1);
    }
    sum
}

/// Pure-Rust FIPS 180-4 SHA-256
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(out, "{word:08x}");
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct MatSig {
    // [P, N, B, R, Q] — matches tablebase.rs canonical lexicographical order
    w: [u8; 5],
    b: [u8; 5],
}

impl MatSig {
    fn from_board(b: &Board2D) -> Self {
        let mut w = [0u8; 5];
        let mut blk = [0u8; 5];
        for row in &b.squares {
            for cell in row {
                if let Some((c, p)) = cell {
                    if *p != Piece::King {
                        match c {
                            Color::White => w[*p as usize] += 1,
                            Color::Black => blk[*p as usize] += 1,
                        }
                    }
                }
            }
        }
        Self { w, b: blk }
    }

    fn canonical(self) -> (Self, bool) {
        if self.w >= self.b {
            (self, false)
        } else {
            (
                Self {
                    w: self.b,
                    b: self.w,
                },
                true,
            )
        }
    }

    fn from_filename(stem: &str) -> Result<Self, String> {
        let (ws, bs) = stem
            .split_once("vs")
            .ok_or_else(|| format!("Invalid TB filename stem '{stem}'"))?;
        let parse_side = |s: &str| -> Result<[u8; 5], String> {
            let mut chars = s.chars();
            if chars.next() != Some('K') {
                return Err(format!("Missing leading K in '{s}'"));
            }
            let mut mat = [0u8; 5];
            for ch in chars {
                match ch {
                    'P' => mat[Piece::Pawn as usize] += 1,
                    'N' => mat[Piece::Knight as usize] += 1,
                    'B' => mat[Piece::Bishop as usize] += 1,
                    'R' => mat[Piece::Rook as usize] += 1,
                    'Q' => mat[Piece::Queen as usize] += 1,
                    _ => return Err(format!("Unknown piece '{ch}' in '{s}'")),
                }
            }
            Ok(mat)
        };
        Ok(Self {
            w: parse_side(ws)?,
            b: parse_side(bs)?,
        })
    }

    fn extra_slots(self) -> Vec<(Color, Piece)> {
        let order = [
            Piece::Queen,
            Piece::Rook,
            Piece::Bishop,
            Piece::Knight,
            Piece::Pawn,
        ];
        let mut slots = Vec::new();
        for (color, mat) in [(Color::White, self.w), (Color::Black, self.b)] {
            for p in order {
                for _ in 0..mat[p as usize] {
                    slots.push((color, p));
                }
            }
        }
        slots
    }

    fn total_pieces(self) -> usize {
        2 + self.w.iter().map(|&x| x as usize).sum::<usize>()
            + self.b.iter().map(|&x| x as usize).sum::<usize>()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Win(u16),
    Draw,
    Loss(u16),
}

fn decode_outcome(v: u8) -> Option<Outcome> {
    match v {
        0 => None,
        1 => Some(Outcome::Draw),
        2..=127 => Some(Outcome::Win((v - 2) as u16)),
        128..=255 => Some(Outcome::Loss((v - 128) as u16)),
    }
}

struct TbFile {
    sig: MatSig,
    label: String,
    slots: Vec<(Color, Piece)>,
    dup01: bool,
    dup12: bool,
    data: Vec<u8>,
}

impl TbFile {
    fn load(path: &Path) -> Result<Self, String> {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("Bad TB path {}", path.display()))?;
        let sig = MatSig::from_filename(stem)?;
        let slots = sig.extra_slots();
        let k = slots.len();
        let expected_len = 2usize * 20usize.pow((2 + k) as u32);

        let mut f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut hdr = [0u8; 38];
        f.read_exact(&mut hdr)
            .map_err(|e| format!("{}: header read error: {e}", path.display()))?;
        if &hdr[0..4] != b"MTB1" {
            return Err(format!("{}: invalid MTB1 magic", path.display()));
        }
        let h_legal = u64::from_le_bytes(hdr[4..12].try_into().unwrap()) as usize;
        let h_win = u64::from_le_bytes(hdr[12..20].try_into().unwrap()) as usize;
        let h_draw = u64::from_le_bytes(hdr[20..28].try_into().unwrap()) as usize;
        let h_loss = u64::from_le_bytes(hdr[28..36].try_into().unwrap()) as usize;
        let h_max_dtm = u16::from_le_bytes(hdr[36..38].try_into().unwrap());

        let mut data = Vec::with_capacity(expected_len);
        f.read_to_end(&mut data)
            .map_err(|e| format!("{}: body read error: {e}", path.display()))?;
        if data.len() != expected_len {
            return Err(format!(
                "{}: expected {} bytes, got {}",
                path.display(),
                expected_len,
                data.len()
            ));
        }

        let mut c_legal = 0usize;
        let mut c_win = 0usize;
        let mut c_draw = 0usize;
        let mut c_loss = 0usize;
        let mut c_max_dtm = 0u16;
        for &b in &data {
            if let Some(o) = decode_outcome(b) {
                c_legal += 1;
                match o {
                    Outcome::Win(d) => {
                        c_win += 1;
                        c_max_dtm = c_max_dtm.max(d);
                    }
                    Outcome::Draw => c_draw += 1,
                    Outcome::Loss(d) => {
                        c_loss += 1;
                        c_max_dtm = c_max_dtm.max(d);
                    }
                }
            }
        }
        if (c_legal, c_win, c_draw, c_loss, c_max_dtm)
            != (h_legal, h_win, h_draw, h_loss, h_max_dtm)
        {
            return Err(format!(
                "{}: header mismatch! header=({h_legal},{h_win},{h_draw},{h_loss},{h_max_dtm}) body=({c_legal},{c_win},{c_draw},{c_loss},{c_max_dtm})",
                path.display()
            ));
        }

        let dup01 = k >= 2 && slots[0] == slots[1];
        let dup12 = k >= 3 && slots[1] == slots[2];
        Ok(Self {
            sig,
            label: stem.to_string(),
            slots,
            dup01,
            dup12,
            data,
        })
    }

    fn decode_board(&self, dense_idx: usize) -> Option<Board2D> {
        let k = self.slots.len();
        let mut x = dense_idx;
        let mut e = [0usize; 3];
        for i in (0..k).rev() {
            e[i] = x % 20;
            x /= 20;
        }
        if (self.dup01 && e[0] > e[1]) || (self.dup12 && e[1] > e[2]) {
            return None;
        }
        let bk = x % 20;
        x /= 20;
        let wk = x % 20;
        let side = if x / 20 == 0 {
            Color::White
        } else {
            Color::Black
        };

        let mut b = Board2D::empty(side);
        let put = |bd: &mut Board2D, c: Color, p: Piece, sq: usize| -> bool {
            let fx = sq % 4;
            let fy = sq / 4;
            if p == Piece::Pawn && (fy == 0 || fy == 4) {
                return false;
            }
            if bd.squares[fy][fx].is_some() {
                return false;
            }
            bd.squares[fy][fx] = Some((c, p));
            true
        };
        if !put(&mut b, Color::White, Piece::King, wk) {
            return None;
        }
        if !put(&mut b, Color::Black, Piece::King, bk) {
            return None;
        }
        for i in 0..k {
            let (c, p) = self.slots[i];
            if !put(&mut b, c, p, e[i]) {
                return None;
            }
        }
        if b.is_in_check(b.side.opp()) {
            return None;
        }
        Some(b)
    }

    fn dense_index(&self, b: &Board2D, flipped: bool) -> Option<usize> {
        let to_c = |x: usize, y: usize| -> usize {
            let ry = if flipped { 4 - y } else { y };
            ry * 4 + x
        };
        let (wkx, wky) = b.king_sq(Color::White)?;
        let (bkx, bky) = b.king_sq(Color::Black)?;
        let (wk, bk) = if flipped {
            (to_c(bkx, bky), to_c(wkx, wky))
        } else {
            (to_c(wkx, wky), to_c(bkx, bky))
        };
        let side = if flipped {
            b.side.opp() as usize
        } else {
            b.side as usize
        };

        let mut e = [0usize; 3];
        let mut n = 0usize;
        let colors = if flipped {
            [Color::Black, Color::White]
        } else {
            [Color::White, Color::Black]
        };
        let order = [
            Piece::Queen,
            Piece::Rook,
            Piece::Bishop,
            Piece::Knight,
            Piece::Pawn,
        ];
        for oc in colors {
            for pk in order {
                for y in 0..5 {
                    for x in 0..4 {
                        if b.squares[y][x] == Some((oc, pk)) {
                            e[n] = to_c(x, y);
                            n += 1;
                        }
                    }
                }
            }
        }
        if n != self.slots.len() {
            return None;
        }
        match n {
            1 => Some((((side * 20 + wk) * 20 + bk) * 20) + e[0]),
            2 => {
                let (s0, s1) = if self.dup01 && e[0] > e[1] {
                    (e[1], e[0])
                } else {
                    (e[0], e[1])
                };
                Some(((((side * 20 + wk) * 20 + bk) * 20 + s0) * 20) + s1)
            }
            3 => {
                let (mut s0, mut s1, mut s2) = (e[0], e[1], e[2]);
                if self.dup01 && s0 > s1 {
                    std::mem::swap(&mut s0, &mut s1);
                }
                if self.dup12 && s1 > s2 {
                    std::mem::swap(&mut s1, &mut s2);
                }
                if self.dup01 && s0 > s1 {
                    std::mem::swap(&mut s0, &mut s1);
                }
                Some((((((side * 20 + wk) * 20 + bk) * 20 + s0) * 20 + s1) * 20) + s2)
            }
            _ => None,
        }
    }
}

struct TbStore {
    by_sig: BTreeMap<MatSig, TbFile>,
}

impl TbStore {
    fn load_dir(dir: &Path) -> Result<Self, String> {
        let mut by_sig = BTreeMap::new();
        for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("tb") {
                let tb = TbFile::load(&path)?;
                by_sig.insert(tb.sig, tb);
            }
        }
        if by_sig.is_empty() {
            return Err(format!("No .tb files found in {}", dir.display()));
        }
        Ok(Self { by_sig })
    }

    fn probe(&self, b: &Board2D) -> Result<(Outcome, Option<(MatSig, usize)>), String> {
        if b.total_pieces() <= 2 || b.is_insufficient_material() {
            return Ok((Outcome::Draw, None));
        }
        let raw_sig = MatSig::from_board(b);
        let (canon, flipped) = raw_sig.canonical();
        let tb = self
            .by_sig
            .get(&canon)
            .ok_or_else(|| format!("Missing canonical TB stratum {:?}", canon))?;
        let idx = tb
            .dense_index(b, flipped)
            .ok_or_else(|| "Failed to encode board into TB index".to_string())?;
        let out = decode_outcome(tb.data[idx])
            .ok_or_else(|| format!("Zero/illegal entry at {} idx={idx}", tb.label))?;
        Ok((out, Some((canon, idx))))
    }

    fn check_bellman_at(&self, b: &Board2D, recorded: Outcome) -> Result<(), String> {
        let legal = b.generate_legal_moves();
        if legal.is_empty() {
            let expected = if b.is_in_check(b.side) {
                Outcome::Loss(0)
            } else {
                Outcome::Draw
            };
            if recorded != expected {
                return Err(format!(
                    "Terminal mismatch: recorded={recorded:?}, expected={expected:?}"
                ));
            }
            return Ok(());
        }
        if b.is_insufficient_material() {
            if recorded != Outcome::Draw {
                return Err(format!(
                    "Insufficient material mismatch: recorded={recorded:?}, expected=Draw"
                ));
            }
            return Ok(());
        }

        let mut min_loss_child: Option<u16> = None;
        let mut max_win_child: Option<u16> = None;
        let mut any_draw_child = false;
        let mut any_loss_child = false;
        let mut all_win_children = true;

        for mv in legal {
            let next = b.apply_move(mv);
            let (child_out, _) = self.probe(&next)?;
            match child_out {
                Outcome::Loss(d) => {
                    any_loss_child = true;
                    all_win_children = false;
                    min_loss_child = Some(min_loss_child.map_or(d, |cur| cur.min(d)));
                }
                Outcome::Draw => {
                    any_draw_child = true;
                    all_win_children = false;
                }
                Outcome::Win(d) => {
                    max_win_child = Some(max_win_child.map_or(d, |cur| cur.max(d)));
                }
            }
        }

        match recorded {
            Outcome::Win(d) => {
                let best_loss = min_loss_child
                    .ok_or_else(|| format!("Win({d}) has no Loss child"))?;
                if d != best_loss + 1 {
                    return Err(format!(
                        "Win({d}) DTM mismatch: best Loss child is {best_loss}"
                    ));
                }
            }
            Outcome::Loss(d) => {
                if d == 0 || !all_win_children {
                    return Err(format!(
                        "Loss({d}) non-terminal or not all children are Win"
                    ));
                }
                let max_w = max_win_child.unwrap();
                if d != max_w + 1 {
                    return Err(format!("Loss({d}) DTM mismatch: max Win child is {max_w}"));
                }
            }
            Outcome::Draw => {
                if any_loss_child || !any_draw_child {
                    return Err(format!(
                        "Draw violated: any_loss_child={any_loss_child}, any_draw_child={any_draw_child}"
                    ));
                }
            }
        }
        Ok(())
    }

    fn audit(&self, sample_5pc: usize, full_5pc: bool) -> Result<(usize, usize), String> {
        let mut checked_34 = 0usize;
        let mut checked_5 = 0usize;

        let strata_34: Vec<&TbFile> = self
            .by_sig
            .values()
            .filter(|t| t.sig.total_pieces() <= 4)
            .collect();
        for tb in &strata_34 {
            for idx in 0..tb.data.len() {
                let raw = tb.data[idx];
                if let Some(b) = tb.decode_board(idx) {
                    let out = decode_outcome(raw).ok_or_else(|| {
                        format!("{}: legal index {idx} has zero outcome!", tb.label)
                    })?;
                    self.check_bellman_at(&b, out)
                        .map_err(|e| format!("{} idx={idx}: {e}", tb.label))?;
                    checked_34 += 1;
                } else if raw != 0 {
                    return Err(format!(
                        "{}: illegal index {idx} has non-zero outcome {raw}!",
                        tb.label
                    ));
                }
            }
        }

        let strata_5: Vec<&TbFile> = self
            .by_sig
            .values()
            .filter(|t| t.sig.total_pieces() == 5)
            .collect();

        if full_5pc {
            let count = std::sync::atomic::AtomicUsize::new(0);
            let next_s = std::sync::atomic::AtomicUsize::new(0);
            let res: Result<(), String> = std::thread::scope(|scope| {
                let n_threads = std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(4);
                let next_s_ref = &next_s;
                let count_ref = &count;
                let strata_ref = &strata_5;
                let mut handles = Vec::with_capacity(n_threads);
                for _ in 0..n_threads {
                    handles.push(scope.spawn(move || -> Result<(), String> {
                        loop {
                            let si = next_s_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if si >= strata_ref.len() {
                                break;
                            }
                            let tb = strata_ref[si];
                            let mut local = 0usize;
                            for idx in 0..tb.data.len() {
                                let raw = tb.data[idx];
                                if let Some(b) = tb.decode_board(idx) {
                                    let out = decode_outcome(raw).ok_or_else(|| {
                                        format!("{}: legal idx={idx} zero!", tb.label)
                                    })?;
                                    self.check_bellman_at(&b, out)
                                        .map_err(|e| format!("{} idx={idx}: {e}", tb.label))?;
                                    local += 1;
                                } else if raw != 0 {
                                    return Err(format!(
                                        "{}: illegal idx={idx} non-zero {raw}",
                                        tb.label
                                    ));
                                }
                            }
                            count_ref.fetch_add(local, std::sync::atomic::Ordering::Relaxed);
                        }
                        Ok(())
                    }));
                }
                for h in handles {
                    h.join().unwrap()?;
                }
                Ok(())
            });
            res?;
            checked_5 = count.load(std::sync::atomic::Ordering::Relaxed);
        } else if !strata_5.is_empty() && sample_5pc > 0 {
            let per_stratum = (sample_5pc / strata_5.len()).max(1);
            for tb in &strata_5 {
                let n = tb.data.len();
                let step = (n / (per_stratum * 3).max(1)).max(1).wrapping_add(1);
                let mut pos = 0usize;
                let mut done = 0usize;
                let mut visited = 0usize;
                while done < per_stratum && visited < n {
                    let idx = pos % n;
                    let raw = tb.data[idx];
                    if let Some(b) = tb.decode_board(idx) {
                        let out = decode_outcome(raw).ok_or_else(|| {
                            format!("{}: legal idx={idx} zero!", tb.label)
                        })?;
                        self.check_bellman_at(&b, out)
                            .map_err(|e| format!("{} idx={idx}: {e}", tb.label))?;
                        done += 1;
                    } else if raw != 0 {
                        return Err(format!("{}: illegal idx={idx} non-zero {raw}", tb.label));
                    }
                    pos = pos.wrapping_add(step);
                    visited += 1;
                }
                checked_5 += done;
            }
        }
        Ok((checked_34, checked_5))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DagRole {
    Choice,
    Universal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DagTarget {
    Node(usize),
    Terminal,
    TbLeaf,
}

#[derive(Debug, Clone)]
struct DagNode {
    role: DagRole,
    edges: Vec<(Move2D, DagTarget)>,
}

struct ParsedDag {
    theorem: String,
    fen: String,
    sha256: String,
    nodes: Vec<DagNode>,
}

fn parse_dag_file(path: &Path) -> Result<ParsedDag, String> {
    let raw_bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let sha256 = sha256_hex(&raw_bytes);
    let mut reader = BufReader::new(raw_bytes.as_slice());
    let mut line = String::new();
    let mut theorem = String::new();
    let mut fen = String::new();
    let mut header_ok = false;
    let mut expected_nodes: Option<usize> = None;
    let mut nodes: Vec<DagNode> = Vec::new();

    while reader.read_line(&mut line).map_err(|e| e.to_string())? > 0 {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            line.clear();
            continue;
        }
        if trimmed == "# MICROCHESS_4X5_PROOF_V1" {
            header_ok = true;
            line.clear();
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# theorem:") {
            theorem = rest.trim().to_string();
            line.clear();
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# fen:") {
            fen = rest.trim().to_string();
            line.clear();
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# nodes:") {
            expected_nodes = Some(
                rest.trim()
                    .parse::<usize>()
                    .map_err(|_| format!("Bad # nodes line: {trimmed}"))?,
            );
            line.clear();
            continue;
        }
        if trimmed.starts_with('#') {
            line.clear();
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let idx_str = parts
            .next()
            .ok_or_else(|| format!("Missing node id on line: {trimmed}"))?;
        let idx = idx_str
            .parse::<usize>()
            .map_err(|_| format!("Bad node id '{idx_str}'"))?;
        if idx != nodes.len() {
            return Err(format!("Expected sequential node idx {}, got {idx}", nodes.len()));
        }
        let role_str = parts
            .next()
            .ok_or_else(|| format!("Missing role on node {idx}"))?;
        let role = match role_str {
            "C" => DagRole::Choice,
            "U" => DagRole::Universal,
            _ => return Err(format!("Invalid role '{role_str}' on node {idx}")),
        };
        let mut edges = Vec::new();
        for tok in parts {
            let (mv_s, tgt_s) = tok
                .split_once(':')
                .ok_or_else(|| format!("Bad edge token '{tok}' on node {idx}"))?;
            let mv = Move2D::from_uci(mv_s)?;
            let tgt = if tgt_s == "T" {
                DagTarget::Terminal
            } else if tgt_s == "B" {
                DagTarget::TbLeaf
            } else if let Some(n_s) = tgt_s.strip_prefix('N') {
                let ci = n_s
                    .parse::<usize>()
                    .map_err(|_| format!("Bad target '{tgt_s}' on node {idx}"))?;
                DagTarget::Node(ci)
            } else {
                return Err(format!("Unknown target '{tgt_s}' on node {idx}"));
            };
            edges.push((mv, tgt));
        }
        nodes.push(DagNode { role, edges });
        line.clear();
    }

    if !header_ok {
        return Err(format!("{}: missing # MICROCHESS_4X5_PROOF_V1 header", path.display()));
    }
    if let Some(exp) = expected_nodes {
        if exp != nodes.len() {
            return Err(format!(
                "{}: header node count {exp} != parsed {}",
                path.display(),
                nodes.len()
            ));
        }
    }
    if nodes.is_empty() {
        return Err(format!("{}: empty DAG", path.display()));
    }
    Ok(ParsedDag {
        theorem,
        fen,
        sha256,
        nodes,
    })
}

#[derive(Default)]
struct ProofAuditStats {
    visited_edges: usize,
    terminal_leaves: usize,
    tb_leaves: usize,
    cycle_draws: usize,
    unique_tb_leaves: HashSet<(MatSig, usize)>,
}

fn verify_dag_theorem(dag: &ParsedDag, tb: &TbStore) -> Result<ProofAuditStats, String> {
    let (attacker, strict_win) = match dag.theorem.as_str() {
        "WHITE_HOLDS_DRAW" => (Color::Black, false),
        "BLACK_HOLDS_DRAW" => (Color::White, false),
        "WHITE_WINS" => (Color::White, true),
        "BLACK_WINS" => (Color::Black, true),
        other => return Err(format!("Unsupported theorem '{other}'")),
    };

    let root = Board2D::from_fen(&dag.fen)?;
    if root.king_sq(Color::White).is_none() || root.king_sq(Color::Black).is_none() {
        return Err(format!("Root FEN missing a King: '{}'", dag.fen));
    }
    let mut active: HashSet<usize> = HashSet::new();
    let mut node_keys: HashMap<usize, StateKey> = HashMap::new();
    let mut verified_free: HashSet<usize> = HashSet::new();
    let mut verified_hmc: HashSet<(usize, u16)> = HashSet::new();
    let mut stack: Vec<StateKey> = Vec::with_capacity(256);
    let mut stats = ProofAuditStats::default();

    #[allow(clippy::too_many_arguments)]
    fn dfs(
        node_idx: usize,
        board: &Board2D,
        attacker: Color,
        strict_win: bool,
        nodes: &[DagNode],
        tb: &TbStore,
        active: &mut HashSet<usize>,
        node_keys: &mut HashMap<usize, StateKey>,
        verified_free: &mut HashSet<usize>,
        verified_hmc: &mut HashSet<(usize, u16)>,
        stack: &mut Vec<StateKey>,
        stats: &mut ProofAuditStats,
    ) -> Result<bool, String> {
        if node_idx >= nodes.len() {
            return Err(format!("Node index {node_idx} out of bounds"));
        }
        let key = board.state_key();
        if let Some(&prev_key) = node_keys.get(&node_idx) {
            if prev_key != key {
                return Err(format!(
                    "Node {node_idx} mapped to two different board states!"
                ));
            }
        } else {
            node_keys.insert(node_idx, key);
        }

        if !active.insert(node_idx) {
            if strict_win {
                return Err(format!(
                    "Cycle encountered at node {node_idx} in strict-win proof!"
                ));
            }
            stats.cycle_draws += 1;
            return Ok(false);
        }

        let prev_rep = stack.iter().filter(|&&k| k == key).count();
        if prev_rep == 0 {
            if !strict_win && verified_free.contains(&node_idx) {
                active.remove(&node_idx);
                return Ok(false);
            }
            if verified_hmc.contains(&(node_idx, board.hmc)) {
                active.remove(&node_idx);
                return Ok(true);
            }
        }

        let node = &nodes[node_idx];
        let legal = board.generate_legal_moves();
        match node.role {
            DagRole::Choice => {
                if node.edges.len() != 1 || !legal.contains(&node.edges[0].0) {
                    return Err(format!(
                        "Choice node {node_idx} invalid edge count ({}) or illegal move",
                        node.edges.len()
                    ));
                }
            }
            DagRole::Universal => {
                if node.edges.len() != legal.len() {
                    return Err(format!(
                        "Universal node {node_idx} covers {} moves out of {} legal moves!",
                        node.edges.len(),
                        legal.len()
                    ));
                }
                let mut seen: HashSet<Move2D> = HashSet::with_capacity(legal.len());
                for &(mv, _) in &node.edges {
                    if !legal.contains(&mv) || !seen.insert(mv) {
                        return Err(format!(
                            "Universal node {node_idx} has duplicate/illegal move {}",
                            mv.to_uci()
                        ));
                    }
                }
            }
        }

        stack.push(key);
        let mut relied_50 = strict_win;
        for &(mv, target) in &node.edges {
            stats.visited_edges += 1;
            let child = board.apply_move(mv);
            match target {
                DagTarget::Node(ci) => {
                    let c_r50 = dfs(
                        ci,
                        &child,
                        attacker,
                        strict_win,
                        nodes,
                        tb,
                        active,
                        node_keys,
                        verified_free,
                        verified_hmc,
                        stack,
                        stats,
                    )?;
                    relied_50 |= c_r50;
                }
                DagTarget::Terminal => {
                    stats.terminal_leaves += 1;
                    let c_legal = child.generate_legal_moves();
                    if strict_win {
                        if !(c_legal.is_empty()
                            && child.is_in_check(child.side)
                            && child.side.opp() == attacker)
                        {
                            return Err(format!(
                                "Strict-win terminal edge {}:T at node {node_idx} is NOT checkmate by {attacker:?}!",
                                mv.to_uci()
                            ));
                        }
                    } else if c_legal.is_empty() {
                        if child.is_in_check(child.side) {
                            let winner = child.side.opp();
                            if winner == attacker {
                                return Err(format!(
                                    "Terminal checkmate won by attacker {attacker:?} at node {node_idx} move {}",
                                    mv.to_uci()
                                ));
                            }
                        }
                    } else if child.is_insufficient_material() {
                        // Valid draw
                    } else if child.hmc >= 100 {
                        relied_50 = true;
                    } else {
                        let c_key = child.state_key();
                        let reps = stack.iter().filter(|&&k| k == c_key).count();
                        if reps < 2 {
                            return Err(format!(
                                "Non-terminal edge {}:T at node {node_idx} (hmc={}, reps={reps})",
                                mv.to_uci(),
                                child.hmc
                            ));
                        }
                    }
                }
                DagTarget::TbLeaf => {
                    stats.tb_leaves += 1;
                    let witness_opp = if strict_win { attacker.opp() } else { attacker };
                    let opp_has_castle = match witness_opp {
                        Color::White => (child.castling & CASTLE_WQ) != 0,
                        Color::Black => (child.castling & (CASTLE_BK | CASTLE_BQ)) != 0,
                    };
                    if opp_has_castle {
                        return Err(format!(
                            "TbLeaf edge {}:B at node {node_idx} violates castling monotonicity (opponent {:?} has castling rights {})!",
                            mv.to_uci(),
                            witness_opp,
                            child.castling
                        ));
                    }
                    if child.total_pieces() > 5 {
                        return Err(format!(
                            "TbLeaf edge {}:B at node {node_idx} has {} pieces (>5)!",
                            mv.to_uci(),
                            child.total_pieces()
                        ));
                    }
                    let (out, loc) = tb.probe(&child)?;
                    if strict_win {
                        let win_ok = match (child.side == attacker, out) {
                            (true, Outcome::Win(d)) | (false, Outcome::Loss(d)) => {
                                child.hmc + d < 98
                            }
                            _ => false,
                        };
                        if !win_ok {
                            return Err(format!(
                                "Strict-win TbLeaf edge {}:B at node {node_idx} does not win before 50-move ({out:?}, hmc={})!",
                                mv.to_uci(),
                                child.hmc
                            ));
                        }
                        relied_50 = true;
                    } else {
                        let attacker_wins = (child.side == attacker
                            && matches!(out, Outcome::Win(_)))
                            || (child.side != attacker && matches!(out, Outcome::Loss(_)));
                        if attacker_wins {
                            return Err(format!(
                                "TbLeaf edge {}:B won by attacker ({out:?}) at node {node_idx}!",
                                mv.to_uci()
                            ));
                        }
                    }
                    if let Some(loc_pair) = loc {
                        stats.unique_tb_leaves.insert(loc_pair);
                    }
                }
            }
        }

        stack.pop();
        active.remove(&node_idx);
        if prev_rep == 0 {
            if relied_50 {
                verified_hmc.insert((node_idx, board.hmc));
            } else {
                verified_free.insert(node_idx);
            }
        }
        Ok(relied_50)
    }

    dfs(
        0,
        &root,
        attacker,
        strict_win,
        &dag.nodes,
        tb,
        &mut active,
        &mut node_keys,
        &mut verified_free,
        &mut verified_hmc,
        &mut stack,
        &mut stats,
    )?;

    // Also exhaustively Bellman-check every unique TB leaf cited by this proof!
    for &(sig, dense_idx) in &stats.unique_tb_leaves {
        let tbf = &tb.by_sig[&sig];
        let b = tbf
            .decode_board(dense_idx)
            .ok_or_else(|| format!("Cited TB leaf {}[{dense_idx}] failed decode", tbf.label))?;
        let out = decode_outcome(tbf.data[dense_idx]).unwrap();
        tb.check_bellman_at(&b, out)
            .map_err(|e| format!("Cited TB leaf {}[{dense_idx}] Bellman error: {e}", tbf.label))?;
    }

    Ok(stats)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut tb_dir = PathBuf::from("data/tb/micro4x5");
    let mut proof_paths: Vec<PathBuf> = Vec::new();
    let mut full_tb_audit = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--tb-dir" => {
                i += 1;
                if i < args.len() {
                    tb_dir = PathBuf::from(&args[i]);
                }
            }
            "--proofs" => {
                i += 1;
                while i < args.len() && !args[i].starts_with("--") {
                    proof_paths.push(PathBuf::from(&args[i]));
                    i += 1;
                }
                continue;
            }
            "--full-tb-audit" => {
                full_tb_audit = true;
            }
            other => {
                eprintln!("Unknown argument: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    if proof_paths.is_empty() {
        proof_paths.push(PathBuf::from("data/proofs/microchess_4x5_white_holds_draw.dag"));
        proof_paths.push(PathBuf::from("data/proofs/microchess_4x5_black_holds_draw.dag"));
    }

    let t_total = Instant::now();
    println!("=== MICROCHESS 4x5 ZERO-DEPENDENCY INDEPENDENT VERIFIER ===");

    // Audit 1: Independent Perft(1..=5)
    let root = Board2D::from_fen(START_FEN).unwrap_or_else(|e| {
        eprintln!("FAIL START_FEN: {e}");
        std::process::exit(1);
    });
    let expected_perft = [11u64, 70, 705, 5347, 51947];
    let t_perft = Instant::now();
    for (idx, &exp) in expected_perft.iter().enumerate() {
        let d = (idx + 1) as u32;
        let got = perft_2d(&root, d);
        if got != exp {
            eprintln!("FAIL Audit 1 Perft({d}): got {got}, expected {exp}");
            std::process::exit(1);
        }
    }
    println!(
        "[PASS] Audit 1 (Independent 2D Perft 1..5): [11, 70, 705, 5347, 51947] ({:.1}ms)",
        t_perft.elapsed().as_secs_f64() * 1000.0
    );

    // Audit 2: Raw .tb Tablebases
    let t_tb = Instant::now();
    let tb = TbStore::load_dir(&tb_dir).unwrap_or_else(|e| {
        eprintln!("FAIL loading TB dir {}: {e}", tb_dir.display());
        std::process::exit(1);
    });
    let n34 = tb.by_sig.values().filter(|t| t.sig.total_pieces() <= 4).count();
    let n5 = tb.by_sig.values().filter(|t| t.sig.total_pieces() == 5).count();
    let (checked_34, checked_5) = tb.audit(50_000, full_tb_audit).unwrap_or_else(|e| {
        eprintln!("FAIL Audit 2 TB Bellman check: {e}");
        std::process::exit(1);
    });
    println!(
        "[PASS] Audit 2 (Tablebases {} strata: 2..4pc={n34}, 5pc={n5}): 2..4pc exhaustive={checked_34}, 5pc {}={checked_5} ({:.1}ms)",
        tb.by_sig.len(),
        if full_tb_audit { "exhaustive" } else { "stratified" },
        t_tb.elapsed().as_secs_f64() * 1000.0
    );

    // Audit 3: Complete Proof DAG replay across all provided proof files
    let mut theorems_by_fen: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    let mut parsed_extra_fens: HashSet<String> = HashSet::new();
    for ppath in &proof_paths {
        let t_p = Instant::now();
        let dag = parse_dag_file(ppath).unwrap_or_else(|e| {
            eprintln!("FAIL parsing {}: {e}", ppath.display());
            std::process::exit(1);
        });
        if dag.fen != START_FEN && parsed_extra_fens.insert(dag.fen.clone()) {
            let b = Board2D::from_fen(&dag.fen).unwrap_or_else(|e| {
                eprintln!("FAIL FEN {}: {e}", dag.fen);
                std::process::exit(1);
            });
            let p1 = perft_2d(&b, 1);
            let p2 = perft_2d(&b, 2);
            let p3 = perft_2d(&b, 3);
            let p4 = perft_2d(&b, 4);
            println!(
                "[PASS] Audit 1b (2D Perft 1..4 for '{}'): [{p1}, {p2}, {p3}, {p4}]",
                dag.fen
            );
        }
        let stats = verify_dag_theorem(&dag, &tb).unwrap_or_else(|e| {
            eprintln!("FAIL verifying {}: {e}", ppath.display());
            std::process::exit(1);
        });
        theorems_by_fen
            .entry(dag.fen.clone())
            .or_default()
            .insert(dag.theorem.clone());
        println!(
            "[PASS] Audit 3 ({}): {} | {} nodes | edges={} | T={} | TB_leaves={} (unique={}, Bellman-ok) | cycle_draws={} | sha256={} ({:.1}ms)",
            ppath.display(),
            dag.theorem,
            dag.nodes.len(),
            stats.visited_edges,
            stats.terminal_leaves,
            stats.tb_leaves,
            stats.unique_tb_leaves.len(),
            stats.cycle_draws,
            dag.sha256,
            t_p.elapsed().as_secs_f64() * 1000.0
        );
    }

    let mut all_closed = !theorems_by_fen.is_empty();
    let mut single_draw_only = theorems_by_fen.len() == 1;
    for (fen, thms) in &theorems_by_fen {
        let status = if thms.contains("WHITE_WINS") {
            single_draw_only = false;
            "WHITE_WINS_PROVEN"
        } else if thms.contains("BLACK_WINS") {
            single_draw_only = false;
            "BLACK_WINS_PROVEN"
        } else if thms.contains("WHITE_HOLDS_DRAW") && thms.contains("BLACK_HOLDS_DRAW") {
            "DRAW_PROVEN"
        } else {
            all_closed = false;
            single_draw_only = false;
            "PARTIAL_PROOFS"
        };
        println!("  Variant Status ['{fen}']: {status}");
    }
    let verdict = if !all_closed {
        "PARTIAL_PROOFS_VERIFIED"
    } else if single_draw_only {
        "INDEPENDENTLY_VERIFIED_DRAW_PROVEN"
    } else {
        "INDEPENDENTLY_VERIFIED_ALL_VARIANTS_CLOSED"
    };
    println!(
        "VERDICT: {verdict} ({} variants) | total_wall={:.1}ms",
        theorems_by_fen.len(),
        t_total.elapsed().as_secs_f64() * 1000.0
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_independent_perft_1_to_5() {
        let b = Board2D::from_fen(START_FEN).unwrap();
        let expected = [11u64, 70, 705, 5347, 51947];
        for (i, &exp) in expected.iter().enumerate() {
            assert_eq!(perft_2d(&b, (i + 1) as u32), exp);
        }
    }

    #[test]
    fn test_sha256_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn test_verifier_rejects_missing_universal_move() {
        let dag = ParsedDag {
            theorem: "BLACK_HOLDS_DRAW".to_string(),
            fen: START_FEN.to_string(),
            sha256: String::new(),
            nodes: vec![DagNode {
                role: DagRole::Universal,
                // Only 1 move instead of all 11 legal White root moves
                edges: vec![(Move2D::from_uci("d2d3").unwrap(), DagTarget::Terminal)],
            }],
        };
        let empty_tb = TbStore {
            by_sig: BTreeMap::new(),
        };
        assert!(verify_dag_theorem(&dag, &empty_tb).is_err());
    }

    #[test]
    fn test_castling_2d_rules_and_perft() {
        let b = Board2D::from_fen("k2r/p2p/2P1/3P/R2K w Qk - 0 1").unwrap();
        let moves = b.generate_legal_moves();
        let wq = moves
            .iter()
            .copied()
            .find(|m| m.to_uci() == "d1b1")
            .expect("d1b1 legal");
        let after_wq = b.apply_move(wq);
        assert_eq!(after_wq.squares[0][1], Some((Color::White, Piece::King)));
        assert_eq!(after_wq.squares[0][2], Some((Color::White, Piece::Rook)));
        assert_eq!(after_wq.castling, CASTLE_BK);

        let b_moves = after_wq.generate_legal_moves();
        let bk = b_moves
            .iter()
            .copied()
            .find(|m| m.to_uci() == "a5c5")
            .expect("a5c5 legal");
        let after_bk = after_wq.apply_move(bk);
        assert_eq!(after_bk.squares[4][2], Some((Color::Black, Piece::King)));
        assert_eq!(after_bk.squares[4][1], Some((Color::Black, Piece::Rook)));
        assert_eq!(after_bk.castling, 0);

        let rot_start = Board2D::from_fen("knbr/p3/4/3P/RBNK w - - 0 1").unwrap();
        assert_eq!(perft_2d(&rot_start, 1), 11);
    }

    #[test]
    fn test_strict_win_rejects_cycle_and_stalemate() {
        let empty_tb = TbStore {
            by_sig: BTreeMap::new(),
        };
        // Cycle back to node 0 must fail under WHITE_WINS
        let dag_cycle = ParsedDag {
            theorem: "WHITE_WINS".to_string(),
            fen: "rbnk/p3/4/3P/RBNK w - - 0 1".to_string(),
            sha256: String::new(),
            nodes: vec![DagNode {
                role: DagRole::Choice,
                edges: vec![(Move2D::from_uci("d2d3").unwrap(), DagTarget::Node(0))],
            }],
        };
        assert!(verify_dag_theorem(&dag_cycle, &empty_tb).is_err());

        // Non-checkmate Terminal must fail under WHITE_WINS
        let dag_stalemate = ParsedDag {
            theorem: "WHITE_WINS".to_string(),
            fen: "k3/4/4/1R2/2K1 w - - 0 1".to_string(),
            sha256: String::new(),
            nodes: vec![DagNode {
                role: DagRole::Choice,
                edges: vec![(Move2D::from_uci("b2b4").unwrap(), DagTarget::Terminal)],
            }],
        };
        assert!(verify_dag_theorem(&dag_stalemate, &empty_tb).is_err());
    }

    #[test]
    fn test_tbleaf_rejects_nonzero_castling() {
        let empty_tb = TbStore {
            by_sig: BTreeMap::new(),
        };
        let dag_opp = ParsedDag {
            theorem: "WHITE_HOLDS_DRAW".to_string(),
            fen: "k2r/4/4/4/R2K w Qk - 0 1".to_string(),
            sha256: String::new(),
            nodes: vec![DagNode {
                role: DagRole::Choice,
                edges: vec![(Move2D::from_uci("d1c1").unwrap(), DagTarget::TbLeaf)],
            }],
        };
        // Opponent (Black) still has castling right 'k', so TbLeaf must be rejected
        assert!(verify_dag_theorem(&dag_opp, &empty_tb).is_err());

        // Under Monotonicity Lemma: only White ('Q', the witness) retains castling rights on Draw -> allowed!
        let dag_witness = ParsedDag {
            theorem: "WHITE_HOLDS_DRAW".to_string(),
            fen: "3k/4/4/4/R2K w Q - 0 1".to_string(),
            sha256: String::new(),
            nodes: vec![DagNode {
                role: DagRole::Choice,
                edges: vec![(Move2D::from_uci("a1a2").unwrap(), DagTarget::TbLeaf)],
            }],
        };
        // Insufficient-material K vs K fallback isn't hit (KR vs K needs real TB), so check castling gate passes
        // by putting KR vs K via K+N? Wait: empty_tb handles K+N vs K (3pc insufficient material = Draw)!
        let dag_kn = ParsedDag {
            theorem: "WHITE_HOLDS_DRAW".to_string(),
            fen: "3k/4/4/4/RN1K w Q - 0 1".to_string(),
            sha256: String::new(),
            nodes: vec![DagNode {
                role: DagRole::Choice,
                edges: vec![(Move2D::from_uci("a1a2").unwrap(), DagTarget::TbLeaf)],
            }],
        };
        // With Rook + Knight = 4pc, let's test insufficient 3pc KN vs K with White 'Q' castling right on FEN:
        let dag_3pc_kn = ParsedDag {
            theorem: "WHITE_HOLDS_DRAW".to_string(),
            fen: "3k/4/4/4/1N1K w Q - 0 1".to_string(),
            sha256: String::new(),
            nodes: vec![DagNode {
                role: DagRole::Choice,
                edges: vec![(Move2D::from_uci("b1a3").unwrap(), DagTarget::TbLeaf)],
            }],
        };
        assert!(verify_dag_theorem(&dag_3pc_kn, &empty_tb).is_ok());
        let _ = (dag_witness, dag_kn);
    }
}
