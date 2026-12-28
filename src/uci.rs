use crate::constants::FENS_FOR_BENCH;
use crate::engine::board::board::Board;
use crate::engine::board::piece::PieceColor::{BLACK, WHITE};
use crate::engine::movegen::generate::{GENTYPE, generate_moves, update_check};
use crate::engine::movegen::movelist::MoveList;

use crate::engine::perft::perft_bulk;
use crate::engine::search::clock::{ClockOption, DYNAMICTIME, TimeManager};
use crate::engine::search::search::{eval, format_score, search};
use crate::engine::search::transposition_table::TranspositionTable;
use std::default::Default;
use std::time::{Duration, Instant};

const STARTPOS_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
pub const TT_MB_DEFAULT: i32 = 16;
pub struct UciOption {
    tt_mb: i32,
}
impl Default for UciOption {
    fn default() -> Self {
        UciOption {
            tt_mb: TT_MB_DEFAULT,
        }
    }
}
pub fn handle_setoption(
    subcommand: &str,
    uci_option: &mut UciOption,
    tt_table: &mut TranspositionTable,
) {
    let rest = match subcommand.strip_prefix("name ") {
        Some(str) => str,
        None => {
            println!("wrong format for setoption should be setoption name <id> [value <x>]");
            return;
        }
    };

    let (id, value) = if let Some(pos) = rest.find(" value ") {
        (
            rest[..pos].trim(),
            Some(rest[pos + " value ".len()..].trim()),
        )
    } else {
        (rest.trim(), None)
    };
    match id {
        "Hash" => {
            let mb_amount = match value {
                Some(val) => match val.parse::<i32>() {
                    Ok(int_val) => {
                        if !(1..=33554432).contains(&int_val) {
                            println!("value outside bounds");
                            return;
                        }
                        int_val
                    }
                    Err(_) => {
                        println!("value for Hash must be an integer");
                        return;
                    }
                },
                None => {
                    println!("this option needs a value");
                    return;
                }
            };

            uci_option.tt_mb = mb_amount;
            *tt_table = TranspositionTable::from_mb(mb_amount as usize);
        }
        _ => {
            println!("no such option");
        }
    }
}

pub fn handle_command(
    command: &str,
    board: &mut Board,
    tt_table: &mut TranspositionTable,
    time_manager: &mut TimeManager,
    uci_option: &mut UciOption,
) {
    let words = command.split_whitespace().collect::<Vec<&str>>();
    let Some(&first_word) = words.first() else {
        return;
    };
    match first_word {
        "uci" => {
            println!("id name rookbot");
            println!("id author rookbot");
            println!(
                "option name Hash type spin default {TT_MB_DEFAULT} min 1 max 33554432"
            );
            println!("uciok");
        }
        "isready" => {
            println!("readyok");
        }
        "quit" => {
            std::process::exit(0);
        }
        "ucinewgame" => {
            *tt_table = TranspositionTable::from_mb(uci_option.tt_mb as usize);
        }
        "setoption" => {
            handle_setoption(&words[1..].join(" "), uci_option, tt_table);
        }
        "d" => {
            println!("{}", board.to_stockfish_string());
        }

        "position" => {
            handle_position(&words[1..], board);
        }
        "go" => {
            handle_go(command, board, tt_table, time_manager);
        }
        "perft" => {
            let parts: Vec<&str> = command.split_whitespace().collect();
            if parts.len() > 1 {
                if let Ok(depth) = parts[1].parse::<u32>()
                    && depth > 0
                {
                    let start_time = std::time::Instant::now();
                    let result = perft_bulk(board, depth);
                    println!("{}", result);
                    println!("Perft took {} ms", start_time.elapsed().as_millis());
                } else {
                    eprintln!("Invalid depth for perft command");
                }
            } else {
                eprintln!("Depth not specified for perft command");
            }
        }

        "bench" => {
            bench(uci_option);
        }
        "eval" => {
            println!("eval: {}", eval(board));
        }
        _ => {
            println!("Unknown command: {}", command);
        }
    }
}

fn bench(uci_option: &UciOption) {
    let mut total_time: Duration = Duration::from_millis(0);
    let mut total_nodes: u64 = 0;

    let mut time_managment = TimeManager::default();
    time_managment.set_clock(ClockOption::from_depth(7));
    for pos in FENS_FOR_BENCH {
        let mut tt_table = TranspositionTable::from_mb(uci_option.tt_mb as usize);
        let mut board = Board::from_fen(pos);
        let now = Instant::now();
        let res = search(&mut board, &mut tt_table, &time_managment);
        total_time += now.elapsed();
        total_nodes += res.nodes_evaluated;
    }

    // Calculate total time in seconds as a float.
    let total_time_seconds: f64 = total_time.as_millis() as f64 / 1000.0;

    // Calculate NPS as a float first for precision.
    let nps_float: f64 = total_nodes as f64 / total_time_seconds;

    // Cast the float result to a u64, which truncates the decimal.
    let nps_integer: u64 = nps_float as u64;

    println!(
        "total nodes searched is {} time taken is {} ms nps is {}",
        total_nodes,
        total_time.as_millis(),
        nps_integer
    );
}
fn legal_moves(board: &mut Board) -> MoveList {
    update_check(board);
    let mut moves = MoveList::new();
    generate_moves(board, GENTYPE::AllMoves, &mut moves);
    moves
}

