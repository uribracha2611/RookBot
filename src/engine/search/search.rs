use crate::engine::board::board::Board;
use crate::engine::board::piece::PieceColor;
use crate::engine::board::see::static_exchange_evaluation;
use crate::engine::movegen::constants::MAX_MOVES;
use crate::engine::movegen::generate::{generate_moves, update_check};
use crate::engine::movegen::movedata::MoveData;
use crate::engine::movegen::movelist::MoveList;
use crate::engine::movegen::movepicker::{MovePicker, MovegenStages};
use crate::engine::search::clock::TimeManager;
use crate::engine::search::constants::{
    INFINITY, MATE_VALUE, RAZOR_DEPTH, RAZOR_MARGIN, VAL_WINDOW,
};
use crate::engine::search::functions::{is_allowed_reverse_futility_pruning, is_improving};
use crate::engine::search::late_move_reduction::{reduce_depth, should_movecount_based_pruning};
use crate::engine::search::move_ordering::get_moves_score;
use crate::engine::search::nnue::NNUE_NETWORK;
use crate::engine::search::transposition_table::EntryType::UpperBound;
use crate::engine::search::transposition_table::{EntryType, TranspositionTable};
use crate::engine::search::types::{SearchOutput, SearchRefs};

pub fn quiescence_search(
    board: &mut Board,
    mut alpha: i32,
    beta: i32,
    refs: &mut SearchRefs,
    time_manager: &TimeManager,
) -> i32 {
    debug_assert!(alpha < beta);
    debug_assert!(alpha >= -INFINITY);
    debug_assert!(beta <= INFINITY);
    // Check if time has exceeded
    if time_manager.check_if_done(refs.get_nodes_evaluated()) {
        return 0;
    }
    let mut tt_move = None;
    let mut bound = EntryType::UpperBound;
    let mut tt_static_eval = -INFINITY;
    if let Some(entry) = refs
        .get_transposition_table()
        .retrieve(board.game_state.zobrist_hash)
    {
        tt_move = entry.best_move;
        tt_static_eval = entry.static_eval;
        match entry.entry_type {
            EntryType::Exact => return entry.eval,
            EntryType::LowerBound => {
                if entry.eval >= beta {
                    return entry.eval;
                }
            }
            UpperBound => {
                if entry.eval <= alpha {
                    return entry.eval;
                }
            }
        }
    }
    let static_eval = if tt_static_eval != -INFINITY {
        tt_static_eval
    } else {
        eval(board)
    };

    let stand_pat = static_eval;
    let mut best_val = stand_pat;

    // Alpha-Beta pruning
    if stand_pat >= beta {
        return stand_pat;
    }
    if alpha < stand_pat {
        alpha = stand_pat;
    }

    update_check(board);
    let mut best_move = None;
    let mut move_picker = MovePicker::new(0, true, tt_move);
    while let Some(mv) = move_picker.next(board, refs) {
        if time_manager.check_if_only_nodes_done(refs.get_nodes_evaluated()) {
            return 0;
        }

        refs.table.prefetch(board.calc_hash_after_move(&mv));
        // Check time again before making a move

        if time_manager.check_if_time_only_done() {
            return 0;
        }

        refs.increment_nodes_evaluated();
        // Make the move and perform recursive quiescence search
        board.make_move(mv);
        let score = -quiescence_search(board, -beta, -alpha, refs, time_manager);
        board.unmake_move(mv);

        // Apply pruning if necessary
        if score >= beta {
            best_move = Some(mv);

            bound = EntryType::LowerBound;
            refs.table.store(
                board.game_state.zobrist_hash,
                0,
                score,
                static_eval,
                bound,
                best_move,
            );
            return score;
        }

        if score > best_val {
            bound = EntryType::Exact;
            best_val = score;
        }

        if score > alpha {
            alpha = score;
        }
    }

    refs.table.store(
        board.game_state.zobrist_hash,
        0,
        best_val,
        static_eval,
        bound,
        best_move,
    );
    best_val
}

