use anatomy::{
    solve_full_pawnless_tablebase, BoardKey, PawnlessSig, RetroOutcome, SolvedTable, TablebaseStats,
};
use board_core::types::sq_of;
use board_core::{Color, PieceKind, Variant};
use std::collections::HashMap;
use std::time::Instant;

use crate::bdd::{WDL_DONT_CARE, WDL_DRAW, WDL_LOSS, WDL_WIN};

#[derive(Debug, Clone)]
pub struct DenseWdlTable {
    pub variant: Variant,
    pub signature: String,
    pub stats: TablebaseStats,
    /// Radix sizes for tensor unfolding: `[2, n_sq, ..., n_sq]`.
    pub dims: Vec<usize>,
    /// Row-major dense WDL array indexed by `dims` (length = dims.iter().product()).
    pub tt_dense: Vec<u8>,
    /// Power-of-two padded dense WDL array of length `1 << bdd_num_bits` for ROBDD.
    pub bdd_dense: Vec<u8>,
    pub bdd_num_bits: u8,
    pub legal_states: usize,
    pub n_loss: usize,
    pub n_draw: usize,
    pub n_win: usize,
    pub raw_2bit_bytes: usize,
    pub shannon_h0_bits: f64,
    pub shannon_h0_bytes: usize,
    pub rle_bytes: usize,
}

#[derive(Debug, Clone)]
pub struct QuantizedTtCore {
    pub r_prev: usize,
    pub dim: usize,
    pub r_next: usize,
    pub q_data: Vec<i8>,
    pub scale: f32,
}

#[derive(Debug, Clone)]
pub struct TtRankResult {
    pub rank: usize,
    pub tt_core_bytes: usize,
    pub exception_count: usize,
    pub exception_rate: f64,
    pub exception_bytes: usize,
    pub total_bytes: usize,
    pub lossless_errors: usize,
    pub build_ms: f64,
}

#[derive(Debug, Clone)]
pub struct TtCompressionReport {
    pub best: TtRankResult,
    pub sweep: Vec<TtRankResult>,
    pub cores: Vec<QuantizedTtCore>,
    pub packed_exceptions: Vec<u32>,
}

fn outcome_to_wdl(o: RetroOutcome) -> u8 {
    match o {
        RetroOutcome::Win(_) => WDL_WIN,
        RetroOutcome::Draw => WDL_DRAW,
        RetroOutcome::Loss(_) => WDL_LOSS,
    }
}

fn compute_rle_bytes(data: &[u8]) -> usize {
    if data.is_empty() {
        return 0;
    }
    // Honest 2-byte/run RLE (splitting runs > 255 into chunks of <= 255).
    let mut runs = 0usize;
    let mut prev = data[0];
    let mut len = 1usize;
    for &b in &data[1..] {
        if b == prev && len < 255 {
            len += 1;
        } else {
            runs += 1;
            prev = b;
            len = 1;
        }
    }
    runs += 1;
    runs * 2
}

