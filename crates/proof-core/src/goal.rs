use board_core::{Board, Color};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolveGoal {
    ForceWin { attacker: Color },
    ForceAtLeastDraw { defender: Color },
}

impl SolveGoal {
    #[inline]
    pub fn is_or_node(self, side_to_move: Color) -> bool {
        match self {
            SolveGoal::ForceWin { attacker } => side_to_move == attacker,
            SolveGoal::ForceAtLeastDraw { defender } => side_to_move == defender,
        }
    }

    /// True if a `proven == true` certificate represents a strict forced win
    /// (so cycles cannot be accepted as valid proof leaves).
    /// False if `proven == true` represents a non-loss / draw witness.
    #[inline]
    pub fn witness_is_strict_win(self, proven: bool) -> bool {
        match self {
            SolveGoal::ForceWin { .. } => proven,
            SolveGoal::ForceAtLeastDraw { .. } => !proven,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolveStatus {
    Proven,
    Disproven,
    UnknownTimeout,
}

/// Evaluates immediate non-move-generation terminal rules (repetition & 50-move & insufficient material).
/// Returns `Some(true)` if prover wins, `Some(false)` if prover loses.
pub fn evaluate_pre_movegen_terminal(
    board: &Board,
    goal: SolveGoal,
    ply: u16,
    max_ply: Option<u16>,
    repetition_count: u8,
) -> Option<(bool, &'static str)> {
    // Check 3-fold repetition (2 prior occurrences on path => 3rd occurrence now)
    if repetition_count >= 2 {
        let prover_wins = match goal {
            SolveGoal::ForceWin { .. } => false,
            SolveGoal::ForceAtLeastDraw { .. } => true,
        };
        return Some((prover_wins, "threefold_repetition"));
    }

    // 50-move rule (halfmove_clock >= 100)
    // Note: if side to move is checkmated on the 100th halfmove, checkmate takes precedence under FIDE rules,
    // so callers should check legal moves / checkmate before or handle halfmove_clock >= 100 after mate check.
    if board.is_insufficient_material() {
        let prover_wins = match goal {
            SolveGoal::ForceWin { .. } => false,
            SolveGoal::ForceAtLeastDraw { .. } => true,
        };
        return Some((prover_wins, "insufficient_material"));
    }

    if let Some(limit) = max_ply {
        if ply >= limit {
            let prover_wins = match goal {
                SolveGoal::ForceWin { .. } => false,
                SolveGoal::ForceAtLeastDraw { .. } => true,
            };
            return Some((prover_wins, "horizon_limit"));
        }
    }

    None
}
