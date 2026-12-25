use std::{collections::HashMap, sync::{atomic::{AtomicBool, Ordering}, mpsc::Sender}, time};

use cozy_chess::{Board, GameStatus, Move, util};
use uci_parser::{UciInfo, UciResponse, UciScore};
use crate::{eval, tables::{BoundType, TranspositionTableEntry, reconstruct_principal_variation}};

const INF: i32 = 100_000_000;
pub const MATE: i32 = 99_000_000;
const MAX_PLY: u16 = 256;
const REPETITION: usize = 3;

pub struct SearchStats {
    pub nodes: u128,
    pub tt_hits: u128,
    pub tt_cutoffs: u128,
    pub tt_inserts: u128,
}

impl SearchStats {
    pub fn zero() -> SearchStats {
        SearchStats { nodes: 0, tt_hits: 0, tt_cutoffs: 0, tt_inserts: 0 }
    }
}

pub fn score_is_mate(score: i32) -> bool {
    // MATE-MAX_PLY < score < MATE
    if MATE-(MAX_PLY as i32) < score.abs() && score.abs() < MATE {
        return true;
    }
    false
}

fn quiescence(position: &Board, mut alpha: i32, beta: i32, ply: u16, stop: &AtomicBool, statistics: &mut SearchStats, hashlist: &mut Vec<u64>) -> Option<i32> {
    statistics.nodes += 1;

    if position.status() == GameStatus::Won {
        return Some(-MATE + ply as i32);
    }

    if position.status() == GameStatus::Drawn {
        return Some(0);
    }

    if hashlist.iter().filter(|&h| *h == position.hash()).count() == REPETITION {
        return Some(0);
    }

    if stop.load(Ordering::Relaxed) {
        return None;
    }

    let mut legal_moves: Vec<Move> = Vec::new();
    position.generate_moves(|moves| {
        legal_moves.extend(moves);
        false
    });

    if position.checkers().len() == 0 {
        let stand_pat: i32 = eval::eval(&position);
        if stand_pat >= beta {
            return Some(stand_pat);
        }
        alpha = alpha.max(stand_pat);
        let enemy_pieces = position.colors(!position.side_to_move());
        legal_moves.retain(|mv| {
            enemy_pieces.has(mv.to) || mv.promotion.is_some()
        });
    }

    for mv in legal_moves {
        let mut child = position.clone();
        child.play(mv);
        hashlist.push(position.hash());
        let score = -quiescence(&child, -beta, -alpha, ply + 1, stop, statistics, hashlist)?;
        hashlist.pop();
        if score >= beta {
            return Some(score);
        }
        alpha = alpha.max(score);
    };

    return Some(alpha);
}

