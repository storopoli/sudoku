# Sudoku

[![MIT](https://img.shields.io/badge/License-MIT-lightgrey.svg)](https://opensource.org/license/mit/)

<div align="center">
    <img src="screenshot.png" alt="Description" width="300"/>
</div>

I tell the history of this game in the [blog post](https://storopoli.com/posts/2024-01-30-sudoku.html).

## Playing

Select a cell and use the keypad or press 1–9. Select **Notes** or press
**P** to toggle pencil mode. A second tap removes a mark. Erase clears all
marks in the selected cell. Undo restores them, even after reloading the game.
A check mark on the keypad means all nine copies of that digit are correct.

Three mistakes end the game. Undo preserves the mistake count. Open
**How to play & shortcuts** under the controls for the full keyboard guide.

## Difficulty

- **Easy** puzzles can be solved by filling cells with only one possible digit.
- **Medium** puzzles also require finding the only place a digit can go in a row, column or box.
- **Hard** puzzles require more than these two techniques.

The generator grades each unique puzzle. After four grids it falls back to
random permutations of previously graded puzzles, keeping generation bounded.
Existing saves keep their original difficulty.

## Performance

🔫
This is the fastest Sudoku game in the West!

- Built with [Rust 🦀](https://rust-lang.org)
  and [Dioxus](https://dioxuslabs.com).
- Compiles to [Web Assembly (WASM)](https://webassembly.org/).
- Efficient stack-allocated data structures with `&str` and `u8` everywhere.
- Fast sudoku generation and solution finding using the [`sudoku`](https://lib.rs/sudoku) crate.

After seeing my mom playing her favorite game in an ad-plagued spyware in
her mobile phone, I've built this for her.

## Development

You need the Rust toolchain pinned in `rust-toolchain.toml` and the
[Dioxus CLI](https://dioxuslabs.com/learn/0.7/getting_started/) (`dx`)
at the same version as the `dioxus` crate in `Cargo.toml`.

```bash
# Serve with hot reload
dx serve

# Build the release bundle into dist/public,
# then restore the icons and write the service worker cache list
dx bundle --web --release
scripts/finish-bundle.sh dist/public
```

Run the browser regression suite after building and finishing the release bundle.

```bash
npm install --no-save --ignore-scripts playwright-core@1.66.0 axe-core@4.14.1
node_modules/.bin/playwright-core install chromium
node tests/browser.cjs
```

Run the seeded generation benchmark with
`cargo test --release benchmark_generation -- --ignored --nocapture`.

## License

The source code is licensed under a
[MIT License](https://opensource.org/license/mit/).

[![MIT](https://upload.wikimedia.org/wikipedia/commons/f/f8/License_icon-mit-88x31-2.svg)](https://opensource.org/license/mit/)
