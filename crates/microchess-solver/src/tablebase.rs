use anatomy::RetroOutcome;
use board_core::types::{file_of, rank_of, sq_of};
use board_core::{Board, Color, Move, PieceKind, Variant};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::hash::{BuildHasher, Hasher};
use std::time::Instant;

#[derive(Clone, Default)]
pub struct FxBuildHasher;

impl BuildHasher for FxBuildHasher {
    type Hasher = FxHasher;

    #[inline]
    fn build_hasher(&self) -> Self::Hasher {
        FxHasher(0)
    }
}

pub struct FxHasher(u64);

impl Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        const K: u64 = 0x517c_c1b7_2722_0a95;
        let mut h = self.0;
        let mut i = 0;
        while i + 8 <= bytes.len() {
            let v = u64::from_ne_bytes(bytes[i..i + 8].try_into().unwrap());
            h = (h.rotate_left(5) ^ v).wrapping_mul(K);
            i += 8;
        }
        if i + 4 <= bytes.len() {
            let v = u32::from_ne_bytes(bytes[i..i + 4].try_into().unwrap()) as u64;
            h = (h.rotate_left(5) ^ v).wrapping_mul(K);
            i += 4;
        }
        while i < bytes.len() {
            h = (h.rotate_left(5) ^ (bytes[i] as u64)).wrapping_mul(K);
            i += 1;
        }
        self.0 = h;
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.0 = (self.0.rotate_left(5) ^ (i as u64)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

const N_SQ: usize = 20; // 4x5 board

/// `[P, N, B, R, Q]` counts for one side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SideMat(pub [u8; 5]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MatSig {
    pub w: SideMat,
    pub b: SideMat,
}

impl MatSig {
    pub fn from_board(board: &Board) -> Self {
        let mut w = [0u8; 5];
        let mut b = [0u8; 5];
        for i in 0..5 {
            w[i] = board.pieces[0][i].count_ones() as u8;
            b[i] = board.pieces[1][i].count_ones() as u8;
        }
        Self {
            w: SideMat(w),
            b: SideMat(b),
        }
    }

    pub fn canonical(self) -> (Self, bool) {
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

    pub fn extra_pieces(self) -> u8 {
        self.w.0.iter().sum::<u8>() + self.b.0.iter().sum::<u8>()
    }

    pub fn pawn_count(self) -> u8 {
        self.w.0[0] + self.b.0[0]
    }

    pub fn label(self) -> String {
        fn fmt_side(arr: [u8; 5]) -> String {
            let mut s = String::from("K");
            let chars = [(4, 'Q'), (3, 'R'), (2, 'B'), (1, 'N'), (0, 'P')];
            for (idx, ch) in chars {
                for _ in 0..arr[idx] {
                    s.push(ch);
                }
            }
            s
        }
        format!("{}vs{}", fmt_side(self.w.0), fmt_side(self.b.0))
    }

    /// Fixed sorted list of non-king slots `(Color, PieceKind)`. Identical consecutive entries
    /// stay adjacent so identical extra squares can be ordered deterministically.
    pub fn extra_slots(self) -> Vec<(Color, PieceKind)> {
        let mut slots = Vec::with_capacity(self.extra_pieces() as usize);
        let order = [
            PieceKind::Queen,
            PieceKind::Rook,
            PieceKind::Bishop,
            PieceKind::Knight,
            PieceKind::Pawn,
        ];
        for (color, mat) in [(Color::White, self.w.0), (Color::Black, self.b.0)] {
            for pk in order {
                for _ in 0..mat[pk.index()] {
                    slots.push((color, pk));
                }
            }
        }
        slots
    }
}

#[inline]
fn to_compact(sq: u8) -> usize {
    (rank_of(sq) as usize) * 4 + (file_of(sq) as usize)
}

#[inline]
fn from_compact(c: usize) -> u8 {
    sq_of((c % 4) as u8, (c / 4) as u8)
}

#[inline]
fn mirror_compact(c: usize) -> usize {
    let f = c % 4;
    let r = c / 4;
    (4 - r) * 4 + f
}

#[inline]
fn king_adj(c1: usize, c2: usize) -> bool {
    let df = (c1 % 4) as i32 - (c2 % 4) as i32;
    let dr = (c1 / 4) as i32 - (c2 / 4) as i32;
    df.abs() <= 1 && dr.abs() <= 1
}

#[inline]
fn encode_outcome(o: RetroOutcome) -> u8 {
    match o {
        RetroOutcome::Draw => 1,
        RetroOutcome::Win(d) => 2 + (d.min(125) as u8),
        RetroOutcome::Loss(d) => 128 + (d.min(127) as u8),
    }
}

#[inline]
fn decode_outcome(v: u8) -> Option<RetroOutcome> {
    match v {
        0 => None,
        1 => Some(RetroOutcome::Draw),
        2..=127 => Some(RetroOutcome::Win((v - 2) as u16)),
        128..=255 => Some(RetroOutcome::Loss((v - 128) as u16)),
    }
}

pub struct StratumTable {
    pub sig: MatSig,
    pub slots: Vec<(Color, PieceKind)>,
    pub dup01: bool,
    pub dup12: bool,
    pub data: Vec<u8>,
    pub legal_count: usize,
    pub win_count: usize,
    pub draw_count: usize,
    pub loss_count: usize,
    pub max_dtm: u16,
    pub consistency_errors: usize,
}

impl StratumTable {
    #[inline]
    pub fn pack_dense_idx(
        side: u8,
        wk: usize,
        bk: usize,
        e: &[usize],
        dup01: bool,
        dup12: bool,
    ) -> usize {
        match e.len() {
            1 => (((side as usize) * N_SQ + wk) * N_SQ + bk) * N_SQ + e[0],
            2 => {
                let (s0, s1) = if dup01 && e[0] > e[1] {
                    (e[1], e[0])
                } else {
                    (e[0], e[1])
                };
                ((((side as usize) * N_SQ + wk) * N_SQ + bk) * N_SQ + s0) * N_SQ + s1
            }
            3 => {
                let (mut s0, mut s1, mut s2) = (e[0], e[1], e[2]);
                if dup01 && s0 > s1 {
                    std::mem::swap(&mut s0, &mut s1);
                }
                if dup12 && s1 > s2 {
                    std::mem::swap(&mut s1, &mut s2);
                }
                if dup01 && s0 > s1 {
                    std::mem::swap(&mut s0, &mut s1);
                }
                ((((((side as usize) * N_SQ + wk) * N_SQ + bk) * N_SQ + s0) * N_SQ + s1) * N_SQ)
                    + s2
            }
            _ => unreachable!("Supports 1..=3 extra pieces"),
        }
    }

