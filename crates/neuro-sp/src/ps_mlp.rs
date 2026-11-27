use anatomy::{RetroOutcome, StateGraph};
use board_core::types::{file_of, rank_of, sq_of};
use board_core::{Board, Color, PieceKind};
use proof_core::{ProofPrior, SolveGoal};
use std::time::Instant;

pub const FEAT_DIM: usize = 24;
const H1: usize = 48;
const H2: usize = 24;
const OUT_DIM: usize = 2;
const CAP_LOG: f32 = 8.0;

#[inline]
fn chebyshev(a: u8, b: u8) -> i32 {
    let df = (file_of(a) as i32 - file_of(b) as i32).abs();
    let dr = (rank_of(a) as i32 - rank_of(b) as i32).abs();
    df.max(dr)
}

#[inline]
fn manhattan(a: u8, b: u8) -> i32 {
    let df = (file_of(a) as i32 - file_of(b) as i32).abs();
    let dr = (rank_of(a) as i32 - rank_of(b) as i32).abs();
    df + dr
}

/// Pure bitboard + local-attack feature extractor (`FEAT_DIM = 24`), zero `generate_legal_moves` calls
/// so live `PS-dfpn` inference executes in ~250 ns per node.
pub fn extract_proof_features(board: &Board, goal: SolveGoal) -> [f32; FEAT_DIM] {
    let mut x = [0.0f32; FEAT_DIM];
    let prover = match goal {
        SolveGoal::ForceWin { attacker } => attacker,
        SolveGoal::ForceAtLeastDraw { defender } => defender,
    };
    let opp = prover.opposite();
    let cfg = board.config();
    let w = cfg.width as i32;
    let h = cfg.height as i32;
    let area = (w * h).max(1) as f32;
    let max_dim = (w.max(h) - 1).max(1) as f32;

    let mut prover_mat = 0.0f32;
    let mut opp_mat = 0.0f32;
    let weights = [1.0f32, 3.0, 3.0, 5.0, 9.0];
    for i in 0..5 {
        let pc = board.pieces[prover.index()][i].count_ones() as f32;
        let oc = board.pieces[opp.index()][i].count_ones() as f32;
        x[i] = pc / 8.0;
        x[5 + i] = oc / 8.0;
        prover_mat += pc * weights[i];
        opp_mat += oc * weights[i];
    }
    x[10] = ((prover_mat - opp_mat) / 15.0).clamp(-1.0, 1.0);
    x[11] = (board.total_pieces() as f32) / area;
    x[12] = if goal.is_or_node(board.side) { 1.0 } else { -1.0 };

    if let (Some(pk), Some(ok)) = (board.king_sq(prover), board.king_sq(opp)) {
        let pf = file_of(pk) as i32;
        let pr = rank_of(pk) as i32;
        let of = file_of(ok) as i32;
        let or = rank_of(ok) as i32;
        let max_edge = ((w.min(h) - 1) / 2).max(1) as f32;

        let opp_edge = of.min(w - 1 - of).min(or).min(h - 1 - or);
        let opp_corner = [of + or, (w - 1 - of) + or, of + (h - 1 - or), (w - 1 - of) + (h - 1 - or)]
            .into_iter()
            .min()
            .unwrap_or(0);
        x[13] = 1.0 - (opp_edge as f32) / max_edge;
        x[14] = 1.0 - (opp_corner as f32) / ((w + h - 2).max(1) as f32);

        let prv_edge = pf.min(w - 1 - pf).min(pr).min(h - 1 - pr);
        x[15] = 1.0 - (prv_edge as f32) / max_edge;

        // Prover heavy/minor piece hanging signal (attacked by opponent and undefended by prover)
        let mut any_hanging = 0.0f32;
        let mut my_non_king = (board.occ[prover.index()]) & !(1u64 << pk);
        while my_non_king != 0 {
            let sq = my_non_king.trailing_zeros() as u8;
            my_non_king &= my_non_king - 1;
            if board.is_square_attacked(sq, opp) && !board.is_square_attacked(sq, prover) {
                any_hanging = 1.0;
                break;
            }
        }
        x[16] = any_hanging;

        x[17] = 1.0 - (chebyshev(pk, ok) as f32) / max_dim;
        x[18] = 1.0 - (manhattan(pk, ok) as f32) / ((w + h - 2).max(1) as f32);

        // Local safe-square proxy around opponent king (movegen-free)
        let mut safe_king_sqs = 0u32;
        let opp_occ = board.occ[opp.index()];
        for dr in -1..=1 {
            for df in -1..=1 {
                if df == 0 && dr == 0 {
                    continue;
                }
                let nf = of + df;
                let nr = or + dr;
                if nf >= 0 && nf < w && nr >= 0 && nr < h {
                    let nsq = sq_of(nf as u8, nr as u8);
                    if ((opp_occ >> nsq) & 1) == 0 && !board.is_square_attacked(nsq, prover) {
                        safe_king_sqs += 1;
                    }
                }
            }
        }
        x[21] = (safe_king_sqs as f32) / 8.0;

        // Prover heavy-piece confinement box around opponent king
        let mut heavy = board.pieces[prover.index()][PieceKind::Rook.index()]
            | board.pieces[prover.index()][PieceKind::Queen.index()];
        let mut best_box = area;
        while heavy != 0 {
            let sq = heavy.trailing_zeros() as u8;
            heavy &= heavy - 1;
            let rf = file_of(sq) as i32;
            let rr = rank_of(sq) as i32;
            let bw = if rf < of {
                w - 1 - rf
            } else if rf > of {
                rf
            } else {
                w
            };
            let bh = if rr < or {
                h - 1 - rr
            } else if rr > or {
                rr
            } else {
                h
            };
            let b_area = (bw * bh) as f32;
            if b_area < best_box {
                best_box = b_area;
            }
        }
        x[22] = best_box / area;
    }

    x[19] = if board.is_in_check(prover) { 1.0 } else { 0.0 };
    x[20] = if board.is_in_check(opp) { 1.0 } else { 0.0 };

    let max_pawn_adv = |c: Color| -> f32 {
        let mut pawns = board.pieces[c.index()][PieceKind::Pawn.index()];
        let mut best = 0.0f32;
        let denom = (h - 1).max(1) as f32;
        while pawns != 0 {
            let sq = pawns.trailing_zeros() as u8;
            pawns &= pawns - 1;
            let r = rank_of(sq) as i32;
            let adv = match c {
                Color::White => (r as f32) / denom,
                Color::Black => ((h - 1 - r) as f32) / denom,
            };
            if adv > best {
                best = adv;
            }
        }
        best
    };
    x[23] = max_pawn_adv(prover) - max_pawn_adv(opp);

    x
}

