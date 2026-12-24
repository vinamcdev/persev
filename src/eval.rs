use cozy_chess::{Board, Color, Piece};

const PAWN: i32 = 100;
const KNIGHT: i32 = 320;
const BISHOP: i32 = 330;
const ROOK: i32 = 500;
const QUEEN: i32 = 900;

const KNIGHT_HEATMAP: [i32; 64] = [
    -50, -35, -30, -30, -30, -30, -35, -50,
    -35, -15,   0,   5,   5,   0, -15, -35,
    -30,   5,  15,  20,  20,  15,   5, -30,
    -30,   0,  20,  30,  30,  20,   0, -30,
    -30,   5,  20,  30,  30,  20,   5, -30,
    -30,   0,  15,  20,  20,  15,   0, -30,
    -35, -15,   0,   0,   0,   0, -15, -35,
    -50, -35, -30, -30, -30, -30, -35, -50,
];

const BISHOP_MOBILITY: i32 = 5;

/*
    eval : position (&Board) -> centipawns (i32)

    eval is a stateless function that returns a static evaluation of a position measured in integer centipawns.
    1. Why integer centipawns?
        Chess evaluation is comparative, therefore, there are two free properties: scale and precision
        Centipawns is a sufficiently granular scale, which is perfectly able to be represented by integers rather than floats.
        32 bits is large for chess evaluation, given that the maximum legal material advantage is 10,400 centipawns, 0.00048% of the maximum value of an i32
            this is to leave room for: 
                intermediate arithmetic, (scary in i16, where legal material adv. is 31%)
                other evaluation terms than material,
                mate-distance encoding,
                search function sentinels.

    The function currently evaluates a position by its material advantage relative to the current side to move.

*/

pub fn eval(position: &Board) -> i32 {
    let mut score = 0;

    for (color, sign, mirror) in [
        (Color::White, 1, 0),
        (Color::Black, -1, 56),
    ] {
        for (piece, value) in [
            (Piece::Pawn, PAWN),
            (Piece::Knight, KNIGHT),
            (Piece::Bishop, BISHOP),
            (Piece::Rook, ROOK),
            (Piece::Queen, QUEEN),
        ] {
            score += sign * (position.colored_pieces(color, piece).len() as i32 * value)
        }

        let mut knights = position.colored_pieces(color, Piece::Knight).0;
        while knights != 0 {
            let square = knights.trailing_zeros() as usize ^ mirror;
            score += sign * KNIGHT_HEATMAP[square];
            knights &= knights - 1;
        }

        let bishops = position.colored_pieces(color, Piece::Bishop);
        position.generate_moves_for(bishops, |moves| {
            score += sign * (moves.len() as i32 * BISHOP_MOBILITY);
            false
        });
    }
    
    if position.side_to_move() == Color::White {score}
    else {-score}
}