    pub fn decode_board(&self, dense_idx: usize) -> Board {
        let mut x = dense_idx;
        let mut e = [0usize; 3];
        let k = self.slots.len();
        for i in (0..k).rev() {
            e[i] = x % N_SQ;
            x /= N_SQ;
        }
        let bk = x % N_SQ;
        x /= N_SQ;
        let wk = x % N_SQ;
        let side = (x / N_SQ) as u8;

        let mut b = Board::empty(Variant::Microchess4x5);
        b.side = if side == 0 { Color::White } else { Color::Black };
        b.put_piece(Color::White, PieceKind::King, from_compact(wk));
        b.put_piece(Color::Black, PieceKind::King, from_compact(bk));
        for (i, &(c, pk)) in self.slots.iter().enumerate() {
            b.put_piece(c, pk, from_compact(e[i]));
        }
        b.recompute_hash();
        b
    }

    pub fn encode_board(&self, board: &Board, flipped: bool) -> usize {
        let mut wk = to_compact(board.king_sq(Color::White).unwrap());
        let mut bk = to_compact(board.king_sq(Color::Black).unwrap());
        if flipped {
            let tmp = mirror_compact(wk);
            wk = mirror_compact(bk);
            bk = tmp;
        }
        let side = if flipped {
            board.side.opposite().index() as u8
        } else {
            board.side.index() as u8
        };

        let mut e = [0usize; 3];
        let mut idx = 0usize;
        let order = [
            PieceKind::Queen,
            PieceKind::Rook,
            PieceKind::Bishop,
            PieceKind::Knight,
            PieceKind::Pawn,
        ];
        let color_pair = if flipped {
            [Color::Black, Color::White]
        } else {
            [Color::White, Color::Black]
        };
        for orig_c in color_pair {
            for pk in order {
                let mut bb = board.pieces[orig_c.index()][pk.index()];
                while bb != 0 {
                    let sq = bb.trailing_zeros() as u8;
                    bb &= bb - 1;
                    let mut c = to_compact(sq);
                    if flipped {
                        c = mirror_compact(c);
                    }
                    e[idx] = c;
                    idx += 1;
                }
            }
        }
        Self::pack_dense_idx(side, wk, bk, &e[..self.slots.len()], self.dup01, self.dup12)
    }

    pub fn save_to_cache(&self, cache_dir: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        if self.consistency_errors != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Refusing to cache stratum with consistency errors",
            ));
        }
        std::fs::create_dir_all(cache_dir)?;
        let label = self.sig.label();
        let final_path = cache_dir.join(format!("{}.tb", label));
        let tmp_path = cache_dir.join(format!("{}.tb.tmp", label));
        let mut f = std::fs::File::create(&tmp_path)?;
        f.write_all(b"MTB1")?;
        f.write_all(&(self.legal_count as u64).to_le_bytes())?;
        f.write_all(&(self.win_count as u64).to_le_bytes())?;
        f.write_all(&(self.draw_count as u64).to_le_bytes())?;
        f.write_all(&(self.loss_count as u64).to_le_bytes())?;
        f.write_all(&self.max_dtm.to_le_bytes())?;
        f.write_all(&self.data)?;
        f.flush()?;
        drop(f);
        let _ = std::fs::remove_file(&final_path);
        std::fs::rename(&tmp_path, &final_path)?;
        Ok(())
    }

    pub fn load_from_cache(sig: MatSig, cache_dir: &std::path::Path) -> Option<Self> {
        let slots = sig.extra_slots();
        let k = slots.len();
        let dup01 = k >= 2 && slots[0] == slots[1];
        let dup12 = k == 3 && slots[1] == slots[2];
        let mut expected_dense = 2usize;
        for _ in 0..(2 + k) {
            expected_dense *= N_SQ;
        }
        let path = cache_dir.join(format!("{}.tb", sig.label()));
        let bytes = std::fs::read(&path).ok()?;
        if bytes.len() != 38 + expected_dense || &bytes[0..4] != b"MTB1" {
            return None;
        }
        let read_u64 = |off: usize| -> usize {
            u64::from_le_bytes(bytes[off..off + 8].try_into().unwrap()) as usize
        };
        let legal_count = read_u64(4);
        let win_count = read_u64(12);
        let draw_count = read_u64(20);
        let loss_count = read_u64(28);
        let max_dtm = u16::from_le_bytes(bytes[36..38].try_into().unwrap());
        let data = bytes[38..].to_vec();
        Some(Self {
            sig,
            slots,
            dup01,
            dup12,
            data,
            legal_count,
            win_count,
            draw_count,
            loss_count,
            max_dtm,
            consistency_errors: 0,
        })
    }
}

