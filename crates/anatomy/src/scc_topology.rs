use crate::graph::StateGraph;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone)]
pub struct TopologyReport {
    pub num_states: usize,
    pub num_edges: usize,
    pub num_strata: usize,
    pub stratum_cycles: usize,
    pub num_sccs: usize,
    pub cyclic_sccs: usize,
    pub max_scc_size: usize,
    pub cyclic_vertex_frac: f64,
    pub irreversible_edge_frac: f64,
    pub mean_portal_ratio: f64,
    pub min_portal_ratio: f64,
    pub betti_0: usize,
    pub betti_1: usize,
    pub betti_1_per_node: f64,
    pub phi_stratum: f64,
    pub phi_fiedler: f64,
    pub fiedler_cut_edges: usize,
}

/// Iterative Tarjan SCC algorithm (`N1`) — safe for arbitrary graph depth without stack overflow.
fn tarjan_scc_iterative(n: usize, edges: &[Vec<(board_core::Move, usize)>]) -> Vec<usize> {
    let mut index_counter = 0usize;
    let mut indices = vec![usize::MAX; n];
    let mut lowlink = vec![usize::MAX; n];
    let mut on_stack = vec![false; n];
    let mut tarjan_stack: Vec<usize> = Vec::new();
    let mut scc_id = vec![usize::MAX; n];
    let mut scc_count = 0usize;

    // Call stack frames: (node, next_edge_cursor)
    let mut call_stack: Vec<(usize, usize)> = Vec::new();

    for start in 0..n {
        if indices[start] != usize::MAX {
            continue;
        }
        indices[start] = index_counter;
        lowlink[start] = index_counter;
        index_counter += 1;
        on_stack[start] = true;
        tarjan_stack.push(start);
        call_stack.push((start, 0));

        while let Some((u, cursor)) = call_stack.pop() {
            if cursor < edges[u].len() {
                let v = edges[u][cursor].1;
                call_stack.push((u, cursor + 1));
                if indices[v] == usize::MAX {
                    indices[v] = index_counter;
                    lowlink[v] = index_counter;
                    index_counter += 1;
                    on_stack[v] = true;
                    tarjan_stack.push(v);
                    call_stack.push((v, 0));
                } else if on_stack[v] {
                    if indices[v] < lowlink[u] {
                        lowlink[u] = indices[v];
                    }
                }
            } else {
                if lowlink[u] == indices[u] {
                    let id = scc_count;
                    scc_count += 1;
                    while let Some(w) = tarjan_stack.pop() {
                        on_stack[w] = false;
                        scc_id[w] = id;
                        if w == u {
                            break;
                        }
                    }
                }
                if let Some(&(parent, _)) = call_stack.last() {
                    if lowlink[u] < lowlink[parent] {
                        lowlink[parent] = lowlink[u];
                    }
                }
            }
        }
    }

    scc_id
}

