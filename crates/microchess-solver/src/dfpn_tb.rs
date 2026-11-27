use crate::tablebase::MicroTablebase;
use anatomy::RetroOutcome;
use board_core::board::{CASTLE_BK, CASTLE_BQ, CASTLE_WK, CASTLE_WQ};
use board_core::types::{file_of, rank_of};
use board_core::{Board, Color, Move, PieceKind};
use proof_core::dfpn::INF;
use proof_core::{
    trim_certificate, verify_certificate, ProofCertificate, ProofEdgeTarget, ProofNode, SolveGoal,
    SolveStatus, TerminalReason, VerifyReport,
};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

#[derive(Debug, Clone, Copy, Default)]
struct TtSlot {
    key: u64,
    pn: u32,
    dn: u32,
    best_move: Option<Move>,
    hmc_limit: u8,
}

#[derive(Debug, Clone, Copy, Default)]
struct CycSlot {
    key: u64,
    req_sig: u64,
    pn: u32,
    dn: u32,
    best_move: Option<Move>,
    min_cyc: u16,
    req_depth: u16,
    hmc_limit: u8,
}

#[derive(Debug, Clone, Copy, Default)]
struct TtBucket {
    proven: TtSlot, // Preserves solved (pn==0 || dn==0) entries against eviction
    cyc: CycSlot,   // Cycle-conditioned proof/disproof cached on active ancestor signature
    work: TtSlot,   // Depth/working bounds
}

#[derive(Debug, Clone, Copy)]
pub struct MicroDfpnConfig {
    pub goal: SolveGoal,
    pub node_limit: u64,
    pub time_limit_ms: u64,
    pub tt_bits: u32,
    pub use_heuristic_prior: bool,
}