#[derive(Debug, Clone)]
pub struct TbBuildStats {
    pub strata_count: usize,
    pub total_legal_states: usize,
    pub total_bytes: usize,
    pub max_dtm: u16,
    pub consistency_errors: usize,
    pub wall_ms: f64,
}

pub struct MicroTablebase {
    pub tables: HashMap<MatSig, StratumTable, FxBuildHasher>,
}

impl MicroTablebase {
    pub fn empty() -> Self {
        Self {
            tables: HashMap::with_hasher(FxBuildHasher),
        }
    }

    #[inline]
    pub fn probe(&self, board: &Board) -> Option<RetroOutcome> {
        if board.castling != 0 {
            return None;
        }
        self.probe_raw_ignore_castling(board)
    }

    #[inline]
    pub fn probe_raw_ignore_castling(&self, board: &Board) -> Option<RetroOutcome> {
        let total = board.total_pieces();
        if total <= 2 || board.is_insufficient_material() {
            return Some(RetroOutcome::Draw);
        }
        if total > 5 {
            return None;
        }
        let raw_sig = MatSig::from_board(board);
        let (canon_sig, flipped) = raw_sig.canonical();
        let st = self.tables.get(&canon_sig)?;
        let dense_idx = st.encode_board(board, flipped);
        decode_outcome(st.data[dense_idx])
    }

    /// Optimal deterministic move inside solved `<=5`-piece TB.
    pub fn best_move(&self, board: &mut Board) -> Option<(Move, RetroOutcome)> {
        let cur = self.probe(board)?;
        let mut legal = Vec::with_capacity(48);
        board.generate_legal_moves(&mut legal);
        if legal.is_empty() {
            return None;
        }
        let mut best: Option<(Move, RetroOutcome, u64)> = None;
        for &mv in &legal {
            let undo = board.make_move(mv);
            let c_out_opt = self.probe(board);
            board.unmake_move(mv, undo);
            let Some(c_out) = c_out_opt else {
                continue;
            };

            let rank_key: u64 = match (cur, c_out) {
                (RetroOutcome::Win(_), RetroOutcome::Loss(d)) => d as u64,
                (RetroOutcome::Win(_), RetroOutcome::Draw) => 10_000,
                (RetroOutcome::Win(_), RetroOutcome::Win(d)) => 20_000 + d as u64,
                (RetroOutcome::Draw, RetroOutcome::Loss(d)) => d as u64,
                (RetroOutcome::Draw, RetroOutcome::Draw) => {
                    let simp = if mv.is_capture() || mv.promo().is_some() { 0 } else { 1 };
                    10_000 + simp
                }
                (RetroOutcome::Draw, RetroOutcome::Win(d)) => 30_000 - (d as u64).min(1000),
                (RetroOutcome::Loss(_), RetroOutcome::Loss(d)) => d as u64,
                (RetroOutcome::Loss(_), RetroOutcome::Draw) => 10_000,
                (RetroOutcome::Loss(_), RetroOutcome::Win(d)) => 25_000 - (d as u64).min(1000),
            };

            let better = match best {
                None => true,
                Some((_, _, bk)) => rank_key < bk,
            };
            if better {
                best = Some((mv, c_out, rank_key));
            }
        }
        best.map(|(mv, o, _)| (mv, o))
    }

    pub fn build_up_to(max_pieces: u8) -> (Self, TbBuildStats) {
        let t0 = Instant::now();
        let mut tb = Self::empty();
        let max_extra = max_pieces.saturating_sub(2).min(2);

        let all_sigs = enumerate_canonical_signatures(max_extra);
        let mut total_legal = 0usize;
        let mut total_bytes = 0usize;
        let mut max_dtm = 0u16;
        let mut consistency_errors = 0usize;

        for extra in 1..=max_extra {
            for pawns in 0..=extra {
                let layer_sigs: Vec<MatSig> = all_sigs
                    .iter()
                    .copied()
                    .filter(|s| s.extra_pieces() == extra && s.pawn_count() == pawns)
                    .collect();
                if layer_sigs.is_empty() {
                    continue;
                }

                let solved_layer: Vec<(MatSig, StratumTable)> = std::thread::scope(|scope| {
                    let tb_ref = &tb;
                    let mut handles = Vec::with_capacity(layer_sigs.len());
                    for sig in layer_sigs {
                        handles.push(scope.spawn(move || (sig, solve_single_stratum(sig, tb_ref))));
                    }
                    handles.into_iter().map(|h| h.join().unwrap()).collect()
                });

                for (sig, st) in solved_layer {
                    total_legal += st.legal_count;
                    total_bytes += st.data.len();
                    if st.max_dtm > max_dtm {
                        max_dtm = st.max_dtm;
                    }
                    consistency_errors += st.consistency_errors;
                    tb.tables.insert(sig, st);
                }
            }
        }

        let stats = TbBuildStats {
            strata_count: tb.tables.len(),
            total_legal_states: total_legal,
            total_bytes,
            max_dtm,
            consistency_errors,
            wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
        };
        (tb, stats)
    }

    pub fn build_up_to_4_pieces() -> (Self, TbBuildStats) {
        Self::build_up_to(4)
    }

