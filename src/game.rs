//! # Game Module
//!
//! The `game` module holds the state of one Sudoku game and every transition
//! a player can make on it. It knows nothing about the UI.
//!
//! [`Game`] stores only what cannot be derived: the puzzle, its solution, its
//! [`Difficulty`], the list of player moves, the number of mistakes and the
//! selected cell. The current board, the given cells, related cells,
//! conflicts, wrong entries and whether the game is solved or lost are all
//! computed from those on demand.
//!
//! A mistake is a digit entered into a cell that differs from the cell's
//! answer. After [`MAX_MISTAKES`] of them the game is over. Hints never count
//! as mistakes, and undoing a wrong digit does not take its mistake back.
//!
//! No method panics, whatever its input: actions that make no sense in the
//! current state (entering a digit with nothing selected, changing a given,
//! undoing a fresh game, any move on a finished game, ...) do nothing.
//!
//! A game can be written to a short line of text with [`Game::encode`] and
//! read back with [`Game::decode`], so it survives the page being closed.
//! Decoding replays the stored moves through the same rule as live input,
//! so stored text can only ever produce a game the player could have reached.

use rand::Rng;
use rand::seq::SliceRandom;
use sudoku::{Sudoku, Symmetry};

/// Number of cells on a Sudoku board.
pub const CELLS: usize = 81;

/// A Sudoku board: the values of its 81 cells, row by row from the top-left
/// corner. `0` is an empty cell, `1..=9` a digit.
pub type Board = [u8; CELLS];

/// The number of mistakes that ends a game.
pub const MAX_MISTAKES: u8 = 3;

/// The technique needed to solve a new puzzle.
///
/// Start with a unique puzzle made by removing rotationally symmetric
/// groups of clues. Add random clues from its solution for easier levels,
/// then grade the result. Uniqueness does not imply individual minimality.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Difficulty {
    /// Naked singles suffice. At least 42 clues.
    Easy,
    /// Needs hidden singles. At least 34 clues. The first-visit default.
    #[default]
    Medium,
    /// Singles alone cannot solve the puzzle.
    Hard,
}

impl Difficulty {
    /// Every level, easiest first.
    pub const ALL: [Self; 3] = [Self::Easy, Self::Medium, Self::Hard];

    /// The number of clues a new puzzle of this level has at least, or
    /// `None` when no extra clues are added.
    #[must_use]
    pub const fn clues(self) -> Option<usize> {
        match self {
            Self::Easy => Some(42),
            Self::Medium => Some(34),
            Self::Hard => None,
        }
    }

    /// The level's name, as shown to the player.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Easy => "Easy",
            Self::Medium => "Medium",
            Self::Hard => "Hard",
        }
    }

    /// The one-letter code the level is saved as: `E`, `M` or `H`.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Easy => "E",
            Self::Medium => "M",
            Self::Hard => "H",
        }
    }

    /// Reads a [`code`](Self::code) back. Anything else is `None`.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.code() == code)
    }
}

/// One player action, which changed exactly one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    /// The cell that changed, in `0..81`.
    pub cell: u8,
    /// The cell's value after the move; `0` means the cell was erased.
    pub value: u8,
}

/// A pencil action toggles a candidate, or clears the cell's notes with 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edit {
    Digit(Move),
    Pencil(Move),
}

impl Edit {
    const fn change(self) -> Move {
        match self {
            Self::Digit(mv) | Self::Pencil(mv) => mv,
        }
    }
}

struct Position {
    board: Board,
    notes: [u16; CELLS],
}

impl Position {
    const fn new(board: Board) -> Self {
        Self {
            board,
            notes: [0; CELLS],
        }
    }

    fn apply(&mut self, edit: Edit) {
        let Move { cell, value } = edit.change();
        let i = usize::from(cell);
        match edit {
            Edit::Digit(_) => {
                self.board[i] = value;
                self.notes[i] = 0;
            }
            Edit::Pencil(_) if value == 0 => self.notes[i] = 0,
            Edit::Pencil(_) => self.notes[i] ^= 1 << value,
        }
    }
}

/// The state of one Sudoku game.
///
/// Invariants, upheld by every method:
///
/// - `solution` is the unique solution of `puzzle`.
/// - Every edit changes a digit or notes on a non-given before the game
///   finishes. Notes are only allowed on empty cells.
/// - `mistakes` is at most [`MAX_MISTAKES`]. Once it is reached, the last
///   move in `history` is the wrong digit that reached it.
/// - `selected` is either `None` or a cell index in `0..81`, and is never
///   `None` once a move has been made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    puzzle: Board,
    solution: Board,
    difficulty: Difficulty,
    history: Vec<Edit>,
    mistakes: u8,
    selected: Option<u8>,
}

/// Values derived from a single replay of the current puzzle.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub board: Board,
    pub notes: [u16; CELLS],
    pub complete: [bool; 10],
    pub wrong: [bool; CELLS],
    pub conflicts: [bool; CELLS],
    pub solved: bool,
    pub over: bool,
    pub can_undo: bool,
}

impl Default for Game {
    fn default() -> Self {
        Self::new(Difficulty::default())
    }
}

impl Game {
    /// Starts a game on a freshly generated, uniquely solvable puzzle of the
    /// given [`Difficulty`].
    #[must_use]
    pub fn new(difficulty: Difficulty) -> Self {
        Self::generate(difficulty, &mut rand::thread_rng())
    }