#[derive(Debug, Clone)]
pub struct ProofSample {
    pub features: [f32; FEAT_DIM],
    pub target_log_pn: f32,
    pub target_log_dn: f32,
}

pub fn build_training_samples_from_graph(
    graph: &StateGraph,
    retro: &[RetroOutcome],
    c_tree: &[u64],
    goal: SolveGoal,
    max_samples: usize,
) -> Vec<ProofSample> {
    let stride = (graph.states.len() / max_samples.max(1)).max(1);
    let mut out = Vec::with_capacity(graph.states.len().min(max_samples));

    for idx in (0..graph.states.len()).step_by(stride) {
        if out.len() >= max_samples {
            break;
        }
        let b = &graph.states[idx];
        let o = retro[idx];
        let c_val = c_tree[idx];
        let c_log = if c_val == u64::MAX {
            CAP_LOG
        } else {
            ((1.0 + c_val as f32).log2()).min(CAP_LOG)
        };

        let (y_pn, y_dn) = match goal {
            SolveGoal::ForceWin { attacker } => match o {
                RetroOutcome::Win(_) if b.side == attacker => (c_log, CAP_LOG),
                RetroOutcome::Loss(_) if b.side != attacker => (c_log, CAP_LOG),
                RetroOutcome::Loss(_) if b.side == attacker => (CAP_LOG, c_log),
                RetroOutcome::Win(_) if b.side != attacker => (CAP_LOG, c_log),
                RetroOutcome::Draw => (CAP_LOG, 1.5),
                _ => (CAP_LOG, CAP_LOG),
            },
            SolveGoal::ForceAtLeastDraw { defender } => match o {
                RetroOutcome::Draw => (1.5, CAP_LOG),
                RetroOutcome::Win(_) if b.side == defender => (c_log, CAP_LOG),
                RetroOutcome::Loss(_) if b.side != defender => (c_log, CAP_LOG),
                RetroOutcome::Loss(_) | RetroOutcome::Win(_) => (CAP_LOG, c_log),
            },
        };

        out.push(ProofSample {
            features: extract_proof_features(b, goal),
            target_log_pn: y_pn,
            target_log_dn: y_dn,
        });
    }
    out
}