    /// Build the 10 core pawnless 5-piece Microchess 4x5 strata (`6.4 MB` dense each, `64 MB` total)
    /// directly atop the already-solved 4-piece TB in bounded 4-thread batches.
    pub fn add_5pc_core_pawnless(&mut self) -> TbBuildStats {
        let t0 = Instant::now();
        // [P, N, B, R, Q]
        let specs: [([u8; 5], [u8; 5]); 10] = [
            ([0, 0, 1, 1, 0], [0, 0, 0, 1, 0]), // KRB vs KR
            ([0, 1, 0, 1, 0], [0, 0, 0, 1, 0]), // KRN vs KR
            ([0, 1, 1, 0, 0], [0, 0, 0, 1, 0]), // KBN vs KR
            ([0, 0, 1, 1, 0], [0, 0, 1, 0, 0]), // KRB vs KB
            ([0, 1, 0, 1, 0], [0, 0, 1, 0, 0]), // KRN vs KB
            ([0, 1, 1, 0, 0], [0, 0, 1, 0, 0]), // KBN vs KB
            ([0, 0, 1, 1, 0], [0, 1, 0, 0, 0]), // KRB vs KN
            ([0, 1, 0, 1, 0], [0, 1, 0, 0, 0]), // KRN vs KN
            ([0, 1, 1, 0, 0], [0, 1, 0, 0, 0]), // KBN vs KN
            ([0, 1, 1, 1, 0], [0, 0, 0, 0, 0]), // KRBN vs K
        ];
        let sigs: Vec<MatSig> = specs
            .iter()
            .map(|&(w, b)| MatSig {
                w: SideMat(w),
                b: SideMat(b),
            })
            .collect();

        let mut total_legal = 0usize;
        let mut total_bytes = 0usize;
        let mut max_dtm = 0u16;
        let mut consistency_errors = 0usize;

        // Solve in batches of 4 concurrent threads to keep peak temporary CSR RAM < 1.2 GB.
        for chunk in sigs.chunks(4) {
            let solved_batch: Vec<(MatSig, StratumTable)> = std::thread::scope(|scope| {
                let tb_ref: &MicroTablebase = self;
                let mut handles = Vec::with_capacity(chunk.len());
                for &sig in chunk {
                    handles.push(scope.spawn(move || (sig, solve_single_stratum(sig, tb_ref))));
                }
                handles.into_iter().map(|h| h.join().unwrap()).collect()
            });
            for (sig, st) in solved_batch {
                total_legal += st.legal_count;
                total_bytes += st.data.len();
                if st.max_dtm > max_dtm {
                    max_dtm = st.max_dtm;
                }
                consistency_errors += st.consistency_errors;
                self.tables.insert(sig, st);
            }
        }

        TbBuildStats {
            strata_count: specs.len(),
            total_legal_states: total_legal,
            total_bytes,
            max_dtm,
            consistency_errors,
            wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
        }
    }

    pub fn load_or_solve_5pc_strata(
        &mut self,
        sigs: &[MatSig],
        cache_dir: &std::path::Path,
    ) -> TbBuildStats {
        let t0 = Instant::now();
        let mut total_legal = 0usize;
        let mut total_bytes = 0usize;
        let mut max_dtm = 0u16;
        let mut consistency_errors = 0usize;
        let mut loaded_count = 0usize;
        let mut pending: Vec<MatSig> = Vec::new();

        for &raw_sig in sigs {
            let (sig, _) = raw_sig.canonical();
            if let Some(st) = self.tables.get(&sig) {
                total_legal += st.legal_count;
                total_bytes += st.data.len();
                if st.max_dtm > max_dtm {
                    max_dtm = st.max_dtm;
                }
                consistency_errors += st.consistency_errors;
                loaded_count += 1;
                continue;
            }
            if let Some(st) = StratumTable::load_from_cache(sig, cache_dir) {
                total_legal += st.legal_count;
                total_bytes += st.data.len();
                if st.max_dtm > max_dtm {
                    max_dtm = st.max_dtm;
                }
                consistency_errors += st.consistency_errors;
                self.tables.insert(sig, st);
                loaded_count += 1;
            } else {
                pending.push(sig);
            }
        }

        for chunk in pending.chunks(4) {
            let solved_batch: Vec<(MatSig, StratumTable)> = std::thread::scope(|scope| {
                let tb_ref: &MicroTablebase = self;
                let mut handles = Vec::with_capacity(chunk.len());
                for &sig in chunk {
                    handles.push(scope.spawn(move || (sig, solve_single_stratum(sig, tb_ref))));
                }
                handles.into_iter().map(|h| h.join().unwrap()).collect()
            });
            for (sig, st) in solved_batch {
                assert_eq!(
                    st.consistency_errors, 0,
                    "TB stratum {} failed self-consistency verification ({} errors)",
                    sig.label(),
                    st.consistency_errors
                );
                let _ = st.save_to_cache(cache_dir);
                total_legal += st.legal_count;
                total_bytes += st.data.len();
                if st.max_dtm > max_dtm {
                    max_dtm = st.max_dtm;
                }
                consistency_errors += st.consistency_errors;
                self.tables.insert(sig, st);
                loaded_count += 1;
            }
        }

        TbBuildStats {
            strata_count: loaded_count,
            total_legal_states: total_legal,
            total_bytes,
            max_dtm,
            consistency_errors,
            wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
        }
    }

