pub const STARTPOS_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
use mimalloc::MiMalloc;
use rook_bot::engine::movegen::magic::precomputed::precompute_magics;
use rook_bot::engine::search::clock::TimeManager;
use rook_bot::engine::search::constants::init_lmr;
use rook_bot::engine::search::transposition_table::TranspositionTable;
use rook_bot::uci::{TT_MB_DEFAULT, handle_command};
use rook_bot::{engine::board::board::Board, uci::UciOption};
use std::io::{self, BufRead};

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;
fn main() {
    precompute_magics();
    init_lmr();
    let stdin = io::stdin();
    let mut board = Board::from_fen(STARTPOS_FEN);
    let mut transposition_table = TranspositionTable::from_mb(TT_MB_DEFAULT as usize);

    let mut time_manager = TimeManager::default();
    let mut uci_option = UciOption::default();
    for command in stdin.lock().lines().map_while(Result::ok) {
        handle_command(
            &command,
            &mut board,
            &mut transposition_table,
            &mut time_manager,
            &mut uci_option,
        );
    }
}