#[inline]
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[inline]
fn rand_uniform_sym(state: &mut u64, scale: f32) -> f32 {
    let u = ((splitmix64(state) >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
    ((u as f32) * 2.0 - 1.0) * scale
}

/// Compact pure-Rust `24 -> 48 -> 24 -> 2` MLP trained with Adam to predict `log2(1 + C_tree)`.
#[derive(Debug, Clone)]
pub struct ProofSizeMlp {
    pub w1: Vec<f32>, // H1 * FEAT_DIM
    pub b1: Vec<f32>, // H1
    pub w2: Vec<f32>, // H2 * H1
    pub b2: Vec<f32>, // H2
    pub w3: Vec<f32>, // OUT_DIM * H2
    pub b3: Vec<f32>, // OUT_DIM
}

#[derive(Debug, Clone)]
pub struct MlpEvalMetrics {
    pub n: usize,
    pub mse: f32,
    pub mae_pn: f32,
    pub mae_dn: f32,
    pub r2_pn: f32,
    pub r2_dn: f32,
}

impl ProofSizeMlp {
    pub fn new_random(seed: u64) -> Self {
        let mut rng = seed ^ 0xA5A5_5A5A_1234_5678;
        let s1 = (6.0f32 / (FEAT_DIM + H1) as f32).sqrt();
        let s2 = (6.0f32 / (H1 + H2) as f32).sqrt();
        let s3 = (6.0f32 / (H2 + OUT_DIM) as f32).sqrt();

        let w1 = (0..H1 * FEAT_DIM).map(|_| rand_uniform_sym(&mut rng, s1)).collect();
        let b1 = vec![0.0f32; H1];
        let w2 = (0..H2 * H1).map(|_| rand_uniform_sym(&mut rng, s2)).collect();
        let b2 = vec![0.0f32; H2];
        let w3 = (0..OUT_DIM * H2).map(|_| rand_uniform_sym(&mut rng, s3)).collect();
        let b3 = vec![3.5f32; OUT_DIM];

        Self {
            w1,
            b1,
            w2,
            b2,
            w3,
            b3,
        }
    }

    /// Zero-allocation stack-only forward pass (~250 ns).
    #[inline]
    pub fn forward(&self, x: &[f32; FEAT_DIM]) -> [f32; OUT_DIM] {
        let mut h1 = [0.0f32; H1];
        for i in 0..H1 {
            let mut s = self.b1[i];
            let off = i * FEAT_DIM;
            for j in 0..FEAT_DIM {
                s += self.w1[off + j] * x[j];
            }
            h1[i] = if s > 0.0 { s } else { 0.0 };
        }

        let mut h2 = [0.0f32; H2];
        for i in 0..H2 {
            let mut s = self.b2[i];
            let off = i * H1;
            for j in 0..H1 {
                s += self.w2[off + j] * h1[j];
            }
            h2[i] = if s > 0.0 { s } else { 0.0 };
        }

        let mut out = [0.0f32; OUT_DIM];
        for i in 0..OUT_DIM {
            let mut s = self.b3[i];
            let off = i * H2;
            for j in 0..H2 {
                s += self.w3[off + j] * h2[j];
            }
            out[i] = s;
        }
        out
    }

    pub fn train(samples: &[ProofSample], epochs: usize, lr: f32, seed: u64) -> Self {
        let mut net = Self::new_random(seed);
        if samples.is_empty() {
            return net;
        }

        let mut m_w1 = vec![0.0f32; net.w1.len()];
        let mut v_w1 = vec![0.0f32; net.w1.len()];
        let mut m_b1 = vec![0.0f32; net.b1.len()];
        let mut v_b1 = vec![0.0f32; net.b1.len()];
        let mut m_w2 = vec![0.0f32; net.w2.len()];
        let mut v_w2 = vec![0.0f32; net.w2.len()];
        let mut m_b2 = vec![0.0f32; net.b2.len()];
        let mut v_b2 = vec![0.0f32; net.b2.len()];
        let mut m_w3 = vec![0.0f32; net.w3.len()];
        let mut v_w3 = vec![0.0f32; net.w3.len()];
        let mut m_b3 = vec![0.0f32; net.b3.len()];
        let mut v_b3 = vec![0.0f32; net.b3.len()];

        let mut gw1 = vec![0.0f32; net.w1.len()];
        let mut gb1 = vec![0.0f32; net.b1.len()];
        let mut gw2 = vec![0.0f32; net.w2.len()];
        let mut gb2 = vec![0.0f32; net.b2.len()];
        let mut gw3 = vec![0.0f32; net.w3.len()];
        let mut gb3 = vec![0.0f32; net.b3.len()];

        let mut order: Vec<usize> = (0..samples.len()).collect();
        let mut rng = seed ^ 0xDEAD_BEEF_CAFE_BABE;
        let batch_size = 32usize;
        let mut step = 0i32;

        let beta1 = 0.9f32;
        let beta2 = 0.999f32;
        let eps = 1e-8f32;

        let adam_step = |param: &mut [f32], grad: &[f32], m: &mut [f32], v: &mut [f32], b1t: f32, b2t: f32, inv_bs: f32| {
            let bc1 = 1.0 - b1t;
            let bc2 = 1.0 - b2t;
            for idx in 0..param.len() {
                let g = grad[idx] * inv_bs;
                m[idx] = beta1 * m[idx] + (1.0 - beta1) * g;
                v[idx] = beta2 * v[idx] + (1.0 - beta2) * g * g;
                let mh = m[idx] / bc1;
                let vh = v[idx] / bc2;
                param[idx] -= lr * mh / (vh.sqrt() + eps);
            }
        };

        for _ in 0..epochs {
            // Fisher-Yates shuffle
            for i in (1..order.len()).rev() {
                let j = (splitmix64(&mut rng) as usize) % (i + 1);
                order.swap(i, j);
            }

            for chunk in order.chunks(batch_size) {
                gw1.fill(0.0);
                gb1.fill(0.0);
                gw2.fill(0.0);
                gb2.fill(0.0);
                gw3.fill(0.0);
                gb3.fill(0.0);

                for &idx in chunk {
                    let s = &samples[idx];
                    let x = &s.features;

                    let mut z1 = [0.0f32; H1];
                    let mut h1 = [0.0f32; H1];
                    for i in 0..H1 {
                        let mut sum = net.b1[i];
                        let off = i * FEAT_DIM;
                        for j in 0..FEAT_DIM {
                            sum += net.w1[off + j] * x[j];
                        }
                        z1[i] = sum;
                        h1[i] = if sum > 0.0 { sum } else { 0.0 };
                    }

                    let mut z2 = [0.0f32; H2];
                    let mut h2 = [0.0f32; H2];
                    for i in 0..H2 {
                        let mut sum = net.b2[i];
                        let off = i * H1;
                        for j in 0..H1 {
                            sum += net.w2[off + j] * h1[j];
                        }
                        z2[i] = sum;
                        h2[i] = if sum > 0.0 { sum } else { 0.0 };
                    }

                    let mut out = [0.0f32; OUT_DIM];
                    for i in 0..OUT_DIM {
                        let mut sum = net.b3[i];
                        let off = i * H2;
                        for j in 0..H2 {
                            sum += net.w3[off + j] * h2[j];
                        }
                        out[i] = sum;
                    }

                    let d_out = [out[0] - s.target_log_pn, out[1] - s.target_log_dn];

                    let mut d_h2 = [0.0f32; H2];
                    for i in 0..OUT_DIM {
                        let go = d_out[i];
                        gb3[i] += go;
                        let off = i * H2;
                        for j in 0..H2 {
                            gw3[off + j] += go * h2[j];
                            d_h2[j] += net.w3[off + j] * go;
                        }
                    }

                    let mut d_h1 = [0.0f32; H1];
                    for i in 0..H2 {
                        if z2[i] <= 0.0 {
                            continue;
                        }
                        let go = d_h2[i];
                        gb2[i] += go;
                        let off = i * H1;
                        for j in 0..H1 {
                            gw2[off + j] += go * h1[j];
                            d_h1[j] += net.w2[off + j] * go;
                        }
                    }

                    for i in 0..H1 {
                        if z1[i] <= 0.0 {
                            continue;
                        }
                        let go = d_h1[i];
                        gb1[i] += go;
                        let off = i * FEAT_DIM;
                        for j in 0..FEAT_DIM {
                            gw1[off + j] += go * x[j];
                        }
                    }
                }

                step += 1;
                let b1t = beta1.powi(step);
                let b2t = beta2.powi(step);
                let inv_bs = 1.0 / (chunk.len() as f32);

                adam_step(&mut net.w1, &gw1, &mut m_w1, &mut v_w1, b1t, b2t, inv_bs);
                adam_step(&mut net.b1, &gb1, &mut m_b1, &mut v_b1, b1t, b2t, inv_bs);
                adam_step(&mut net.w2, &gw2, &mut m_w2, &mut v_w2, b1t, b2t, inv_bs);
                adam_step(&mut net.b2, &gb2, &mut m_b2, &mut v_b2, b1t, b2t, inv_bs);
                adam_step(&mut net.w3, &gw3, &mut m_w3, &mut v_w3, b1t, b2t, inv_bs);
                adam_step(&mut net.b3, &gb3, &mut m_b3, &mut v_b3, b1t, b2t, inv_bs);
            }
        }
        net
    }
}

pub fn evaluate_mlp(mlp: &ProofSizeMlp, samples: &[ProofSample]) -> MlpEvalMetrics {
    let n = samples.len();
    if n == 0 {
        return MlpEvalMetrics {
            n: 0,
            mse: 0.0,
            mae_pn: 0.0,
            mae_dn: 0.0,
            r2_pn: 0.0,
            r2_dn: 0.0,
        };
    }

    let mut sum_pn = 0.0f64;
    let mut sum_dn = 0.0f64;
    for s in samples {
        sum_pn += s.target_log_pn as f64;
        sum_dn += s.target_log_dn as f64;
    }
    let mean_pn = sum_pn / n as f64;
    let mean_dn = sum_dn / n as f64;

    let mut sq_err = 0.0f64;
    let mut sse_pn = 0.0f64;
    let mut sse_dn = 0.0f64;
    let mut sst_pn = 0.0f64;
    let mut sst_dn = 0.0f64;
    let mut ae_pn = 0.0f64;
    let mut ae_dn = 0.0f64;

    for s in samples {
        let p = mlp.forward(&s.features);
        let ep = (p[0] - s.target_log_pn) as f64;
        let ed = (p[1] - s.target_log_dn) as f64;
        sq_err += 0.5 * (ep * ep + ed * ed);
        sse_pn += ep * ep;
        sse_dn += ed * ed;
        ae_pn += ep.abs();
        ae_dn += ed.abs();
        sst_pn += (s.target_log_pn as f64 - mean_pn).powi(2);
        sst_dn += (s.target_log_dn as f64 - mean_dn).powi(2);
    }

    MlpEvalMetrics {
        n,
        mse: (sq_err / n as f64) as f32,
        mae_pn: (ae_pn / n as f64) as f32,
        mae_dn: (ae_dn / n as f64) as f32,
        r2_pn: if sst_pn > 1e-9 { (1.0 - sse_pn / sst_pn) as f32 } else { 0.0 },
        r2_dn: if sst_dn > 1e-9 { (1.0 - sse_dn / sst_dn) as f32 } else { 0.0 },
    }
}

pub fn benchmark_mlp_ns_per_call(mlp: &ProofSizeMlp, board: &Board, goal: SolveGoal, iters: usize) -> f64 {
    let t0 = Instant::now();
    let mut acc = 0.0f32;
    for _ in 0..iters {
        let feat = extract_proof_features(board, goal);
        let out = mlp.forward(&feat);
        acc += out[0] + out[1];
    }
    let elapsed_ns = t0.elapsed().as_nanos() as f64;
    if acc.is_nan() {
        0.0
    } else {
        elapsed_ns / (iters.max(1) as f64)
    }
}

#[derive(Debug, Clone)]
pub struct MlpProofPrior {
    pub mlp: ProofSizeMlp,
    pub max_prior: u32,
    pub max_prior_ply: Option<u16>,
}

impl MlpProofPrior {
    pub fn new(mlp: ProofSizeMlp, max_prior: u32, max_prior_ply: Option<u16>) -> Self {
        Self {
            mlp,
            max_prior: max_prior.clamp(1, 512),
            max_prior_ply,
        }
    }
}

impl ProofPrior for MlpProofPrior {
    #[inline]
    fn init_pn_dn(&self, board: &Board, goal: SolveGoal, ply: u16) -> (u32, u32) {
        if let Some(limit) = self.max_prior_ply {
            if ply > limit {
                return (1, 1);
            }
        }
        let feat = extract_proof_features(board, goal);
        let out = self.mlp.forward(&feat);
        let pn = (2.0f32.powf(out[0].clamp(0.0, 5.5)).round() as u32).clamp(1, self.max_prior);
        let dn = (2.0f32.powf(out[1].clamp(0.0, 5.5)).round() as u32).clamp(1, self.max_prior);
        (pn, dn)
    }
}
