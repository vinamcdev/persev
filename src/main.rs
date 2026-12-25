use std::{
    collections::HashMap, io, sync::{
        Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc
    }, thread::{self, JoinHandle}
};
use cozy_chess::{Board, util};
use uci_parser::{UciCommand, UciResponse};
use crate::{tables::{TranspositionTableEntry}};

mod eval;
mod search;
mod tables;

fn main() {
    let stop: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    let mut position = Board::startpos();
    let transposition_table: Arc<Mutex<HashMap<u64, TranspositionTableEntry>>> = Arc::new(Mutex::new(HashMap::new()));

    let mut search_handle: Option<JoinHandle<()>> = None;
    let (tx, rx) = mpsc::channel::<UciResponse>();

    let mut hashlist: Vec<u64> = Vec::new();

    thread::spawn(move || {
        while let Ok(response) = rx.recv() {
            println!("{}", response);
        }
    });

    loop {
        let mut input = String::new();

        io::stdin().read_line(&mut input).unwrap();

        let command: UciCommand = input.trim().parse().unwrap();

        match command {
            UciCommand::Uci => {
                tx.send(UciResponse::uciok()).unwrap();
            }
            UciCommand::IsReady => {
                tx.send(UciResponse::readyok()).unwrap();
            }
            UciCommand::UciNewGame => {
                transposition_table.lock().unwrap().clear();
                hashlist.clear();
            }
            UciCommand::Position { fen, moves } => {
                    position = match fen {
                        Some(fen) => Board::from_fen(&fen, false).expect("Invalid FEN"),
                        None => Board::startpos(),
                    };

                    for mv_string in moves {
                        let mv = util::parse_uci_move(&position, &mv_string).unwrap();
                        position.play(mv);
                    }

                    hashlist.push(position.hash());
            }
            UciCommand::Go(options) => {
                if let Some(search_handle) = search_handle.take() {
                    stop.store(true, Ordering::Relaxed);
                    search_handle.join().unwrap();
                };

                stop.store(false, Ordering::Relaxed);

                let thread_board = position.clone();
                let thread_stop = Arc::clone(&stop);
                let thread_tx = tx.clone();
                let thread_tt = Arc::clone(&transposition_table);
                let mut thread_hashlist = hashlist.clone();

                search_handle = Some(thread::spawn(move || {
                    let mut tt = thread_tt.lock().unwrap();
                    search::search(&thread_board, options.depth.unwrap_or(1), &mut tt, &thread_stop, &thread_tx, &mut thread_hashlist);
                }));
            }
            UciCommand::Stop => {
                if let Some(search_handle) = search_handle.take() {
                    stop.store(true, Ordering::Relaxed);
                    search_handle.join().unwrap();
                }
            }
            UciCommand::Quit => {
                stop.store(true, Ordering::Relaxed);

                if let Some(search_handle) = search_handle.take() {
                    search_handle.join().unwrap();
                }

                break;
            }
            _ => {}
        }
    }
}