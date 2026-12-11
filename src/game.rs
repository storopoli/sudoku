//! # Game Module
//!
//! The `game` module holds the state of one Sudoku game and every transition
//! a player can make on it. It knows nothing about the UI.
//!
//! [`Game`] stores only what cannot be derived: the puzzle, its solution, the
//! list of player moves and the selected cell. The current board, the given
//! cells, related cells, conflicts and whether the puzzle is solved are all
//! computed from those on demand.
//!
//! No method panics, whatever its input: actions that make no sense in the
//! current state (entering a digit with nothing selected, changing a given,
//! undoing a fresh game, ...) do nothing.

use rand::Rng;
use rand::seq::SliceRandom;
use sudoku::{Sudoku, Symmetry};

/// Number of cells on a Sudoku board.
pub const CELLS: usize = 81;

/// A Sudoku board: the values of its 81 cells, row by row from the top-left
/// corner. `0` is an empty cell, `1..=9` a digit.
pub type Board = [u8; CELLS];

/// One player action, which changed exactly one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    /// The cell that changed, in `0..81`.
    pub cell: u8,
    /// The cell's value after the move; `0` means the cell was erased.
    pub value: u8,
}

/// The state of one Sudoku game.
///
/// Invariants, upheld by every method:
///
/// - `solution` is the unique solution of `puzzle`.
/// - Every [`Move`] in `history` targets a cell that is empty in `puzzle`
///   (so the givens never change) and stores a value in `0..=9`.
/// - `selected` is either `None` or a cell index in `0..81`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    puzzle: Board,
    solution: Board,
    history: Vec<Move>,
    selected: Option<u8>,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    /// Starts a game on a freshly generated, uniquely solvable puzzle.
    #[must_use]
    pub fn new() -> Self {
        // Generating the puzzle from a solved grid gives us its (unique)
        // solution without having to solve it.
        let solved = Sudoku::generate_solved();
        let puzzle = Sudoku::generate_with_symmetry_from(solved, Symmetry::HalfRotation);
        Self::with_solution(puzzle.to_bytes(), solved.to_bytes())
    }

    /// Starts a game on the given puzzle.
    ///
    /// Returns `None` if the puzzle has a value above 9, has no solution or
    /// has more than one.
    #[must_use]
    pub fn from_puzzle(puzzle: Board) -> Option<Self> {
        let solution = Sudoku::from_bytes(puzzle).ok()?.solution()?;
        Some(Self::with_solution(puzzle, solution.to_bytes()))
    }

    const fn with_solution(puzzle: Board, solution: Board) -> Self {
        Self {
            puzzle,
            solution,
            history: Vec::new(),
            selected: None,
        }
    }

    /// The selected cell, if any.
    #[must_use]
    pub const fn selected(&self) -> Option<u8> {
        self.selected
    }

    /// The current board: the puzzle with every player move applied.
    #[must_use]
    pub fn board(&self) -> Board {
        let mut board = self.puzzle;
        for mv in &self.history {
            if let Some(value) = board.get_mut(usize::from(mv.cell)) {
                *value = mv.value;
            }
        }
        board
    }

    /// Whether `cell` is one of the puzzle's clues, which the player cannot
    /// change. Out-of-range cells are not givens.
    #[must_use]
    pub fn is_given(&self, cell: u8) -> bool {
        self.puzzle
            .get(usize::from(cell))
            .is_some_and(|&value| value != 0)
    }

    /// Whether `cell` holds a player entry that differs from the solution.
    ///
    /// Empty cells and givens are never wrong. Out-of-range cells are not
    /// wrong either.
    #[must_use]
    pub fn is_wrong(&self, cell: u8) -> bool {
        let index = usize::from(cell);
        let board = self.board();
        match (board.get(index), self.solution.get(index)) {
            (Some(&value), Some(&answer)) => value != 0 && value != answer,
            _ => false,
        }
    }

    /// For each cell, whether it holds a digit that also appears in one of
    /// its [peers](are_peers).
    ///
    /// Both sides of a clash are reported, givens included.
    #[must_use]
    pub fn conflicts(&self) -> [bool; CELLS] {
        let board = self.board();
        let mut conflicts = [false; CELLS];
        for (a, &value_a) in cells().zip(board.iter()) {
            if value_a == 0 {
                continue;
            }
            for (b, &value_b) in cells().zip(board.iter()) {
                if value_a == value_b && are_peers(a, b) {
                    conflicts[usize::from(a)] = true;
                    break;
                }
            }
        }
        conflicts
    }

    /// Whether the board matches the solution.
    #[must_use]
    pub fn is_solved(&self) -> bool {
        self.board() == self.solution
    }

    /// Selects `cell`, which may be a given. Out-of-range cells are ignored.
    ///
    /// Returns whether the selection changed.
    pub fn select(&mut self, cell: u8) -> bool {
        if usize::from(cell) >= CELLS || self.selected == Some(cell) {
            return false;
        }
        self.selected = Some(cell);
        true
    }

    /// Writes `digit` (`1..=9`) into the selected cell.
    ///
    /// Does nothing if nothing is selected, the selected cell is a given,
    /// `digit` is out of range or the cell already holds `digit`.
    ///
    /// Returns whether a move was recorded.
    pub fn enter(&mut self, digit: u8) -> bool {
        (1..=9).contains(&digit) && self.set_selected(digit)
    }

    /// Empties the selected cell.
    ///
    /// Does nothing if nothing is selected, the selected cell is a given or
    /// it is already empty.
    ///
    /// Returns whether a move was recorded.
    pub fn erase(&mut self) -> bool {
        self.set_selected(0)
    }

    fn set_selected(&mut self, value: u8) -> bool {
        let Some(cell) = self.selected else {
            return false;
        };
        let current = self.board().get(usize::from(cell)).copied();
        if self.is_given(cell) || current.is_none_or(|current| current == value) {
            return false;
        }
        self.history.push(Move { cell, value });
        true
    }

    /// Fills in one cell with its correct value and selects it.
    ///
    /// If any cell is empty, one of them is chosen at random. Otherwise one
    /// wrong player entry, chosen at random, is corrected. Nothing else
    /// changes. Does nothing if the puzzle is already solved.
    ///
    /// Returns the cell that changed.
    pub fn hint<R: Rng + ?Sized>(&mut self, rng: &mut R) -> Option<u8> {
        let board = self.board();
        let pick = |wanted: fn(u8, u8) -> bool| -> Vec<u8> {
            cells()
                .zip(board.iter().zip(self.solution.iter()))
                .filter(|&(_, (&value, &answer))| wanted(value, answer))
                .map(|(cell, _)| cell)
                .collect()
        };
        let mut candidates = pick(|value, _| value == 0);
        if candidates.is_empty() {
            candidates = pick(|value, answer| value != answer);
        }
        let &cell = candidates.choose(rng)?;
        let value = *self.solution.get(usize::from(cell))?;
        self.history.push(Move { cell, value });
        self.selected = Some(cell);
        Some(cell)
    }

    /// Takes back the last move and selects the cell it changed.
    ///
    /// Does nothing on a game without moves.
    ///
    /// Returns the cell that changed back.
    pub fn undo(&mut self) -> Option<u8> {
        let mv = self.history.pop()?;
        self.selected = Some(mv.cell);
        Some(mv.cell)
    }

    /// Replaces this game with a fresh one on a new puzzle.
    pub fn new_game(&mut self) {
        *self = Self::new();
    }
}