fn negamax(position: &Board, depth: u32, mut alpha: i32, mut beta: i32, ply: u16, transposition_table: &mut HashMap<u64, TranspositionTableEntry>, stop: &AtomicBool, statistics: &mut SearchStats, hashlist: &mut Vec<u64>) -> Option<i32> {
    statistics.nodes += 1;
    let zobrist: u64 = position.hash();

    if position.status() == GameStatus::Won {
        statistics.tt_inserts += 1;
        transposition_table.insert(zobrist, TranspositionTableEntry {
            best_move: None,
            score: -MATE + ply as i32,
            depth: depth,
            bound_type: BoundType::Exact,
        });
        return Some(-MATE + ply as i32);
    }

    if position.status() == GameStatus::Drawn {
        statistics.tt_inserts += 1;
        transposition_table.insert(zobrist, TranspositionTableEntry {
            best_move: None,
            score: 0,
            depth: depth,
            bound_type: BoundType::Exact,
        });
        return Some(0);
    }

    if hashlist.iter().filter(|&h| *h == zobrist).count() == REPETITION {
        return Some(0);
    }

    if stop.load(Ordering::Relaxed) {
        return None;
    }

    if depth == 0 {
        statistics.tt_inserts += 1;
        let score: i32 = quiescence(position, alpha, beta, ply, stop, statistics, hashlist)?;
        transposition_table.insert(zobrist, TranspositionTableEntry {
            best_move: None,
            score: score,
            depth: depth,
            bound_type: BoundType::Exact,
        });
        return Some(score);
    }

    let tt_entry: Option<&TranspositionTableEntry> = transposition_table.get(&zobrist);
    let alpha_original: i32 = alpha;
    let beta_original: i32 = beta;

    if tt_entry.is_some() {
        statistics.tt_hits += 1;
        let entry = tt_entry.unwrap();
        if entry.depth >= depth {
            match entry.bound_type {
                BoundType::Exact => {
                    statistics.tt_cutoffs += 1;
                    return Some(entry.score);
                },
                BoundType::Upper => {
                    beta = beta.min(entry.score);
                    if alpha >= beta {
                        statistics.tt_cutoffs += 1;
                        return Some(entry.score);
                    }
                },
                BoundType::Lower => {
                    alpha = alpha.max(entry.score);
                    if alpha >= beta {
                        statistics.tt_cutoffs += 1;
                        return Some(entry.score);
                    }
                }
            }
        }
    }

    let mut best_score: i32 = -INF;
    let mut best_move: Option<Move> = None;
    let mut score: i32;
    let mut legal_moves: Vec<Move> = Vec::new();

    position.generate_moves(|moves| {
        legal_moves.extend(moves);
        false
    });

    if tt_entry.is_some() {
        let entry: &TranspositionTableEntry = tt_entry.unwrap();
        if entry.best_move.is_some() {
            let index: Option<usize> = legal_moves.iter().position(|&mv| mv == entry.best_move.unwrap());
            if index.is_some() {
                legal_moves.swap(0, index.unwrap());
            }
        }
    }

    for mv in legal_moves {
        let mut child: Board = position.clone();
        child.play(mv);
        hashlist.push(position.hash());
        score = -negamax(&child, depth - 1, -beta, -alpha, ply + 1, transposition_table, stop, statistics, hashlist)?;
        hashlist.pop();
        if score > best_score {
            best_score = score;
            best_move = Some(mv);
        }
        alpha = alpha.max(best_score);
        if alpha >= beta {
            break;
        }
    }

    if best_score <= alpha_original {
        statistics.tt_inserts += 1;
        transposition_table.insert(zobrist, TranspositionTableEntry {
            best_move: best_move,
            score: best_score,
            depth: depth,
            bound_type: BoundType::Upper,
        });
    } else if best_score >= beta_original {
        statistics.tt_inserts += 1;
        transposition_table.insert(zobrist, TranspositionTableEntry {
            best_move: best_move,
            score: best_score,
            depth: depth,
            bound_type: BoundType::Lower,
        });
    } else {
        statistics.tt_inserts += 1;
        transposition_table.insert(zobrist, TranspositionTableEntry {
            best_move: best_move,
            score: best_score,
            depth: depth,
            bound_type: BoundType::Exact,
        });
    }

    Some(best_score)
}

pub fn search(position: &Board, max_depth: u32, transposition_table: &mut HashMap<u64, TranspositionTableEntry>, stop: &AtomicBool, tx: &Sender<UciResponse>, hashlist: &mut Vec<u64>) {
    let mut principal_variation: Vec<String> = Vec::new();
    for current_depth in 1..=max_depth {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        
        let mut statistics: SearchStats = SearchStats::zero();
        let now = time::Instant::now();

        let result = negamax(position, current_depth, -INF, INF, 0, transposition_table, stop, &mut statistics, hashlist);
        let elapsed = now.elapsed().as_millis();

        let Some(score) = result else {
            break;
        };

        let uciscore: UciScore = if score_is_mate(score) {
            let distance = if score > 0 {
                (MATE - score + 1) / 2
            } else {
                -((MATE + score + 1) / 2)
            };
            UciScore::mate(distance)
        } else {
            UciScore::cp(score)
        };

        principal_variation = reconstruct_principal_variation(position, transposition_table).iter().map(|mv| util::display_uci_move(position, *mv).to_string()).collect::<Vec<String>>();
        
        let nps = if elapsed > 0 {
            statistics.nodes * 1000 / elapsed
        } else {
            0
        };
        
        tx.send(
            UciResponse::info(UciInfo::new()
            .nodes(statistics.nodes)
            .nps(nps)
            .time(elapsed)
            .depth(current_depth)
            .score(uciscore)
            .pv(principal_variation.iter())
        )).unwrap();
    }
    tx.send(UciResponse::BestMove {
        bestmove: principal_variation.first().cloned(),
        ponder: principal_variation.get(1).cloned()
    }).unwrap();
}