    fn generate(difficulty: Difficulty, rng: &mut impl Rng) -> Self {
        // Limit synchronous work on the browser thread. Trying different
        // extra clues is cheaper than generating another unique grid.
        for _ in 0..4 {
            let solved = Sudoku::generate_solved_with_rng(rng);
            let base =
                Sudoku::generate_with_symmetry_and_rng_from(solved, Symmetry::HalfRotation, rng)
                    .to_bytes();
            let solution = solved.to_bytes();
            let attempts = if difficulty == Difficulty::Medium {
                6
            } else {
                1
            };
            for _ in 0..attempts {
                let mut puzzle = base;
                if let Some(clues) = difficulty.clues() {
                    reveal(&mut puzzle, &solution, clues, rng);
                }
                if crate::grading::grade(puzzle) == difficulty {
                    return Self {
                        difficulty,
                        ..Self::with_solution(puzzle, solution)
                    };
                }
            }
        }
        let (puzzle, solution) = crate::grading::fallback(difficulty, rng);
        Self {
            difficulty,
            ..Self::with_solution(puzzle, solution)
        }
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

    /// A fresh [`Hard`](Difficulty::Hard) game, the level of any puzzle
    /// that was not made easier.
    const fn with_solution(puzzle: Board, solution: Board) -> Self {
        Self {
            puzzle,
            solution,
            difficulty: Difficulty::Hard,
            history: Vec::new(),
            mistakes: 0,
            selected: None,
        }
    }

    /// The level the game was started at.
    #[must_use]
    pub const fn difficulty(&self) -> Difficulty {
        self.difficulty
    }

    /// The number of mistakes made so far, at most [`MAX_MISTAKES`].
    #[must_use]
    pub const fn mistakes(&self) -> u8 {
        self.mistakes
    }

    /// The number of clues the puzzle started with.
    #[must_use]
    pub fn clues(&self) -> usize {
        self.puzzle.iter().filter(|&&value| value != 0).count()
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
        for edit in &self.history {
            if let Edit::Digit(mv) = edit {
                board[usize::from(mv.cell)] = mv.value;
            }
        }
        board
    }

    fn position(&self) -> Position {
        let mut position = Position::new(self.puzzle);
        for &edit in &self.history {
            position.apply(edit);
        }
        position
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

    /// For each cell, whether it holds a player entry that differs from the
    /// solution. See [`is_wrong`](Self::is_wrong).
    #[must_use]
    pub fn wrong(&self) -> [bool; CELLS] {
        self.snapshot().wrong
    }

    /// Mark both sides of any clash, including givens.
    #[must_use]
    pub fn conflicts(&self) -> [bool; CELLS] {
        self.snapshot().conflicts
    }

    /// Count each digit once per row, column and box, then mark duplicates.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let Position { board, notes } = self.position();
        let mut correct = [0u8; 10];
        let mut counts = [[0u8; 10]; 27];
        for (i, &value) in board.iter().enumerate() {
            if value == self.solution[i] {
                correct[usize::from(value)] += 1;
            }
            for unit in crate::grading::units(i) {
                counts[unit][usize::from(value)] += 1;
            }
        }
        let conflicts = std::array::from_fn(|i| {
            let digit = usize::from(board[i]);
            digit != 0
                && crate::grading::units(i)
                    .iter()
                    .any(|&u| counts[u][digit] > 1)
        });
        let solved = board == self.solution;
        let over = self.is_over();
        Snapshot {
            board,
            notes,
            complete: correct.map(|count| count == 9),
            wrong: std::array::from_fn(|i| board[i] != 0 && board[i] != self.solution[i]),
            conflicts,
            solved,
            over,
            can_undo: !self.history.is_empty() && !over && !solved,
        }
    }

    /// Whether the board matches the solution.
    ///
    /// A solved game is final: see [`is_finished`](Self::is_finished).
    #[must_use]
    pub fn is_solved(&self) -> bool {
        self.board() == self.solution
    }

    /// Whether the game is lost: [`MAX_MISTAKES`] mistakes were made.
    ///
    /// A lost game is final: see [`is_finished`](Self::is_finished).
    #[must_use]
    pub const fn is_over(&self) -> bool {
        self.mistakes >= MAX_MISTAKES
    }

    /// Whether the game is solved or [over](Self::is_over). A finished game
    /// is final: [`enter`](Self::enter), [`erase`](Self::erase),
    /// [`hint`](Self::hint) and [`undo`](Self::undo) do nothing on it.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.is_over() || self.is_solved()
    }

    /// Whether the player has made at least one move on a game that is not
    /// finished yet, i.e. whether starting a new game would throw work away.
    #[must_use]
    pub fn is_in_progress(&self) -> bool {
        !self.history.is_empty() && !self.is_finished()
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

    /// Writes `digit` (`1..=9`) into the selected cell. A digit that is not
    /// the cell's answer counts as a mistake.
    ///
    /// Does nothing if nothing is selected, the selected cell is a given,
    /// `digit` is out of range, the cell already holds `digit` or the game
    /// is finished.
    ///
    /// Returns whether a move was recorded.
    pub fn enter(&mut self, digit: u8) -> bool {
        if !(1..=9).contains(&digit) || !self.edit(digit, false) {
            return false;
        }
        if self.is_wrong_value(self.selected, digit) {
            self.mistakes = self.mistakes.saturating_add(1).min(MAX_MISTAKES);
        }
        true
    }

    /// Whether `value` is a digit other than the answer of `cell`.
    fn is_wrong_value(&self, cell: Option<u8>, value: u8) -> bool {
        cell.and_then(|cell| self.solution.get(usize::from(cell)))
            .is_some_and(|&answer| value != 0 && value != answer)
    }

    /// Toggle a pencil mark on an empty cell without spending a mistake.
    pub fn pencil(&mut self, digit: u8) -> bool {
        digit != 0 && self.edit(digit, true)
    }

    /// Empties the selected cell, including any pencil marks.
    ///
    /// Does nothing if nothing is selected, the selected cell is a given or
    /// it is already empty.
    ///
    /// Returns whether a move was recorded.
    pub fn erase(&mut self) -> bool {
        self.edit(0, false)
    }

    fn edit(&mut self, value: u8, pencil: bool) -> bool {
        let Some(cell) = self.selected else {
            return false;
        };
        let mv = Move { cell, value };
        let position = self.position();
        let clear_notes = value == 0 && position.notes[usize::from(cell)] != 0;
        let edit = if pencil || clear_notes {
            Edit::Pencil(mv)
        } else {
            Edit::Digit(mv)
        };
        if !self.allows(&position, edit) {
            return false;
        }
        self.history.push(edit);
        true
    }

    /// Live input and restored edits share the same validation.
    fn allows(&self, position: &Position, edit: Edit) -> bool {
        let Move { cell, value } = edit.change();
        let i = usize::from(cell);
        if i >= CELLS
            || value > 9
            || self.is_given(cell)
            || self.is_over()
            || position.board == self.solution
        {
            return false;
        }
        match edit {
            Edit::Digit(_) => position.board[i] != value,
            Edit::Pencil(_) => position.board[i] == 0 && (value != 0 || position.notes[i] != 0),
        }
    }

    /// Fills in one cell with its correct value and selects it.
    ///
    /// If any cell is empty, one of them is chosen at random. Otherwise one
    /// wrong player entry, chosen at random, is corrected. Nothing else
    /// changes; in particular a hint is never a mistake. Does nothing if the
    /// game is finished.
    ///
    /// Returns the cell that changed.
    pub fn hint<R: Rng + ?Sized>(&mut self, rng: &mut R) -> Option<u8> {
        let board = self.board();
        if board == self.solution || self.is_over() {
            return None;
        }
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
        self.history.push(Edit::Digit(Move { cell, value }));
        self.selected = Some(cell);
        Some(cell)
    }

    /// Whether Undo can change the board.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.is_in_progress()
    }

