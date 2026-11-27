use anatomy::{BoardKey, RetroOutcome};
use board_core::types::{file_of, rank_of};
use board_core::{Board, Color, Move, PieceKind, Variant};
use proof_core::{
    verify_certificate, ProofCertificate, ProofEdgeTarget, ProofNode, SolveGoal, TerminalReason,
    VerifyReport,
};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// 16 interpretable chess-geometric move predicates/features for SyGuS (`G4`, `M9`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MoveFeature {
    DeliversMate,
    DeliversCheck,
    AvoidsStalemate,
    IsCapture,
    IsPromotion,
    OppKingEdgeDist,
    OppKingCornerDist,
    KingChebyshevProx,
    KingOpposition,
    NegOppMobility,
    NegRookBoxArea,
    FriendlyHeavySafe,
    PawnAdvancement,
    PawnRuleOfSquare,
    PassedPawn,
    MaterialBalance,
}

impl MoveFeature {
    pub const ALL: [MoveFeature; 16] = [
        MoveFeature::DeliversMate,
        MoveFeature::DeliversCheck,
        MoveFeature::AvoidsStalemate,
        MoveFeature::IsCapture,
        MoveFeature::IsPromotion,
        MoveFeature::OppKingEdgeDist,
        MoveFeature::OppKingCornerDist,
        MoveFeature::KingChebyshevProx,
        MoveFeature::KingOpposition,
        MoveFeature::NegOppMobility,
        MoveFeature::NegRookBoxArea,
        MoveFeature::FriendlyHeavySafe,
        MoveFeature::PawnAdvancement,
        MoveFeature::PawnRuleOfSquare,
        MoveFeature::PassedPawn,
        MoveFeature::MaterialBalance,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            MoveFeature::DeliversMate => "DeliversMate",
            MoveFeature::DeliversCheck => "DeliversCheck",
            MoveFeature::AvoidsStalemate => "AvoidsStalemate",
            MoveFeature::IsCapture => "IsCapture",
            MoveFeature::IsPromotion => "IsPromotion",
            MoveFeature::OppKingEdgeDist => "OppKingEdgeDist",
            MoveFeature::OppKingCornerDist => "OppKingCornerDist",
            MoveFeature::KingChebyshevProx => "KingChebyshevProx",
            MoveFeature::KingOpposition => "KingOpposition",
            MoveFeature::NegOppMobility => "NegOppMobility",
            MoveFeature::NegRookBoxArea => "NegRookBoxArea",
            MoveFeature::FriendlyHeavySafe => "FriendlyHeavySafe",
            MoveFeature::PawnAdvancement => "PawnAdvancement",
            MoveFeature::PawnRuleOfSquare => "PawnRuleOfSquare",
            MoveFeature::PassedPawn => "PassedPawn",
            MoveFeature::MaterialBalance => "MaterialBalance",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PolicyRule {
    pub feature: MoveFeature,
    pub weight: i8,
}

#[derive(Debug, Clone)]
pub struct StrategyProgram {
    pub rules: Vec<PolicyRule>,
}

impl StrategyProgram {
    /// Compact binary DSL encoding cost: 2-byte header + 3 bytes per weighted rule.
    pub fn prog_bytes(&self) -> usize {
        2 + self.rules.len() * 3
    }

    pub fn to_dsl_string(&self) -> String {
        if self.rules.is_empty() {
            return "argmax(0)".to_string();
        }
        let terms: Vec<String> = self
            .rules
            .iter()
            .map(|r| {
                if r.weight >= 0 {
                    format!("+{}*{}", r.weight, r.feature.name())
                } else {
                    format!("{}*{}", r.weight, r.feature.name())
                }
            })
            .collect();
        format!("argmax({})", terms.join(" "))
    }

    #[inline]
    pub fn score_features(&self, feats: &[f64; 16]) -> f64 {
        let mut s = 0.0;
        for rule in &self.rules {
            s += (rule.weight as f64) * feats[rule.feature as usize];
        }
        s
    }

    pub fn choose_move(&self, board: &mut Board, legal: &[Move]) -> Move {
        debug_assert!(!legal.is_empty());
        let mover = board.side;
        let mut best_mv = legal[0];
        let mut best_score = f64::NEG_INFINITY;
        let mut opp_legal = Vec::with_capacity(32);

        for &mv in legal {
            let undo = board.make_move(mv);
            let feats = extract_features(board, mover, mv, &mut opp_legal);
            board.unmake_move(mv, undo);
            let sc = self.score_features(&feats);
            if sc > best_score {
                best_score = sc;
                best_mv = mv;
            }
        }
        best_mv
    }
}

#[inline]
fn piece_value(pk: PieceKind) -> f64 {
    match pk {
        PieceKind::Pawn => 1.0,
        PieceKind::Knight | PieceKind::Bishop => 3.0,
        PieceKind::Rook => 5.0,
        PieceKind::Queen => 9.0,
        PieceKind::King => 0.0,
    }
}

#[inline]
fn chebyshev(sq1: u8, sq2: u8) -> i32 {
    let df = (file_of(sq1) as i32 - file_of(sq2) as i32).abs();
    let dr = (rank_of(sq1) as i32 - rank_of(sq2) as i32).abs();
    df.max(dr)
}

#[inline]
fn manhattan(sq1: u8, sq2: u8) -> i32 {
    let df = (file_of(sq1) as i32 - file_of(sq2) as i32).abs();
    let dr = (rank_of(sq1) as i32 - rank_of(sq2) as i32).abs();
    df + dr
}

/// Extract normalized `[−1, 1]` feature vector right after `mover` plays `mv`.
pub fn extract_features(
    board_after: &mut Board,
    mover: Color,
    mv: Move,
    opp_legal_buf: &mut Vec<Move>,
) -> [f64; 16] {
    let mut f = [0.0f64; 16];
    let opp = mover.opposite();
    let cfg = board_after.variant.config();
    let w = cfg.width as i32;
    let h = cfg.height as i32;
    let max_dim = (w.max(h) - 1).max(1) as f64;
    let total_area = (w * h).max(1) as f64;

    board_after.generate_legal_moves(opp_legal_buf);
    let opp_mob = opp_legal_buf.len();
    let opp_in_check = board_after.is_in_check(opp);

    if opp_mob == 0 {
        if opp_in_check {
            f[MoveFeature::DeliversMate as usize] = 1.0;
        }
        f[MoveFeature::AvoidsStalemate as usize] = 0.0;
        f[MoveFeature::NegOppMobility as usize] = if opp_in_check { 0.0 } else { -1.0 };
    } else {
        f[MoveFeature::AvoidsStalemate as usize] = 1.0;
        f[MoveFeature::NegOppMobility as usize] = -(opp_mob as f64) / 28.0;
    }
    if opp_in_check {
        f[MoveFeature::DeliversCheck as usize] = 1.0;
    }
    if mv.is_capture() {
        f[MoveFeature::IsCapture as usize] = 1.0;
    }
    if mv.promo().is_some() {
        f[MoveFeature::IsPromotion as usize] = 1.0;
    }

    if let (Some(my_k), Some(opp_k)) = (board_after.king_sq(mover), board_after.king_sq(opp)) {
        let of = file_of(opp_k) as i32;
        let or = rank_of(opp_k) as i32;
        let edge_dist = of.min(w - 1 - of).min(or).min(h - 1 - or);
        let max_edge = ((w.min(h) - 1) / 2).max(1) as f64;
        f[MoveFeature::OppKingEdgeDist as usize] = 1.0 - (edge_dist as f64) / max_edge;

        let corner_dist = [
            of + or,
            (w - 1 - of) + or,
            of + (h - 1 - or),
            (w - 1 - of) + (h - 1 - or),
        ]
        .into_iter()
        .min()
        .unwrap_or(0);
        f[MoveFeature::OppKingCornerDist as usize] =
            1.0 - (corner_dist as f64) / ((w + h - 2).max(1) as f64);

        let k_dist = chebyshev(my_k, opp_k);
        let m_dist = manhattan(my_k, opp_k);
        f[MoveFeature::KingChebyshevProx as usize] =
            1.0 - (k_dist as f64 + 0.02 * (m_dist as f64)) / (max_dim * 1.05);

        let df = (file_of(my_k) as i32 - of).abs();
        let dr = (rank_of(my_k) as i32 - or).abs();
        if k_dist == 2 && (df == 0 || dr == 0 || df == dr) {
            f[MoveFeature::KingOpposition as usize] = 1.0;
        }

        // Rook/Queen confinement box area around opponent king.
        let mut heavy_bb = board_after.pieces[mover.index()][PieceKind::Rook.index()]
            | board_after.pieces[mover.index()][PieceKind::Queen.index()];
        let mut best_box = total_area;
        let mut safe_bonus = 1.0;
        let mut any_heavy = false;
        let max_rook_sep = (w + h - 2).max(1) as f64;
        let mut rook_king_sep = 0.0;
        let mut coord_bias = 0.0;
        while heavy_bb != 0 {
            any_heavy = true;
            let sq = heavy_bb.trailing_zeros() as u8;
            heavy_bb &= heavy_bb - 1;
            let rf = file_of(sq) as i32;
            let rr = rank_of(sq) as i32;
            let sep = ((rf - of).abs() + (rr - or).abs()) as f64 / max_rook_sep;
            if sep > rook_king_sep {
                rook_king_sep = sep;
            }
            coord_bias += ((rf * 3 + rr * 5) as f64) / (8.0 * max_rook_sep);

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
            let area = (bw * bh) as f64;
            if area < best_box {
                best_box = area;
            }
            let opp_attacks_heavy = board_after.is_square_attacked(sq, opp);
            let defended = board_after.is_square_attacked(sq, mover);
            if opp_attacks_heavy && !defended {
                safe_bonus = 0.0;
            }
        }
        if any_heavy {
            f[MoveFeature::NegRookBoxArea as usize] =
                -best_box / total_area + 0.05 * rook_king_sep + 0.002 * coord_bias;
            f[MoveFeature::FriendlyHeavySafe as usize] = safe_bonus;
        } else {
            f[MoveFeature::FriendlyHeavySafe as usize] = 1.0;
        }

        // Pawn features (for KPK / pawn endgames)
        let mut my_pawns = board_after.pieces[mover.index()][PieceKind::Pawn.index()];
        let opp_pawns = board_after.pieces[opp.index()][PieceKind::Pawn.index()];
        let mut max_adv = 0.0f64;
        let mut any_rule_sq = 0.0f64;
        let mut any_passed = 0.0f64;
        while my_pawns != 0 {
            let sq = my_pawns.trailing_zeros() as u8;
            my_pawns &= my_pawns - 1;
            let pf = file_of(sq) as i32;
            let pr = rank_of(sq) as i32;
            let (adv, promo_r) = match mover {
                Color::White => (pr as f64 / (h - 1).max(1) as f64, h - 1),
                Color::Black => (((h - 1 - pr) as f64) / (h - 1).max(1) as f64, 0),
            };
            if adv > max_adv {
                max_adv = adv;
            }
            let dist_promo = (promo_r - pr).abs();
            // opp to move now after our move
            let ok_dist = chebyshev(opp_k, sq)
                .max((of - pf).abs())
                .max((or - promo_r).abs());
            if dist_promo < ok_dist {
                any_rule_sq = 1.0;
            }
            // Check adjacent/same files ahead for opposing pawns
            let mut op = opp_pawns;
            let mut blocked = false;
            while op != 0 {
                let osq = op.trailing_zeros() as u8;
                op &= op - 1;
                let opf = file_of(osq) as i32;
                let opr = rank_of(osq) as i32;
                let ahead = match mover {
                    Color::White => opr > pr,
                    Color::Black => opr < pr,
                };
                if ahead && (opf - pf).abs() <= 1 {
                    blocked = true;
                    break;
                }
            }
            if !blocked {
                any_passed = 1.0;
            }
        }
        // Tie-breaker bonus for king distance to opp king using manhattan lightly avoided via NegRookBoxArea
        let _ = manhattan(my_k, opp_k);
        f[MoveFeature::PawnAdvancement as usize] = max_adv;
        f[MoveFeature::PawnRuleOfSquare as usize] = any_rule_sq;
        f[MoveFeature::PassedPawn as usize] = any_passed;
    }

    let mut mat = 0.0f64;
    for pk in PieceKind::ALL {
        let v = piece_value(pk);
        if v == 0.0 {
            continue;
        }
        mat += (board_after.pieces[mover.index()][pk.index()].count_ones() as f64) * v;
        mat -= (board_after.pieces[opp.index()][pk.index()].count_ones() as f64) * v;
    }
    f[MoveFeature::MaterialBalance as usize] = (mat / 10.0).clamp(-1.0, 1.0);

    f
}

struct TrainItem {
    board: Board,
    cand_feats: Vec<[f64; 16]>,
    cand_good: Vec<bool>,
    weight: f64,
}

fn build_train_item(
    board: &Board,
    goal: SolveGoal,
    oracle: &HashMap<BoardKey, RetroOutcome>,
    weight: f64,
) -> Option<TrainItem> {
    let mut b = board.clone();
    let mut legal = Vec::with_capacity(32);
    b.generate_legal_moves(&mut legal);
    if legal.len() <= 1 {
        return None;
    }
    let key = BoardKey::from_board(&b);
    let cur_outcome = *oracle.get(&key)?;
    let mover = b.side;
    if !goal.is_or_node(mover) {
        return None;
    }

    let mut child_outcomes = Vec::with_capacity(legal.len());
    let mut cand_feats = Vec::with_capacity(legal.len());
    let mut opp_buf = Vec::with_capacity(32);

    for &mv in &legal {
        let undo = b.make_move(mv);
        let ckey = BoardKey::from_board(&b);
        let out = oracle.get(&ckey).copied().unwrap_or(RetroOutcome::Draw);
        let feats = extract_features(&mut b, mover, mv, &mut opp_buf);
        b.unmake_move(mv, undo);
        child_outcomes.push(out);
        cand_feats.push(feats);
    }

    let cand_good: Vec<bool> = match goal {
        SolveGoal::ForceWin { .. } => {
            let cur_d = match cur_outcome {
                RetroOutcome::Win(d) => d,
                _ => return None,
            };
            child_outcomes
                .iter()
                .map(|&o| matches!(o, RetroOutcome::Loss(d) if d < cur_d))
                .collect()
        }
        SolveGoal::ForceAtLeastDraw { .. } => {
            let any_non_win = child_outcomes
                .iter()
                .any(|&o| matches!(o, RetroOutcome::Draw | RetroOutcome::Loss(_)));
            if !any_non_win {
                return None;
            }
            child_outcomes
                .iter()
                .map(|&o| matches!(o, RetroOutcome::Draw | RetroOutcome::Loss(_)))
                .collect()
        }
    };

    if cand_good.iter().all(|&g| g) || !cand_good.iter().any(|&g| g) {
        return None;
    }

    Some(TrainItem {
        board: b,
        cand_feats,
        cand_good,
        weight,
    })
}

fn evaluate_train_loss(prog: &StrategyProgram, items: &[TrainItem]) -> (f64, usize) {
    let mut weighted_err = 0.0;
    let mut raw_err = 0usize;
    for item in items {
        let mut best_idx = 0usize;
        let mut best_sc = f64::NEG_INFINITY;
        let mut best_good_sc = f64::NEG_INFINITY;
        let mut best_bad_sc = f64::NEG_INFINITY;
        for (i, feats) in item.cand_feats.iter().enumerate() {
            let sc = prog.score_features(feats);
            if sc > best_sc {
                best_sc = sc;
                best_idx = i;
            }
            if item.cand_good[i] {
                if sc > best_good_sc {
                    best_good_sc = sc;
                }
            } else if sc > best_bad_sc {
                best_bad_sc = sc;
            }
        }
        if !item.cand_good[best_idx] {
            raw_err += 1;
            weighted_err += item.weight;
        } else {
            // Smooth tie-break penalty if good vs bad margin is small
            let margin = best_good_sc - best_bad_sc;
            if margin < 1.0 {
                weighted_err += item.weight * 1e-4 * (1.0 - margin);
            }
        }
    }
    (weighted_err, raw_err)
}

fn fit_program(items: &[TrainItem], max_rules: usize) -> StrategyProgram {
    const WEIGHT_CANDS: [i8; 12] = [60, 24, 12, 5, 2, 1, -1, -2, -5, -12, -24, -60];
    let mut rules: Vec<PolicyRule> = Vec::new();
    let mut best_loss = f64::INFINITY;

    // Step 1: Greedy forward feature selection.
    for _ in 0..max_rules {
        let mut best_step: Option<(MoveFeature, i8, f64)> = None;
        for &feat in &MoveFeature::ALL {
            if rules.iter().any(|r| r.feature == feat) {
                continue;
            }
            for &w in &WEIGHT_CANDS {
                let mut cand = rules.clone();
                cand.push(PolicyRule {
                    feature: feat,
                    weight: w,
                });
                let (loss, raw_err) = evaluate_train_loss(&StrategyProgram { rules: cand }, items);
                let better = match best_step {
                    None => true,
                    Some((_, _, bl)) => loss + 1e-9 < bl,
                };
                if better {
                    best_step = Some((feat, w, loss));
                    if raw_err == 0 && loss < 1e-6 {
                        break;
                    }
                }
            }
        }
        if let Some((feat, w, loss)) = best_step {
            if loss + 1e-9 < best_loss || rules.is_empty() {
                rules.push(PolicyRule {
                    feature: feat,
                    weight: w,
                });
                best_loss = loss;
                if best_loss <= 1e-9 {
                    break;
                }
            } else {
                break;
            }
        } else {
            break;
        }
    }

    // Step 2: Coordinate descent + single-feature replacement refinement.
    for _pass in 0..3 {
        let mut improved = false;
        for idx in 0..rules.len() {
            let orig_w = rules[idx].weight;
            let mut best_w = orig_w;
            for w in [-90i8, -60, -32, -16, -8, -4, -2, -1, 1, 2, 4, 8, 16, 32, 60, 90] {
                rules[idx].weight = w;
                let (loss, _) = evaluate_train_loss(
                    &StrategyProgram {
                        rules: rules.clone(),
                    },
                    items,
                );
                if loss + 1e-9 < best_loss {
                    best_loss = loss;
                    best_w = w;
                    improved = true;
                }
            }
            rules[idx].weight = best_w;

            // Try swapping slot `idx` with an unused feature.
            let orig_feat = rules[idx].feature;
            let orig_best_w = rules[idx].weight;
            for &cand_feat in &MoveFeature::ALL {
                if rules.iter().any(|r| r.feature == cand_feat) {
                    continue;
                }
                for &w in &WEIGHT_CANDS {
                    rules[idx] = PolicyRule {
                        feature: cand_feat,
                        weight: w,
                    };
                    let (loss, _) = evaluate_train_loss(
                        &StrategyProgram {
                            rules: rules.clone(),
                        },
                        items,
                    );
                    if loss + 1e-9 < best_loss {
                        best_loss = loss;
                        improved = true;
                    } else {
                        rules[idx] = PolicyRule {
                            feature: orig_feat,
                            weight: orig_best_w,
                        };
                    }
                }
            }
        }
        if !improved {
            break;
        }
    }

    StrategyProgram { rules }
}

struct RolloutState<'a> {
    prog: &'a StrategyProgram,
    goal: SolveGoal,
    nodes: Vec<ProofNode>,
    memo: HashMap<BoardKey, usize>,
    active: HashSet<BoardKey>,
    counterexamples: Vec<Board>,
    ce_seen: HashSet<BoardKey>,
    max_nodes: usize,
    aborted: bool,
}

impl<'a> RolloutState<'a> {
    fn record_ce(&mut self, b: &Board) {
        let k = BoardKey::from_board(b);
        if self.ce_seen.insert(k) {
            self.counterexamples.push(b.clone());
        }
    }

