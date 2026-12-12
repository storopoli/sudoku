//! Rate a valid puzzle by the simplest technique that can finish it.
//! Each bit from 1 to 9 represents one digit. A cell belongs to three units.

use crate::game::{Board, CELLS, Difficulty};

pub const fn units(i: usize) -> [usize; 3] {
    [i / 9, 9 + i % 9, 18 + i / 27 * 3 + i % 9 / 3]
}

fn candidates(board: &Board) -> [u16; CELLS] {
    let mut used = [0; 27];
    for (i, &value) in board.iter().enumerate() {
        for unit in units(i) {
            used[unit] |= 1 << value;
        }
    }
    std::array::from_fn(|i| {
        let [row, column, block] = units(i);
        if board[i] == 0 {
            0x3fe & !(used[row] | used[column] | used[block])
        } else {
            0
        }
    })
}

/// A hidden single is a digit with just one possible location in a unit.
fn hidden_single(masks: &[u16; CELLS]) -> Option<(usize, u16)> {
    let mut seen = [0; 27];
    let mut repeated = [0; 27];
    for (i, &mask) in masks.iter().enumerate() {
        for unit in units(i) {
            repeated[unit] |= seen[unit] & mask;
            seen[unit] |= mask;
        }
    }
    for (i, &mask) in masks.iter().enumerate() {
        for unit in units(i) {
            let only = mask & !repeated[unit];
            if only != 0 {
                return Some((i, only));
            }
        }
    }
    None
}

pub fn grade(mut board: Board) -> Difficulty {
    let mut level = Difficulty::Easy;
    while board.contains(&0) {
        let masks = candidates(&board);
        let mut progressed = false;
        for (cell, mask) in board.iter_mut().zip(masks) {
            if mask.is_power_of_two() {
                *cell = digit(mask);
                progressed = true;
            }
        }
        if !progressed {
            let Some((i, mask)) = hidden_single(&masks) else {
                return Difficulty::Hard;
            };
            board[i] = digit(mask);
            level = Difficulty::Medium;
        }
    }
    level
}

#[allow(clippy::cast_possible_truncation)] // A u16 has at most 16 trailing zeros.
const fn digit(mask: u16) -> u8 {
    mask.trailing_zeros() as u8
}

/// Randomize a pre-graded puzzle when the retry budget expires. Reordering
/// bands, rows within bands, stacks, columns and digits preserves the grade.
pub fn fallback(level: Difficulty, rng: &mut impl rand::Rng) -> (Board, Board) {
    use rand::seq::SliceRandom;
    fn axis(rng: &mut impl rand::Rng) -> [usize; 9] {
        let mut bands = [0, 1, 2];
        bands.shuffle(rng);
        let mut indexes = std::array::from_fn(|i| bands[i / 3] * 3 + i % 3);
        for band in indexes.as_chunks_mut::<3>().0 {
            band.shuffle(rng);
        }
        indexes
    }
    let templates = match level {
        Difficulty::Easy => [
            b"000507408725834906408060070209003041573000020040208357090010200300600705802400003",
            b"000500390000920051090083072406005013980000047150700809305670020840152706020309080",
        ],
        Difficulty::Medium => [
            b"007108000380002010901050608042000063000060000630500497203040001070200005090805300",
            b"000490708804000005030500941042601300010070050308905010069000020400000506105009000",
        ],
        Difficulty::Hard => [
            b"000040500030200014204009000000500030019602450050004000000300801720008090003060000",
            b"005004020087506000004010000709003000500807006000100407000060500000908240090200700",
        ],
    };
    let template = templates[rng.gen_range(0..templates.len())];
    let mut digits = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
    digits[1..].shuffle(rng);
    let rows = axis(rng);
    let cols = axis(rng);
    let puzzle = std::array::from_fn(|i| {
        let digit = template[rows[i / 9] * 9 + cols[i % 9]] - b'0';
        digits[usize::from(digit)]
    });
    let solution = sudoku::Sudoku::from_bytes(puzzle)
        .ok()
        .and_then(sudoku::Sudoku::solution)
        .expect("validated fallback puzzle has one solution");
    (puzzle, solution.to_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn shuffled_templates_keep_their_techniques_and_clues() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(123);
        for level in Difficulty::ALL {
            for _ in 0..24 {
                let (puzzle, answer) = fallback(level, &mut rng);
                assert_eq!(grade(puzzle), level);
                assert!(puzzle.iter().filter(|&&d| d != 0).count() >= level.clues().unwrap_or(0));
                assert!(
                    puzzle
                        .into_iter()
                        .zip(answer)
                        .all(|(p, a)| p == 0 || p == a)
                );
            }
        }
    }
}