    /// Build or disk-load the 31-stratum 5-piece Microchess 4x5 closure:
    /// Layer A (23 canonical pawnless promotion targets/core) followed by
    /// Layer B (8 key 1-pawn strata whose quiet promotions land inside Layer A).
    pub fn add_5pc_microchess_suite(&mut self, cache_dir: &std::path::Path) -> TbBuildStats {
        use std::collections::HashSet;
        let t0 = Instant::now();
        // [P, N, B, R, Q]
        let core_pawnless: [([u8; 5], [u8; 5]); 10] = [
            ([0, 0, 1, 1, 0], [0, 0, 0, 1, 0]), // KRB vs KR
            ([0, 1, 0, 1, 0], [0, 0, 0, 1, 0]), // KRN vs KR
            ([0, 1, 1, 0, 0], [0, 0, 0, 1, 0]), // KBN vs KR
            ([0, 0, 1, 1, 0], [0, 0, 1, 0, 0]), // KRB vs KB
            ([0, 1, 0, 1, 0], [0, 0, 1, 0, 0]), // KRN vs KB
            ([0, 1, 1, 0, 0], [0, 0, 1, 0, 0]), // KBN vs KB
            ([0, 0, 1, 1, 0], [0, 1, 0, 0, 0]), // KRB vs KN
            ([0, 1, 0, 1, 0], [0, 1, 0, 0, 0]), // KRN vs KN
            ([0, 1, 1, 0, 0], [0, 1, 0, 0, 0]), // KBN vs KN
            ([0, 1, 1, 1, 0], [0, 0, 0, 0, 0]), // KRBN vs K
        ];
        let pawn_1_specs: [([u8; 5], [u8; 5]); 8] = [
            ([1, 0, 0, 1, 0], [0, 0, 0, 1, 0]), // KRP vs KR
            ([1, 0, 1, 0, 0], [0, 0, 0, 1, 0]), // KBP vs KR
            ([1, 1, 0, 0, 0], [0, 0, 0, 1, 0]), // KNP vs KR
            ([1, 0, 0, 1, 0], [0, 0, 1, 0, 0]), // KRP vs KB
            ([1, 0, 0, 1, 0], [0, 1, 0, 0, 0]), // KRP vs KN
            ([0, 0, 1, 1, 0], [1, 0, 0, 0, 0]), // KRB vs KP
            ([0, 1, 0, 1, 0], [1, 0, 0, 0, 0]), // KRN vs KP
            ([0, 1, 1, 0, 0], [1, 0, 0, 0, 0]), // KBN vs KP
        ];

        let mut seen_a = HashSet::new();
        let mut layer_a = Vec::new();
        for &(w, b) in &core_pawnless {
            let (canon, _) = (MatSig {
                w: SideMat(w),
                b: SideMat(b),
            })
            .canonical();
            if seen_a.insert(canon) {
                layer_a.push(canon);
            }
        }
        for &(w, b) in &pawn_1_specs {
            if w[0] > 0 {
                for promo in 1..=4 {
                    let mut nw = w;
                    nw[0] -= 1;
                    nw[promo] += 1;
                    let (canon, _) = (MatSig {
                        w: SideMat(nw),
                        b: SideMat(b),
                    })
                    .canonical();
                    if seen_a.insert(canon) {
                        layer_a.push(canon);
                    }
                }
            }
            if b[0] > 0 {
                for promo in 1..=4 {
                    let mut nb = b;
                    nb[0] -= 1;
                    nb[promo] += 1;
                    let (canon, _) = (MatSig {
                        w: SideMat(w),
                        b: SideMat(nb),
                    })
                    .canonical();
                    if seen_a.insert(canon) {
                        layer_a.push(canon);
                    }
                }
            }
        }

        let mut seen_b = HashSet::new();
        let mut layer_b = Vec::new();
        for &(w, b) in &pawn_1_specs {
            let (canon, _) = (MatSig {
                w: SideMat(w),
                b: SideMat(b),
            })
            .canonical();
            if seen_b.insert(canon) {
                layer_b.push(canon);
            }
        }

        let sa = self.load_or_solve_5pc_strata(&layer_a, cache_dir);
        let sb = self.load_or_solve_5pc_strata(&layer_b, cache_dir);

        TbBuildStats {
            strata_count: sa.strata_count + sb.strata_count,
            total_legal_states: sa.total_legal_states + sb.total_legal_states,
            total_bytes: sa.total_bytes + sb.total_bytes,
            max_dtm: sa.max_dtm.max(sb.max_dtm),
            consistency_errors: sa.consistency_errors + sb.consistency_errors,
            wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
        }
    }

    /// Build or disk-load the complete 73-stratum reachable 5-piece closure for Microchess 4x5
    /// in strict dependency order: layer_0 (46 0-pawn) -> layer_1 (24 1-pawn) -> layer_2 (3 2-pawn).
    pub fn add_5pc_complete_microchess(&mut self, cache_dir: &std::path::Path) -> TbBuildStats {
        let t0 = Instant::now();
        let (layer_0, layer_1, layer_2) = enumerate_reachable_microchess_5pc_layers();
        let s0 = self.load_or_solve_5pc_strata(&layer_0, cache_dir);
        let s1 = self.load_or_solve_5pc_strata(&layer_1, cache_dir);
        let s2 = self.load_or_solve_5pc_strata(&layer_2, cache_dir);

        TbBuildStats {
            strata_count: s0.strata_count + s1.strata_count + s2.strata_count,
            total_legal_states: s0.total_legal_states + s1.total_legal_states + s2.total_legal_states,
            total_bytes: s0.total_bytes + s1.total_bytes + s2.total_bytes,
            max_dtm: s0.max_dtm.max(s1.max_dtm).max(s2.max_dtm),
            consistency_errors: s0.consistency_errors + s1.consistency_errors + s2.consistency_errors,
            wall_ms: t0.elapsed().as_secs_f64() * 1000.0,
        }
    }

