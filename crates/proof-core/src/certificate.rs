use crate::goal::SolveGoal;
use board_core::{Move, Variant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalReason {
    Checkmate,
    Stalemate,
    InsufficientMaterial,
    FiftyMoveRule,
    ThreefoldRepetition,
    HorizonLimit,
    CycleDraw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProofEdgeTarget {
    Node(usize),
    Terminal(TerminalReason),
}

#[derive(Debug, Clone)]
pub struct ProofNode {
    pub state_hash: u64,
    pub halfmove_clock: u16,
    pub ply: u16,
    pub is_or_node: bool,
    pub edges: Vec<(Move, ProofEdgeTarget)>,
}

#[derive(Debug, Clone)]
pub struct ProofCertificate {
    pub variant: Variant,
    pub root_fen: String,
    pub goal: SolveGoal,
    pub max_ply: Option<u16>,
    pub proven: bool,
    pub root_idx: usize,
    pub nodes: Vec<ProofNode>,
    pub root_terminal: Option<TerminalReason>,
}

impl ProofCertificate {
    pub fn estimated_bytes(&self) -> usize {
        let mut bytes = std::mem::size_of::<Self>() + self.root_fen.len();
        for n in &self.nodes {
            bytes += std::mem::size_of::<ProofNode>();
            bytes += n.edges.len() * std::mem::size_of::<(Move, ProofEdgeTarget)>();
        }
        bytes
    }

    pub fn edge_count(&self) -> usize {
        self.nodes.iter().map(|n| n.edges.len()).sum()
    }
}