    /// Takes back the last move and selects the cell it changed. Taking
    /// back a wrong digit does not take back its mistake.
    ///
    /// Does nothing on a game without moves or on a finished game.
    ///
    /// Returns the cell that changed back.
    pub fn undo(&mut self) -> Option<u8> {
        if self.is_finished() {
            return None;
        }
        let mv = self.history.pop()?.change();
        self.selected = Some(mv.cell);
        Some(mv.cell)
    }

    /// Replaces this game with a fresh one on a new puzzle of the given
    /// [`Difficulty`], with no mistakes.
    pub fn new_game(&mut self, difficulty: Difficulty) {
        *self = Self::new(difficulty);
    }

    /// Rebuilds a game from what [`Game`] stores: its puzzle, its level, the
    /// moves made on it, oldest first, the number of mistakes and the
    /// selected cell.
    ///
    /// The solution is recomputed from `puzzle`, and every move is replayed
    /// through the same rule as live input, so the board is always one the
    /// player could have reached by playing.
    ///
    /// Returns `None` if the puzzle is not uniquely solvable, if any move
    /// would be refused during play (a given, a cell above 80, a value
    /// above 9, a move that changes nothing or comes after the board was
    /// solved), if `selected` is out of range or missing after a move, if
    /// `mistakes` is above [`MAX_MISTAKES`], or if it is at the limit but the
    /// last move is not the wrong digit that reached it.
    ///
    /// The other mistakes cannot be checked against the moves, since undoing
    /// a wrong digit keeps its mistake; nor can the level against the
    /// puzzle, since games saved before levels existed load as
    /// [`Hard`](Difficulty::Hard) whatever their puzzle.
    #[must_use]
    pub fn restore(
        puzzle: Board,
        difficulty: Difficulty,
        moves: &[Move],
        mistakes: u8,
        selected: Option<u8>,
    ) -> Option<Self> {
        let edits = moves.iter().copied().map(Edit::Digit).collect();
        Self::restore_edits(puzzle, difficulty, edits, mistakes, selected)
    }

    fn restore_edits(
        puzzle: Board,
        difficulty: Difficulty,
        moves: Vec<Edit>,
        mistakes: u8,
        selected: Option<u8>,
    ) -> Option<Self> {
        let mut game = Self::from_puzzle(puzzle)?;
        game.difficulty = difficulty;
        let mut position = Position::new(puzzle);
        for &edit in &moves {
            if !game.allows(&position, edit) {
                return None;
            }
            position.apply(edit);
        }
        let in_range = selected.is_none_or(|cell| usize::from(cell) < CELLS);
        if !in_range || (selected.is_none() && !moves.is_empty()) {
            return None;
        }
        let lost_on_last_move = matches!(moves.last(), Some(Edit::Digit(mv))
            if game.is_wrong_value(Some(mv.cell), mv.value));
        if mistakes > MAX_MISTAKES || (mistakes == MAX_MISTAKES && !lost_on_last_move) {
            return None;
        }
        game.history = moves;
        game.mistakes = mistakes;
        game.selected = selected;
        Some(game)
    }

    /// Writes the game, and `elapsed`, the seconds played on it, as one line
    /// of text that [`decode`](Self::decode) reads back.
    ///
    /// Only what cannot be derived is stored, as seven fields separated by
    /// `;`:
    ///
    /// 1. the format version, [`SAVE_VERSION`] or [`NOTES_VERSION`];
    /// 2. the level, as its [code](Difficulty::code): `E`, `M` or `H`;
    /// 3. the number of mistakes, in decimal;
    /// 4. `elapsed`, in decimal;
    /// 5. the puzzle, 81 digits row by row, `0` for an empty cell;
    /// 6. the selected cell in decimal, or nothing;
    /// 7. the moves, oldest first, separated by `,`, each written
    ///    `cell.value` in decimal. Version 3 also accepts `cell.pdigit` to
    ///    toggle a pencil mark, or `cell.p0` to erase all marks in that cell.
    ///
    /// For example `2;M;1;95;5300700…079;2;2.4,3.6` is a Medium game played
    /// for 95 seconds, with one mistake and two moves (4 in cell 2, then 6
    /// in cell 3), and cell 2 selected.
    #[must_use]
    pub fn encode(&self, elapsed: u32) -> String {
        let mut text = String::with_capacity(110 + 5 * self.history.len());
        for field in [
            if self
                .history
                .iter()
                .any(|edit| matches!(edit, Edit::Pencil(_)))
            {
                NOTES_VERSION
            } else {
                SAVE_VERSION
            },
            self.difficulty.code(),
            &self.mistakes.to_string(),
            &elapsed.to_string(),
        ] {
            text.push_str(field);
            text.push(';');
        }
        text.extend(self.puzzle.iter().map(|&value| char::from(b'0' + value)));
        text.push(';');
        if let Some(cell) = self.selected {
            text.push_str(&cell.to_string());
        }
        text.push(';');
        for (i, edit) in self.history.iter().enumerate() {
            let mv = edit.change();
            if i > 0 {
                text.push(',');
            }
            text.push_str(&mv.cell.to_string());
            text.push('.');
            if matches!(edit, Edit::Pencil(_)) {
                text.push('p');
            }
            text.push_str(&mv.value.to_string());
        }
        text
    }