    /// Barcha yuklangan/qurilgan stratalarni (2–5 dona) kesh katalogiga `.tb` fayllar sifatida saqlaydi.
    pub fn save_all_to_cache(&self, cache_dir: &std::path::Path) -> std::io::Result<usize> {
        let mut saved = 0usize;
        for table in self.tables.values() {
            table.save_to_cache(cache_dir)?;
            saved += 1;
        }
        Ok(saved)
    }
}

/// Enumerate all reachable canonical 5-piece Microchess 4x5 strata (`rbnk/p3/4/3P/RBNK`),
/// partitioned by pawn count into `(layer_0: 46, layer_1: 24, layer_2: 3)`.
pub fn enumerate_reachable_microchess_5pc_layers() -> (Vec<MatSig>, Vec<MatSig>, Vec<MatSig>) {
    use std::collections::HashSet;
    let mut sides: Vec<SideMat> = Vec::new();
    for p in 0..=1u8 {
        for q in 0..=1u8 {
            for r in 0..=2u8 {
                for b in 0..=2u8 {
                    for n in 0..=2u8 {
                        let promo_used = q
                            + r.saturating_sub(1)
                            + b.saturating_sub(1)
                            + n.saturating_sub(1);
                        let total = p + n + b + r + q;
                        if promo_used <= 1 - p && total <= 3 {
                            sides.push(SideMat([p, n, b, r, q]));
                        }
                    }
                }
            }
        }
    }

    let mut seen = HashSet::new();
    let mut layer_0 = Vec::new();
    let mut layer_1 = Vec::new();
    let mut layer_2 = Vec::new();
    for &w in &sides {
        for &b in &sides {
            if w < b {
                continue;
            }
            let sig = MatSig { w, b };
            if sig.extra_pieces() != 3 {
                continue;
            }
            let (canon, _) = sig.canonical();
            if !seen.insert(canon) {
                continue;
            }
            match canon.pawn_count() {
                0 => layer_0.push(canon),
                1 => layer_1.push(canon),
                2 => layer_2.push(canon),
                _ => unreachable!("At most 2 pawns in reachable 5pc Microchess"),
            }
        }
    }
    assert_eq!(layer_0.len(), 46, "Expected 46 0-pawn 5pc strata");
    assert_eq!(layer_1.len(), 24, "Expected 24 1-pawn 5pc strata");
    assert_eq!(layer_2.len(), 3, "Expected 3 2-pawn 5pc strata");
    (layer_0, layer_1, layer_2)
}

fn enumerate_canonical_signatures(max_extra: u8) -> Vec<MatSig> {
    let mut sides: Vec<SideMat> = Vec::new();
    sides.push(SideMat([0; 5]));
    for p1 in 0..5 {
        let mut a = [0u8; 5];
        a[p1] = 1;
        sides.push(SideMat(a));
    }
    if max_extra >= 2 {
        for p1 in 0..5 {
            for p2 in p1..5 {
                let mut a = [0u8; 5];
                a[p1] += 1;
                a[p2] += 1;
                sides.push(SideMat(a));
            }
        }
    }

    let mut sigs = Vec::new();
    for &w in &sides {
        for &b in &sides {
            if w < b {
                continue;
            }
            let s = MatSig { w, b };
            let ex = s.extra_pieces();
            if ex >= 1 && ex <= max_extra {
                sigs.push(s);
            }
        }
    }
    sigs
}