fn handle_position(words: &[&str], board: &mut Board) {
    let moves_at = words.iter().position(|&w| w == "moves").unwrap_or(words.len());
    let fen = match words[..moves_at] {
        ["startpos"] => STARTPOS_FEN.to_string(),
        ["fen", ref fields @ ..] if (4..=6).contains(&fields.len()) => {
            let mut fields = fields.to_vec();
            fields.extend_from_slice(&["0", "1"][fields.len() - 4..]);
            fields.join(" ")
        }
        _ => {
            println!("info string invalid position command");
            return;
        }
    };

    let mut new_board = Board::from_fen(&fen);
    for &text in words.iter().skip(moves_at + 1) {
        let legal = legal_moves(&mut new_board);
        let Some(mv) = legal.iter_mv().find(|m| m.to_algebraic() == text) else {
            println!("info string illegal move {text}");
            return;
        };
        new_board.make_move(mv);
    }
    *board = new_board;
}

fn parse_ms(text: &str) -> Option<u64> {
    text.parse::<i64>().ok().map(|v| v.max(0) as u64)
}

pub fn handle_go(
    command: &str,
    board: &mut Board,
    tt_table: &mut TranspositionTable,
    time_manager: &mut TimeManager,
) {
    time_manager.start();
    let mut depth = None;
    let mut movetime = None;
    let mut wtime = None;
    let mut btime = None;
    let mut winc = None;
    let mut binc = None;
    let mut nodes = None;

    let parts: Vec<&str> = command.split_whitespace().collect();
    let mut i = 1; // Skip the "go" part

    while i < parts.len() {
        match parts[i] {
            "depth" if i + 1 < parts.len() => {
                depth = parts[i + 1].parse::<u32>().ok();
                i += 1;
            }
            "movetime" if i + 1 < parts.len() => {
                movetime = parse_ms(parts[i + 1]);
                i += 1;
            }
            "wtime" if i + 1 < parts.len() => {
                wtime = parse_ms(parts[i + 1]);
                i += 1;
            }
            "btime" if i + 1 < parts.len() => {
                btime = parse_ms(parts[i + 1]);

                i += 1;
            }
            "winc" if i + 1 < parts.len() => {
                winc = parse_ms(parts[i + 1]);
                i += 1;
            }
            "binc" if i + 1 < parts.len() => {
                binc = parse_ms(parts[i + 1]);
                i += 1;
            }
            "nodes" if i + 1 < parts.len() => {
                nodes = parts[i + 1].parse::<u64>().ok();
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    if let Some(wtime) = wtime
        && board.turn == WHITE
    {
        time_manager.set_clock(ClockOption::form_time(DYNAMICTIME::new(
            wtime,
            winc.unwrap_or(0),
        )));
    } else if let Some(btime) = btime
        && board.turn == BLACK
    {
        time_manager.set_clock(ClockOption::form_time(DYNAMICTIME::new(
            btime,
            binc.unwrap_or(0),
        )));
    } else if let Some(movetime) = movetime {
        time_manager.set_clock(ClockOption::MOVETIME(movetime));
    } else if let Some(depth) = depth {
        time_manager.set_clock(ClockOption::DEPTH(depth));
    } else if let Some(nodes) = nodes {
        time_manager.set_clock(ClockOption::NODES(nodes));
    } else {
        panic!("only depth, movetime, winc, binc and nodes supported so far for go command");
    };

    if legal_moves(board).is_empty() {
        println!("bestmove 0000");
        return;
    }

    let time_test = Instant::now();

    let result = search(board, tt_table, time_manager);

    let pv = result
        .principal_variation
        .iter()
        .map(|x| x.to_algebraic())
        .collect::<Vec<String>>()
        .join(" ");
    let best_move = result.principal_variation.first().unwrap();
    let score = result.eval;
    let depth = result.depth;
    let nodes = result.nodes_evaluated;
    println!(
        "info depth {} nodes {} score {} pv {} time {}",
        depth,
        nodes,
        format_score(score),
        pv,
        time_test.elapsed().as_millis()
    );
    println!("bestmove {}", best_move.to_algebraic());
}