impl MicroDfpnConfig {
    pub fn new(goal: SolveGoal, node_limit: u64, time_limit_ms: u64) -> Self {
        Self {
            goal,
            node_limit,
            time_limit_ms,
            tt_bits: 20,
            use_heuristic_prior: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MicroSolveResult {
    pub status: SolveStatus,
    pub nodes_expanded: u64,
    pub tb_cutoffs: u64,
    pub tt_hits: u64,
    pub ghi_skips: u64,
    pub wall_ms: f64,
    pub certificate: Option<ProofCertificate>,
    pub verify_report: Option<VerifyReport>,
    pub tb_dag_verified: bool,
    pub tb_dag_nodes: usize,
    pub tb_dag: Option<Vec<TbDagNode>>,
}

#[derive(Debug, Clone, Copy)]
struct EvalRes {
    pn: u32,
    dn: u32,
    min_cyc: u16,
    max_cyc: u16,
    relied_50: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TbDagTarget {
    Node(usize),
    Terminal,
    TbLeaf,
}

#[derive(Debug, Clone)]
pub struct TbDagNode {
    pub state_hash: u64,
    pub is_or_node: bool,
    pub edges: Vec<(Move, TbDagTarget)>,
}

/// Root-dan (`root_idx`) yetib boriladigan barcha tugunlarni qayta indekslab (`root_idx -> 0`),
/// o'lik/foydasiz shoxobchalarni olib tashlaydi.
pub fn trim_tb_dag(nodes: &[TbDagNode], root_idx: usize) -> Vec<TbDagNode> {
    if nodes.is_empty() || root_idx >= nodes.len() {
        return Vec::new();
    }
    let mut remap: HashMap<usize, usize> = HashMap::new();
    let mut order: Vec<usize> = Vec::new();
    remap.insert(root_idx, 0);
    order.push(root_idx);

    let mut qi = 0usize;
    while qi < order.len() {
        let old_idx = order[qi];
        qi += 1;
        for &(_, target) in &nodes[old_idx].edges {
            if let TbDagTarget::Node(ci) = target {
                if !remap.contains_key(&ci) && ci < nodes.len() {
                    let next_id = order.len();
                    remap.insert(ci, next_id);
                    order.push(ci);
                }
            }
        }
    }

    let mut out = Vec::with_capacity(order.len());
    for &old_idx in &order {
        let orig = &nodes[old_idx];
        let edges = orig
            .edges
            .iter()
            .map(|&(mv, tgt)| {
                let new_tgt = match tgt {
                    TbDagTarget::Node(ci) => TbDagTarget::Node(remap[&ci]),
                    TbDagTarget::Terminal => TbDagTarget::Terminal,
                    TbDagTarget::TbLeaf => TbDagTarget::TbLeaf,
                };
                (mv, new_tgt)
            })
            .collect();
        out.push(TbDagNode {
            state_hash: orig.state_hash,
            is_or_node: orig.is_or_node,
            edges,
        });
    }
    out
}

/// Bir nechta sub-isbot DAG'larini yagona mustaqil tekshiriladigan `.dag` sertifikat fayliga birlashtiruvchi tuzilma.
#[derive(Debug, Clone, Default)]
pub struct ExportedDag {
    pub nodes: Vec<TbDagNode>,
}

impl ExportedDag {
    pub fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    pub fn add_node(
        &mut self,
        state_hash: u64,
        is_or_node: bool,
        edges: Vec<(Move, TbDagTarget)>,
    ) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(TbDagNode {
            state_hash,
            is_or_node,
            edges,
        });
        idx
    }

    /// `sub` DAG'ini (indeks 0 = sub-ildiz) joriy DAG'ga qo'shadi va sub-ildizning yangi indeksini qaytaradi.
    pub fn merge_subdag(&mut self, sub: &[TbDagNode]) -> usize {
        let base = self.nodes.len();
        self.nodes.reserve(sub.len());
        for node in sub {
            let edges = node
                .edges
                .iter()
                .map(|&(mv, tgt)| {
                    let mapped = match tgt {
                        TbDagTarget::Node(ci) => TbDagTarget::Node(base + ci),
                        TbDagTarget::Terminal => TbDagTarget::Terminal,
                        TbDagTarget::TbLeaf => TbDagTarget::TbLeaf,
                    };
                    (mv, mapped)
                })
                .collect();
            self.nodes.push(TbDagNode {
                state_hash: node.state_hash,
                is_or_node: node.is_or_node,
                edges,
            });
        }
        base
    }

    pub fn trim(self, root_idx: usize) -> Self {
        Self {
            nodes: trim_tb_dag(&self.nodes, root_idx),
        }
    }

    /// Tashqi mustaqil verifier (`microchess-verify`) uchun deterministik `.dag` faylga yozadi.
    /// Format (`# MICROCHESS_4X5_PROOF_V1`):
    /// `<node_idx> <C|U> <uci>:<N<child_idx>|T|B> ...`
    pub fn write_proof_file(
        &self,
        path: &std::path::Path,
        theorem: &str,
        start_fen: &str,
        witness_is_or: bool,
    ) -> std::io::Result<()> {
        use std::io::Write;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let f = std::fs::File::create(path)?;
        let mut w = std::io::BufWriter::with_capacity(1 << 20, f);
        writeln!(w, "# MICROCHESS_4X5_PROOF_V1")?;
        writeln!(w, "# theorem: {theorem}")?;
        writeln!(w, "# fen: {start_fen}")?;
        writeln!(w, "# nodes: {}", self.nodes.len())?;
        for (idx, node) in self.nodes.iter().enumerate() {
            let role = if witness_is_or == node.is_or_node {
                'C'
            } else {
                'U'
            };
            write!(w, "{idx} {role}")?;
            for &(mv, tgt) in &node.edges {
                match tgt {
                    TbDagTarget::Node(ci) => write!(w, " {}:N{ci}", mv.to_uci())?,
                    TbDagTarget::Terminal => write!(w, " {}:T", mv.to_uci())?,
                    TbDagTarget::TbLeaf => write!(w, " {}:B", mv.to_uci())?,
                }
            }
            writeln!(w)?;
        }
        w.flush()
    }
}

pub struct MicroDfpnSolver<'a> {
    tb: &'a MicroTablebase,
    config: MicroDfpnConfig,
    tt: Vec<TtBucket>,
    tt_mask: usize,
    cycle_witnesses: HashMap<(u64, u64), Move>,
    witness_map: HashMap<u64, Move>,
    path_stack: Vec<u64>,
    path_sigs: Vec<u64>,
    path_bloom: [u8; 1024],
    move_pool: Vec<Vec<Move>>,
    nodes_expanded: u64,
    tb_cutoffs: u64,
    tt_hits: u64,
    ghi_skips: u64,
    start: Instant,
    aborted: bool,
    stop: Option<&'a AtomicBool>,
}

impl<'a> MicroDfpnSolver<'a> {
    pub fn new(tb: &'a MicroTablebase, config: MicroDfpnConfig) -> Self {
        let bits = config.tt_bits.clamp(14, 24);
        let len = 1usize << bits;
        Self {
            tb,
            config,
            tt: vec![TtBucket::default(); len],
            tt_mask: len - 1,
            cycle_witnesses: HashMap::new(),
            witness_map: HashMap::with_capacity(1 << 16),
            path_stack: Vec::with_capacity(256),
            path_sigs: Vec::with_capacity(256),
            path_bloom: [0u8; 1024],
            move_pool: Vec::with_capacity(64),
            nodes_expanded: 0,
            tb_cutoffs: 0,
            tt_hits: 0,
            ghi_skips: 0,
            start: Instant::now(),
            aborted: false,
            stop: None,
        }
    }

    pub fn with_stop(mut self, stop: &'a AtomicBool) -> Self {
        self.stop = Some(stop);
        self
    }

    #[inline]
    fn count_hash(stack: &[u64], h: u64) -> u8 {
        let mut c = 0u8;
        for &x in stack {
            if x == h {
                c = c.saturating_add(1);
            }
        }
        c
    }

    #[inline]
    fn push_path(&mut self, h: u64) {
        self.path_stack.push(h);
        let prev = self.path_sigs.last().copied().unwrap_or(0);
        self.path_sigs.push(Self::advance_sig(prev, h));
        self.path_bloom[(h as usize) & 1023] =
            self.path_bloom[(h as usize) & 1023].saturating_add(1);
    }

    #[inline]
    fn pop_path(&mut self, h: u64) {
        self.path_stack.pop();
        self.path_sigs.pop();
        let slot = &mut self.path_bloom[(h as usize) & 1023];
        *slot = slot.saturating_sub(1);
    }

    #[inline]
    fn find_ancestor_depth(&self, h: u64) -> Option<u16> {
        if self.path_bloom[(h as usize) & 1023] == 0 {
            return None;
        }
        for (i, &x) in self.path_stack.iter().enumerate() {
            if x == h {
                return Some(i as u16);
            }
        }
        None
    }

    #[inline]
    fn make_pos_key(board: &Board) -> u64 {
        if board.pos_hash == 0 {
            1
        } else {
            board.pos_hash
        }
    }

    #[inline]
    fn make_hmc_key(board: &Board) -> u64 {
        Self::make_pos_key(board) ^ (board.halfmove_clock as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    #[inline]
    fn advance_sig(sig: u64, pos_hash: u64) -> u64 {
        sig.rotate_left(13) ^ pos_hash.wrapping_mul(0x94D0_49BB_1331_11EB)
    }

    #[inline]
    fn hmc_valid(&self, pn: u32, hmc: u16, hmc_limit: u8) -> bool {
        let prover_is_draw_holder =
            matches!(self.config.goal, SolveGoal::ForceAtLeastDraw { .. });
        if pn == 0 {
            if prover_is_draw_holder {
                hmc >= hmc_limit as u16
            } else {
                hmc <= hmc_limit as u16
            }
        } else if prover_is_draw_holder {
            hmc <= hmc_limit as u16
        } else {
            hmc >= hmc_limit as u16
        }
    }

    #[inline]
    fn tt_get(&self, pos_key: u64, hmc: u16) -> Option<(TtSlot, u16, u16)> {
        let b = &self.tt[(pos_key as usize) & self.tt_mask];
        if b.proven.key == pos_key && self.hmc_valid(b.proven.pn, hmc, b.proven.hmc_limit) {
            return Some((b.proven, u16::MAX, 0));
        }
        if b.cyc.key == pos_key
            && (b.cyc.req_depth as usize) < self.path_sigs.len()
            && self.path_sigs[b.cyc.req_depth as usize] == b.cyc.req_sig
            && self.hmc_valid(b.cyc.pn, hmc, b.cyc.hmc_limit)
        {
            let slot = TtSlot {
                key: b.cyc.key,
                pn: b.cyc.pn,
                dn: b.cyc.dn,
                best_move: b.cyc.best_move,
                hmc_limit: b.cyc.hmc_limit,
            };
            return Some((slot, b.cyc.min_cyc, b.cyc.req_depth));
        }
        if b.work.key == pos_key {
            Some((b.work, u16::MAX, 0))
        } else {
            None
        }
    }

    #[inline]
    fn tt_put(
        &mut self,
        pos_key: u64,
        pn: u32,
        dn: u32,
        best_move: Option<Move>,
        hmc_limit: u8,
    ) {
        let b = &mut self.tt[(pos_key as usize) & self.tt_mask];
        let slot = TtSlot {
            key: pos_key,
            pn,
            dn,
            best_move,
            hmc_limit,
        };
        if pn == 0 || dn == 0 {
            b.proven = slot;
            if b.work.key == pos_key {
                b.work.key = 0;
            }
        } else {
            b.work = slot;
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn tt_put_cyc(
        &mut self,
        pos_key: u64,
        pn: u32,
        dn: u32,
        best_move: Option<Move>,
        min_cyc: u16,
        req_depth: u16,
        req_sig: u64,
        hmc_limit: u8,
    ) {
        let b = &mut self.tt[(pos_key as usize) & self.tt_mask];
        b.cyc = CycSlot {
            key: pos_key,
            req_sig,
            pn,
            dn,
            best_move,
            min_cyc,
            req_depth,
            hmc_limit,
        };
        if b.work.key == pos_key {
            b.work.key = 0;
        }
    }

    #[inline]
    fn side_has_castling(castling: u8, side: Color) -> bool {
        match side {
            Color::White => (castling & (CASTLE_WK | CASTLE_WQ)) != 0,
            Color::Black => (castling & (CASTLE_BK | CASTLE_BQ)) != 0,
        }
    }

    #[inline]
    fn witness_opponent(goal: SolveGoal, proven: bool) -> Color {
        match (goal, proven) {
            (SolveGoal::ForceWin { attacker }, true) => attacker.opposite(),
            (SolveGoal::ForceWin { attacker }, false) => attacker,
            (SolveGoal::ForceAtLeastDraw { defender }, true) => defender.opposite(),
            (SolveGoal::ForceAtLeastDraw { defender }, false) => defender,
        }
    }

    #[inline]
    fn tb_eval(&mut self, board: &Board) -> (Option<(u32, u32)>, bool) {
        if board.total_pieces() > 5 {
            return (None, false);
        }
        let Some(tb_out) = self.tb.probe_raw_ignore_castling(board) else {
            return (None, false);
        };
        let eval = match (self.config.goal, tb_out) {
            (SolveGoal::ForceWin { attacker }, RetroOutcome::Win(d))
                if board.side == attacker =>
            {
                if board.halfmove_clock + d < 98 {
                    (Some((0, INF)), false)
                } else {
                    (None, true)
                }
            }
            (SolveGoal::ForceWin { attacker }, RetroOutcome::Loss(d))
                if board.side != attacker =>
            {
                if board.halfmove_clock + d < 98 {
                    (Some((0, INF)), false)
                } else {
                    (None, true)
                }
            }
            (SolveGoal::ForceWin { attacker }, RetroOutcome::Loss(_))
                if board.side == attacker =>
            {
                (Some((INF, 0)), false)
            }
            (SolveGoal::ForceWin { attacker }, RetroOutcome::Win(_))
                if board.side != attacker =>
            {
                (Some((INF, 0)), false)
            }
            (SolveGoal::ForceWin { .. }, RetroOutcome::Draw) => (Some((INF, 0)), false),
            (SolveGoal::ForceAtLeastDraw { .. }, RetroOutcome::Draw) => (Some((0, INF)), false),
            (SolveGoal::ForceAtLeastDraw { defender }, RetroOutcome::Win(_))
                if board.side == defender =>
            {
                (Some((0, INF)), false)
            }
            (SolveGoal::ForceAtLeastDraw { defender }, RetroOutcome::Loss(_))
                if board.side != defender =>
            {
                (Some((0, INF)), false)
            }
            (SolveGoal::ForceAtLeastDraw { defender }, RetroOutcome::Loss(d))
                if board.side == defender =>
            {
                if board.halfmove_clock + d < 98 {
                    (Some((INF, 0)), false)
                } else {
                    (None, true)
                }
            }
            (SolveGoal::ForceAtLeastDraw { defender }, RetroOutcome::Win(d))
                if board.side != defender =>
            {
                if board.halfmove_clock + d < 98 {
                    (Some((INF, 0)), false)
                } else {
                    (None, true)
                }
            }
            _ => (None, false),
        };
        if let (Some((pn, dn)), r50) = eval {
            let proven = pn == 0;
            if Self::side_has_castling(
                board.castling,
                Self::witness_opponent(self.config.goal, proven),
            ) {
                return (None, false);
            }
            self.tb_cutoffs += 1;
            return (Some((pn, dn)), r50);
        }
        eval
    }

    #[inline]
    fn fast_child_eval(
        &mut self,
        board: &Board,
        ancestor_depth: Option<u16>,
    ) -> (Option<(u32, u32, u16, bool)>, bool) {
        if let Some(k) = ancestor_depth {
            let (pn, dn) = match self.config.goal {
                SolveGoal::ForceWin { .. } => (INF, 0),
                SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
            };
            return (Some((pn, dn, k, false)), false);
        }
        if board.is_insufficient_material() {
            let (pn, dn) = match self.config.goal {
                SolveGoal::ForceWin { .. } => (INF, 0),
                SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
            };
            return (Some((pn, dn, u16::MAX, false)), false);
        }
        if board.halfmove_clock >= 100 {
            let (pn, dn) = match self.config.goal {
                SolveGoal::ForceWin { .. } => (INF, 0),
                SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
            };
            return (Some((pn, dn, u16::MAX, true)), false);
        }
        let (tb_res, sup50) = self.tb_eval(board);
        if let Some((pn, dn)) = tb_res {
            return (Some((pn, dn, u16::MAX, false)), sup50);
        }
        (None, sup50)
    }

    fn eval_node_full(
        &mut self,
        board: &mut Board,
        ancestor_depth: Option<u16>,
        legal: &mut Vec<Move>,
    ) -> (Option<(u32, u32, u16, bool)>, bool) {
        let (fast, sup50) = self.fast_child_eval(board, ancestor_depth);
        if fast.is_some() {
            return (fast, sup50);
        }
        board.generate_legal_moves(legal);
        if legal.is_empty() {
            if board.is_in_check(board.side) {
                let winner = board.side.opposite();
                let prover_wins = match self.config.goal {
                    SolveGoal::ForceWin { attacker } => winner == attacker,
                    SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
                };
                let (pn, dn) = if prover_wins { (0, INF) } else { (INF, 0) };
                return (Some((pn, dn, u16::MAX, false)), sup50);
            } else {
                let (pn, dn) = match self.config.goal {
                    SolveGoal::ForceWin { .. } => (INF, 0),
                    SolveGoal::ForceAtLeastDraw { .. } => (0, INF),
                };
                return (Some((pn, dn, u16::MAX, false)), sup50);
            }
        }
        (None, sup50)
    }

    #[inline]
    fn piece_val(pk: PieceKind) -> i32 {
        match pk {
            PieceKind::Pawn => 100,
            PieceKind::Knight => 310,
            PieceKind::Bishop => 330,
            PieceKind::Rook => 500,
            PieceKind::Queen => 900,
            PieceKind::King => 0,
        }
    }

    fn order_moves(board: &Board, moves: &mut [Move], hint: Option<Move>) {
        let n = moves.len();
        if n <= 1 {
            return;
        }
        #[inline]
        fn score_mv(board: &Board, mv: Move, hint: Option<Move>) -> i32 {
            if Some(mv) == hint {
                return -1_000_000;
            }
            let mut sc = 0i32;
            if let Some(p) = mv.promo() {
                sc -= 100_000 + MicroDfpnSolver::piece_val(p);
            }
            if mv.is_capture() {
                let victim = board
                    .piece_at(mv.to_sq())
                    .map(|(_, pk)| MicroDfpnSolver::piece_val(pk))
                    .unwrap_or(100);
                sc -= 50_000 + victim * 10;
            }
            let f = file_of(mv.to_sq()) as i32;
            let r = rank_of(mv.to_sq()) as i32;
            sc + (f * 2 - 3).abs() + (r - 2).abs()
        }

        if n <= 64 {
            let mut keyed = [(0i32, moves[0]); 64];
            for (i, &mv) in moves.iter().enumerate() {
                keyed[i] = (score_mv(board, mv, hint), mv);
            }
            keyed[..n].sort_unstable_by(|a, b| a.0.cmp(&b.0));
            for (i, &(_, mv)) in keyed[..n].iter().enumerate() {
                moves[i] = mv;
            }
        } else {
            moves.sort_by_key(|&mv| score_mv(board, mv, hint));
        }
    }

    #[inline]
    fn check_limits(&mut self) -> bool {
        if self.aborted {
            return true;
        }
        if self.nodes_expanded >= self.config.node_limit {
            self.aborted = true;
            return true;
        }
        if (self.nodes_expanded & 2047) == 0 {
            if let Some(flag) = self.stop {
                if flag.load(Ordering::Relaxed) {
                    self.aborted = true;
                    return true;
                }
            }
            if self.start.elapsed().as_millis() as u64 >= self.config.time_limit_ms {
                self.aborted = true;
                return true;
            }
        }
        false
    }

    #[inline]
    fn heuristic_pn_dn(&self, board: &Board) -> (u32, u32) {
        let mat = |c: Color| -> i32 {
            let ci = c.index();
            (board.pieces[ci][0].count_ones() as i32) * 100
                + (board.pieces[ci][1].count_ones() as i32) * 310
                + (board.pieces[ci][2].count_ones() as i32) * 330
                + (board.pieces[ci][3].count_ones() as i32) * 500
                + (board.pieces[ci][4].count_ones() as i32) * 900
        };
        let rem = (board.total_pieces().saturating_sub(5)) as i32; // 0..=5
        let tb_bonus = (5 - rem) * 35; // 0 at 10pc -> +175 at 5pc
        let adj = match self.config.goal {
            SolveGoal::ForceWin { attacker } => {
                let diff = mat(attacker) - mat(attacker.opposite());
                if diff > 100 {
                    diff + tb_bonus
                } else {
                    diff - tb_bonus
                }
            }
            SolveGoal::ForceAtLeastDraw { defender } => {
                let diff = mat(defender) - mat(defender.opposite()) + 120;
                if diff >= 0 {
                    diff + tb_bonus
                } else {
                    diff - tb_bonus
                }
            }
        };
        let bucket = (adj / 90).clamp(-7, 7);
        let pn = (8 - bucket).clamp(1, 16) as u32;
        let dn = (8 + bucket).clamp(1, 16) as u32;
        (pn, dn)
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_mid(
        &mut self,
        board: &Board,
        pos_key: u64,
        my_depth: u16,
        is_or: bool,
        cur_pn: u32,
        cur_dn: u32,
        mut final_min_cyc: u16,
        mut final_max_cyc: u16,
        final_r50: bool,
        best_move: Option<Move>,
        legal: Vec<Move>,
    ) -> EvalRes {
        if cur_pn == 0 || cur_dn == 0 {
            let prover_is_draw_holder =
                matches!(self.config.goal, SolveGoal::ForceAtLeastDraw { .. });
            let is_draw_holder_result =
                (cur_dn == 0 && !prover_is_draw_holder) || (cur_pn == 0 && prover_is_draw_holder);
            let hmc_limit = if is_draw_holder_result {
                if final_r50 {
                    board.halfmove_clock.min(255) as u8
                } else {
                    0
                }
            } else {
                board.halfmove_clock.min(255) as u8
            };
            if final_min_cyc >= my_depth {
                final_min_cyc = u16::MAX;
                final_max_cyc = 0;
                self.tt_put(pos_key, cur_pn, cur_dn, best_move, hmc_limit);
                if (cur_pn == 0 && is_or) || (cur_dn == 0 && !is_or) {
                    if let Some(mv) = best_move {
                        if self.witness_map.len() < 2_000_000 {
                            self.witness_map.insert(pos_key, mv);
                        }
                    }
                }
            } else {
                let req_depth = final_max_cyc.min(my_depth.saturating_sub(1));
                let req_sig = self.path_sigs[req_depth as usize];
                self.tt_put_cyc(
                    pos_key,
                    cur_pn,
                    cur_dn,
                    best_move,
                    final_min_cyc,
                    req_depth,
                    req_sig,
                    hmc_limit,
                );
                final_max_cyc = req_depth;
                if let Some(mv) = best_move {
                    if self.cycle_witnesses.len() < 1_000_000 {
                        let anc_hash = self.path_stack[final_min_cyc as usize];
                        self.cycle_witnesses.insert((anc_hash, board.pos_hash), mv);
                    }
                }
            }
        } else {
            final_min_cyc = u16::MAX;
            final_max_cyc = 0;
            if !self.aborted {
                self.tt_put(pos_key, cur_pn, cur_dn, best_move, 0);
            }
        }
        self.pop_path(board.pos_hash);
        if self.move_pool.len() < 256 {
            self.move_pool.push(legal);
        }
        EvalRes {
            pn: cur_pn,
            dn: cur_dn,
            min_cyc: final_min_cyc,
            max_cyc: final_max_cyc,
            relied_50: final_r50,
        }
    }

    fn mid(&mut self, board: &mut Board, th_pn: u32, th_dn: u32) -> EvalRes {
        if self.check_limits() {
            return EvalRes {
                pn: 1,
                dn: 1,
                min_cyc: u16::MAX,
                max_cyc: 0,
                relied_50: false,
            };
        }
        self.nodes_expanded += 1;

        let my_depth = self.path_stack.len() as u16;
        let anc_depth = self.find_ancestor_depth(board.pos_hash);
        let pos_key = Self::make_pos_key(board);
        let mut tt_hint = None;

        if anc_depth.is_none() {
            if let Some((entry, min_cyc, max_cyc)) = self.tt_get(pos_key, board.halfmove_clock) {
                self.tt_hits += 1;
                tt_hint = entry.best_move;
                if entry.pn == 0 || entry.dn == 0 || entry.pn >= th_pn || entry.dn >= th_dn {
                    let r50 = (entry.pn == 0 || entry.dn == 0) && entry.hmc_limit > 0;
                    return EvalRes {
                        pn: entry.pn,
                        dn: entry.dn,
                        min_cyc,
                        max_cyc,
                        relied_50: r50,
                    };
                }
            }
        } else {
            self.ghi_skips += 1;
        }

        let mut legal = self.move_pool.pop().unwrap_or_else(|| Vec::with_capacity(48));
        legal.clear();
        let (full_opt, self_sup50) = self.eval_node_full(board, anc_depth, &mut legal);
        if let Some((pn, dn, mut cyc, r50)) = full_opt {
            let total_r50 = r50 || self_sup50;
            if (pn == 0 || dn == 0) && cyc >= my_depth {
                cyc = u16::MAX;
            }
            if anc_depth.is_none() && cyc == u16::MAX {
                let prover_is_draw_holder =
                    matches!(self.config.goal, SolveGoal::ForceAtLeastDraw { .. });
                let is_draw_holder_result =
                    (dn == 0 && !prover_is_draw_holder) || (pn == 0 && prover_is_draw_holder);
                let hmc_limit = if is_draw_holder_result {
                    if total_r50 {
                        board.halfmove_clock.min(255) as u8
                    } else {
                        0
                    }
                } else {
                    board.halfmove_clock.min(255) as u8
                };
                self.tt_put(pos_key, pn, dn, None, hmc_limit);
            }
            if self.move_pool.len() < 256 {
                self.move_pool.push(legal);
            }
            let max_cyc = if cyc == u16::MAX { 0 } else { cyc };
            return EvalRes {
                pn,
                dn,
                min_cyc: cyc,
                max_cyc,
                relied_50: total_r50,
            };
        }

        Self::order_moves(board, &mut legal, tt_hint);
        let is_or = self.config.goal.is_or_node(board.side);
        self.push_path(board.pos_hash);

        let n_ch = legal.len();
        debug_assert!(n_ch <= 64);
        let mut child_pn = [1u32; 64];
        let mut child_dn = [1u32; 64];
        let mut child_min_cyc = [u16::MAX; 64];
        let mut child_max_cyc = [0u16; 64];
        let mut child_r50 = [false; 64];

        for (i, &mv) in legal.iter().enumerate() {
            let undo = board.make_move(mv);
            let c_anc = self.find_ancestor_depth(board.pos_hash);
            let mut resolved = false;
            if c_anc.is_some() || board.total_pieces() <= 5 {
                if c_anc.is_some() {
                    self.ghi_skips += 1;
                }
                let (fast_opt, c_sup50) = self.fast_child_eval(board, c_anc);
                child_r50[i] = c_sup50;
                if let Some((pn, dn, cyc, r50)) = fast_opt {
                    child_pn[i] = pn;
                    child_dn[i] = dn;
                    child_min_cyc[i] = cyc;
                    child_max_cyc[i] = if cyc == u16::MAX { 0 } else { cyc };
                    child_r50[i] |= r50;
                    resolved = true;
                }
            }
            if !resolved && c_anc.is_none() {
                let c_key = Self::make_pos_key(board);
                if let Some((entry, min_cyc, max_cyc)) = self.tt_get(c_key, board.halfmove_clock) {
                    self.tt_hits += 1;
                    child_pn[i] = entry.pn;
                    child_dn[i] = entry.dn;
                    child_min_cyc[i] = min_cyc;
                    child_max_cyc[i] = max_cyc;
                    child_r50[i] |= (entry.pn == 0 || entry.dn == 0) && entry.hmc_limit > 0;
                    resolved = true;
                }
            }
            if !resolved {
                if board.total_pieces() > 5 {
                    let (fast_opt, c_sup50) = self.fast_child_eval(board, c_anc);
                    child_r50[i] = c_sup50;
                    if let Some((pn, dn, cyc, r50)) = fast_opt {
                        child_pn[i] = pn;
                        child_dn[i] = dn;
                        child_min_cyc[i] = cyc;
                        child_max_cyc[i] = if cyc == u16::MAX { 0 } else { cyc };
                        child_r50[i] |= r50;
                        resolved = true;
                    }
                }
                if !resolved && self.config.use_heuristic_prior {
                    let (pn, dn) = self.heuristic_pn_dn(board);
                    child_pn[i] = pn;
                    child_dn[i] = dn;
                }
            }
            board.unmake_move(mv, undo);

            if (is_or && child_pn[i] == 0) || (!is_or && child_dn[i] == 0) {
                let (ret_pn, ret_dn) = if is_or { (0, INF) } else { (INF, 0) };
                return self.finish_mid(
                    board,
                    pos_key,
                    my_depth,
                    is_or,
                    ret_pn,
                    ret_dn,
                    child_min_cyc[i],
                    child_max_cyc[i],
                    child_r50[i] || self_sup50,
                    Some(mv),
                    legal,
                );
            }
        }

        let final_min_cyc;
        let final_max_cyc;
        let final_r50;
        let mut best_move = None;

        let (cur_pn, cur_dn) = loop {
            let (pn, dn, best_idx, second_val) = if is_or {
                let mut min_pn = INF;
                let mut second_pn = INF;
                let mut min_idx = 0usize;
                let mut sum_dn = 0u32;
                for i in 0..n_ch {
                    let p = child_pn[i];
                    if p < min_pn {
                        second_pn = min_pn;
                        min_pn = p;
                        min_idx = i;
                    } else if p < second_pn {
                        second_pn = p;
                    }
                    sum_dn = sum_dn.saturating_add(child_dn[i]).min(INF);
                }
                (min_pn, sum_dn, min_idx, second_pn)
            } else {
                let mut min_dn = INF;
                let mut second_dn = INF;
                let mut min_idx = 0usize;
                let mut sum_pn = 0u32;
                for i in 0..n_ch {
                    let d = child_dn[i];
                    if d < min_dn {
                        second_dn = min_dn;
                        min_dn = d;
                        min_idx = i;
                    } else if d < second_dn {
                        second_dn = d;
                    }
                    sum_pn = sum_pn.saturating_add(child_pn[i]).min(INF);
                }
                (sum_pn, min_dn, min_idx, second_dn)
            };

            if pn == 0 {
                if is_or {
                    best_move = Some(legal[best_idx]);
                    final_min_cyc = child_min_cyc[best_idx];
                    final_max_cyc = child_max_cyc[best_idx];
                    final_r50 = child_r50[best_idx] || self_sup50;
                } else {
                    final_min_cyc = child_min_cyc[..n_ch].iter().copied().min().unwrap_or(u16::MAX);
                    final_max_cyc = child_min_cyc[..n_ch]
                        .iter()
                        .zip(&child_max_cyc[..n_ch])
                        .filter(|(&mn, _)| mn < my_depth)
                        .map(|(_, &mx)| mx)
                        .max()
                        .unwrap_or(0);
                    final_r50 = self_sup50 || child_r50[..n_ch].iter().any(|&r| r);
                }
                break (pn, dn);
            }
            if dn == 0 {
                if !is_or {
                    best_move = Some(legal[best_idx]);
                    final_min_cyc = child_min_cyc[best_idx];
                    final_max_cyc = child_max_cyc[best_idx];
                    final_r50 = child_r50[best_idx] || self_sup50;
                } else {
                    final_min_cyc = child_min_cyc[..n_ch].iter().copied().min().unwrap_or(u16::MAX);
                    final_max_cyc = child_min_cyc[..n_ch]
                        .iter()
                        .zip(&child_max_cyc[..n_ch])
                        .filter(|(&mn, _)| mn < my_depth)
                        .map(|(_, &mx)| mx)
                        .max()
                        .unwrap_or(0);
                    final_r50 = self_sup50 || child_r50[..n_ch].iter().any(|&r| r);
                }
                break (pn, dn);
            }
            if pn >= th_pn || dn >= th_dn || self.aborted {
                best_move = Some(legal[best_idx]);
                final_min_cyc = u16::MAX;
                final_max_cyc = 0;
                final_r50 = self_sup50 || child_r50[..n_ch].iter().any(|&r| r);
                break (pn, dn);
            }

            let (c_th_pn, c_th_dn) = if is_or {
                let delta = (second_val >> 2).max(1);
                let c_pn = th_pn.min(second_val.saturating_add(delta)).min(INF);
                let c_dn = if th_dn >= INF {
                    INF
                } else {
                    (th_dn - dn).saturating_add(child_dn[best_idx]).min(INF)
                };
                (c_pn, c_dn)
            } else {
                let c_pn = if th_pn >= INF {
                    INF
                } else {
                    (th_pn - pn).saturating_add(child_pn[best_idx]).min(INF)
                };
                let delta = (second_val >> 2).max(1);
                let c_dn = th_dn.min(second_val.saturating_add(delta)).min(INF);
                (c_pn, c_dn)
            };

            let mv = legal[best_idx];
            let undo = board.make_move(mv);
            let c_res = self.mid(board, c_th_pn, c_th_dn);
            board.unmake_move(mv, undo);

            child_pn[best_idx] = c_res.pn;
            child_dn[best_idx] = c_res.dn;
            child_min_cyc[best_idx] = c_res.min_cyc;
            child_max_cyc[best_idx] = c_res.max_cyc;
            child_r50[best_idx] |= c_res.relied_50;
        };

        self.finish_mid(
            board,
            pos_key,
            my_depth,
            is_or,
            cur_pn,
            cur_dn,
            final_min_cyc,
            final_max_cyc,
            final_r50,
            best_move,
            legal,
        )
    }

    pub fn solve(&mut self, root: &Board) -> MicroSolveResult {
        self.cycle_witnesses.clear();
        self.witness_map.clear();
        self.path_stack.clear();
        self.path_sigs.clear();
        self.path_bloom = [0u8; 1024];
        self.move_pool.clear();
        self.nodes_expanded = 0;
        self.tb_cutoffs = 0;
        self.tt_hits = 0;
        self.ghi_skips = 0;
        self.start = Instant::now();
        self.aborted = false;

        let mut b = root.clone();
        let res = self.mid(&mut b, INF, INF);
        let mut status = if self.aborted {
            SolveStatus::UnknownTimeout
        } else if res.pn == 0 {
            SolveStatus::Proven
        } else if res.dn == 0 {
            SolveStatus::Disproven
        } else {
            SolveStatus::UnknownTimeout
        };

        let (certificate, verify_report, tb_dag_verified, tb_dag_nodes, tb_dag) = match status {
            SolveStatus::Proven | SolveStatus::Disproven => {
                let proven = status == SolveStatus::Proven;
                let (extracted, tb_ok, dag_opt) = self.extract_and_verify_tb_dag(root, proven);
                let tb_n = dag_opt.as_ref().map_or(0, |d| d.len());
                if !extracted {
                    status = SolveStatus::UnknownTimeout;
                    (None, None, false, 0, None)
                } else {
                    let (cert_opt, vr_opt) = if tb_ok && tb_n <= 2_000 {
                        if let Some(cert) = self.extract_standalone_certificate(root, proven) {
                            let trimmed = trim_certificate(&cert);
                            let vr = verify_certificate(&trimmed);
                            (Some(trimmed), Some(vr))
                        } else {
                            (None, None)
                        }
                    } else {
                        (None, None)
                    };
                    (cert_opt, vr_opt, tb_ok, tb_n, dag_opt)
                }
            }
            SolveStatus::UnknownTimeout => (None, None, false, 0, None),
        };

        MicroSolveResult {
            status,
            nodes_expanded: self.nodes_expanded,
            tb_cutoffs: self.tb_cutoffs,
            tt_hits: self.tt_hits,
            ghi_skips: self.ghi_skips,
            wall_ms: self.start.elapsed().as_secs_f64() * 1000.0,
            certificate,
            verify_report,
            tb_dag_verified,
            tb_dag_nodes,
            tb_dag,
        }
    }

    #[inline]
    fn tb_satisfies_witness(goal: SolveGoal, proven: bool, side: Color, out: RetroOutcome) -> bool {
        match goal {
            SolveGoal::ForceWin { attacker } => {
                let attacker_wins = matches!((side, out), (s, RetroOutcome::Win(_)) if s == attacker)
                    || matches!((side, out), (s, RetroOutcome::Loss(_)) if s != attacker);
                attacker_wins == proven
            }
            SolveGoal::ForceAtLeastDraw { defender } => {
                let opp_wins = matches!((side, out), (s, RetroOutcome::Win(_)) if s != defender)
                    || matches!((side, out), (s, RetroOutcome::Loss(_)) if s == defender);
                (!opp_wins) == proven
            }
        }
    }

    fn extract_and_verify_tb_dag(
        &self,
        root: &Board,
        proven: bool,
    ) -> (bool, bool, Option<Vec<TbDagNode>>) {
        let mut board = root.clone();
        let mut nodes: Vec<TbDagNode> = Vec::new();
        let mut dag_cache: HashMap<u64, usize> = HashMap::new();
        let mut active_nodes: HashMap<u64, usize> = HashMap::new();
        let mut active_by_hash: HashMap<u64, usize> = HashMap::new();
        let mut path_stack: Vec<u64> = Vec::with_capacity(256);
        let deadline = Instant::now() + std::time::Duration::from_millis(5_000);
        let mut timed_out = false;
        let mut checks = 0u32;

        let Ok(root_idx) = self.build_tb_dag_dfs(
            &mut board,
            0,
            proven,
            deadline,
            &mut timed_out,
            &mut checks,
            &mut nodes,
            &mut dag_cache,
            &mut active_nodes,
            &mut active_by_hash,
            &mut path_stack,
        ) else {
            return (false, false, None);
        };

        // Independent soundness replay verification with TB leaf checks
        let mut v_board = root.clone();
        let mut v_active: HashSet<usize> = HashSet::new();
        let mut v_free: HashSet<usize> = HashSet::new();
        let mut v_hmc: HashSet<(usize, u16)> = HashSet::new();
        let mut v_stack: Vec<u64> = Vec::with_capacity(256);
        let strict_win = self.config.goal.witness_is_strict_win(proven);
        let v_deadline = Instant::now() + std::time::Duration::from_millis(5_000);
        let mut v_checks = 0u32;
        let (ok, _) = self.verify_tb_dag_dfs(
            &nodes,
            root_idx,
            &mut v_board,
            strict_win,
            proven,
            v_deadline,
            &mut v_checks,
            &mut v_active,
            &mut v_free,
            &mut v_hmc,
            &mut v_stack,
        );
        if ok {
            (true, true, Some(trim_tb_dag(&nodes, root_idx)))
        } else {
            (true, false, None)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_tb_dag_dfs(
        &self,
        board: &mut Board,
        path_sig: u64,
        proven: bool,
        deadline: Instant,
        timed_out: &mut bool,
        checks: &mut u32,
        nodes: &mut Vec<TbDagNode>,
        dag_cache: &mut HashMap<u64, usize>,
        active_nodes: &mut HashMap<u64, usize>,
        active_by_hash: &mut HashMap<u64, usize>,
        path_stack: &mut Vec<u64>,
    ) -> Result<usize, ()> {
        if *timed_out || nodes.len() > 250_000 {
            *timed_out = true;
            return Err(());
        }
        *checks = checks.wrapping_add(1);
        if (*checks & 255) == 0 && Instant::now() >= deadline {
            *timed_out = true;
            return Err(());
        }

        let strict_win = matches!(self.config.goal, SolveGoal::ForceWin { .. }) && proven;
        let rep_count = Self::count_hash(path_stack, board.pos_hash);
        let cache_key = if !strict_win && board.halfmove_clock < 90 {
            Self::make_pos_key(board)
        } else {
            Self::make_hmc_key(board)
        };
        let next_sig = Self::advance_sig(path_sig, board.pos_hash);

        if rep_count == 0 {
            if let Some(&existing_idx) = dag_cache.get(&cache_key) {
                return Ok(existing_idx);
            }
        }

        let node_idx = nodes.len();
        let is_or = self.config.goal.is_or_node(board.side);
        nodes.push(TbDagNode {
            state_hash: board.pos_hash,
            is_or_node: is_or,
            edges: Vec::new(),
        });
        if rep_count == 0 {
            dag_cache.insert(cache_key, node_idx);
        }
        active_nodes.insert(cache_key, node_idx);
        let prev_hash = active_by_hash.insert(board.pos_hash, node_idx);
        path_stack.push(board.pos_hash);

        let witness_chooses_one = if proven { is_or } else { !is_or };
        let mut legal = Vec::with_capacity(48);
        board.generate_legal_moves(&mut legal);
        let mut edges = Vec::new();
        let mut ok = true;

        let candidates_opt = if witness_chooses_one {
            Some(self.rank_witness_candidates(
                board,
                cache_key,
                next_sig,
                proven,
                strict_win,
                &legal,
                dag_cache,
                active_nodes,
                active_by_hash,
                path_stack,
            ))
        } else {
            None
        };

        let mut expand_tb_child = |b: &mut Board, mv: Move| -> Result<TbDagTarget, ()> {
            let undo = b.make_move(mv);
            let c_rep = Self::count_hash(path_stack, b.pos_hash);
            let c_key = if !strict_win && b.halfmove_clock < 90 {
                Self::make_pos_key(b)
            } else {
                Self::make_hmc_key(b)
            };

            let res = if let Some(reason) = Self::terminal_only(b, c_rep, &mut Vec::new()) {
                if Self::terminal_satisfies_witness(self.config.goal, proven, b, reason) {
                    Ok(TbDagTarget::Terminal)
                } else {
                    Err(())
                }
            } else if b.total_pieces() <= 5
                && !Self::side_has_castling(
                    b.castling,
                    Self::witness_opponent(self.config.goal, proven),
                )
                && self.tb.probe_raw_ignore_castling(b).map_or(false, |out| {
                    let d = match out {
                        RetroOutcome::Win(d) | RetroOutcome::Loss(d) => d,
                        RetroOutcome::Draw => 0,
                    };
                    Self::tb_satisfies_witness(self.config.goal, proven, b.side, out)
                        && (!strict_win || out == RetroOutcome::Draw || b.halfmove_clock + d < 98)
                })
            {
                Ok(TbDagTarget::TbLeaf)
            } else if !strict_win && c_rep >= 1 {
                if let Some(&idx) = active_nodes.get(&c_key) {
                    Ok(TbDagTarget::Node(idx))
                } else if let Some(&idx) = active_by_hash.get(&b.pos_hash) {
                    Ok(TbDagTarget::Node(idx))
                } else if let Some(&idx) = dag_cache.get(&c_key) {
                    Ok(TbDagTarget::Node(idx))
                } else {
                    Err(())
                }
            } else if active_by_hash.contains_key(&b.pos_hash) && strict_win {
                Err(())
            } else if c_rep == 0 {
                if let Some(&idx) = dag_cache.get(&c_key) {
                    Ok(TbDagTarget::Node(idx))
                } else {
                    self.build_tb_dag_dfs(
                        b,
                        next_sig,
                        proven,
                        deadline,
                        timed_out,
                        checks,
                        nodes,
                        dag_cache,
                        active_nodes,
                        active_by_hash,
                        path_stack,
                    )
                    .map(TbDagTarget::Node)
                }
            } else {
                self.build_tb_dag_dfs(
                    b,
                    next_sig,
                    proven,
                    deadline,
                    timed_out,
                    checks,
                    nodes,
                    dag_cache,
                    active_nodes,
                    active_by_hash,
                    path_stack,
                )
                .map(TbDagTarget::Node)
            };

            b.unmake_move(mv, undo);
            res
        };

        if let Some(candidates) = candidates_opt {
            let mut chosen = None;
            for mv in candidates {
                match expand_tb_child(board, mv) {
                    Ok(t) => {
                        chosen = Some((mv, t));
                        break;
                    }
                    Err(()) => {
                        if Instant::now() >= deadline {
                            break;
                        }
                    }
                }
            }
            if let Some(e) = chosen {
                edges.push(e);
            } else {
                ok = false;
            }
        } else {
            for &mv in &legal {
                if let Ok(t) = expand_tb_child(board, mv) {
                    edges.push((mv, t));
                } else {
                    ok = false;
                    break;
                }
            }
        }

        path_stack.pop();
        active_nodes.remove(&cache_key);
        match prev_hash {
            Some(old) => {
                active_by_hash.insert(board.pos_hash, old);
            }
            None => {
                active_by_hash.remove(&board.pos_hash);
            }
        }

        if ok {
            nodes[node_idx].edges = edges;
            Ok(node_idx)
        } else {
            if rep_count == 0 {
                dag_cache.remove(&cache_key);
            }
            Err(())
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn verify_tb_dag_dfs(
        &self,
        nodes: &[TbDagNode],
        node_idx: usize,
        board: &mut Board,
        strict_win: bool,
        proven: bool,
        deadline: Instant,
        checks: &mut u32,
        active: &mut HashSet<usize>,
        verified_free: &mut HashSet<usize>,
        verified_hmc: &mut HashSet<(usize, u16)>,
        stack: &mut Vec<u64>,
    ) -> (bool, bool) {
        *checks = checks.wrapping_add(1);
        if (*checks & 1023) == 0 && Instant::now() >= deadline {
            return (false, false);
        }
        if node_idx >= nodes.len() {
            return (false, false);
        }
        let node = &nodes[node_idx];
        if node.state_hash != board.pos_hash {
            return (false, false);
        }
        if !active.insert(node_idx) {
            return (!strict_win, false);
        }
        let prev_cnt = Self::count_hash(stack, board.pos_hash);
        if prev_cnt >= 1 && !strict_win {
            active.remove(&node_idx);
            return (true, false);
        }
        if prev_cnt == 0 {
            if verified_free.contains(&node_idx) {
                active.remove(&node_idx);
                return (true, false);
            }
            if verified_hmc.contains(&(node_idx, board.halfmove_clock)) {
                active.remove(&node_idx);
                return (true, true);
            }
        }

        stack.push(board.pos_hash);
        let mut legal = Vec::with_capacity(48);
        board.generate_legal_moves(&mut legal);
        let witness_one = if proven {
            node.is_or_node
        } else {
            !node.is_or_node
        };

        let mut ok = true;
        let mut node_used_50 = false;
        if witness_one {
            if node.edges.len() != 1 || !legal.contains(&node.edges[0].0) {
                ok = false;
            }
        } else if node.edges.len() != legal.len() {
            ok = false;
        } else {
            let mut seen = HashSet::with_capacity(legal.len());
            for &(mv, _) in &node.edges {
                if !legal.contains(&mv) || !seen.insert(mv) {
                    ok = false;
                    break;
                }
            }
        }

        if ok {
            for &(mv, target) in &node.edges {
                let undo = board.make_move(mv);
                let (child_ok, child_u50) = match target {
                    TbDagTarget::Node(ci) => self.verify_tb_dag_dfs(
                        nodes,
                        ci,
                        board,
                        strict_win,
                        proven,
                        deadline,
                        checks,
                        active,
                        verified_free,
                        verified_hmc,
                        stack,
                    ),
                    TbDagTarget::Terminal => {
                        let rep = Self::count_hash(stack, board.pos_hash);
                        match Self::terminal_only(board, rep, &mut Vec::new()) {
                            Some(TerminalReason::Checkmate) => {
                                let winner = board.side.opposite();
                                let win = match self.config.goal {
                                    SolveGoal::ForceWin { attacker } => winner == attacker,
                                    SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
                                };
                                (win == proven, false)
                            }
                            Some(reason) => {
                                let win = matches!(self.config.goal, SolveGoal::ForceAtLeastDraw { .. });
                                (
                                    win == proven,
                                    matches!(reason, TerminalReason::FiftyMoveRule),
                                )
                            }
                            None => (false, false),
                        }
                    }
                    TbDagTarget::TbLeaf => {
                        if board.total_pieces() > 5
                            || Self::side_has_castling(
                                board.castling,
                                Self::witness_opponent(self.config.goal, proven),
                            )
                        {
                            (false, false)
                        } else if let Some(out) = self.tb.probe_raw_ignore_castling(board) {
                            let d = match out {
                                RetroOutcome::Win(d) | RetroOutcome::Loss(d) => d,
                                RetroOutcome::Draw => 0,
                            };
                            let leaf_ok = Self::tb_satisfies_witness(
                                self.config.goal,
                                proven,
                                board.side,
                                out,
                            ) && (!strict_win
                                || out == RetroOutcome::Draw
                                || board.halfmove_clock + d < 98);
                            (leaf_ok, strict_win && out != RetroOutcome::Draw)
                        } else {
                            (false, false)
                        }
                    }
                };
                board.unmake_move(mv, undo);
                node_used_50 |= child_u50;
                if !child_ok {
                    ok = false;
                    break;
                }
            }
        }

        stack.pop();
        if ok && prev_cnt == 0 {
            if node_used_50 {
                verified_hmc.insert((node_idx, board.halfmove_clock));
            } else {
                verified_free.insert(node_idx);
            }
        }
        active.remove(&node_idx);
        (ok, node_used_50)
    }

    fn extract_standalone_certificate(
        &self,
        root: &Board,
        proven: bool,
    ) -> Option<ProofCertificate> {
        let mut board = root.clone();
        let root_fen = board.to_fen();
        let mut nodes: Vec<ProofNode> = Vec::new();
        let mut dag_cache: HashMap<u64, usize> = HashMap::new();
        let mut active_nodes: HashMap<u64, usize> = HashMap::new();
        let mut active_by_hash: HashMap<u64, usize> = HashMap::new();
        let mut path_stack: Vec<u64> = Vec::with_capacity(256);
        let mut legal = Vec::new();

        if let Some(reason) = Self::terminal_only(&mut board, 0, &mut legal) {
            return Some(ProofCertificate {
                variant: root.variant,
                root_fen,
                goal: self.config.goal,
                max_ply: None,
                proven,
                root_idx: 0,
                nodes: Vec::new(),
                root_terminal: Some(reason),
            });
        }

        let deadline = Instant::now() + std::time::Duration::from_millis(2_000);
        let mut timed_out = false;
        let mut checks = 0u32;
        let root_idx = self.build_cert_dfs(
            &mut board,
            0,
            0,
            proven,
            deadline,
            &mut timed_out,
            &mut checks,
            &mut nodes,
            &mut dag_cache,
            &mut active_nodes,
            &mut active_by_hash,
            &mut path_stack,
        )?;

        Some(ProofCertificate {
            variant: root.variant,
            root_fen,
            goal: self.config.goal,
            max_ply: None,
            proven,
            root_idx,
            nodes,
            root_terminal: None,
        })
    }

    #[inline]
    fn terminal_satisfies_witness(
        goal: SolveGoal,
        proven: bool,
        board: &Board,
        reason: TerminalReason,
    ) -> bool {
        let prover_won = match reason {
            TerminalReason::Checkmate => {
                let winner = board.side.opposite();
                match goal {
                    SolveGoal::ForceWin { attacker } => winner == attacker,
                    SolveGoal::ForceAtLeastDraw { defender } => winner == defender,
                }
            }
            _ => matches!(goal, SolveGoal::ForceAtLeastDraw { .. }),
        };
        prover_won == proven
    }

    fn terminal_only(
        board: &mut Board,
        rep_count: u8,
        legal: &mut Vec<Move>,
    ) -> Option<TerminalReason> {
        if rep_count >= 2 {
            return Some(TerminalReason::ThreefoldRepetition);
        }
        if board.is_insufficient_material() {
            return Some(TerminalReason::InsufficientMaterial);
        }
        board.generate_legal_moves(legal);
        if legal.is_empty() {
            if board.is_in_check(board.side) {
                Some(TerminalReason::Checkmate)
            } else {
                Some(TerminalReason::Stalemate)
            }
        } else if board.halfmove_clock >= 100 {
            Some(TerminalReason::FiftyMoveRule)
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_cert_dfs(
        &self,
        board: &mut Board,
        ply: u16,
        path_sig: u64,
        proven: bool,
        deadline: Instant,
        timed_out: &mut bool,
        checks: &mut u32,
        nodes: &mut Vec<ProofNode>,
        dag_cache: &mut HashMap<u64, usize>,
        active_nodes: &mut HashMap<u64, usize>,
        active_by_hash: &mut HashMap<u64, usize>,
        path_stack: &mut Vec<u64>,
    ) -> Option<usize> {
        if *timed_out || nodes.len() > 50_000 {
            *timed_out = true;
            return None;
        }
        *checks = checks.wrapping_add(1);
        if (*checks & 255) == 0 && Instant::now() >= deadline {
            *timed_out = true;
            return None;
        }
        let rep_count = Self::count_hash(path_stack, board.pos_hash);
        let tt_key = Self::make_hmc_key(board);
        let next_sig = Self::advance_sig(path_sig, board.pos_hash);

        if rep_count == 0 {
            if let Some(&existing_idx) = dag_cache.get(&tt_key) {
                return Some(existing_idx);
            }
        }

        let node_idx = nodes.len();
        let is_or = self.config.goal.is_or_node(board.side);
        nodes.push(ProofNode {
            state_hash: board.pos_hash,
            halfmove_clock: board.halfmove_clock,
            ply,
            is_or_node: is_or,
            edges: Vec::new(),
        });

        if rep_count == 0 {
            dag_cache.insert(tt_key, node_idx);
        }
        active_nodes.insert(tt_key, node_idx);
        let prev_active_hash = active_by_hash.insert(board.pos_hash, node_idx);
        path_stack.push(board.pos_hash);

        let witness_chooses_one = if proven { is_or } else { !is_or };
        let strict_win = matches!(self.config.goal, SolveGoal::ForceWin { .. }) && proven;

        let mut legal = Vec::with_capacity(48);
        board.generate_legal_moves(&mut legal);
        let mut edges = Vec::new();
        let mut ok = true;

        if witness_chooses_one {
            let candidates = self.rank_witness_candidates(
                board,
                tt_key,
                next_sig,
                proven,
                strict_win,
                &legal,
                dag_cache,
                active_nodes,
                active_by_hash,
                path_stack,
            );
            let mut chosen_edge = None;
            for mv in candidates {
                if *timed_out {
                    break;
                }
                if let Some(target) = self.expand_child(
                    board,
                    mv,
                    ply,
                    next_sig,
                    proven,
                    strict_win,
                    deadline,
                    timed_out,
                    checks,
                    nodes,
                    dag_cache,
                    active_nodes,
                    active_by_hash,
                    path_stack,
                ) {
                    chosen_edge = Some((mv, target));
                    break;
                }
            }
            if let Some(e) = chosen_edge {
                edges.push(e);
            } else {
                ok = false;
            }
        } else {
            for &mv in &legal {
                if *timed_out {
                    ok = false;
                    break;
                }
                if let Some(target) = self.expand_child(
                    board,
                    mv,
                    ply,
                    next_sig,
                    proven,
                    strict_win,
                    deadline,
                    timed_out,
                    checks,
                    nodes,
                    dag_cache,
                    active_nodes,
                    active_by_hash,
                    path_stack,
                ) {
                    edges.push((mv, target));
                } else {
                    ok = false;
                    break;
                }
            }
        }

        path_stack.pop();
        active_nodes.remove(&tt_key);
        match prev_active_hash {
            Some(old) => {
                active_by_hash.insert(board.pos_hash, old);
            }
            None => {
                active_by_hash.remove(&board.pos_hash);
            }
        }

        if ok {
            nodes[node_idx].edges = edges;
            Some(node_idx)
        } else {
            if rep_count == 0 {
                dag_cache.remove(&tt_key);
            }
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn expand_child(
        &self,
        board: &mut Board,
        mv: Move,
        ply: u16,
        next_sig: u64,
        proven: bool,
        strict_win: bool,
        deadline: Instant,
        timed_out: &mut bool,
        checks: &mut u32,
        nodes: &mut Vec<ProofNode>,
        dag_cache: &mut HashMap<u64, usize>,
        active_nodes: &mut HashMap<u64, usize>,
        active_by_hash: &mut HashMap<u64, usize>,
        path_stack: &mut Vec<u64>,
    ) -> Option<ProofEdgeTarget> {
        let undo = board.make_move(mv);
        let c_rep = Self::count_hash(path_stack, board.pos_hash);
        let c_key = Self::make_hmc_key(board);

        let target = if let Some(reason) = Self::terminal_only(board, c_rep, &mut Vec::new()) {
            if Self::terminal_satisfies_witness(self.config.goal, proven, board, reason) {
                Some(ProofEdgeTarget::Terminal(reason))
            } else {
                None
            }
        } else if !strict_win && c_rep >= 1 {
            if let Some(&idx) = active_nodes.get(&c_key) {
                Some(ProofEdgeTarget::Node(idx))
            } else if let Some(&idx) = active_by_hash.get(&board.pos_hash) {
                Some(ProofEdgeTarget::Node(idx))
            } else if let Some(&idx) = dag_cache.get(&c_key) {
                Some(ProofEdgeTarget::Node(idx))
            } else {
                None
            }
        } else if let Some(&idx) = active_nodes.get(&c_key) {
            if !strict_win {
                Some(ProofEdgeTarget::Node(idx))
            } else {
                None
            }
        } else if active_by_hash.contains_key(&board.pos_hash) && strict_win {
            None
        } else if c_rep == 0 {
            if let Some(&idx) = dag_cache.get(&c_key) {
                Some(ProofEdgeTarget::Node(idx))
            } else {
                self.build_cert_dfs(
                    board,
                    ply + 1,
                    next_sig,
                    proven,
                    deadline,
                    timed_out,
                    checks,
                    nodes,
                    dag_cache,
                    active_nodes,
                    active_by_hash,
                    path_stack,
                )
                .map(ProofEdgeTarget::Node)
            }
        } else {
            self.build_cert_dfs(
                board,
                ply + 1,
                next_sig,
                proven,
                deadline,
                timed_out,
                checks,
                nodes,
                dag_cache,
                active_nodes,
                active_by_hash,
                path_stack,
            )
            .map(ProofEdgeTarget::Node)
        };

        board.unmake_move(mv, undo);
        target
    }

    #[allow(clippy::too_many_arguments)]
    fn rank_witness_candidates(
        &self,
        board: &mut Board,
        _tt_key: u64,
        _next_sig: u64,
        proven: bool,
        strict_win: bool,
        legal: &[Move],
        dag_cache: &HashMap<u64, usize>,
        active_nodes: &HashMap<u64, usize>,
        active_by_hash: &HashMap<u64, usize>,
        path_stack: &[u64],
    ) -> Vec<Move> {
        let mut ranked: Vec<Move> = Vec::with_capacity(legal.len());
        #[inline]
        fn push_uniq(ranked: &mut Vec<Move>, mv: Move) {
            if !ranked.contains(&mv) {
                ranked.push(mv);
            }
        }

        // 1) Inside <=5-piece solved TB: optimal or cycle-closing witness move
        if board.total_pieces() <= 5 && self.tb.probe_raw_ignore_castling(board).is_some() {
            let opp = Self::witness_opponent(self.config.goal, proven);
            if !strict_win {
                for &mv in legal {
                    let undo = board.make_move(mv);
                    let c_rep = Self::count_hash(path_stack, board.pos_hash);
                    let c_key = if !strict_win && board.halfmove_clock < 90 {
                        Self::make_pos_key(board)
                    } else {
                        Self::make_hmc_key(board)
                    };
                    let safe_draw = !Self::side_has_castling(board.castling, opp)
                        && self.tb.probe_raw_ignore_castling(board).map_or(false, |o| {
                            Self::tb_satisfies_witness(self.config.goal, proven, board.side, o)
                        });
                    let closes_now = (c_rep >= 1 && active_by_hash.contains_key(&board.pos_hash))
                        || dag_cache.contains_key(&c_key)
                        || board.is_insufficient_material();
                    board.unmake_move(mv, undo);
                    if safe_draw && closes_now {
                        push_uniq(&mut ranked, mv);
                    }
                }
            }
            if let Some((mv, _)) = self.tb.best_move(board) {
                let undo = board.make_move(mv);
                let ok = !(strict_win && active_by_hash.contains_key(&board.pos_hash));
                board.unmake_move(mv, undo);
                if ok {
                    push_uniq(&mut ranked, mv);
                }
            }
        }

        // 2) Path-specific cycle witness
        for &anc in path_stack.iter().rev() {
            if let Some(&mv) = self.cycle_witnesses.get(&(anc, board.pos_hash)) {
                if legal.contains(&mv) {
                    let undo = board.make_move(mv);
                    let ok = !(strict_win && active_by_hash.contains_key(&board.pos_hash));
                    board.unmake_move(mv, undo);
                    if ok {
                        push_uniq(&mut ranked, mv);
                    }
                }
            }
        }

        let pos_key = Self::make_pos_key(board);

        // 3) Dedicated eviction-safe witness_map
        if let Some(&mv) = self.witness_map.get(&pos_key) {
            if legal.contains(&mv) {
                let undo = board.make_move(mv);
                let ok = !(strict_win && active_by_hash.contains_key(&board.pos_hash));
                board.unmake_move(mv, undo);
                if ok {
                    push_uniq(&mut ranked, mv);
                }
            }
        }

        // 4) TT witness
        if let Some((entry, _, _)) = self.tt_get(pos_key, board.halfmove_clock) {
            if let Some(mv) = entry.best_move {
                if legal.contains(&mv) {
                    let undo = board.make_move(mv);
                    let ok = !(strict_win && active_by_hash.contains_key(&board.pos_hash));
                    board.unmake_move(mv, undo);
                    if ok {
                        push_uniq(&mut ranked, mv);
                    }
                }
            }
        }

        // 5) Proven children in TT / terminals / active cycle closes
        for &mv in legal {
            let undo = board.make_move(mv);
            let c_rep = Self::count_hash(path_stack, board.pos_hash);
            let c_key = Self::make_hmc_key(board);
            let c_pos_key = Self::make_pos_key(board);
            if strict_win
                && (active_by_hash.contains_key(&board.pos_hash) || active_nodes.contains_key(&c_key))
            {
                board.unmake_move(mv, undo);
                continue;
            }
            let term_ok = if let Some(r) = Self::terminal_only(board, c_rep, &mut Vec::new()) {
                let prover_wins = match r {
                    TerminalReason::Checkmate => match self.config.goal {
                        SolveGoal::ForceWin { attacker } => board.side != attacker,
                        SolveGoal::ForceAtLeastDraw { defender } => board.side != defender,
                    },
                    _ => matches!(self.config.goal, SolveGoal::ForceAtLeastDraw { .. }),
                };
                prover_wins == proven
            } else {
                false
            };
            let tt_ok = self
                .tt_get(c_pos_key, board.halfmove_clock)
                .map_or(false, |(e, _, _)| {
                    if proven {
                        e.pn == 0
                    } else {
                        e.dn == 0
                    }
                });
            let cycle_ok = !strict_win && c_rep >= 1 && active_by_hash.contains_key(&board.pos_hash);
            board.unmake_move(mv, undo);
            if term_ok || tt_ok || cycle_ok {
                push_uniq(&mut ranked, mv);
            }
        }

        // 6) Fallback candidates (only if neither witness_map nor TT had a match)
        for &mv in legal {
            if strict_win {
                let undo = board.make_move(mv);
                let cyc = active_by_hash.contains_key(&board.pos_hash);
                board.unmake_move(mv, undo);
                if cyc {
                    continue;
                }
            }
            push_uniq(&mut ranked, mv);
        }

        ranked
    }
}