    /// Reads a game written by [`encode`](Self::encode), with the seconds
    /// played on it.
    ///
    /// Games saved before levels, mistakes and the timer existed (format
    /// version `1`: the version, puzzle, selection and moves fields only)
    /// are read too, as [`Hard`](Difficulty::Hard) games with no mistakes
    /// and no time played.
    ///
    /// Returns `None` for anything else: another format version, malformed
    /// text, or a game that [`restore`](Self::restore) refuses.
    #[must_use]
    pub fn decode(text: &str) -> Option<(Self, u32)> {
        let fields: Vec<&str> = text.split(';').collect();
        let (difficulty, mistakes, elapsed, rest) = match fields.as_slice() {
            [
                SAVE_VERSION | NOTES_VERSION,
                difficulty,
                mistakes,
                elapsed,
                rest @ ..,
            ] => (
                Difficulty::from_code(difficulty)?,
                decimal(mistakes)?,
                seconds(elapsed)?,
                rest,
            ),
            ["1", rest @ ..] => (Difficulty::Hard, 0, 0, rest),
            _ => return None,
        };
        let &[puzzle, selected, moves] = rest else {
            return None;
        };
        let puzzle = puzzle
            .bytes()
            .map(|byte| byte.is_ascii_digit().then(|| byte - b'0'))
            .collect::<Option<Vec<u8>>>()?;
        let puzzle = Board::try_from(puzzle).ok()?;
        let selected = match selected {
            "" => None,
            cell => Some(decimal(cell)?),
        };
        let moves = if moves.is_empty() {
            Vec::new()
        } else {
            moves
                .split(',')
                .map(|mv| {
                    let (cell, value) = mv.split_once('.')?;
                    let cell = decimal(cell)?;
                    if let Some(mark) = value.strip_prefix('p') {
                        if fields[0] != NOTES_VERSION {
                            return None;
                        }
                        Some(Edit::Pencil(Move {
                            cell,
                            value: decimal(mark)?,
                        }))
                    } else {
                        Some(Edit::Digit(Move {
                            cell,
                            value: decimal(value)?,
                        }))
                    }
                })
                .collect::<Option<Vec<Edit>>>()?
        };
        let game = Self::restore_edits(puzzle, difficulty, moves, mistakes, selected)?;
        Some((game, elapsed))
    }
}

/// Ordinary games retain version 2. Version 1 is still readable.
pub const SAVE_VERSION: &str = "2";
/// Version 3 is needed only for histories containing pencil actions.
pub const NOTES_VERSION: &str = "3";

/// Turns empty cells of `puzzle` into clues, copying their value from
/// `solution`, until it has `clues` clues. The cells are chosen at random.
/// A puzzle that already has that many is left alone.
fn reveal<R: Rng + ?Sized>(puzzle: &mut Board, solution: &Board, clues: usize, rng: &mut R) {
    let mut empty: Vec<usize> = (0..CELLS).filter(|&i| puzzle[i] == 0).collect();
    let have = CELLS - empty.len();
    empty.shuffle(rng);
    for i in empty.into_iter().take(clues.saturating_sub(have)) {
        puzzle[i] = solution[i];
    }
}

