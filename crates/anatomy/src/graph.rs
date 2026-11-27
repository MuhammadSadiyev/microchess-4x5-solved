use board_core::types::{file_of, rank_of, sq_of};
use board_core::{Board, Color, Move, PieceKind, Variant};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BoardKey {
    pub pieces: [[u64; 6]; 2],
    pub side: u8,
    pub castling: u8,
    pub ep: u8,
}

impl BoardKey {
    pub fn from_board(b: &Board) -> Self {
        Self {
            pieces: b.pieces,
            side: b.side as u8,
            castling: b.castling,
            ep: b.effective_ep_sq().unwrap_or(255),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetroOutcome {
    Win(u16),
    Loss(u16),
    Draw,
}

#[derive(Debug, Clone)]
pub struct StateGraph {
    pub variant: Variant,
    pub root_idx: usize,
    pub states: Vec<Board>,
    pub keys: Vec<BoardKey>,
    pub edges: Vec<Vec<(Move, usize)>>,
    pub reverse_edges: Vec<Vec<usize>>,
    pub state_to_idx: HashMap<BoardKey, usize>,
    pub terminal_insufficient: Vec<bool>,
}

pub fn build_reachable_graph(root: &Board, max_states: usize) -> Result<StateGraph, String> {
    let mut states = Vec::new();
    let mut keys = Vec::new();
    let mut edges = Vec::new();
    let mut reverse_edges = Vec::new();
    let mut terminal_insufficient = Vec::new();
    let mut state_to_idx = HashMap::new();
    let mut queue = VecDeque::new();

    let root_key = BoardKey::from_board(root);
    state_to_idx.insert(root_key, 0);
    states.push(root.clone());
    keys.push(root_key);
    edges.push(Vec::new());
    reverse_edges.push(Vec::new());
    terminal_insufficient.push(root.is_insufficient_material());
    queue.push_back(0usize);

    let mut legal = Vec::with_capacity(64);
    while let Some(u) = queue.pop_front() {
        if terminal_insufficient[u] {
            continue;
        }
        let mut board = states[u].clone();
        board.generate_legal_moves(&mut legal);
        let mut u_edges = Vec::with_capacity(legal.len());
        for &mv in &legal {
            let undo = board.make_move(mv);
            let c_key = BoardKey::from_board(&board);
            let v = if let Some(&idx) = state_to_idx.get(&c_key) {
                idx
            } else {
                if states.len() >= max_states {
                    return Err(format!(
                        "State graph exceeded max_states ({max_states}) on {:?}",
                        root.variant
                    ));
                }
                let idx = states.len();
                state_to_idx.insert(c_key, idx);
                states.push(board.clone());
                keys.push(c_key);
                edges.push(Vec::new());
                reverse_edges.push(Vec::new());
                terminal_insufficient.push(board.is_insufficient_material());
                queue.push_back(idx);
                idx
            };
            u_edges.push((mv, v));
            reverse_edges[v].push(u);
            board.unmake_move(mv, undo);
        }
        edges[u] = u_edges;
    }

    Ok(StateGraph {
        variant: root.variant,
        root_idx: 0,
        states,
        keys,
        edges,
        reverse_edges,
        state_to_idx,
        terminal_insufficient,
    })
}

/// Exact fixed-point retrograde solver on a closed `StateGraph`.
pub fn solve_retrograde(graph: &StateGraph) -> Vec<RetroOutcome> {
    let n = graph.states.len();
    let mut outcomes = vec![RetroOutcome::Draw; n];
    let mut resolved = vec![false; n];
    let mut remaining = vec![0usize; n];
    let mut queue: VecDeque<usize> = VecDeque::new();

    for u in 0..n {
        if graph.terminal_insufficient[u] {
            resolved[u] = true;
            outcomes[u] = RetroOutcome::Draw;
            continue;
        }
        if graph.edges[u].is_empty() {
            resolved[u] = true;
            if graph.states[u].is_in_check(graph.states[u].side) {
                outcomes[u] = RetroOutcome::Loss(0);
                queue.push_back(u);
            } else {
                outcomes[u] = RetroOutcome::Draw;
            }
        } else {
            remaining[u] = graph.edges[u].len();
        }
    }

    while let Some(v) = queue.pop_front() {
        match outcomes[v] {
            RetroOutcome::Loss(d) => {
                for &u in &graph.reverse_edges[v] {
                    if !resolved[u] {
                        resolved[u] = true;
                        outcomes[u] = RetroOutcome::Win(d + 1);
                        queue.push_back(u);
                    }
                }
            }
            RetroOutcome::Win(d) => {
                for &u in &graph.reverse_edges[v] {
                    if !resolved[u] {
                        remaining[u] -= 1;
                        if remaining[u] == 0 {
                            resolved[u] = true;
                            outcomes[u] = RetroOutcome::Loss(d + 1);
                            queue.push_back(u);
                        }
                    }
                }
            }
            RetroOutcome::Draw => {}
        }
    }

    outcomes
}

/// Canonical pawnless signature: counts of [N, B, R, Q] for White and Black (each has 1 King).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PawnlessSig {
    pub white: [u8; 4],
    pub black: [u8; 4],
}

impl PawnlessSig {
    pub fn from_slices(w: &[PieceKind], b: &[PieceKind]) -> Self {
        let mut white = [0u8; 4];
        let mut black = [0u8; 4];
        for &pk in w {
            match pk {
                PieceKind::Knight => white[0] += 1,
                PieceKind::Bishop => white[1] += 1,
                PieceKind::Rook => white[2] += 1,
                PieceKind::Queen => white[3] += 1,
                _ => {}
            }
        }
        for &pk in b {
            match pk {
                PieceKind::Knight => black[0] += 1,
                PieceKind::Bishop => black[1] += 1,
                PieceKind::Rook => black[2] += 1,
                PieceKind::Queen => black[3] += 1,
                _ => {}
            }
        }
        Self { white, black }
    }

    pub fn from_board(b: &Board) -> Self {
        let mut white = [0u8; 4];
        let mut black = [0u8; 4];
        for (i, pk) in [
            PieceKind::Knight,
            PieceKind::Bishop,
            PieceKind::Rook,
            PieceKind::Queen,
        ]
        .iter()
        .enumerate()
        {
            white[i] = b.pieces[0][pk.index()].count_ones() as u8;
            black[i] = b.pieces[1][pk.index()].count_ones() as u8;
        }
        Self { white, black }
    }

    pub fn total_pieces(self) -> u32 {
        2 + self.white.iter().map(|&x| x as u32).sum::<u32>()
            + self.black.iter().map(|&x| x as u32).sum::<u32>()
    }

    pub fn is_insufficient_material(self) -> bool {
        if self.white[2] > 0 || self.white[3] > 0 || self.black[2] > 0 || self.black[3] > 0 {
            return false;
        }
        let w_minor = self.white[0] + self.white[1];
        let b_minor = self.black[0] + self.black[1];
        w_minor + b_minor <= 1
    }

    pub fn label(self) -> String {
        fn fmt_side(arr: [u8; 4]) -> String {
            let mut s = String::from("K");
            for _ in 0..arr[3] {
                s.push('Q');
            }
            for _ in 0..arr[2] {
                s.push('R');
            }
            for _ in 0..arr[1] {
                s.push('B');
            }
            for _ in 0..arr[0] {
                s.push('N');
            }
            s
        }
        format!("{}vs{}", fmt_side(self.white), fmt_side(self.black))
    }
}

#[derive(Debug, Clone)]
pub struct SolvedTable {
    pub state_to_idx: HashMap<BoardKey, usize>,
    pub outcomes: Vec<RetroOutcome>,
}

#[derive(Debug, Clone)]
pub struct TablebaseStats {
    pub variant: Variant,
    pub signature: String,
    pub pieces: u32,
    pub density: f64,
    pub legal_states: usize,
    pub win_states: usize,
    pub draw_states: usize,
    pub loss_states: usize,
    pub checkmate_states: usize,
    pub stalemate_states: usize,
    pub max_dtm: u16,
    pub mean_win_dtm: f64,
    pub avg_branching: f64,
    pub capture_frac: f64,
    pub wall_ms: f64,
}

fn enumerate_pawnless_states(
    variant: Variant,
    sig: PawnlessSig,
) -> (Vec<Board>, Vec<BoardKey>, HashMap<BoardKey, usize>) {
    let cfg = variant.config();
    let n_sq = (cfg.width * cfg.height) as usize;
    let mut sq_list = Vec::with_capacity(n_sq);
    for r in 0..cfg.height {
        for f in 0..cfg.width {
            sq_list.push(sq_of(f, r));
        }
    }

    // Build ordered list of (Color, PieceKind, must_be_gt_prev)
    let mut specs: Vec<(Color, PieceKind, bool)> = Vec::new();
    let mut push_group = |c: Color, pk: PieceKind, cnt: u8| {
        for i in 0..cnt {
            specs.push((c, pk, i > 0));
        }
    };
    push_group(Color::White, PieceKind::Queen, sig.white[3]);
    push_group(Color::White, PieceKind::Rook, sig.white[2]);
    push_group(Color::White, PieceKind::Bishop, sig.white[1]);
    push_group(Color::White, PieceKind::Knight, sig.white[0]);
    push_group(Color::Black, PieceKind::Queen, sig.black[3]);
    push_group(Color::Black, PieceKind::Rook, sig.black[2]);
    push_group(Color::Black, PieceKind::Bishop, sig.black[1]);
    push_group(Color::Black, PieceKind::Knight, sig.black[0]);

    let mut states = Vec::new();
    let mut keys = Vec::new();
    let mut state_to_idx = HashMap::new();
    let mut board = Board::empty(variant);
    let mut used_mask = 0u64;

    fn rec_place(
        depth: usize,
        prev_idx: usize,
        specs: &[(Color, PieceKind, bool)],
        sq_list: &[u8],
        board: &mut Board,
        used_mask: &mut u64,
        states: &mut Vec<Board>,
        keys: &mut Vec<BoardKey>,
        state_to_idx: &mut HashMap<BoardKey, usize>,
    ) {
        if depth == specs.len() {
            for side in [Color::White, Color::Black] {
                board.side = side;
                if board.is_in_check(side.opposite()) {
                    continue;
                }
                let mut b_copy = board.clone();
                b_copy.recompute_hash();
                let key = BoardKey::from_board(&b_copy);
                let idx = states.len();
                state_to_idx.insert(key, idx);
                states.push(b_copy);
                keys.push(key);
            }
            return;
        }
        let (color, pk, same_as_prev) = specs[depth];
        let start = if same_as_prev { prev_idx + 1 } else { 0 };
        for i in start..sq_list.len() {
            let sq = sq_list[i];
            let bit = 1u64 << sq;
            if (*used_mask & bit) != 0 {
                continue;
            }
            *used_mask |= bit;
            board.put_piece(color, pk, sq);
            rec_place(
                depth + 1,
                i,
                specs,
                sq_list,
                board,
                used_mask,
                states,
                keys,
                state_to_idx,
            );
            board.remove_piece(color, pk, sq);
            *used_mask &= !bit;
        }
    }

    for &wk_sq in &sq_list {
        let wf = file_of(wk_sq) as i8;
        let wr = rank_of(wk_sq) as i8;
        board.put_piece(Color::White, PieceKind::King, wk_sq);
        used_mask |= 1u64 << wk_sq;

        for &bk_sq in &sq_list {
            if bk_sq == wk_sq {
                continue;
            }
            let bf = file_of(bk_sq) as i8;
            let br = rank_of(bk_sq) as i8;
            if (wf - bf).abs() <= 1 && (wr - br).abs() <= 1 {
                continue;
            }
            board.put_piece(Color::Black, PieceKind::King, bk_sq);
            used_mask |= 1u64 << bk_sq;

            rec_place(
                0,
                0,
                &specs,
                &sq_list,
                &mut board,
                &mut used_mask,
                &mut states,
                &mut keys,
                &mut state_to_idx,
            );

            board.remove_piece(Color::Black, PieceKind::King, bk_sq);
            used_mask &= !(1u64 << bk_sq);
        }

        board.remove_piece(Color::White, PieceKind::King, wk_sq);
        used_mask &= !(1u64 << wk_sq);
    }

    (states, keys, state_to_idx)
}

fn solve_pawnless_recursive(
    variant: Variant,
    sig: PawnlessSig,
    cache: &mut HashMap<PawnlessSig, SolvedTable>,
) -> Option<TablebaseStats> {
    if cache.contains_key(&sig) {
        return None;
    }

    let t0 = Instant::now();
    let (states, _keys, state_to_idx) = enumerate_pawnless_states(variant, sig);
    let n = states.len();

    // First, ensure all directly reachable capture sub-signatures are solved
    let mut sub_sigs = Vec::new();
    for i in 0..4 {
        if sig.white[i] > 0 {
            let mut s = sig;
            s.white[i] -= 1;
            if !s.is_insufficient_material() {
                sub_sigs.push(s);
            }
        }
        if sig.black[i] > 0 {
            let mut s = sig;
            s.black[i] -= 1;
            if !s.is_insufficient_material() {
                sub_sigs.push(s);
            }
        }
    }
    for s in sub_sigs {
        solve_pawnless_recursive(variant, s, cache);
    }

    let mut reverse_non_cap: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut unresolved_count = vec![0usize; n];
    let mut best_win_d = vec![u16::MAX; n];
    let mut max_child_win_d = vec![0u16; n];
    let mut outcomes = vec![RetroOutcome::Draw; n];
    let mut resolved = vec![false; n];

    // Heap items: (d, kind: 0 = Loss, 1 = Win, state_idx)
    let mut heap: BinaryHeap<Reverse<(u16, u8, usize)>> = BinaryHeap::new();

    let mut checkmate_states = 0usize;
    let mut stalemate_states = 0usize;
    let mut total_edges = 0usize;
    let mut capture_edges = 0usize;

    let mut legal = Vec::with_capacity(64);
    for u in 0..n {
        let mut board = states[u].clone();
        if board.is_insufficient_material() {
            resolved[u] = true;
            outcomes[u] = RetroOutcome::Draw;
            continue;
        }
        board.generate_legal_moves(&mut legal);
        if legal.is_empty() {
            if board.is_in_check(board.side) {
                outcomes[u] = RetroOutcome::Loss(0);
                checkmate_states += 1;
                heap.push(Reverse((0, 0, u)));
            } else {
                resolved[u] = true;
                outcomes[u] = RetroOutcome::Draw;
                stalemate_states += 1;
            }
            continue;
        }

        total_edges += legal.len();
        unresolved_count[u] = legal.len();

        for &mv in &legal {
            let undo = board.make_move(mv);
            if mv.is_capture() {
                capture_edges += 1;
                if board.is_insufficient_material() {
                    // Capture leads to Draw: remains in unresolved_count forever (cannot be Loss)
                } else {
                    let c_sig = PawnlessSig::from_board(&board);
                    let c_key = BoardKey::from_board(&board);
                    let c_table = &cache[&c_sig];
                    let c_idx = c_table.state_to_idx[&c_key];
                    match c_table.outcomes[c_idx] {
                        RetroOutcome::Loss(dc) => {
                            let cand = dc + 1;
                            if cand < best_win_d[u] {
                                best_win_d[u] = cand;
                                heap.push(Reverse((cand, 1, u)));
                            }
                        }
                        RetroOutcome::Win(dc) => {
                            unresolved_count[u] -= 1;
                            if dc > max_child_win_d[u] {
                                max_child_win_d[u] = dc;
                            }
                        }
                        RetroOutcome::Draw => {}
                    }
                }
            } else {
                let c_key = BoardKey::from_board(&board);
                let v = state_to_idx[&c_key];
                reverse_non_cap[v].push(u);
            }
            board.unmake_move(mv, undo);
        }

        if unresolved_count[u] == 0 {
            let loss_d = max_child_win_d[u] + 1;
            heap.push(Reverse((loss_d, 0, u)));
        }
    }

    while let Some(Reverse((d, kind, v))) = heap.pop() {
        if resolved[v] {
            continue;
        }
        resolved[v] = true;
        if kind == 0 {
            outcomes[v] = RetroOutcome::Loss(d);
            for &u in &reverse_non_cap[v] {
                if !resolved[u] {
                    let cand = d + 1;
                    if cand < best_win_d[u] {
                        best_win_d[u] = cand;
                        heap.push(Reverse((cand, 1, u)));
                    }
                }
            }
        } else {
            outcomes[v] = RetroOutcome::Win(d);
            for &u in &reverse_non_cap[v] {
                if !resolved[u] {
                    unresolved_count[u] -= 1;
                    if d > max_child_win_d[u] {
                        max_child_win_d[u] = d;
                    }
                    if unresolved_count[u] == 0 {
                        let loss_d = max_child_win_d[u] + 1;
                        heap.push(Reverse((loss_d, 0, u)));
                    }
                }
            }
        }
    }

    let mut win_states = 0usize;
    let mut draw_states = 0usize;
    let mut loss_states = 0usize;
    let mut max_dtm = 0u16;
    let mut sum_win_dtm = 0u64;

    for &o in &outcomes {
        match o {
            RetroOutcome::Win(d) => {
                win_states += 1;
                sum_win_dtm += d as u64;
                if d > max_dtm {
                    max_dtm = d;
                }
            }
            RetroOutcome::Loss(d) => {
                loss_states += 1;
                if d > max_dtm {
                    max_dtm = d;
                }
            }
            RetroOutcome::Draw => draw_states += 1,
        }
    }

    let cfg = variant.config();
    let area = (cfg.width as f64) * (cfg.height as f64);
    let pieces = sig.total_pieces();
    let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let stats = TablebaseStats {
        variant,
        signature: sig.label(),
        pieces,
        density: (pieces as f64) / area,
        legal_states: n,
        win_states,
        draw_states,
        loss_states,
        checkmate_states,
        stalemate_states,
        max_dtm,
        mean_win_dtm: if win_states > 0 {
            sum_win_dtm as f64 / win_states as f64
        } else {
            0.0
        },
        avg_branching: if n > 0 {
            total_edges as f64 / n as f64
        } else {
            0.0
        },
        capture_frac: if total_edges > 0 {
            capture_edges as f64 / total_edges as f64
        } else {
            0.0
        },
        wall_ms,
    };

    cache.insert(
        sig,
        SolvedTable {
            state_to_idx,
            outcomes,
        },
    );

    Some(stats)
}

pub fn solve_full_pawnless_tablebase(
    variant: Variant,
    white_extra: &[PieceKind],
    black_extra: &[PieceKind],
    cache: &mut HashMap<PawnlessSig, SolvedTable>,
) -> TablebaseStats {
    let sig = PawnlessSig::from_slices(white_extra, black_extra);
    if let Some(stats) = solve_pawnless_recursive(variant, sig, cache) {
        return stats;
    }
    // Already cached: recompute stats quickly from cached table
    let tbl = &cache[&sig];
    let n = tbl.outcomes.len();
    let mut win_states = 0usize;
    let mut draw_states = 0usize;
    let mut loss_states = 0usize;
    let mut max_dtm = 0u16;
    let mut sum_win_dtm = 0u64;
    for &o in &tbl.outcomes {
        match o {
            RetroOutcome::Win(d) => {
                win_states += 1;
                sum_win_dtm += d as u64;
                if d > max_dtm {
                    max_dtm = d;
                }
            }
            RetroOutcome::Loss(d) => {
                loss_states += 1;
                if d > max_dtm {
                    max_dtm = d;
                }
            }
            RetroOutcome::Draw => draw_states += 1,
        }
    }
    let cfg = variant.config();
    let pieces = sig.total_pieces();
    TablebaseStats {
        variant,
        signature: sig.label(),
        pieces,
        density: (pieces as f64) / ((cfg.width as f64) * (cfg.height as f64)),
        legal_states: n,
        win_states,
        draw_states,
        loss_states,
        checkmate_states: 0,
        stalemate_states: 0,
        max_dtm,
        mean_win_dtm: if win_states > 0 {
            sum_win_dtm as f64 / win_states as f64
        } else {
            0.0
        },
        avg_branching: 0.0,
        capture_frac: 0.0,
        wall_ms: 0.0,
    }
}