pub fn analyze_topology(graph: &StateGraph) -> TopologyReport {
    let n = graph.states.len();
    let mut num_edges = 0usize;
    for e in &graph.edges {
        num_edges += e.len();
    }

    // 1. Stratified SCC-DAG analysis (N1)
    let mut stratum_map: HashMap<u64, usize> = HashMap::new();
    let mut node_stratum = vec![0usize; n];
    let mut stratum_sizes: Vec<usize> = Vec::new();
    for (u, b) in graph.states.iter().enumerate() {
        let sig = b.material_pawn_signature();
        let sid = if let Some(&id) = stratum_map.get(&sig) {
            id
        } else {
            let id = stratum_sizes.len();
            stratum_map.insert(sig, id);
            stratum_sizes.push(0);
            id
        };
        node_stratum[u] = sid;
        stratum_sizes[sid] += 1;
    }
    let num_strata = stratum_sizes.len();

    let mut irreversible_edges = 0usize;
    let mut entry_portals: Vec<HashSet<usize>> = vec![HashSet::new(); num_strata];
    let mut stratum_adj: Vec<HashSet<usize>> = vec![HashSet::new(); num_strata];
    for u in 0..n {
        let su = node_stratum[u];
        for &(_, v) in &graph.edges[u] {
            let sv = node_stratum[v];
            if su != sv {
                irreversible_edges += 1;
                entry_portals[sv].insert(v);
                stratum_adj[su].insert(sv);
            }
        }
    }

    // Check acyclicity of stratum condensation graph via Kahn's algorithm
    let mut indeg = vec![0usize; num_strata];
    for adj in &stratum_adj {
        for &sv in adj {
            indeg[sv] += 1;
        }
    }
    let mut q: VecDeque<usize> = VecDeque::new();
    for (s, &d) in indeg.iter().enumerate() {
        if d == 0 {
            q.push_back(s);
        }
    }
    let mut popped = 0usize;
    while let Some(s) = q.pop_front() {
        popped += 1;
        for &sv in &stratum_adj[s] {
            indeg[sv] -= 1;
            if indeg[sv] == 0 {
                q.push_back(sv);
            }
        }
    }
    let stratum_cycles = num_strata.saturating_sub(popped);

    // Portal ratio for non-root strata receiving cross-stratum transitions
    let mut portal_ratios = Vec::new();
    for s in 0..num_strata {
        if !entry_portals[s].is_empty() && stratum_sizes[s] > 0 {
            portal_ratios.push(entry_portals[s].len() as f64 / stratum_sizes[s] as f64);
        }
    }
    let mean_portal_ratio = if portal_ratios.is_empty() {
        1.0
    } else {
        portal_ratios.iter().sum::<f64>() / portal_ratios.len() as f64
    };
    let min_portal_ratio = portal_ratios.iter().copied().fold(1.0f64, f64::min);

    // 2. Exact Tarjan SCCs on state graph
    let scc_id = tarjan_scc_iterative(n, &graph.edges);
    let num_sccs = scc_id.iter().copied().max().map_or(0, |m| m + 1);
    let mut scc_sizes = vec![0usize; num_sccs];
    for &id in &scc_id {
        scc_sizes[id] += 1;
    }
    let mut cyclic_sccs = 0usize;
    let mut max_scc_size = 0usize;
    let mut cyclic_vertices = 0usize;
    for &sz in &scc_sizes {
        if sz > max_scc_size {
            max_scc_size = sz;
        }
        if sz > 1 {
            cyclic_sccs += 1;
            cyclic_vertices += sz;
        }
    }

    // 3. Undirected graph + Betti numbers (M10)
    let mut undir: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut edge_set: HashSet<(usize, usize)> = HashSet::with_capacity(num_edges);
    for u in 0..n {
        for &(_, v) in &graph.edges[u] {
            if u == v {
                continue;
            }
            let pair = if u < v { (u, v) } else { (v, u) };
            if edge_set.insert(pair) {
                undir[pair.0].push(pair.1);
                undir[pair.1].push(pair.0);
            }
        }
    }
    let num_undir_edges = edge_set.len();

    let mut comp_id = vec![usize::MAX; n];
    let mut comps: Vec<Vec<usize>> = Vec::new();
    for start in 0..n {
        if comp_id[start] != usize::MAX {
            continue;
        }
        let cid = comps.len();
        let mut comp = Vec::new();
        let mut bfs = VecDeque::new();
        comp_id[start] = cid;
        bfs.push_back(start);
        while let Some(u) = bfs.pop_front() {
            comp.push(u);
            for &v in &undir[u] {
                if comp_id[v] == usize::MAX {
                    comp_id[v] = cid;
                    bfs.push_back(v);
                }
            }
        }
        comps.push(comp);
    }
    let betti_0 = comps.len();
    let betti_1 = num_undir_edges.saturating_sub(n).saturating_add(betti_0);

    // 4. Natural stratum-cut conductance (best single-stratum vs rest cut on undirected graph)
    let total_vol: usize = undir.iter().map(|adj| adj.len()).sum();
    let mut phi_stratum = 1.0f64;
    if num_strata > 1 && total_vol > 0 {
        let mut stratum_vol = vec![0usize; num_strata];
        let mut stratum_cut = vec![0usize; num_strata];
        for u in 0..n {
            let su = node_stratum[u];
            stratum_vol[su] += undir[u].len();
            for &v in &undir[u] {
                if node_stratum[v] != su {
                    stratum_cut[su] += 1;
                }
            }
        }
        for s in 0..num_strata {
            let vol_a = stratum_vol[s];
            let vol_b = total_vol - vol_a;
            let m = vol_a.min(vol_b);
            if m > 0 {
                let phi = stratum_cut[s] as f64 / m as f64;
                if phi < phi_stratum {
                    phi_stratum = phi;
                }
            }
        }
    }

    // 5. Spectral Fiedler bisection conductance on largest connected component (Cheeger sweep)
    let (phi_fiedler, fiedler_cut_edges) = compute_fiedler_sweep(&undir, &comps);

    TopologyReport {
        num_states: n,
        num_edges,
        num_strata,
        stratum_cycles,
        num_sccs,
        cyclic_sccs,
        max_scc_size,
        cyclic_vertex_frac: if n > 0 {
            cyclic_vertices as f64 / n as f64
        } else {
            0.0
        },
        irreversible_edge_frac: if num_edges > 0 {
            irreversible_edges as f64 / num_edges as f64
        } else {
            0.0
        },
        mean_portal_ratio,
        min_portal_ratio,
        betti_0,
        betti_1,
        betti_1_per_node: if n > 0 {
            betti_1 as f64 / n as f64
        } else {
            0.0
        },
        phi_stratum,
        phi_fiedler,
        fiedler_cut_edges,
    }
}

