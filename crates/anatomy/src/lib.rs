pub mod graph;
pub mod proof_complexity;
pub mod scc_topology;

pub use graph::{
    build_reachable_graph, solve_full_pawnless_tablebase, solve_retrograde, BoardKey,
    PawnlessSig, RetroOutcome, SolvedTable, StateGraph, TablebaseStats,
};
pub use proof_complexity::{
    compute_min_proof_tree_sizes, extract_witness_certificate, ols_log_fit, WitnessPolicy,
    WitnessSummary,
};
pub use scc_topology::{analyze_topology, TopologyReport};