fn solve_single_stratum(sig: MatSig, lower_tb: &MicroTablebase) -> StratumTable {
    let slots = sig.extra_slots();
    let k = slots.len();
    assert!((1..=3).contains(&k));
    let dup01 = k >= 2 && slots[0] == slots[1];
    let dup12 = k == 3 && slots[1] == slots[2];
    let n_dense = match k {
        1 => 2 * N_SQ * N_SQ * N_SQ,
        2 => 2 * N_SQ * N_SQ * N_SQ * N_SQ,
        3 => 2 * N_SQ * N_SQ * N_SQ * N_SQ * N_SQ,
        _ => unreachable!(),
    };

    let mut dense_to_legal = vec![-1i32; n_dense];
    let mut legal_dense: Vec<u32> = Vec::with_capacity(n_dense / 3);

    for side in 0u8..2u8 {
        let side_c = if side == 0 { Color::White } else { Color::Black };
        for wk in 0..N_SQ {
            let wk_sq = from_compact(wk);
            let wk_bit = 1u64 << wk_sq;
            for bk in 0..N_SQ {
                if king_adj(wk, bk) {
                    continue;
                }
                let bk_sq = from_compact(bk);
                let u2 = wk_bit | (1u64 << bk_sq);
                let (c0, p0) = slots[0];
                for e0 in 0..N_SQ {
                    if p0 == PieceKind::Pawn && (e0 / 4 == 0 || e0 / 4 == 4) {
                        continue;
                    }
                    let e0_sq = from_compact(e0);
                    let e0_bit = 1u64 << e0_sq;
                    if (u2 & e0_bit) != 0 {
                        continue;
                    }
                    if k == 1 {
                        let mut b = Board::empty(Variant::Microchess4x5);
                        b.side = side_c;
                        b.put_piece(Color::White, PieceKind::King, wk_sq);
                        b.put_piece(Color::Black, PieceKind::King, bk_sq);
                        b.put_piece(c0, p0, e0_sq);
                        if !b.is_in_check(side_c.opposite()) {
                            let d_idx =
                                StratumTable::pack_dense_idx(side, wk, bk, &[e0], false, false);
                            let id = legal_dense.len() as i32;
                            dense_to_legal[d_idx] = id;
                            legal_dense.push(d_idx as u32);
                        }
                    } else {
                        let u3 = u2 | e0_bit;
                        let (c1, p1) = slots[1];
                        let e1_start = if dup01 { e0 + 1 } else { 0 };
                        for e1 in e1_start..N_SQ {
                            if p1 == PieceKind::Pawn && (e1 / 4 == 0 || e1 / 4 == 4) {
                                continue;
                            }
                            let e1_sq = from_compact(e1);
                            let e1_bit = 1u64 << e1_sq;
                            if (u3 & e1_bit) != 0 {
                                continue;
                            }
                            if k == 2 {
                                let mut b = Board::empty(Variant::Microchess4x5);
                                b.side = side_c;
                                b.put_piece(Color::White, PieceKind::King, wk_sq);
                                b.put_piece(Color::Black, PieceKind::King, bk_sq);
                                b.put_piece(c0, p0, e0_sq);
                                b.put_piece(c1, p1, e1_sq);
                                if !b.is_in_check(side_c.opposite()) {
                                    let d_idx = StratumTable::pack_dense_idx(
                                        side,
                                        wk,
                                        bk,
                                        &[e0, e1],
                                        dup01,
                                        false,
                                    );
                                    let id = legal_dense.len() as i32;
                                    dense_to_legal[d_idx] = id;
                                    legal_dense.push(d_idx as u32);
                                }
                            } else {
                                // k == 3 (may have identical pair dup01 or dup12)
                                let u4 = u3 | e1_bit;
                                let (c2, p2) = slots[2];
                                let e2_start = if dup12 { e1 + 1 } else { 0 };
                                for e2 in e2_start..N_SQ {
                                    if p2 == PieceKind::Pawn && (e2 / 4 == 0 || e2 / 4 == 4) {
                                        continue;
                                    }
                                    let e2_sq = from_compact(e2);
                                    let e2_bit = 1u64 << e2_sq;
                                    if (u4 & e2_bit) != 0 {
                                        continue;
                                    }
                                    let mut b = Board::empty(Variant::Microchess4x5);
                                    b.side = side_c;
                                    b.put_piece(Color::White, PieceKind::King, wk_sq);
                                    b.put_piece(Color::Black, PieceKind::King, bk_sq);
                                    b.put_piece(c0, p0, e0_sq);
                                    b.put_piece(c1, p1, e1_sq);
                                    b.put_piece(c2, p2, e2_sq);
                                    if !b.is_in_check(side_c.opposite()) {
                                        let d_idx = StratumTable::pack_dense_idx(
                                            side,
                                            wk,
                                            bk,
                                            &[e0, e1, e2],
                                            dup01,
                                            dup12,
                                        );
                                        let id = legal_dense.len() as i32;
                                        dense_to_legal[d_idx] = id;
                                        legal_dense.push(d_idx as u32);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let n_legal = legal_dense.len();
    let template = StratumTable {
        sig,
        slots: slots.clone(),
        dup01,
        dup12,
        data: Vec::new(),
        legal_count: n_legal,
        win_count: 0,
        draw_count: 0,
        loss_count: 0,
        max_dtm: 0,
        consistency_errors: 0,
    };

    let mut outcomes = vec![RetroOutcome::Draw; n_legal];
    let mut finalized = vec![false; n_legal];
    let mut rem_int_deg = vec![0u16; n_legal];
    let mut best_ext_win = vec![u16::MAX; n_legal];
    let mut worst_ext_loss = vec![0u16; n_legal];
    let mut worst_int_loss = vec![0u16; n_legal];
    let mut has_ext_draw = vec![false; n_legal];
    let mut heap: BinaryHeap<Reverse<(u16, bool, u32)>> = BinaryHeap::new();

    // Build flat CSR reverse adjacency (`rev_offsets`, `rev_parents`) with ZERO per-node Vecs!
    let mut edge_pairs: Vec<(u32, u32)> = Vec::with_capacity(n_legal * 8);
    let mut rev_counts = vec![0u32; n_legal];

    let mut legal_buf = Vec::with_capacity(48);
    for u in 0..n_legal {
        let mut b = template.decode_board(legal_dense[u] as usize);
        if b.is_insufficient_material() {
            outcomes[u] = RetroOutcome::Draw;
            finalized[u] = true;
            continue;
        }
        b.generate_legal_moves(&mut legal_buf);
        if legal_buf.is_empty() {
            if b.is_in_check(b.side) {
                outcomes[u] = RetroOutcome::Loss(0);
                heap.push(Reverse((0u16, false, u as u32)));
            } else {
                outcomes[u] = RetroOutcome::Draw;
                finalized[u] = true;
            }
            continue;
        }

        for &mv in &legal_buf {
            let undo = b.make_move(mv);
            if mv.is_capture() || mv.promo().is_some() || b.is_insufficient_material() {
                let c_out = lower_tb.probe(&b).unwrap_or_else(|| {
                    panic!(
                        "Missing lower TB stratum for {} (child {}) while solving {}",
                        MatSig::from_board(&b).canonical().0.label(),
                        MatSig::from_board(&b).label(),
                        sig.label()
                    )
                });
                match c_out {
                    RetroOutcome::Loss(d) => {
                        if d < best_ext_win[u] {
                            best_ext_win[u] = d;
                        }
                    }
                    RetroOutcome::Win(d) => {
                        if d > worst_ext_loss[u] {
                            worst_ext_loss[u] = d;
                        }
                    }
                    RetroOutcome::Draw => {
                        has_ext_draw[u] = true;
                    }
                }
            } else {
                let v_dense = template.encode_board(&b, false);
                let v = dense_to_legal[v_dense];
                debug_assert!(v >= 0, "Internal child missing in stratum {}", sig.label());
                let vu = v as u32;
                edge_pairs.push((vu, u as u32));
                rev_counts[vu as usize] += 1;
                rem_int_deg[u] += 1;
            }
            b.unmake_move(mv, undo);
        }

        if best_ext_win[u] < u16::MAX {
            heap.push(Reverse((best_ext_win[u] + 1, true, u as u32)));
        }
        if rem_int_deg[u] == 0 && !has_ext_draw[u] && best_ext_win[u] == u16::MAX {
            heap.push(Reverse((worst_ext_loss[u] + 1, false, u as u32)));
        }
    }

    let mut rev_offsets = vec![0usize; n_legal + 1];
    for v in 0..n_legal {
        rev_offsets[v + 1] = rev_offsets[v] + rev_counts[v] as usize;
    }
    let mut rev_cursor = rev_offsets[..n_legal].to_vec();
    let mut rev_parents = vec![0u32; edge_pairs.len()];
    for (v, u) in edge_pairs {
        let pos = rev_cursor[v as usize];
        rev_parents[pos] = u;
        rev_cursor[v as usize] += 1;
    }

    // Exact Dijkstra min-DTM retrograde propagation
    while let Some(Reverse((d, is_win, u_u32))) = heap.pop() {
        let u = u_u32 as usize;
        if finalized[u] {
            continue;
        }
        finalized[u] = true;
        outcomes[u] = if is_win {
            RetroOutcome::Win(d)
        } else {
            RetroOutcome::Loss(d)
        };

        let start = rev_offsets[u];
        let end = rev_offsets[u + 1];
        for &p_u32 in &rev_parents[start..end] {
            let p = p_u32 as usize;
            if finalized[p] {
                continue;
            }
            if is_win {
                rem_int_deg[p] -= 1;
                if d > worst_int_loss[p] {
                    worst_int_loss[p] = d;
                }
                if rem_int_deg[p] == 0 && !has_ext_draw[p] && best_ext_win[p] == u16::MAX {
                    let ld = worst_int_loss[p].max(worst_ext_loss[p]) + 1;
                    heap.push(Reverse((ld, false, p_u32)));
                }
            } else {
                heap.push(Reverse((d + 1, true, p_u32)));
            }
        }
    }

    let mut data = vec![0u8; n_dense];
    let mut win_count = 0usize;
    let mut draw_count = 0usize;
    let mut loss_count = 0usize;
    let mut max_dtm = 0u16;
    for u in 0..n_legal {
        let o = outcomes[u];
        data[legal_dense[u] as usize] = encode_outcome(o);
        match o {
            RetroOutcome::Win(d) => {
                win_count += 1;
                if d > max_dtm {
                    max_dtm = d;
                }
            }
            RetroOutcome::Draw => draw_count += 1,
            RetroOutcome::Loss(d) => {
                loss_count += 1;
                if d > max_dtm {
                    max_dtm = d;
                }
            }
        }
    }

    // Exhaustive 100% self-consistency verification pass
    let mut consistency_errors = 0usize;
    for u in 0..n_legal {
        let mut b = template.decode_board(legal_dense[u] as usize);
        let o = outcomes[u];
        if b.is_insufficient_material() {
            if o != RetroOutcome::Draw {
                consistency_errors += 1;
            }
            continue;
        }
        b.generate_legal_moves(&mut legal_buf);
        if legal_buf.is_empty() {
            let expected = if b.is_in_check(b.side) {
                RetroOutcome::Loss(0)
            } else {
                RetroOutcome::Draw
            };
            if o != expected {
                consistency_errors += 1;
            }
            continue;
        }

        let mut min_child_loss: Option<u16> = None;
        let mut max_child_win: Option<u16> = None;
        let mut has_draw = false;
        let mut has_non_win = false;

        for &mv in &legal_buf {
            let undo = b.make_move(mv);
            let co = if mv.is_capture() || mv.promo().is_some() || b.is_insufficient_material() {
                lower_tb.probe(&b)
            } else {
                let vd = template.encode_board(&b, false);
                let vi = dense_to_legal[vd];
                if vi >= 0 {
                    Some(outcomes[vi as usize])
                } else {
                    None
                }
            };
            b.unmake_move(mv, undo);

            match co {
                None => consistency_errors += 1,
                Some(RetroOutcome::Loss(d)) => {
                    has_non_win = true;
                    min_child_loss = Some(min_child_loss.map_or(d, |m| m.min(d)));
                }
                Some(RetroOutcome::Draw) => {
                    has_non_win = true;
                    has_draw = true;
                }
                Some(RetroOutcome::Win(d)) => {
                    max_child_win = Some(max_child_win.map_or(d, |m| m.max(d)));
                }
            }
        }

        match o {
            RetroOutcome::Win(du) => {
                if min_child_loss != Some(du - 1) {
                    consistency_errors += 1;
                }
            }
            RetroOutcome::Loss(du) => {
                if has_non_win || max_child_win != Some(du - 1) {
                    consistency_errors += 1;
                }
            }
            RetroOutcome::Draw => {
                if min_child_loss.is_some() || !has_draw {
                    consistency_errors += 1;
                }
            }
        }
    }

    StratumTable {
        sig,
        slots,
        dup01,
        dup12,
        data,
        legal_count: n_legal,
        win_count,
        draw_count,
        loss_count,
        max_dtm,
        consistency_errors,
    }
}