pub fn eval(board: &Board) -> i32 {
    if board.is_insufficient_material() {
        return 0;
    }
    #[cfg(debug_assertions)]
    {
        let (real_white, real_black) = board.rebuild_acc();

        if real_white != board.game_state.acc_white || real_black != board.game_state.acc_black {
            println!("NNUE Drift Detected!");
            println!("Side to move: {:?}", board.turn);

            for i in 0..board.game_state.acc_white.vals.len() {
                let diff = real_white.vals[i] - board.game_state.acc_white.vals[i];
                if diff != 0 {
                    println!(
                        "White Acc Index [{}]: Expected {}, Got {} (Diff: {})",
                        i, real_white.vals[i], board.game_state.acc_white.vals[i], diff
                    );
                }
            }

            for i in 0..board.game_state.acc_black.vals.len() {
                let diff = real_black.vals[i] - board.game_state.acc_black.vals[i];
                if diff != 0 {
                    println!(
                        "Black Acc Index [{}]: Expected {}, Got {} (Diff: {})",
                        i, real_black.vals[i], board.game_state.acc_black.vals[i], diff
                    );
                }
            }
            panic!("Accumulator out of sync!");
        }
    }
    let (friendly_acc, opp_acc) = if board.turn == PieceColor::WHITE {
        (board.game_state.acc_white, board.game_state.acc_black)
    } else {
        (board.game_state.acc_black, board.game_state.acc_white)
    };

    NNUE_NETWORK.evaluate_nnue(&friendly_acc, &opp_acc)
}

pub fn format_score(score: i32) -> String {
    let plies = MATE_VALUE - score.abs();
    if (0..1000).contains(&plies) {
        let moves = (plies + 1) / 2;
        format!("mate {}", if score > 0 { moves } else { -moves })
    } else {
        format!("cp {}", score)
    }
}

pub fn pick_move(ml: &mut MoveList, start_index: u8, scores: &mut [i32]) {
    for i in (start_index + 1)..(ml.len() as u8) {
        if scores[i as usize] > scores[start_index as usize] {
            ml.swap(start_index as usize, i as usize);
            scores.swap(start_index as usize, i as usize);
        }
    }
}

pub fn search(
    board: &mut Board,
    tt_table: &mut TranspositionTable,
    time_manager: &TimeManager,
) -> SearchOutput {
    let mut refs = SearchRefs::new_search_refs(tt_table);
    let mut current_depth = 1;
    let mut principal_variation: Vec<MoveData> = Vec::new();
    let mut best_eval = -INFINITY;

    while !time_manager.check_if_depth_done(current_depth) {
        let mut alpha = -INFINITY;
        let mut beta = INFINITY;
        if current_depth >= 5 {
            alpha = best_eval - VAL_WINDOW;
            beta = best_eval + VAL_WINDOW;
        }
        if current_depth > 1 && time_manager.check_if_soft_time_done() {
            break;
        }
        let old_pv = principal_variation.clone();
        let eval = search_common(
            board,
            current_depth as i32,
            0,
            alpha,
            beta,
            &mut principal_variation,
            &mut refs,
            time_manager,
        );
        if time_manager.check_if_done(refs.get_nodes_evaluated()) {
            principal_variation = old_pv;
            break;
        }

        best_eval = eval;
        if (current_depth >= 5 && best_eval >= beta) || (best_eval <= alpha) {
            alpha = -INFINITY;
            beta = INFINITY;
            let eval = search_common(
                board,
                current_depth as i32,
                0,
                alpha,
                beta,
                &mut principal_variation,
                &mut refs,
                time_manager,
            );
            best_eval = eval;
        }
        println!(
            "info depth {} nodes {} score {} pv {} time {}",
            current_depth,
            refs.get_nodes_evaluated(),
            format_score(best_eval),
            principal_variation
                .iter()
                .map(|x| x.to_algebraic())
                .collect::<Vec<String>>()
                .join(" "),
            time_manager.elapsed().as_millis()
        );

        current_depth += 1;
    }
    if principal_variation.is_empty() {
        update_check(board);
        let tt_mv = refs
            .get_transposition_table()
            .get_tt_move(board.game_state.zobrist_hash);
        if let Some(tt_mv) = tt_mv
            && board.is_move_legal(tt_mv)
        {
            principal_variation.push(tt_mv);
        } else {
            let mut moves = MoveList::new();
            generate_moves(
                board,
                crate::engine::movegen::generate::GENTYPE::AllMoves,
                &mut moves,
            );
            if moves.is_empty() {
                panic!("ran search in a position with zero legal moves")
            }
            let length = moves.len();
            get_moves_score(&mut moves, 0, board, &refs, 0, length);
            principal_variation.push(
                moves
                    .iter()
                    .max_by_key(|mv| mv.get_score())
                    .unwrap()
                    .get_mv(),
            );
        }
    }

    SearchOutput {
        nodes_evaluated: refs.get_nodes_evaluated(),
        principal_variation,
        eval: best_eval,
        depth: (current_depth - 1) as i32,
    }
}

