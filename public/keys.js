"use strict";

// Keyboard play.
//
// Every key acts through the page's own controls, a click on a cell or a
// button, so it follows the same rules as a tap: givens never change, the
// buttons of a finished game are disabled and ignore clicks, and nothing but
// the new game dialog answers while it is open. A Dioxus keyboard handler
// would link about 26 KB of wasm for this; these few lines cost nothing.
//
//   1 to 9                      enter the digit in the selected cell
//   0, Backspace, Delete        erase it
//   arrows                      move the selection, stopping at the edges
//   Enter, Space                select the focused cell
//   Ctrl+Z, Cmd+Z               undo
//   H                           hint
//   N                           new game
//   Esc                         "Keep playing", while the dialog is open
//
// Keys held with Ctrl, Cmd or Alt are left to the browser, but for undo.
// Undo, hint and new game ignore key repeat: holding a key does it once.
//
// The board is one Tab stop (see src/components/cell.rs): focus and the
// selection move together while focus is on the board.

(() => {
  const MOVES = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };

  const board = () => document.getElementById("container");
  const isCell = (element) => !!element && element.parentElement === board();
  const press = (selector) => document.querySelector(selector)?.click();

  // Moves the selection one step, or, with nothing selected, selects the
  // focused cell or else the top-left one. Focus follows.
  const move = ([dRow, dColumn]) => {
    const cells = board().children;
    const selected = board().querySelector(".selected");
    const focused = document.activeElement;
    let target = isCell(focused) ? focused : cells[0];
    if (selected) {
      const clamp = (n) => Math.min(8, Math.max(0, n));
      const index = Number(selected.id);
      const row = clamp(Math.floor(index / 9) + dRow);
      const column = clamp((index % 9) + dColumn);
      target = cells[row * 9 + column];
    }
    target.click();
    target.focus();
  };

  // Runs the action for `event`, if it has one; returns whether it did.
  const handle = (event) => {
    const { key, repeat } = event;
    const lower = key.toLowerCase();
    if (event.altKey) {
      return false;
    }
    if (event.ctrlKey || event.metaKey) {
      if (lower !== "z" || event.shiftKey) {
        return false;
      }
      if (!repeat) press("button.undo");
    } else if (/^[1-9]$/.test(key)) {
      [...document.querySelectorAll("button.number")].find((b) => b.textContent === key)?.click();
    } else if (key === "0" || key === "Backspace" || key === "Delete") {
      press("button.delete");
    } else if (MOVES[key]) {
      move(MOVES[key]);
    } else if ((key === "Enter" || key === " ") && isCell(document.activeElement)) {
      document.activeElement.click();
    } else if (lower === "h") {
      if (!repeat) press("button.hint");
    } else if (lower === "n") {
      if (!repeat) press("button.new");
    } else {
      return false;
    }
    return true;
  };

  addEventListener("keydown", (event) => {
    if (event.defaultPrevented || event.isComposing) {
      return;
    }
    if (document.querySelector(".dialog")) {
      // only the new game dialog answers while it is open; its level
      // buttons take Tab, Enter and Space like any button
      if (event.key === "Escape") {
        press(".dialog .keep");
      }
    } else if (board() && handle(event)) {
      event.preventDefault();
    }
  });

  // A click or tap on a cell selects it without focusing it, so it neither
  // shows a focus ring nor scrolls the page; focus only moves along if it
  // was already on the board.
  addEventListener("mousedown", (event) => {
    const cell = event.target.closest?.("#container > div");
    if (cell) {
      event.preventDefault();
      if (isCell(document.activeElement)) {
        cell.focus({ preventScroll: true });
      }
    }
  });

  // When a hint or an undo moves the selection, focus on the board follows.
  new MutationObserver(() => {
    const selected = board()?.querySelector(".selected");
    const focused = document.activeElement;
    if (selected && focused !== selected && isCell(focused)) {
      selected.focus();
    }
  }).observe(document.documentElement, { subtree: true, attributeFilter: ["class"] });
})();