/// Parses a plain decimal `u32` of at most ten digits and nothing else (no
/// sign, no spaces), as the saved seconds played.
fn seconds(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 10 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Parses a plain decimal `u8`: one to three ASCII digits and nothing else
/// (no sign, no spaces).
fn decimal(text: &str) -> Option<u8> {
    if text.is_empty() || text.len() > 3 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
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
            let game = Game::new(Difficulty::Hard);
            let solved = Sudoku::from_bytes(game.puzzle)
                .expect("valid bytes")
                .solution()
                .expect("uniquely solvable");
            assert_eq!(solved.to_bytes(), game.solution);
            assert_eq!(game.history, Vec::<Edit>::new());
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
        game.new_game(Difficulty::Hard);
        assert_eq!(game.history, Vec::<Edit>::new());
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
        assert_eq!(game.history, Vec::<Edit>::new());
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

        // A full board with one wrong entry is not solved.
        let mut wrong = self::game();
        for cell in empty_cells(&wrong) {
            wrong.select(cell);
            wrong.enter(if cell == EMPTY {
                1
            } else {
                SOLUTION[usize::from(cell)]
            });
        }
        assert_eq!(empty_cells(&wrong), Vec::<u8>::new());
        assert!(!wrong.is_solved());
    }

    // ---- a solved game is final ----

    /// Solves the test puzzle by hand, leaving `last` (an empty cell of the
    /// puzzle) for the final move.
    fn solved_game(last: u8) -> Game {
        let mut game = game();
        for cell in empty_cells(&game).into_iter().filter(|&c| c != last) {
            game.select(cell);
            game.enter(SOLUTION[usize::from(cell)]);
        }
        game.select(last);
        assert!(game.enter(SOLUTION[usize::from(last)]));
        assert!(game.is_solved());
        game
    }

    #[test]
    fn solved_game_ignores_digits_erase_hint_and_undo() {
        let mut game = solved_game(EMPTY);
        let before = game.clone();
        for cell in [EMPTY, GIVEN, 3, 80] {
            game.select(cell);
            for digit in 0..=u8::MAX {
                assert!(!game.enter(digit));
            }
            assert!(!game.erase());
            assert_eq!(game.hint(&mut rng()), None);
            assert_eq!(game.undo(), None);
            assert!(game.is_solved());
        }
        assert_eq!(game.history, before.history);
        assert_eq!(game.board(), SOLUTION);
    }

    #[test]
    fn solved_game_can_still_select_and_start_over() {
        let mut game = solved_game(EMPTY);
        assert!(game.select(GIVEN));
        assert_eq!(game.selected(), Some(GIVEN));
        game.new_game(Difficulty::Hard);
        assert!(!game.is_solved());
        assert_eq!(game.history, Vec::<Edit>::new());
    }

    #[test]
    fn solving_by_hints_is_final_too() {
        let mut game = game();
        while game.hint(&mut rng()).is_some() {}
        assert!(game.is_solved());
        let moves = game.history.len();
        game.select(EMPTY);
        assert!(!game.erase());
        assert_eq!(game.undo(), None);
        assert_eq!(game.history.len(), moves);
    }

    #[test]
    fn in_progress_needs_a_move_and_an_unsolved_board() {
        let mut game = game();
        assert!(!game.is_in_progress(), "fresh game");
        game.select(EMPTY);
        assert!(!game.is_in_progress(), "selecting is not a move");
        game.enter(4);
        assert!(game.is_in_progress());
        game.erase();
        assert!(game.is_in_progress(), "erasing is a move too");
        game.undo();
        game.undo();
        assert!(!game.is_in_progress(), "everything undone");
        assert!(!solved_game(EMPTY).is_in_progress(), "solved");
        assert!(
            !Game::from_puzzle(SOLUTION)
                .expect("solved grid")
                .is_in_progress()
        );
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
            // wrong in EMPTY (answer is 4), so the full board is not solved
            game.enter(if cell == EMPTY {
                1
            } else {
                SOLUTION[usize::from(cell)]
            });
        }
        assert_eq!(empty_cells(&game), Vec::<u8>::new());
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
        assert_eq!(solved.history, Vec::<Edit>::new());
    }

    #[test]
    fn repeated_hints_solve_any_board() {
        let mut game = game();
        // Two wrong entries (one short of losing), each clashing with a given.
        for (cell, digit) in [(EMPTY, 5), (3, 1)] {
            game.select(cell);
            game.enter(digit);
        }
        assert!(!game.is_over());
        let empty = empty_cells(&game).len();
        for _ in 0..empty + 2 {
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

    // ---- mistakes ----

    /// Cells of the test puzzle that are empty, with a wrong digit for each.
    const WRONG: [(u8, u8); 4] = [(EMPTY, 1), (3, 1), (5, 1), (6, 2)];

    /// The test game after `n` wrong digits, each in its own cell.
    fn with_mistakes(n: usize) -> Game {
        let mut game = game();
        for &(cell, digit) in &WRONG[..n] {
            game.select(cell);
            assert!(game.enter(digit));
            assert_ne!(digit, SOLUTION[usize::from(cell)]);
        }
        game
    }

    #[test]
    fn a_fresh_game_has_no_mistakes() {
        assert_eq!(game().mistakes(), 0);
        for level in Difficulty::ALL {
            let game = Game::new(level);
            assert_eq!(game.mistakes(), 0);
            assert!(!game.is_over());
            assert!(!game.is_finished());
        }
    }

    #[test]
    fn a_wrong_digit_is_a_mistake_and_a_right_one_is_not() {
        let mut game = game();
        game.select(EMPTY);
        assert!(game.enter(4)); // right
        assert_eq!(game.mistakes(), 0);
        assert!(game.enter(1)); // wrong
        assert_eq!(game.mistakes(), 1);
        assert!(game.is_wrong(EMPTY));
        assert!(game.enter(7)); // wrong again, same cell
        assert_eq!(game.mistakes(), 2);
        assert!(!game.enter(7), "the same digit again is not a move");
        assert_eq!(game.mistakes(), 2);
        assert!(game.erase());
        assert_eq!(game.mistakes(), 2, "erasing is not a mistake");
        assert!(game.enter(4));
        assert_eq!(game.mistakes(), 2, "nor is fixing one");
    }

    #[test]
    fn refused_input_is_never_a_mistake() {
        let mut game = game();
        for digit in 0..=u8::MAX {
            game.enter(digit); // nothing selected
        }
        game.select(GIVEN);
        for digit in 0..=u8::MAX {
            game.enter(digit);
        }
        game.select(EMPTY);
        for digit in [0, 10, u8::MAX] {
            game.enter(digit);
        }
        assert_eq!(game.mistakes(), 0);
    }

    #[test]
    fn hints_and_undo_leave_mistakes_alone() {
        let mut game = with_mistakes(2);
        game.hint(&mut rng());
        game.hint(&mut rng());
        assert_eq!(game.mistakes(), 2, "hints never count");
        while game.undo().is_some() {}
        assert_eq!(game.board(), PUZZLE);
        assert_eq!(game.mistakes(), 2, "undo does not give mistakes back");
        assert!(!game.is_in_progress(), "nothing left to lose but mistakes");
    }

    #[test]
    fn wrong_marks_every_wrong_entry_conflicting_or_not() {
        let mut game = game();
        assert_eq!(game.wrong(), [false; CELLS]);
        let (cell, digit) = empty_cells(&game)
            .into_iter()
            .filter(|&c| c != EMPTY && !are_peers(c, EMPTY))
            .find_map(|c| wrong_but_not_conflicting(&game, c).map(|d| (c, d)))
            .expect("some empty cell admits a wrong, non-conflicting digit");
        game.select(cell);
        game.enter(digit);
        game.select(EMPTY);
        game.enter(5); // wrong and clashes with the given 5
        let wrong = game.wrong();
        assert!(wrong[usize::from(cell)] && !game.conflicts()[usize::from(cell)]);
        assert!(wrong[EMPTY as usize] && game.conflicts()[EMPTY as usize]);
        assert!(!wrong[GIVEN as usize], "a given in conflict is not wrong");
        assert_eq!(wrong.iter().filter(|&&w| w).count(), 2);
        for c in cells() {
            assert_eq!(wrong[usize::from(c)], game.is_wrong(c));
        }
        game.enter(4);
        assert!(!game.wrong()[EMPTY as usize], "fixed");
        assert!(game.wrong()[usize::from(cell)], "still on the board");
    }

    #[test]
    fn the_last_mistake_ends_the_game() {
        let game = with_mistakes(usize::from(MAX_MISTAKES) - 1);
        assert!(!game.is_over());
        assert!(game.is_in_progress());
        let game = with_mistakes(usize::from(MAX_MISTAKES));
        assert_eq!(game.mistakes(), MAX_MISTAKES);
        assert!(game.is_over());
        assert!(game.is_finished());
        assert!(!game.is_solved());
        assert!(!game.is_in_progress(), "nothing left to lose");
    }

    #[test]
    fn a_lost_game_ignores_digits_erase_hint_and_undo() {
        let mut game = with_mistakes(usize::from(MAX_MISTAKES));
        let before = game.clone();
        for cell in [EMPTY, GIVEN, 4, 80] {
            game.select(cell);
            for digit in 0..=u8::MAX {
                assert!(!game.enter(digit));
            }
            assert!(!game.erase());
            assert_eq!(game.hint(&mut rng()), None);
            assert_eq!(game.undo(), None);
        }
        assert_eq!(game.history, before.history);
        assert_eq!(game.mistakes(), MAX_MISTAKES);
        game.new_game(Difficulty::Easy);
        assert_eq!(game.mistakes(), 0, "a new game starts with none");
        assert!(!game.is_finished());
    }

    // ---- difficulty ----

    #[test]
    fn seeded_generation_preserves_grade_and_uniqueness() {
        use rand::SeedableRng;
        for level in Difficulty::ALL {
            let mut rng = rand::rngs::StdRng::seed_from_u64(42);
            for _ in 0..32 {
                let game = Game::generate(level, &mut rng);
                assert_eq!(crate::grading::grade(game.puzzle), level);
                assert_eq!(
                    Game::from_puzzle(game.puzzle).expect("unique").solution,
                    game.solution
                );
            }
        }
    }

    #[test]
    #[ignore = "manual timing, run with --release --ignored --nocapture"]
    fn benchmark_generation() {
        use rand::SeedableRng;
        for level in Difficulty::ALL {
            let mut rng = rand::rngs::StdRng::seed_from_u64(42);
            let mut times = Vec::new();
            for _ in 0..500 {
                let start = std::time::Instant::now();
                let game = Game::generate(level, &mut rng);
                times.push(start.elapsed());
                assert_eq!(crate::grading::grade(game.puzzle), level);
            }
            times.sort_unstable();
            println!("{level:?} median {:?}, p95 {:?}", times[249], times[474]);
        }
    }

    #[test]
    fn levels_have_their_number_of_clues_and_a_matching_solution() {
        for _ in 0..10 {
            for level in Difficulty::ALL {
                let game = Game::new(level);
                assert_eq!(game.difficulty(), level);
                let solved = Sudoku::from_bytes(game.puzzle)
                    .expect("valid bytes")
                    .solution()
                    .expect("uniquely solvable");
                assert_eq!(solved.to_bytes(), game.solution);
                if let Some(clues) = level.clues() {
                    assert!(game.clues() >= clues, "{level:?}");
                }
                assert!(
                    game.puzzle
                        .iter()
                        .zip(&game.solution)
                        .all(|(&p, &s)| p == 0 || p == s)
                );
            }
        }
    }

    #[test]
    fn reveal_adds_clues_from_the_solution_up_to_the_target() {
        let mut rng = rng();
        for target in [
            0,
            10,
            PUZZLE.iter().filter(|&&v| v != 0).count(),
            34,
            42,
            81,
        ] {
            let mut puzzle = PUZZLE;
            reveal(&mut puzzle, &SOLUTION, target, &mut rng);
            let clues = puzzle.iter().filter(|&&v| v != 0).count();
            assert_eq!(clues, target.max(30), "target {target}");
            for i in 0..CELLS {
                assert!(PUZZLE[i] == 0 || puzzle[i] == PUZZLE[i], "givens stay");
                assert!(
                    puzzle[i] == 0 || puzzle[i] == SOLUTION[i],
                    "from the solution"
                );
            }
        }
    }

    #[test]
    fn levels_round_trip_through_their_codes() {
        for level in Difficulty::ALL {
            assert_eq!(Difficulty::from_code(level.code()), Some(level));
        }
        for bad in ["", "e", "Easy", "EM", " E", "X"] {
            assert_eq!(Difficulty::from_code(bad), None, "{bad:?}");
        }
        assert_eq!(Difficulty::default(), Difficulty::Medium);
        assert_eq!(Game::default().difficulty(), Difficulty::Medium);
        assert_eq!(game().difficulty(), Difficulty::Hard);
    }

    #[test]
    fn a_new_game_takes_the_level_asked_for() {
        let mut game = game();
        for level in Difficulty::ALL {
            game.new_game(level);
            assert_eq!(game.difficulty(), level);
        }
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
        game.new_game(Difficulty::Hard);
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
                match rng.gen_range(0..6) {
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
                    4 => {
                        game.pencil(rng.gen_range(1..=9));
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
                        .all(|m| !game.is_given(m.change().cell) && m.change().value <= 9)
                );
                assert_eq!(decoded(&game.encode(7)).as_ref(), Some(&game));
            }
        }
    }

    #[test]
    fn pencil_marks_are_reversible_and_survive_reload() {
        let mut g = game();
        assert!(!g.pencil(1));
        g.select(GIVEN);
        assert!(!g.pencil(1));
        g.select(EMPTY);
        assert!(!g.pencil(0));
        assert!(!g.pencil(10));
        assert!(g.pencil(1));
        assert!(g.pencil(4));
        assert_eq!(g.mistakes(), 0);
        assert_eq!(g.board(), PUZZLE);
        assert!(g.erase());
        assert_eq!(g.snapshot().notes[2], 0);
        assert_eq!(g.undo(), Some(EMPTY));
        assert_eq!(g.snapshot().notes[2], 18);
        assert!(g.enter(4));
        assert!(!g.pencil(5));
        assert_eq!(g.snapshot().notes[2], 0);
        let text = g.encode(12);
        assert!(text.starts_with("3;"));
        let mut loaded = decoded(&text).expect("valid notes");
        assert_eq!(loaded, g);
        loaded.undo();
        assert_eq!(loaded.snapshot().notes[2], 18);
        assert!(loaded.pencil(1));
        assert_eq!(loaded.snapshot().notes[2], 16);
        assert!(!solved_game(EMPTY).pencil(3));
    }

    #[test]
    fn saved_marks_obey_input_rules() {
        assert!(decoded(&saved("2", "2.p1")).is_none());
        for edits in ["0.p1", "2.p10", "2.p0", "2.4,2.p1", "81.p4", "2.p"] {
            let text = format!("3;M;0;0;{};2;{edits}", puzzle_text());
            assert!(decoded(&text).is_none());
        }
        assert!(decoded(&format!("3;M;3;0;{};2;2.p1", puzzle_text())).is_none());
    }

    // ---- save format ----

    /// The test puzzle as stored: 81 digits.
    fn puzzle_text() -> String {
        PUZZLE.iter().map(|&v| char::from(b'0' + v)).collect()
    }

    /// A saved game on the test puzzle.
    fn saved(selected: &str, moves: &str) -> String {
        format!("{SAVE_VERSION};H;0;0;{};{selected};{moves}", puzzle_text())
    }

    /// The game in `text`, without its time.
    fn decoded(text: &str) -> Option<Game> {
        Game::decode(text).map(|(game, _)| game)
    }

    #[test]
    fn encode_writes_the_documented_format() {
        let mut game = game();
        assert_eq!(game.encode(0), saved("", ""));
        game.select(EMPTY);
        game.enter(4);
        game.select(3);
        game.enter(6);
        game.erase();
        assert_eq!(game.encode(0), saved("3", "2.4,3.6,3.0"));
        game.select(EMPTY);
        game.enter(1); // wrong: the answer is 4
        assert_eq!(
            game.encode(95),
            format!("2;H;1;95;{};2;2.4,3.6,3.0,2.1", puzzle_text())
        );
    }

    #[test]
    fn decode_round_trips_a_fresh_game() {
        for _ in 0..5 {
            for level in Difficulty::ALL {
                let game = Game::new(level);
                assert_eq!(Game::decode(&game.encode(0)), Some((game, 0)));
            }
        }
    }

    #[test]
    fn decode_round_trips_moves_and_selection_and_undo_still_works() {
        let mut game = game();
        game.select(EMPTY);
        game.enter(5); // conflicting
        game.enter(4);
        game.hint(&mut rng());
        game.select(3);
        game.enter(6);
        game.erase();
        game.select(GIVEN);

        let mut loaded = decoded(&game.encode(0)).expect("valid save");
        assert_eq!(loaded, game);
        assert_eq!(loaded.selected(), Some(GIVEN));
        assert_eq!(loaded.board(), game.board());
        assert_eq!(loaded.conflicts(), game.conflicts());
        // Undo walks back through the restored history exactly as before.
        while let Some(cell) = game.undo() {
            assert_eq!(loaded.undo(), Some(cell));
            assert_eq!(loaded, game);
        }
        assert_eq!(loaded.undo(), None);
        assert_eq!(loaded.board(), PUZZLE);
    }

    #[test]
    fn decode_round_trips_a_solved_game_which_stays_final() {
        let game = solved_game(EMPTY);
        let mut loaded = decoded(&game.encode(0)).expect("valid save");
        assert_eq!(loaded, game);
        assert!(loaded.is_solved());
        assert_eq!(loaded.undo(), None);
        loaded.select(EMPTY);
        assert!(!loaded.erase());
        assert_eq!(loaded, game);
    }

    #[test]
    fn decode_rejects_other_versions_and_malformed_text() {
        let puzzle = puzzle_text();
        for bad in [
            String::new(),
            "1".to_owned(),
            "2".to_owned(),
            format!("0;{puzzle};;"),
            format!("4;H;0;0;{puzzle};;"),
            format!("10;H;0;0;{puzzle};;"),
            format!(" 2;H;0;0;{puzzle};;"),
            format!("v2;H;0;0;{puzzle};;"),
            format!("2;{puzzle};;"),           // version 2 without its fields
            format!("1;H;0;0;{puzzle};;"),     // version 1 with them
            format!("2;H;0;0;{puzzle};"),      // missing field
            format!("2;H;0;{puzzle};;"),       // missing field
            format!("2;H;0;0;{puzzle};;;"),    // extra field
            format!("2;H;0;0;{puzzle};;2.4;"), // extra field
            format!("2;H;0;0;{puzzle};;\n"),   // trailing newline
            format!("2;H;0;0;{};;", &puzzle[..80]), // short puzzle
            format!("2;H;0;0;{puzzle}0;;"),    // long puzzle
            format!("2;H;0;0;{}x;;", &puzzle[..80]), // non-digit
            format!("2;H;0;0;{}-1;;", &puzzle[..79]), // sign
            format!("2;H;0;0;{};;", "é".repeat(41)), // not ASCII
            format!("2;;0;0;{puzzle};;"),      // no level
            format!("2;h;0;0;{puzzle};;"),     // level codes are capitals
            format!("2;Easy;0;0;{puzzle};;"),  // level name, not code
            format!("2;X;0;0;{puzzle};;"),     // no such level
            format!("2;H;;0;{puzzle};;"),      // no mistakes
            format!("2;H;-1;0;{puzzle};;"),    // sign
            format!("2;H;4;0;{puzzle};;"),     // above the limit
            format!("2;H;256;0;{puzzle};;"),   // overflows
            format!("2;H;0;;{puzzle};;"),      // no time
            format!("2;H;0;-1;{puzzle};;"),    // sign
            format!("2;H;0;+1;{puzzle};;"),    // sign
            format!("2;H;0;1.5;{puzzle};;"),   // not whole seconds
            format!("2;H;0;4294967296;{puzzle};;"), // overflows u32
            format!("2;H;0;00000000001;{puzzle};;"), // more than ten digits
            format!("1;{puzzle};;;"),          // version 1, extra field
            format!("1;{puzzle};"),            // version 1, missing field
        ] {
            assert_eq!(Game::decode(&bad), None, "{bad:?}");
        }
        assert!(decoded(&saved("", "")).is_some(), "control");
        assert_eq!(
            Game::decode(&format!("2;E;2;4294967295;{puzzle};;")).map(|(g, t)| (
                g.difficulty(),
                g.mistakes(),
                t
            )),
            Some((Difficulty::Easy, 2, u32::MAX))
        );
    }

    #[test]
    fn decode_rejects_puzzles_without_a_unique_solution() {
        let empty = "0".repeat(CELLS);
        assert_eq!(Game::decode(&format!("1;{empty};;")), None);
        assert_eq!(Game::decode(&format!("2;H;0;0;{empty};;")), None);
        let mut clash = PUZZLE;
        clash[EMPTY as usize] = 5; // row 0 already has a 5
        let clash: String = clash.iter().map(|&v| char::from(b'0' + v)).collect();
        assert_eq!(Game::decode(&format!("1;{clash};;")), None);
        assert_eq!(Game::decode(&format!("2;M;0;0;{clash};;")), None);
    }

    #[test]
    fn decode_rejects_bad_selection() {
        for bad in [
            "81", "99", "255", "256", "1000", "-1", "+1", " 1", "1 ", "x", "2.0",
        ] {
            assert_eq!(decoded(&saved(bad, "")), None, "{bad:?}");
        }
        assert_eq!(decoded(&saved("", "2.4")), None, "moves need a selection");
        assert_eq!(
            decoded(&saved("80", "")).map(|g| g.selected()),
            Some(Some(80))
        );
        assert_eq!(
            decoded(&saved("0", "")).map(|g| g.selected()),
            Some(Some(0))
        );
    }

    #[test]
    fn decode_rejects_moves_live_input_would_refuse() {
        for (moves, why) in [
            ("0.5", "move on a given"),
            ("0.0", "erasing a given"),
            ("2.10", "value above 9"),
            ("2.255", "value above 9"),
            ("2.256", "value overflows"),
            ("81.4", "cell above 80"),
            ("255.4", "cell above 80"),
            ("300.4", "cell overflows"),
            ("2.0", "erasing an empty cell changes nothing"),
            ("2.4,2.4", "same digit twice changes nothing"),
            ("2.4,", "empty move"),
            (",2.4", "empty move"),
            ("2.4,,3.6", "empty move"),
            ("2", "missing value"),
            ("2.", "missing value"),
            (".4", "missing cell"),
            ("2.4.1", "extra part"),
            ("a.4", "not a number"),
            ("2.+4", "sign"),
            ("2:4", "wrong separator"),
        ] {
            assert_eq!(decoded(&saved("2", moves)), None, "{moves:?}: {why}");
        }
        assert!(decoded(&saved("2", "2.4,2.0,2.9")).is_some(), "control");
    }

    #[test]
    fn decode_round_trips_level_mistakes_and_time() {
        let mut game = with_mistakes(2);
        game.difficulty = Difficulty::Easy;
        let text = game.encode(3725);
        assert!(text.starts_with("2;E;2;3725;"), "{text}");
        assert_eq!(Game::decode(&text), Some((game, 3725)));
    }

    #[test]
    fn decode_round_trips_a_lost_game_which_stays_final() {
        let game = with_mistakes(usize::from(MAX_MISTAKES));
        let (mut loaded, elapsed) = Game::decode(&game.encode(61)).expect("valid save");
        assert_eq!((&loaded, elapsed), (&game, 61));
        assert!(loaded.is_over());
        assert_eq!(loaded.undo(), None);
        loaded.select(EMPTY);
        assert!(!loaded.enter(4));
        assert_eq!(loaded.history, game.history);
        assert_eq!(loaded.mistakes(), MAX_MISTAKES);
    }

    #[test]
    fn decode_checks_mistakes_against_the_moves() {
        let save = |mistakes: u8, moves: &str| {
            decoded(&format!("2;H;{mistakes};0;{};2;{moves}", puzzle_text()))
        };
        // Up to the limit, earlier mistakes may have been undone.
        assert!(save(1, "").is_some());
        assert!(save(2, "2.4").is_some());
        // At the limit the game ended on a wrong digit, and nothing came after.
        assert!(save(3, "2.1").is_some());
        assert!(save(3, "2.4,2.1").is_some());
        assert!(save(3, "").is_none(), "no losing move");
        assert!(save(3, "2.4").is_none(), "last move is right");
        assert!(save(3, "2.1,2.0").is_none(), "last move is an erase");
        assert!(save(3, "2.1,2.4").is_none(), "a move after losing");
        assert!(save(4, "2.1").is_none(), "above the limit");
    }

    #[test]
    fn a_version_1_save_loads_as_hard_with_no_mistakes_and_no_time() {
        let puzzle = puzzle_text();
        // Exactly what the previous version wrote: two wrong digits on the
        // board, which do not count as mistakes, and cell 3 selected.
        let text = format!("1;{puzzle};3;2.1,3.1,3.6");
        let (game, elapsed) = Game::decode(&text).expect("version 1 still loads");
        assert_eq!(elapsed, 0);
        assert_eq!(game.difficulty(), Difficulty::Hard);
        assert_eq!(game.mistakes(), 0);
        assert_eq!(game.selected(), Some(3));
        assert_eq!(game.board()[EMPTY as usize], 1);
        assert_eq!(game.board()[3], 6);
        assert!(game.is_wrong(EMPTY), "still marked wrong");
        assert_eq!(game.history.len(), 3);
        // It is saved again in the current version and loads back the same.
        let again = game.encode(12);
        assert_eq!(again, format!("2;H;0;12;{puzzle};3;2.1,3.1,3.6"));
        assert_eq!(Game::decode(&again), Some((game, 12)));
        // The old checks still apply to it.
        assert_eq!(Game::decode(&format!("1;{puzzle};;2.1")), None);
        assert_eq!(Game::decode(&format!("1;{puzzle};2;0.5")), None);
        assert!(Game::decode(&format!("1;{puzzle};;")).is_some());
    }

    #[test]
    fn decode_rejects_moves_after_the_board_is_solved() {
        let game = solved_game(EMPTY);
        let text = game.encode(0);
        for extra in [",2.1", ",2.0", ",3.4"] {
            assert_eq!(Game::decode(&format!("{text}{extra}")), None, "{extra:?}");
        }
    }

    #[test]
    fn restore_checks_the_same_rules_as_decode() {
        let mv = |cell, value| Move { cell, value };
        let restore =
            |moves: &[Move], selected| Game::restore(PUZZLE, Difficulty::Hard, moves, 0, selected);
        assert!(restore(&[mv(EMPTY, 4)], Some(EMPTY)).is_some());
        assert!(restore(&[mv(GIVEN, 4)], Some(GIVEN)).is_none());
        assert!(restore(&[mv(EMPTY, 10)], Some(EMPTY)).is_none());
        assert!(restore(&[mv(81, 4)], Some(EMPTY)).is_none());
        assert!(restore(&[mv(u8::MAX, 4)], Some(EMPTY)).is_none());
        assert!(restore(&[], Some(81)).is_none());
        assert!(restore(&[mv(EMPTY, 4)], None).is_none());
        assert!(Game::restore([0; CELLS], Difficulty::Hard, &[], 0, None).is_none());
        let restored = restore(&[], None).expect("fresh game");
        assert_eq!(restored, game());
    }
}