    fn rollout(
        &mut self,
        board: &mut Board,
        ply: u16,
        last_or_board: Option<&Board>,
    ) -> Option<ProofEdgeTarget> {
        if self.nodes.len() >= self.max_nodes || ply >= 90 {
            self.aborted = true;
            if let Some(or_b) = last_or_board {
                self.record_ce(or_b);
            }
            return None;
        }

        let mut legal = Vec::with_capacity(32);
        board.generate_legal_moves(&mut legal);
        if legal.is_empty() {
            if board.is_in_check(board.side) {
                let term = TerminalReason::Checkmate;
                let is_good = match self.goal {
                    SolveGoal::ForceWin { attacker } => board.side != attacker,
                    SolveGoal::ForceAtLeastDraw { defender } => board.side != defender,
                };
                if !is_good {
                    if let Some(or_b) = last_or_board {
                        self.record_ce(or_b);
                    }
                    return None;
                }
                return Some(ProofEdgeTarget::Terminal(term));
            } else {
                let is_good = match self.goal {
                    SolveGoal::ForceWin { .. } => false,
                    SolveGoal::ForceAtLeastDraw { .. } => true,
                };
                if !is_good {
                    if let Some(or_b) = last_or_board {
                        self.record_ce(or_b);
                    }
                    return None;
                }
                return Some(ProofEdgeTarget::Terminal(TerminalReason::Stalemate));
            }
        }

        if board.is_insufficient_material() {
            let is_good = match self.goal {
                SolveGoal::ForceWin { .. } => false,
                SolveGoal::ForceAtLeastDraw { .. } => true,
            };
            if !is_good {
                if let Some(or_b) = last_or_board {
                    self.record_ce(or_b);
                }
                return None;
            }
            return Some(ProofEdgeTarget::Terminal(
                TerminalReason::InsufficientMaterial,
            ));
        }

        let key = BoardKey::from_board(board);
        let strict_win = matches!(self.goal, SolveGoal::ForceWin { .. });

        if self.active.contains(&key) {
            if strict_win {
                if let Some(or_b) = last_or_board {
                    self.record_ce(or_b);
                }
                return None;
            } else {
                // ForceAtLeastDraw safely repeats to a CycleDraw node if already allocated in memo!
                if let Some(&idx) = self.memo.get(&key) {
                    return Some(ProofEdgeTarget::Node(idx));
                }
            }
        }

        if let Some(&idx) = self.memo.get(&key) {
            return Some(ProofEdgeTarget::Node(idx));
        }

        let node_idx = self.nodes.len();
        self.memo.insert(key, node_idx);
        self.nodes.push(ProofNode {
            state_hash: board.pos_hash,
            halfmove_clock: board.halfmove_clock,
            ply,
            is_or_node: self.goal.is_or_node(board.side),
            edges: Vec::new(),
        });
        self.active.insert(key);

        let is_or = self.goal.is_or_node(board.side);
        let mut edges = Vec::new();
        let mut failed = false;

        if is_or {
            let chosen = self.prog.choose_move(board, &legal);
            let cur_snapshot = board.clone();
            let undo = board.make_move(chosen);
            let target = self.rollout(board, ply + 1, Some(&cur_snapshot));
            board.unmake_move(chosen, undo);
            match target {
                Some(t) => edges.push((chosen, t)),
                None => {
                    self.record_ce(&cur_snapshot);
                    failed = true;
                }
            }
        } else {
            for &mv in &legal {
                let undo = board.make_move(mv);
                let target = self.rollout(board, ply + 1, last_or_board);
                board.unmake_move(mv, undo);
                match target {
                    Some(t) => edges.push((mv, t)),
                    None => {
                        failed = true;
                    }
                }
                if self.aborted {
                    break;
                }
            }
        }

        self.active.remove(&key);
        if failed {
            self.memo.remove(&key);
            return None;
        }
        self.nodes[node_idx].edges = edges;
        Some(ProofEdgeTarget::Node(node_idx))
    }
}

#[derive(Debug, Clone)]
pub struct SygusResult {
    pub label: String,
    pub variant: Variant,
    pub oracle_states: usize,
    pub raw_2bit_bytes: usize,
    pub program: StrategyProgram,
    pub prog_bytes: usize,
    pub kolmogorov_ratio: f64,
    pub cegis_rounds: usize,
    pub weak_solved: bool,
    pub counterexamples_left: usize,
    pub strong_acc: f64,
    pub strong_sample_n: usize,
    pub verified_report: Option<VerifyReport>,
    pub dsl_text: String,
    pub build_ms: f64,
}

/// Synthesize a compact `StrategyProgram` via CEGIS (`M9`, `G4`), evaluate strong accuracy
/// across sampled oracle states, and independently verify the rolled-out weak-solution certificate (`M8`).
pub fn synthesize_strategy(
    label: &str,
    root: &Board,
    goal: SolveGoal,
    oracle: &HashMap<BoardKey, RetroOutcome>,
    oracle_boards: &[Board],
    max_rules: usize,
    max_rounds: usize,
) -> SygusResult {
    let t0 = Instant::now();
    let oracle_states = oracle.len();
    let raw_2bit_bytes = (oracle_states * 2 + 7) / 8;

    // Build stratified training sample of up to 400 OR-nodes (always prioritizing root if OR-node).
    let mut train_items: Vec<TrainItem> = Vec::new();
    let mut seen_train: HashSet<BoardKey> = HashSet::new();

    if let Some(root_item) = build_train_item(root, goal, oracle, 2.0) {
        seen_train.insert(BoardKey::from_board(root));
        train_items.push(root_item);
    }

    let stride = (oracle_boards.len() / 120).max(1);
    for b in oracle_boards.iter().step_by(stride) {
        if train_items.len() >= 80 {
            break;
        }
        if !goal.is_or_node(b.side) {
            continue;
        }
        let k = BoardKey::from_board(b);
        if seen_train.contains(&k) {
            continue;
        }
        if let Some(item) = build_train_item(b, goal, oracle, 1.0) {
            seen_train.insert(k);
            train_items.push(item);
        }
    }

    // Build evaluation sample of up to 800 OR-nodes disjoint or full across oracle.
    let eval_stride = (oracle_boards.len() / 800).max(1);
    let mut eval_items: Vec<TrainItem> = Vec::new();
    for b in oracle_boards.iter().step_by(eval_stride) {
        if eval_items.len() >= 800 {
            break;
        }
        if !goal.is_or_node(b.side) {
            continue;
        }
        if let Some(item) = build_train_item(b, goal, oracle, 1.0) {
            eval_items.push(item);
        }
    }

    let mut program = fit_program(&train_items, max_rules);
    let mut weak_solved = false;
    let mut verified_report: Option<VerifyReport> = None;
    let mut counterexamples_left = 0usize;
    let mut cegis_rounds = 0usize;

    for round in 1..=max_rounds {
        cegis_rounds = round;
        let mut rollout = RolloutState {
            prog: &program,
            goal,
            nodes: Vec::new(),
            memo: HashMap::new(),
            active: HashSet::new(),
            counterexamples: Vec::new(),
            ce_seen: HashSet::new(),
            max_nodes: 120_000,
            aborted: false,
        };
        let mut b = root.clone();
        let target = rollout.rollout(&mut b, 0, goal.is_or_node(root.side).then_some(root));
        if target.is_some() && rollout.counterexamples.is_empty() {
            let root_term = match target {
                Some(ProofEdgeTarget::Terminal(t)) => Some(t),
                _ => None,
            };
            let cert = ProofCertificate {
                variant: root.variant,
                root_fen: root.to_fen(),
                goal,
                max_ply: None,
                proven: true,
                root_idx: 0,
                nodes: rollout.nodes,
                root_terminal: root_term,
            };
            let report = verify_certificate(&cert);
            weak_solved = report.ok;
            verified_report = Some(report);
            counterexamples_left = 0;
            if weak_solved {
                break;
            }
        }

        counterexamples_left = rollout.counterexamples.len();
        if round == max_rounds {
            break;
        }

        let mut added = 0usize;
        for ce in &rollout.counterexamples {
            let k = BoardKey::from_board(ce);
            if seen_train.insert(k) {
                if let Some(item) = build_train_item(ce, goal, oracle, 50.0) {
                    train_items.push(item);
                    added += 1;
                }
            } else if let Some(existing) = train_items
                .iter_mut()
                .find(|it| BoardKey::from_board(&it.board) == k)
            {
                existing.weight += 50.0;
                added += 1;
            }
            if added >= 32 {
                break;
            }
        }
        if added == 0 {
            break;
        }
        program = fit_program(&train_items, max_rules);
    }

    let (_, eval_errs) = evaluate_train_loss(&program, &eval_items);
    let strong_sample_n = eval_items.len();
    let strong_acc = if strong_sample_n > 0 {
        (strong_sample_n - eval_errs) as f64 / strong_sample_n as f64
    } else {
        1.0
    };

    let prog_bytes = program.prog_bytes();
    let kolmogorov_ratio = if prog_bytes > 0 {
        raw_2bit_bytes as f64 / prog_bytes as f64
    } else {
        0.0
    };
    let dsl_text = program.to_dsl_string();

    SygusResult {
        label: label.to_string(),
        variant: root.variant,
        oracle_states,
        raw_2bit_bytes,
        program,
        prog_bytes,
        kolmogorov_ratio,
        cegis_rounds,
        weak_solved,
        counterexamples_left,
        strong_acc,
        strong_sample_n,
        verified_report,
        dsl_text,
        build_ms: t0.elapsed().as_secs_f64() * 1000.0,
    }
}