fn search_common(
    board: &mut Board,
    mut depth: i32,
    ply: i32,
    mut alpha: i32,
    beta: i32,
    pv: &mut Vec<MoveData>,
    refs: &mut SearchRefs,
    time_manager: &TimeManager,
) -> i32 {
    debug_assert!(ply >= 0);
    debug_assert!(alpha < beta);
    debug_assert!(alpha >= -INFINITY);
    debug_assert!(beta <= INFINITY);
    // Stop search if time has elapsed
    if time_manager.check_if_done(refs.get_nodes_evaluated()) {
        return 0;
    }
    let mut best_score = -INFINITY;
    let mut tt_static_eval = -INFINITY;
    update_check(board);
    if board.game_state.is_check && depth < 63 {
        depth += 1;
    }
    if depth <= 0 {
        return quiescence_search(board, alpha, beta, refs, time_manager);
    }

    if board.is_board_draw() {
        if board.game_state.is_check && board.game_state.halfmove_clock >= 100 {
            let mut evasions = MoveList::new();
            generate_moves(
                board,
                crate::engine::movegen::generate::GENTYPE::AllMoves,
                &mut evasions,
            );
            if evasions.is_empty() {
                return -MATE_VALUE + ply;
            }
        }
        return 0;
    }

    let mut tt_move = None;

    if let Some(entry) = refs
        .get_transposition_table()
        .retrieve(board.game_state.zobrist_hash)
    {
        tt_move = entry.best_move;
        tt_static_eval = entry.static_eval;
        if ply > 0 && entry.depth >= depth as u8 {
            match entry.entry_type {
                EntryType::Exact => return entry.eval,
                EntryType::LowerBound => {
                    if entry.eval >= beta {
                        return entry.eval;
                    }
                }
                UpperBound => {
                    if entry.eval <= alpha {
                        return entry.eval;
                    }
                }
            }
        }
    }

    let curr_eval = if board.game_state.is_check {
        -INFINITY
    } else if tt_static_eval != -INFINITY {
        tt_static_eval
    } else {
        eval(board)
    };
    if board.game_state.is_check {
        refs.disable_eval_ply(ply);
    } else {
        refs.set_eval_ply(ply, curr_eval);
    }
    let improving = is_improving(board, curr_eval, refs, ply);

    if alpha.abs() < 2000
        && depth <= RAZOR_DEPTH
        && curr_eval + RAZOR_MARGIN < beta
        && !board.game_state.is_check
    {
        let value = quiescence_search(board, alpha, alpha + 1, refs, time_manager);
        if value <= alpha {
            return value;
        }
    }
    if is_allowed_reverse_futility_pruning(depth as u8, beta, curr_eval, board, improving) {
        return curr_eval;
    }
    if !board.game_state.is_check
        && depth >= 3
        && curr_eval >= beta
        && board.has_major_or_minor_material()
    {
        refs.table.prefetch(board.calc_hash_after_null_move());
        let r = 3 + depth / 4;
        board.make_null_move();
        let mut null_pv = Vec::new();
        let null_move_score = -search_common(
            board,
            depth - 1 - r,
            ply + 1,
            -beta,
            -beta + 1,
            &mut null_pv,
            refs,
            time_manager,
        );
        board.unmake_null_move();
        if null_move_score >= beta {
            return null_move_score;
        }
    }

    if tt_move.is_none() && depth > 5 {
        depth -= 2;
    }

    let mut best_move = None;
    let mut entry_type = EntryType::UpperBound;
    let mut quiet_moves_count = 0;

    let mut quiet_moves: Vec<MoveData> = Vec::with_capacity(MAX_MOVES);
    let mut is_pvs = false;
    let mut legal_move_count = 0;
    let mut move_picker = MovePicker::new(ply as usize, false, tt_move);
    while let Some(curr_move) = move_picker.next(board, refs) {
        legal_move_count += 1;
        if time_manager.check_if_only_nodes_done(refs.get_nodes_evaluated()) {
            return 0;
        }
        let mut is_quiet_move = false;

        if curr_move.is_capture()
            && move_picker.stage == MovegenStages::BadCap
            && static_exchange_evaluation(board, curr_move) < -25 * depth * depth
            && !board.game_state.is_check
            && alpha > -MATE_VALUE + 500
            && legal_move_count > 1
        {
            continue;
        }

        if board.is_quiet_move(curr_move) {
            is_quiet_move = true;
            if should_movecount_based_pruning(depth as u32, quiet_moves_count, alpha, improving)
                && is_pvs
            {
                continue;
            }
            quiet_moves_count += 1;
        }
        refs.table.prefetch(board.calc_hash_after_move(&curr_move));
        refs.increment_nodes_evaluated();
        let mut node_pv: Vec<MoveData> = Vec::new();
        let hist = refs.get_history_value(curr_move, board.turn)
            + refs.get_cont_history(board, ply, curr_move);
        refs.set_move_ply(ply, curr_move, board);
        let (curr_white_acc, curr_black_acc) =
            (board.game_state.acc_white, board.game_state.acc_black);

        #[cfg(debug_assertions)]
        let board_before_move = board.clone();

        board.make_move(curr_move);
        let mut score_mv = 0;
        if depth >= 3 && !curr_move.is_capture() && !curr_move.is_promotion() && is_pvs {
            let new_depth = depth - reduce_depth(depth, legal_move_count, improving, hist);

            score_mv = -search_common(
                board,
                new_depth,
                ply + 1,
                -alpha - 1,
                -alpha,
                &mut node_pv,
                refs,
                time_manager,
            );

            if score_mv > alpha {
                node_pv.clear();
                score_mv = -search_common(
                    board,
                    depth - 1,
                    ply + 1,
                    -alpha - 1,
                    -alpha,
                    &mut node_pv,
                    refs,
                    time_manager,
                );
            }
        } else if is_pvs {
            node_pv.clear();
            score_mv = -search_common(
                board,
                depth - 1,
                ply + 1,
                -alpha - 1,
                -alpha,
                &mut node_pv,
                refs,
                time_manager,
            );
        }
        if !is_pvs || score_mv > alpha {
            node_pv.clear();
            debug_assert!(node_pv.is_empty());
            score_mv = -search_common(
                board,
                depth - 1,
                ply + 1,
                -beta,
                -alpha,
                &mut node_pv,
                refs,
                time_manager,
            );
        }

        board.unmake_move(curr_move);
        #[cfg(debug_assertions)]
        if board.game_state != board_before_move.game_state {
            eprintln!(
                "MAKE/UNMAKE CORRUPTION!\n\
            ply: {}\n\
            depth: {}\n\
            move: {}\n\
            before: {}\n\
            after:  {}\n",
                ply,
                depth,
                curr_move,
                board_before_move.to_fen(),
                board.to_fen(),
            );

            debug_assert!(false);
        }
        debug_assert!(
            curr_white_acc == board.game_state.acc_white
                && curr_black_acc == board.game_state.acc_black
        );
        if score_mv >= beta {
            entry_type = EntryType::LowerBound;
            best_move = Some(curr_move);

            refs.table.store(
                board.game_state.zobrist_hash,
                depth as u8,
                score_mv,
                curr_eval,
                entry_type,
                best_move,
            );

            if !curr_move.is_capture() {
                refs.store_killers(curr_move, ply as usize);

                refs.add_history(board.turn, curr_move, depth, false);
                refs.add_cont_hist(board, depth, ply, curr_move, false);
            }
            for quiet_move in quiet_moves {
                refs.add_cont_hist(board, depth, ply, quiet_move, true);
                refs.add_history(board.turn, quiet_move, depth, true);
            }

            return score_mv;
        }
        if score_mv > best_score {
            best_score = score_mv;
            if score_mv > alpha {
                alpha = score_mv;
                best_move = Some(curr_move);
                entry_type = EntryType::Exact;
                #[cfg(debug_assertions)]
                {
                    let mut pv_board = board.clone();
                    pv_board.make_move(curr_move);
                    update_check(&mut pv_board);

                    for (i, &pv_move) in node_pv.iter().enumerate() {
                        update_check(&mut pv_board);
                        if !pv_board.is_move_legal(pv_move) {
                            eprintln!(
                                "ILLEGAL NODE PV\n\
                             parent ply={}\n\
                             pv index={}\n\
                             move={}\n\
                             board fen={}\n\
                             node pv={:?}\n\
                             original board fen={}\n\
                             curr_move is {:?}\n\
                             depth={}\n\
                            amount of moves played={}",
                                ply,
                                i,
                                pv_move,
                                pv_board.to_fen(),
                                node_pv,
                                board.to_fen(),
                                curr_move,
                                depth,
                                legal_move_count
                            );

                            debug_assert!(false);
                        }

                        pv_board.make_move(pv_move);
                    }
                }
                // Update PV
                pv.clear();
                pv.push(curr_move);
                pv.append(&mut node_pv);
            }
        }

        if is_quiet_move {
            quiet_moves.push(curr_move);
        }
        is_pvs = true;
    }

    if legal_move_count == 0 {
        return if board.game_state.is_check {
            -MATE_VALUE + ply
        } else {
            0
        };
    }
    refs.get_transposition_table().store(
        board.game_state.zobrist_hash,
        depth as u8,
        best_score,
        curr_eval,
        entry_type,
        best_move,
    );

    best_score
}