/// Every cell index, `0..81`.
fn cells() -> impl Iterator<Item = u8> {
    0..81
}

/// Whether cells `a` and `b` are distinct and share a row, a column or a
/// 3x3 box.
///
/// Every cell has 20 peers.
#[must_use]
pub const fn are_peers(a: u8, b: u8) -> bool {
    let (row_a, col_a) = (a / 9, a % 9);
    let (row_b, col_b) = (b / 9, b % 9);
    let same_box = row_a / 3 == row_b / 3 && col_a / 3 == col_b / 3;
    a != b && (row_a == row_b || col_a == col_b || same_box)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[rustfmt::skip]
    const PUZZLE: Board = [
        5, 3, 0, 0, 7, 0, 0, 0, 0,
        6, 0, 0, 1, 9, 5, 0, 0, 0,
        0, 9, 8, 0, 0, 0, 0, 6, 0,
        8, 0, 0, 0, 6, 0, 0, 0, 3,
        4, 0, 0, 8, 0, 3, 0, 0, 1,
        7, 0, 0, 0, 2, 0, 0, 0, 6,
        0, 6, 0, 0, 0, 0, 2, 8, 0,
        0, 0, 0, 4, 1, 9, 0, 0, 5,
        0, 0, 0, 0, 8, 0, 0, 7, 9,
    ];

    #[rustfmt::skip]
    const SOLUTION: Board = [
        5, 3, 4, 6, 7, 8, 9, 1, 2,
        6, 7, 2, 1, 9, 5, 3, 4, 8,
        1, 9, 8, 3, 4, 2, 5, 6, 7,
        8, 5, 9, 7, 6, 1, 4, 2, 3,
        4, 2, 6, 8, 5, 3, 7, 9, 1,
        7, 1, 3, 9, 2, 4, 8, 5, 6,
        9, 6, 1, 5, 3, 7, 2, 8, 4,
        2, 8, 7, 4, 1, 9, 6, 3, 5,
        3, 4, 5, 2, 8, 6, 1, 7, 9,
    ];

    /// Cell 2 (row 0, column 2) is empty; its answer is 4.
    const EMPTY: u8 = 2;
    /// Cell 0 is a given 5.
    const GIVEN: u8 = 0;

    fn game() -> Game {
        let game = Game::from_puzzle(PUZZLE).expect("PUZZLE is uniquely solvable");
        assert_eq!(game.solution, SOLUTION);
        game
    }

    fn rng() -> rand::rngs::ThreadRng {
        rand::thread_rng()
    }

    fn givens_intact(game: &Game) -> bool {
        let board = game.board();
        PUZZLE
            .iter()
            .zip(board.iter())
            .all(|(&given, &now)| given == 0 || given == now)
    }

    fn empty_cells(game: &Game) -> Vec<u8> {
        let board = game.board();
        cells().filter(|&c| board[usize::from(c)] == 0).collect()
    }

    /// A digit that is wrong for `cell` but clashes with none of its peers.
    fn wrong_but_not_conflicting(game: &Game, cell: u8) -> Option<u8> {
        let board = game.board();
        (1..=9).find(|&digit| {
            digit != SOLUTION[usize::from(cell)]
                && cells().all(|p| !are_peers(cell, p) || board[usize::from(p)] != digit)
        })
    }

    // ---- construction ----

    #[test]
    fn new_game_has_a_matching_unique_solution() {
        for _ in 0..20 {
            let game = Game::new();
            let solved = Sudoku::from_bytes(game.puzzle)
                .expect("valid bytes")
                .solution()
                .expect("uniquely solvable");
            assert_eq!(solved.to_bytes(), game.solution);
            assert_eq!(game.history, Vec::<Move>::new());
            assert_eq!(game.selected(), None);
            assert_eq!(game.board(), game.puzzle);
            assert!(!game.is_solved());
        }
    }

    #[test]
    fn from_puzzle_rejects_bad_puzzles() {
        assert!(Game::from_puzzle([0; CELLS]).is_none(), "many solutions");
        let mut out_of_range = PUZZLE;
        out_of_range[EMPTY as usize] = 10;
        assert!(Game::from_puzzle(out_of_range).is_none());
        let mut clash = PUZZLE;
        clash[EMPTY as usize] = 5; // row 0 already has a 5
        assert!(Game::from_puzzle(clash).is_none());
        assert!(
            Game::from_puzzle(SOLUTION).is_some(),
            "a solved grid is a puzzle"
        );
    }

    #[test]
    fn new_game_replaces_everything() {
        let mut game = game();
        game.select(EMPTY);
        game.enter(4);
        game.new_game();
        assert_eq!(game.history, Vec::<Move>::new());
        assert_eq!(game.selected(), None);
        assert_ne!(game.puzzle, PUZZLE);
    }

    // ---- geometry ----

    #[test]
    fn every_cell_has_twenty_symmetric_peers() {
        for a in cells() {
            assert!(!are_peers(a, a));
            assert_eq!(cells().filter(|&b| are_peers(a, b)).count(), 20);
            for b in cells() {
                assert_eq!(are_peers(a, b), are_peers(b, a));
            }
        }
        assert!(are_peers(40, 39)); // row
        assert!(are_peers(40, 49)); // column
        assert!(are_peers(40, 30)); // box
        assert!(!are_peers(40, 0));
        assert!(are_peers(0, 20) && !are_peers(0, 21));
    }

    // ---- select ----

    #[test]
    fn select_accepts_any_cell_and_ignores_out_of_range() {
        let mut game = game();
        assert!(game.select(GIVEN));
        assert_eq!(game.selected(), Some(GIVEN));
        assert!(!game.select(GIVEN), "same cell is not a change");
        assert!(game.select(80));
        for cell in 81..=u8::MAX {
            assert!(!game.select(cell));
            assert_eq!(game.selected(), Some(80));
        }
        assert!(game.history.is_empty(), "selection is not a move");
    }

    // ---- enter / erase ----

    #[test]
    fn enter_writes_the_selected_cell() {
        let mut game = game();
        game.select(EMPTY);
        assert!(game.enter(4));
        assert_eq!(game.board()[EMPTY as usize], 4);
        assert!(game.enter(7));
        assert_eq!(game.board()[EMPTY as usize], 7);
        assert_eq!(game.history.len(), 2);
    }

    #[test]
    fn enter_same_digit_or_out_of_range_is_a_no_op() {
        let mut game = game();
        game.select(EMPTY);
        game.enter(4);
        assert!(!game.enter(4));
        assert!(!game.enter(0));
        assert!(!game.enter(10));
        assert!(!game.enter(u8::MAX));
        assert_eq!(game.history.len(), 1);
    }

    #[test]
    fn erase_empties_the_selected_cell_once() {
        let mut game = game();
        game.select(EMPTY);
        assert!(!game.erase(), "already empty");
        game.enter(4);
        assert!(game.erase());
        assert_eq!(game.board()[EMPTY as usize], 0);
        assert!(!game.erase());
        assert_eq!(game.history.len(), 2);
    }

    #[test]
    fn enter_and_erase_never_touch_a_given() {
        let mut game = game();
        game.select(GIVEN);
        for digit in 0..=u8::MAX {
            assert!(!game.enter(digit));
        }
        assert!(!game.erase());
        assert_eq!(game.history, Vec::<Move>::new());
        assert_eq!(game.board(), PUZZLE);
    }

    // ---- derived state ----

    #[test]
    fn is_given_and_is_wrong() {
        let mut game = game();
        assert!(game.is_given(GIVEN));
        assert!(!game.is_given(EMPTY));
        assert!(!game.is_given(81));
        assert!(!game.is_wrong(EMPTY), "empty is not wrong");
        assert!(!game.is_wrong(GIVEN));
        game.select(EMPTY);
        game.enter(1);
        assert!(game.is_wrong(EMPTY));
        game.enter(4);
        assert!(!game.is_wrong(EMPTY));
        assert!(!game.is_wrong(200));
    }

    #[test]
    fn conflicts_mark_both_sides_and_clear_on_erase() {
        let mut game = game();
        assert_eq!(game.conflicts(), [false; CELLS]);
        game.select(EMPTY);
        game.enter(5); // clashes with the given 5 in cell 0 (row and box)
        let conflicts = game.conflicts();
        assert!(conflicts[EMPTY as usize]);
        assert!(conflicts[GIVEN as usize]);
        assert_eq!(conflicts.iter().filter(|&&c| c).count(), 2);
        game.erase();
        assert_eq!(game.conflicts(), [false; CELLS]);
    }

    #[test]
    fn is_solved_only_when_the_board_matches_the_solution() {
        let mut game = game();
        for cell in empty_cells(&game) {
            assert!(!game.is_solved());
            game.select(cell);
            game.enter(SOLUTION[usize::from(cell)]);
        }
        assert!(game.is_solved());
        game.enter(
            if SOLUTION[game.selected().expect("selected") as usize] == 1 {
                2
            } else {
                1
            },
        );
        assert!(!game.is_solved());
    }

    // ---- hint ----

    #[test]
    fn hint_fills_one_empty_cell_with_its_answer_and_selects_it() {
        let mut game = game();
        let before = game.board();
        let cell = game.hint(&mut rng()).expect("board has empty cells");
        let after = game.board();
        assert_eq!(before[usize::from(cell)], 0);
        assert_eq!(after[usize::from(cell)], SOLUTION[usize::from(cell)]);
        assert_eq!(
            cells()
                .filter(|&c| before[usize::from(c)] != after[usize::from(c)])
                .count(),
            1
        );
        assert_eq!(game.selected(), Some(cell));
        assert_eq!(game.history.len(), 1);
    }

    #[test]
    fn hint_on_full_but_wrong_board_corrects_the_wrong_entry() {
        let mut game = game();
        for cell in empty_cells(&game) {
            game.select(cell);
            game.enter(SOLUTION[usize::from(cell)]);
        }
        game.select(EMPTY);
        game.enter(1); // wrong (answer is 4) and the board stays full
        game.select(GIVEN);
        let moves = game.history.len();
        assert_eq!(game.hint(&mut rng()), Some(EMPTY));
        assert_eq!(game.history.len(), moves + 1);
        assert_eq!(game.selected(), Some(EMPTY));
        assert!(game.is_solved());
    }

    #[test]
    fn hint_on_solved_board_does_nothing() {
        let mut game = game();
        for cell in empty_cells(&game) {
            game.select(cell);
            game.enter(SOLUTION[usize::from(cell)]);
        }
        game.select(GIVEN);
        let before = game.clone();
        assert_eq!(game.hint(&mut rng()), None);
        assert_eq!(game, before);

        let mut solved = Game::from_puzzle(SOLUTION).expect("solved grid");
        assert_eq!(solved.hint(&mut rng()), None);
        assert_eq!(solved.history, Vec::<Move>::new());
    }

    #[test]
    fn repeated_hints_solve_any_board() {
        let mut game = game();
        // Three wrong entries, each clashing with a given.
        for (cell, digit) in [(EMPTY, 5), (3, 1), (70, 9)] {
            game.select(cell);
            game.enter(digit);
        }
        let empty = empty_cells(&game).len();
        for _ in 0..empty + 3 {
            game.hint(&mut rng());
        }
        assert!(game.is_solved());
        assert!(givens_intact(&game));
    }

    // ---- undo ----

    #[test]
    fn undo_steps_back_one_move_and_selects_its_cell() {
        let mut game = game();
        game.select(EMPTY);
        game.enter(4);
        game.select(3);
        game.enter(6);
        game.select(GIVEN);
        assert_eq!(game.undo(), Some(3));
        assert_eq!(game.selected(), Some(3));
        assert_eq!(game.board()[3], 0);
        assert_eq!(game.board()[EMPTY as usize], 4);
        assert_eq!(game.undo(), Some(EMPTY));
        assert_eq!(game.selected(), Some(EMPTY));
        assert_eq!(game.board(), PUZZLE);
    }

    #[test]
    fn undo_reverts_a_hint() {
        let mut game = game();
        let cell = game.hint(&mut rng()).expect("hint");
        game.select(GIVEN);
        assert_eq!(game.undo(), Some(cell));
        assert_eq!(game.selected(), Some(cell));
        assert_eq!(game.board(), PUZZLE);
    }

    // ---- regression tests, one per reported bug ----

    /// Bug 1: a digit or Delete before selecting a cell (or right after New
    /// Game) indexed the board with the sentinel 90 and panicked.
    #[test]
    fn bug1_digit_or_erase_with_nothing_selected_is_a_no_op() {
        let mut game = game();
        for digit in 0..=9 {
            assert!(!game.enter(digit));
        }
        assert!(!game.erase());
        assert_eq!(game.board(), PUZZLE);

        game.select(EMPTY);
        game.enter(4);
        game.new_game();
        let fresh = game.clone();
        assert!(!game.enter(4));
        assert!(!game.erase());
        assert_eq!(game, fresh);
    }

    /// Bug 2: Hint after a wrong digit that does not visibly conflict
    /// re-solved the (now unsolvable) board and panicked.
    #[test]
    fn bug2_hint_after_wrong_non_conflicting_entry() {
        let mut game = game();
        let (cell, digit) = empty_cells(&game)
            .into_iter()
            .find_map(|c| wrong_but_not_conflicting(&game, c).map(|d| (c, d)))
            .expect("some empty cell admits a wrong, non-conflicting digit");
        game.select(cell);
        game.enter(digit);
        assert!(game.conflicts().iter().all(|&c| !c));
        let hinted = game.hint(&mut rng()).expect("hint still works");
        assert_ne!(hinted, cell, "empty cells come first");
        assert_eq!(game.board()[usize::from(cell)], digit, "entry left alone");
        assert_eq!(
            game.board()[usize::from(hinted)],
            SOLUTION[usize::from(hinted)]
        );
    }

    /// Bug 3: Hint with conflicts zeroed every conflicting cell, givens
    /// included, and Undo could then leave a given selected and editable.
    #[test]
    fn bug3_hint_when_entry_conflicts_with_given_keeps_the_given() {
        let mut game = game();
        game.select(EMPTY);
        game.enter(5); // clashes with the given 5 in cell 0
        let before = game.board();
        let hinted = game.hint(&mut rng()).expect("hint");
        let after = game.board();
        assert!(givens_intact(&game));
        assert_eq!(after[GIVEN as usize], 5);
        assert_eq!(after[EMPTY as usize], 5, "the player's entry is not erased");
        assert_eq!(
            cells()
                .filter(|&c| before[usize::from(c)] != after[usize::from(c)])
                .collect::<Vec<_>>(),
            vec![hinted]
        );

        assert_eq!(game.undo(), Some(hinted));
        assert_eq!(game.undo(), Some(EMPTY));
        assert!(!game.is_given(game.selected().expect("selected")));
        assert_eq!(game.board(), PUZZLE);
    }

    /// Bug 4: Undo after "enter a digit, then delete it" did nothing, because
    /// it compared the board with the puzzle instead of the history.
    #[test]
    fn bug4_undo_after_enter_then_erase_restores_the_digit() {
        let mut game = game();
        game.select(EMPTY);
        game.enter(4);
        game.erase();
        assert_eq!(game.board(), PUZZLE);
        assert_eq!(game.undo(), Some(EMPTY));
        assert_eq!(game.board()[EMPTY as usize], 4);
        assert_eq!(game.undo(), Some(EMPTY));
        assert_eq!(game.board(), PUZZLE);
    }

    /// Bug 5: after Undo or Hint moved the selection, a separate "mutable"
    /// flag went stale, so the highlighted cell rejected input (or a given
    /// accepted it).
    #[test]
    fn bug5_selection_moved_by_undo_or_hint_is_editable_at_once() {
        let mut game = game();
        game.select(EMPTY);
        game.enter(4);
        game.select(GIVEN);
        game.undo();
        assert!(
            game.enter(7),
            "undo moved the selection to an editable cell"
        );
        assert_eq!(game.board()[EMPTY as usize], 7);

        game.select(GIVEN);
        let hinted = game.hint(&mut rng()).expect("hint");
        assert_eq!(game.selected(), Some(hinted));
        assert!(game.erase(), "hinted cell is editable");

        game.select(3);
        game.select(GIVEN);
        assert!(!game.enter(1), "a given never accepts input");
    }

    /// Bug 6: two Undos in the same tick popped the history past its first
    /// entry and panicked.
    #[test]
    fn bug6_undo_never_goes_past_the_start() {
        let mut game = game();
        for _ in 0..5 {
            assert_eq!(game.undo(), None);
        }
        assert_eq!(game.selected(), None);
        game.select(EMPTY);
        game.enter(4);
        assert_eq!(game.undo(), Some(EMPTY));
        assert_eq!(game.undo(), None);
        assert_eq!(game.undo(), None);
        assert_eq!(game.board(), PUZZLE);
        assert_eq!(game.selected(), Some(EMPTY));
    }

    /// Bug 7: the selected cell hid its own conflict. The UI now composes
    /// both states; here we check the model reports the conflict of the
    /// selected cell.
    #[test]
    fn bug7_selected_cell_reports_its_own_conflict() {
        let mut game = game();
        game.select(EMPTY);
        game.enter(5);
        assert_eq!(game.selected(), Some(EMPTY));
        assert!(game.conflicts()[EMPTY as usize]);
    }

    /// Bug 8: Hint with conflicts pushed two history entries, and Undo found
    /// "the changed cell" by diffing boards.
    #[test]
    fn bug8_every_action_adds_at_most_one_history_entry() {
        let mut game = game();
        game.select(EMPTY);
        game.enter(5); // conflict
        assert_eq!(game.history.len(), 1);
        let hinted = game.hint(&mut rng()).expect("hint");
        assert_eq!(game.history.len(), 2, "one hint, one entry");
        assert_eq!(game.undo(), Some(hinted));
        assert_eq!(game.history.len(), 1);
        assert_eq!(game.board()[EMPTY as usize], 5);
    }

    // ---- invariants under arbitrary input ----

    #[test]
    fn givens_survive_any_sequence_of_actions() {
        let mut rng = rng();
        for _ in 0..50 {
            let mut game = game();
            for _ in 0..300 {
                match rng.gen_range(0..5) {
                    0 => {
                        game.select(rng.r#gen());
                    }
                    1 => {
                        game.enter(rng.r#gen());
                    }
                    2 => {
                        game.erase();
                    }
                    3 => {
                        game.hint(&mut rng);
                    }
                    _ => {
                        game.undo();
                    }
                }
                assert!(givens_intact(&game));
                assert!(game.selected().is_none_or(|c| usize::from(c) < CELLS));
                assert!(
                    game.history
                        .iter()
                        .all(|m| !game.is_given(m.cell) && m.value <= 9)
                );
            }
        }
    }
}