fn compute_fiedler_sweep(undir: &[Vec<usize>], comps: &[Vec<usize>]) -> (f64, usize) {
    let largest = match comps.iter().max_by_key(|c| c.len()) {
        Some(c) if c.len() >= 4 => c,
        _ => return (1.0, 0),
    };

    let m = largest.len();
    let mut local_idx = HashMap::with_capacity(m);
    for (i, &g) in largest.iter().enumerate() {
        local_idx.insert(g, i);
    }

    let mut deg = vec![0.0f64; m];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); m];
    let mut total_vol = 0usize;
    for (i, &g) in largest.iter().enumerate() {
        for &gv in &undir[g] {
            if let Some(&j) = local_idx.get(&gv) {
                adj[i].push(j);
            }
        }
        deg[i] = adj[i].len() as f64;
        total_vol += adj[i].len();
    }
    if total_vol == 0 {
        return (1.0, 0);
    }

    // Lazy random walk power iteration orthogonal to stationary distribution `d`:
    // x <- 0.5 * (x + D^{-1} A x), then project out d-weighted mean and normalize.
    let mut x: Vec<f64> = (0..m)
        .map(|i| ((i as f64) * 1.618_033_988_75).sin())
        .collect();
    let sum_d: f64 = deg.iter().sum();

    let project_and_norm = |v: &mut Vec<f64>| {
        let dot_d: f64 = v.iter().zip(deg.iter()).map(|(a, b)| a * b).sum();
        let shift = dot_d / sum_d;
        let mut norm2 = 0.0f64;
        for i in 0..m {
            v[i] -= shift;
            norm2 += v[i] * v[i] * deg[i];
        }
        let norm = norm2.sqrt();
        if norm > 1e-12 {
            for val in v.iter_mut() {
                *val /= norm;
            }
        }
    };

    project_and_norm(&mut x);
    let mut next = vec![0.0f64; m];
    for _ in 0..64 {
        for i in 0..m {
            if deg[i] <= 0.0 {
                next[i] = 0.0;
                continue;
            }
            let sum_nbr: f64 = adj[i].iter().map(|&j| x[j]).sum();
            next[i] = 0.5 * (x[i] + sum_nbr / deg[i]);
        }
        std::mem::swap(&mut x, &mut next);
        project_and_norm(&mut x);
    }

    let mut order: Vec<usize> = (0..m).collect();
    order.sort_by(|&a, &b| x[a].partial_cmp(&x[b]).unwrap_or(std::cmp::Ordering::Equal));

    let mut in_a = vec![false; m];
    let mut vol_a = 0usize;
    let mut cut = 0usize;
    let mut best_phi = 1.0f64;
    let mut best_cut = 0usize;

    for idx in 0..(m - 1) {
        let u = order[idx];
        in_a[u] = true;
        vol_a += adj[u].len();
        for &v in &adj[u] {
            if in_a[v] {
                cut -= 1;
            } else {
                cut += 1;
            }
        }
        let vol_b = total_vol - vol_a;
        let min_vol = vol_a.min(vol_b);
        if min_vol > 0 {
            let phi = cut as f64 / min_vol as f64;
            if phi < best_phi {
                best_phi = phi;
                best_cut = cut;
            }
        }
    }

    (best_phi, best_cut)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{
        build_reachable_graph, solve_full_pawnless_tablebase, solve_retrograde, PawnlessSig,
        RetroOutcome,
    };
    use crate::proof_complexity::{
        compute_min_proof_tree_sizes, extract_witness_certificate, WitnessPolicy,
    };
    use board_core::{Board, PieceKind, Variant};

    #[test]
    fn test_micro_and_mini_retrograde_witnesses_verified() {
        for (variant, fen) in [
            (Variant::Micro3x3, "2k/3/RK1 w - - 0 1"),
            (Variant::Mini4x4, "3k/4/1R2/K3 w - - 0 1"),
        ] {
            let root = Board::from_fen(variant, fen).unwrap();
            let graph = build_reachable_graph(&root, 50_000).unwrap();
            let retro = solve_retrograde(&graph);
            assert!(matches!(retro[0], RetroOutcome::Win(_)));
            let c_tree = compute_min_proof_tree_sizes(&graph, &retro);
            for policy in [
                WitnessPolicy::FastestDtm,
                WitnessPolicy::MinProofTree,
                WitnessPolicy::GreedyDagReuse,
            ] {
                let (_, summary) = extract_witness_certificate(&graph, &retro, &c_tree, policy);
                assert!(
                    summary.verifier_ok,
                    "Verify failed on {:?} {:?}: {:?}",
                    variant, policy, summary.verifier_error
                );
            }
        }
    }

    #[test]
    fn test_kpk_stratification_has_zero_cycles() {
        let root = Board::from_fen(Variant::Micro3x4, "2k/3/1P1/1K1 w - - 0 1").unwrap();
        let graph = build_reachable_graph(&root, 50_000).unwrap();
        let topo = analyze_topology(&graph);
        assert_eq!(topo.stratum_cycles, 0);
        assert!(topo.num_strata >= 2);
        assert!(topo.betti_0 >= 1);
    }

    #[test]
    fn test_micro3x3_pawnless_tablebase() {
        let mut cache: HashMap<PawnlessSig, _> = HashMap::new();
        let krk = solve_full_pawnless_tablebase(
            Variant::Micro3x3,
            &[PieceKind::Rook],
            &[],
            &mut cache,
        );
        assert!(krk.legal_states > 10);
        assert!(krk.max_dtm > 0);
        let kqkr = solve_full_pawnless_tablebase(
            Variant::Micro3x3,
            &[PieceKind::Queen],
            &[PieceKind::Rook],
            &mut cache,
        );
        assert!(kqkr.legal_states > krk.legal_states);
    }
}