/// Enumerate the canonical full tensor grid `[side, p_0, ..., p_{k-1}]` for a solved pawnless tablebase.
pub fn build_dense_wdl_pawnless(
    variant: Variant,
    white_extra: &[PieceKind],
    black_extra: &[PieceKind],
    cache: &mut HashMap<PawnlessSig, SolvedTable>,
) -> DenseWdlTable {
    let stats = solve_full_pawnless_tablebase(variant, white_extra, black_extra, cache);
    let sig = PawnlessSig::from_slices(white_extra, black_extra);
    let solved = cache
        .get(&sig)
        .expect("SolvedTable must be populated in cache after solve_full_pawnless_tablebase");

    let cfg = variant.config();
    let n_sq = (cfg.width * cfg.height) as usize;
    let sq_bits = (n_sq.next_power_of_two().trailing_zeros()).max(1) as u8;

    let mut slot_specs: Vec<(Color, PieceKind)> = Vec::with_capacity(2 + white_extra.len() + black_extra.len());
    slot_specs.push((Color::White, PieceKind::King));
    for &pk in white_extra {
        slot_specs.push((Color::White, pk));
    }
    slot_specs.push((Color::Black, PieceKind::King));
    for &pk in black_extra {
        slot_specs.push((Color::Black, pk));
    }
    let k = slot_specs.len();
    assert!(k <= 5, "Pawnless dense enumeration supports up to 5 pieces");

    let mut sq_table = Vec::with_capacity(n_sq);
    for r in 0..cfg.height {
        for f in 0..cfg.width {
            sq_table.push(sq_of(f, r));
        }
    }

    let mut dims = Vec::with_capacity(1 + k);
    dims.push(2usize);
    for _ in 0..k {
        dims.push(n_sq);
    }
    let tt_len: usize = dims.iter().product();
    let mut tt_dense = vec![WDL_DONT_CARE; tt_len];

    let bdd_num_bits = 1u8 + (k as u8) * sq_bits;
    let mut bdd_dense = vec![WDL_DONT_CARE; 1usize << bdd_num_bits];

    // Recursive cartesian fill over piece slots avoids unused combinations of distinct-square checks.
    #[allow(clippy::too_many_arguments)]
    fn fill_slots(
        depth: usize,
        side: u8,
        tt_idx: usize,
        bdd_addr: usize,
        used_mask: u64,
        pieces: &mut [[u64; 6]; 2],
        slot_specs: &[(Color, PieceKind)],
        sq_table: &[u8],
        sq_bits: u8,
        solved: &SolvedTable,
        tt_dense: &mut [u8],
        bdd_dense: &mut [u8],
        counts: &mut [usize; 4],
    ) {
        let n_sq = sq_table.len();
        if depth == slot_specs.len() {
            let key = BoardKey {
                pieces: *pieces,
                side,
                castling: 0,
                ep: 255,
            };
            if let Some(&idx) = solved.state_to_idx.get(&key) {
                let wdl = outcome_to_wdl(solved.outcomes[idx]);
                tt_dense[tt_idx] = wdl;
                bdd_dense[bdd_addr] = wdl;
                counts[wdl as usize] += 1;
                counts[3] += 1;
            }
            return;
        }
        let (c, pk) = slot_specs[depth];
        let c_idx = c.index();
        let pk_idx = pk.index();
        for (c_sq, &sq) in sq_table.iter().enumerate() {
            let bit = 1u64 << sq;
            if (used_mask & bit) != 0 {
                continue;
            }
            pieces[c_idx][pk_idx] |= bit;
            fill_slots(
                depth + 1,
                side,
                tt_idx * n_sq + c_sq,
                (bdd_addr << sq_bits) | c_sq,
                used_mask | bit,
                pieces,
                slot_specs,
                sq_table,
                sq_bits,
                solved,
                tt_dense,
                bdd_dense,
                counts,
            );
            pieces[c_idx][pk_idx] &= !bit;
        }
    }

    let mut counts = [0usize; 4];
    for side in 0u8..2u8 {
        let mut pieces = [[0u64; 6]; 2];
        fill_slots(
            0,
            side,
            side as usize,
            side as usize,
            0u64,
            &mut pieces,
            &slot_specs,
            &sq_table,
            sq_bits,
            solved,
            &mut tt_dense,
            &mut bdd_dense,
            &mut counts,
        );
    }

    let n_loss = counts[WDL_LOSS as usize];
    let n_draw = counts[WDL_DRAW as usize];
    let n_win = counts[WDL_WIN as usize];
    let legal_states = counts[3];

    // Recompute distinct non-permuted unique legal states from dense vs solved tablebase.
    // Note: if identical pieces exist (e.g. KRRvsK), symmetric placements cover the same BoardKey
    // and each placement appears in the dense tensor (2x for duplicate pieces).
    let raw_2bit_bytes = (legal_states * 2 + 7) / 8;
    let mut shannon_h0_bits = 0.0f64;
    if legal_states > 0 {
        for &c in &[n_loss, n_draw, n_win] {
            if c > 0 {
                let p = c as f64 / legal_states as f64;
                shannon_h0_bits -= p * p.log2();
            }
        }
    }
    let shannon_h0_bytes = ((legal_states as f64) * shannon_h0_bits / 8.0).ceil() as usize;
    let rle_bytes = compute_rle_bytes(&tt_dense);

    DenseWdlTable {
        variant,
        signature: sig.label(),
        stats,
        dims,
        tt_dense,
        bdd_dense,
        bdd_num_bits,
        legal_states,
        n_loss,
        n_draw,
        n_win,
        raw_2bit_bytes,
        shannon_h0_bits,
        shannon_h0_bytes,
        rle_bytes,
    }
}

