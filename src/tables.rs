use std::collections::HashMap;

use cozy_chess::{Board, Move};

#[derive(PartialEq, Clone)]
pub enum BoundType {
    Exact,
    Lower,
    Upper,
}

#[derive(Clone)]
pub struct TranspositionTableEntry {
    pub best_move: Option<Move>,
    pub score: i32,
    pub depth: u32,
    pub bound_type: BoundType,
}

pub fn reconstruct_principal_variation(position: &Board, transposition_table: &HashMap<u64, TranspositionTableEntry>) -> Vec<Move> {
    let mut copy_board: Board = position.clone();
    let mut principal_variation: Vec<Move> = Vec::new();
    loop {
        if let Some(entry) = transposition_table.get(&copy_board.hash()) {
            if entry.bound_type != BoundType::Exact { break; }
            if let Some(mv) = entry.best_move {
                principal_variation.push(mv);
                copy_board.play(mv);
            } else {
                break;
            }
        } else {
            break;
        }
    }
    principal_variation
}