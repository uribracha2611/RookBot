use crate::engine::board::board::Board;
use crate::engine::search::types::SearchRefs;

pub fn is_allowed_reverse_futility_pruning(
    depth: u8,
    beta: i32,
    eval: i32,
    board: &Board,
    improving: bool,
) -> bool {
    if depth > 9 || depth == 0 {
        return false; // Lower depth threshold
    }

    if board.game_state.is_check {
        return false; // Avoid pruning in check
    }

    let margin = if improving { 50 } else { 100 };
    let rep_margin = margin * (depth as i32); // Lower margin
    eval - rep_margin >= beta
}
#[inline(always)]
pub fn is_improving(board: &Board, eval: i32, refs: &SearchRefs, ply: i32) -> bool {
    if board.game_state.is_check {
        return false;
    }
    if ply >= 2
        && let Some(two_moves_ago) = refs.get_eval_ply(ply - 2)
    {
        eval > two_moves_ago
    } else if ply >= 4
        && let Some(four_moves_ago) = refs.get_eval_ply(ply - 4)
    {
        eval > four_moves_ago
    } else {
        true
    }
}