/// Classical cyclic Jacobi eigensolver for a real symmetric `n x n` matrix stored row-major.
/// Returns `(eigvals, eigvecs_row_major)` sorted in descending order of eigenvalues.
/// Column `j` of `eigvecs` corresponds to `eigvals[j]`.
pub fn jacobi_eigen_sym(n: usize, mat: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let mut a = mat.to_vec();
    let mut v = vec![0.0f64; n * n];
    for i in 0..n {
        v[i * n + i] = 1.0;
    }

    let max_sweeps = 60;
    for _ in 0..max_sweeps {
        let mut off_norm = 0.0f64;
        for p in 0..n {
            for q in (p + 1)..n {
                off_norm += a[p * n + q].abs();
            }
        }
        if off_norm < 1e-12 {
            break;
        }
        for p in 0..n {
            for q in (p + 1)..n {
                let apq = a[p * n + q];
                if apq.abs() < 1e-13 {
                    continue;
                }
                let app = a[p * n + p];
                let aqq = a[q * n + q];
                let tau = (aqq - app) / (2.0 * apq);
                let t = if tau >= 0.0 {
                    1.0 / (tau + (1.0 + tau * tau).sqrt())
                } else {
                    -1.0 / (-tau + (1.0 + tau * tau).sqrt())
                };
                let c = 1.0 / (1.0 + t * t).sqrt();
                let s = t * c;

                a[p * n + p] = app - t * apq;
                a[q * n + q] = aqq + t * apq;
                a[p * n + q] = 0.0;
                a[q * n + p] = 0.0;

                for r in 0..n {
                    if r == p || r == q {
                        continue;
                    }
                    let arp = a[r * n + p];
                    let arq = a[r * n + q];
                    let nrp = c * arp - s * arq;
                    let nrq = s * arp + c * arq;
                    a[r * n + p] = nrp;
                    a[p * n + r] = nrp;
                    a[r * n + q] = nrq;
                    a[q * n + r] = nrq;
                }
                for r in 0..n {
                    let vrp = v[r * n + p];
                    let vrq = v[r * n + q];
                    v[r * n + p] = c * vrp - s * vrq;
                    v[r * n + q] = s * vrp + c * vrq;
                }
            }
        }
    }

    let mut pairs: Vec<(f64, usize)> = (0..n).map(|i| (a[i * n + i], i)).collect();
    pairs.sort_by(|x, y| y.0.partial_cmp(&x.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut eigvals = vec![0.0f64; n];
    let mut eigvecs = vec![0.0f64; n * n];
    for (new_col, &(val, old_col)) in pairs.iter().enumerate() {
        eigvals[new_col] = val;
        for row in 0..n {
            eigvecs[row * n + new_col] = v[row * n + old_col];
        }
    }
    (eigvals, eigvecs)
}

#[inline]
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

/// Modified Gram-Schmidt orthonormalization on an `m x k` row-major matrix.
fn mgs_orthonormalize(m: usize, k: usize, mat: &mut [f64]) {
    for j in 0..k {
        for prev in 0..j {
            let mut dot = 0.0;
            for r in 0..m {
                dot += mat[r * k + prev] * mat[r * k + j];
            }
            for r in 0..m {
                mat[r * k + j] -= dot * mat[r * k + prev];
            }
        }
        let mut norm_sq = 0.0;
        for r in 0..m {
            let x = mat[r * k + j];
            norm_sq += x * x;
        }
        let norm = norm_sq.sqrt();
        if norm > 1e-12 {
            let inv = 1.0 / norm;
            for r in 0..m {
                mat[r * k + j] *= inv;
            }
        } else {
            // Canonical fallback vector orthogonal to previous columns.
            for r in 0..m {
                mat[r * k + j] = if r == (j % m) { 1.0 } else { 0.0 };
            }
            for prev in 0..j {
                let mut dot = 0.0;
                for r in 0..m {
                    dot += mat[r * k + prev] * mat[r * k + j];
                }
                for r in 0..m {
                    mat[r * k + j] -= dot * mat[r * k + prev];
                }
            }
            let mut n2 = 0.0;
            for r in 0..m {
                let x = mat[r * k + j];
                n2 += x * x;
            }
            let nn = n2.sqrt();
            if nn > 1e-12 {
                let inv = 1.0 / nn;
                for r in 0..m {
                    mat[r * k + j] *= inv;
                }
            }
        }
    }
}

/// Compute top-`target_rank` truncated left singular vectors `U (m x r)` and `U^T C (r x n)`
/// of row-major `C (m x n)` using exact Gram-Jacobi when `m <= 64`, else subspace iteration.
fn truncated_svd(m: usize, n: usize, c: &[f64], target_rank: usize) -> (usize, Vec<f64>, Vec<f64>) {
    let max_possible = m.min(n);
    let r = target_rank.min(max_possible).max(1);

    if m <= 64 {
        // Exact symmetric Gram matrix G = C C^T (m x m).
        let mut g = vec![0.0f64; m * m];
        for i in 0..m {
            let row_i = &c[i * n..(i + 1) * n];
            for j in i..m {
                let row_j = &c[j * n..(j + 1) * n];
                let mut s = 0.0;
                for k in 0..n {
                    s += row_i[k] * row_j[k];
                }
                g[i * m + j] = s;
                g[j * m + i] = s;
            }
        }
        let (_eigvals, eigvecs) = jacobi_eigen_sym(m, &g);
        let mut u = vec![0.0f64; m * r];
        for row in 0..m {
            for col in 0..r {
                u[row * r + col] = eigvecs[row * m + col];
            }
        }
        let mut next_c = vec![0.0f64; r * n];
        for col in 0..n {
            for k in 0..r {
                let mut acc = 0.0;
                for row in 0..m {
                    acc += u[row * r + k] * c[row * n + col];
                }
                next_c[k * n + col] = acc;
            }
        }
        return (r, u, next_c);
    }

    // Randomized Subspace Iteration (Halko-Martinsson-Tropp, q = 2).
    let k = (r + 8).min(max_possible);
    let mut rng = 0x517cc1b727220a95u64;
    let mut z = vec![0.0f64; n * k];
    for x in &mut z {
        let bits = splitmix64(&mut rng);
        *x = if (bits & 1) == 0 { 1.0 } else { -1.0 };
    }

    // Y = C * Z (m x k)
    let mut y = vec![0.0f64; m * k];
    let multiply_c = |z_in: &[f64], y_out: &mut [f64]| {
        y_out.fill(0.0);
        for row in 0..m {
            let c_row = &c[row * n..(row + 1) * n];
            let y_row = &mut y_out[row * k..(row + 1) * k];
            for col in 0..n {
                let v = c_row[col];
                if v == 0.0 {
                    continue;
                }
                let z_row = &z_in[col * k..(col + 1) * k];
                for t in 0..k {
                    y_row[t] += v * z_row[t];
                }
            }
        }
    };

    let multiply_ct = |y_in: &[f64], z_out: &mut [f64]| {
        z_out.fill(0.0);
        for row in 0..m {
            let c_row = &c[row * n..(row + 1) * n];
            let y_row = &y_in[row * k..(row + 1) * k];
            for col in 0..n {
                let v = c_row[col];
                if v == 0.0 {
                    continue;
                }
                let z_row = &mut z_out[col * k..(col + 1) * k];
                for t in 0..k {
                    z_row[t] += v * y_row[t];
                }
            }
        }
    };

    multiply_c(&z, &mut y);
    mgs_orthonormalize(m, k, &mut y);
    for _ in 0..2 {
        multiply_ct(&y, &mut z);
        mgs_orthonormalize(n, k, &mut z);
        multiply_c(&z, &mut y);
        mgs_orthonormalize(m, k, &mut y);
    }

    // B = Y^T * C (k x n)
    let mut b = vec![0.0f64; k * n];
    for row in 0..m {
        let c_row = &c[row * n..(row + 1) * n];
        let y_row = &y[row * k..(row + 1) * k];
        for col in 0..n {
            let v = c_row[col];
            if v == 0.0 {
                continue;
            }
            for t in 0..k {
                b[t * n + col] += y_row[t] * v;
            }
        }
    }

    // Small Gram G = B B^T (k x k)
    let mut g = vec![0.0f64; k * k];
    for i in 0..k {
        let bi = &b[i * n..(i + 1) * n];
        for j in i..k {
            let bj = &b[j * n..(j + 1) * n];
            let mut s = 0.0;
            for col in 0..n {
                s += bi[col] * bj[col];
            }
            g[i * k + j] = s;
            g[j * k + i] = s;
        }
    }
    let (_eigvals, ub) = jacobi_eigen_sym(k, &g);

    // U = Y * Ub[:, 0..r] (m x r)
    let mut u = vec![0.0f64; m * r];
    for row in 0..m {
        let y_row = &y[row * k..(row + 1) * k];
        let u_row = &mut u[row * r..(row + 1) * r];
        for t in 0..r {
            let mut acc = 0.0;
            for s in 0..k {
                acc += y_row[s] * ub[s * k + t];
            }
            u_row[t] = acc;
        }
    }

    // next_c = Ub[:, 0..r]^T * B (r x n)
    let mut next_c = vec![0.0f64; r * n];
    for t in 0..r {
        for col in 0..n {
            let mut acc = 0.0;
            for s in 0..k {
                acc += ub[s * k + t] * b[s * n + col];
            }
            next_c[t * n + col] = acc;
        }
    }

    (r, u, next_c)
}

fn quantize_core(r_prev: usize, dim: usize, r_next: usize, data: &[f64]) -> QuantizedTtCore {
    let max_abs = data.iter().fold(0.0f64, |m, &x| m.max(x.abs()));
    let scale = if max_abs > 1e-12 {
        (max_abs / 127.0) as f32
    } else {
        1.0f32
    };
    let inv = 1.0 / (scale as f64);
    let q_data = data
        .iter()
        .map(|&x| (x * inv).round().clamp(-127.0, 127.0) as i8)
        .collect();
    QuantizedTtCore {
        r_prev,
        dim,
        r_next,
        q_data,
        scale,
    }
}

fn build_tt_cores_quantized(table: &DenseWdlTable, max_rank: usize) -> Vec<QuantizedTtCore> {
    let dims = &table.dims;
    let d = dims.len();
    let mut cur: Vec<f64> = table
        .tt_dense
        .iter()
        .map(|&v| match v {
            WDL_LOSS => -1.0,
            WDL_WIN => 1.0,
            _ => 0.0,
        })
        .collect();

    let mut cores = Vec::with_capacity(d);
    let mut r_prev = 1usize;
    for mode in 0..(d - 1) {
        let dim = dims[mode];
        let rows = r_prev * dim;
        let cols = cur.len() / rows;
        let (r_next, u, next_c) = truncated_svd(rows, cols, &cur, max_rank);
        cores.push(quantize_core(r_prev, dim, r_next, &u));
        cur = next_c;
        r_prev = r_next;
    }
    cores.push(quantize_core(r_prev, dims[d - 1], 1, &cur));
    cores
}

fn reconstruct_tt_dense(cores: &[QuantizedTtCore]) -> Vec<f64> {
    let mut cur = vec![1.0f64];
    let mut prefixes = 1usize;
    let mut r_prev = 1usize;

    for core in cores {
        let dim = core.dim;
        let r_next = core.r_next;
        let scale = core.scale as f64;
        let next_prefixes = prefixes * dim;
        let mut next = vec![0.0f64; next_prefixes * r_next];

        for p in 0..prefixes {
            let cur_row = &cur[p * r_prev..(p + 1) * r_prev];
            for s in 0..dim {
                let dst = &mut next[(p * dim + s) * r_next..(p * dim + s + 1) * r_next];
                for i in 0..r_prev {
                    let c_val = cur_row[i];
                    if c_val == 0.0 {
                        continue;
                    }
                    let core_offset = (i * dim + s) * r_next;
                    for j in 0..r_next {
                        dst[j] += c_val * (core.q_data[core_offset + j] as f64) * scale;
                    }
                }
            }
        }
        cur = next;
        prefixes = next_prefixes;
        r_prev = r_next;
    }
    cur
}

#[inline]
pub fn classify_tt_scalar(val: f64) -> u8 {
    if val < -0.5 {
        WDL_LOSS
    } else if val > 0.5 {
        WDL_WIN
    } else {
        WDL_DRAW
    }
}

/// Lookup WDL using sorted `packed_exceptions` (`(idx << 2) | wdl`) falling back to `reconstructed[idx]`.
#[inline]
pub fn eval_tt_with_exceptions(idx: usize, reconstructed: &[f64], packed_exceptions: &[u32]) -> u8 {
    let target_key = (idx as u32) << 2;
    if let Ok(pos) = packed_exceptions.binary_search_by_key(&target_key, |&entry| entry & !0b11u32) {
        return (packed_exceptions[pos] & 0b11u32) as u8;
    }
    classify_tt_scalar(reconstructed[idx])
}

/// Sweep TT-SVD ranks on `table`, choosing the rank minimizing `tt_core_bytes + exception_bytes`
/// while verifying 100% lossless accuracy (`lossless_errors == 0`) over all legal states.
pub fn compress_wdl_tt_retro(table: &DenseWdlTable, ranks: &[usize]) -> TtCompressionReport {
    let mut sweep = Vec::with_capacity(ranks.len());
    let mut best_bundle: Option<(TtRankResult, Vec<QuantizedTtCore>, Vec<u32>)> = None;

    for &rank in ranks {
        let t0 = Instant::now();
        let cores = build_tt_cores_quantized(table, rank);
        let reconstructed = reconstruct_tt_dense(&cores);

        let tt_core_bytes: usize = cores.iter().map(|c| c.q_data.len() + 4).sum();
        let mut packed_exceptions = Vec::new();
        for (idx, &true_wdl) in table.tt_dense.iter().enumerate() {
            if true_wdl == WDL_DONT_CARE {
                continue;
            }
            if classify_tt_scalar(reconstructed[idx]) != true_wdl {
                packed_exceptions.push(((idx as u32) << 2) | (true_wdl as u32));
            }
        }

        // Verify 100% lossless exactness via Exception Table lookup + TT fallback.
        let mut lossless_errors = 0usize;
        for (idx, &true_wdl) in table.tt_dense.iter().enumerate() {
            if true_wdl == WDL_DONT_CARE {
                continue;
            }
            if eval_tt_with_exceptions(idx, &reconstructed, &packed_exceptions) != true_wdl {
                lossless_errors += 1;
            }
        }

        let exception_count = packed_exceptions.len();
        let exception_bytes = exception_count * 4;
        let exception_rate = if table.legal_states > 0 {
            exception_count as f64 / table.legal_states as f64
        } else {
            0.0
        };
        let result = TtRankResult {
            rank,
            tt_core_bytes,
            exception_count,
            exception_rate,
            exception_bytes,
            total_bytes: tt_core_bytes + exception_bytes,
            lossless_errors,
            build_ms: t0.elapsed().as_secs_f64() * 1000.0,
        };
        sweep.push(result.clone());

        let replace = match &best_bundle {
            None => true,
            Some((prev, _, _)) => result.total_bytes < prev.total_bytes,
        };
        if replace {
            best_bundle = Some((result, cores, packed_exceptions));
        }
    }

    let (best, cores, packed_exceptions) = best_bundle.expect("At least one rank required");
    TtCompressionReport {
        best,
        sweep,
        cores,
        packed_exceptions,
    }
}
