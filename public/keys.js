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
//   P                           pencil marks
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
  const isCell = (element) => !!element?.parentElement && element.parentElement === board();
  const press = (selector) => document.querySelector(selector)?.click();

  // Moves the selection one step, or, with nothing selected, selects the
  // focused cell or else the top-left one. Focus follows.
  const move = ([dRow, dColumn]) => {
    const cells = board().children;
    const selected = board().querySelector(".selected");
    const focused = document.activeElement;
    let target = isCell(focused) ? focused : cells[0];
    if (selected || isCell(focused)) {
      const clamp = (n) => Math.min(8, Math.max(0, n));
      const index = Number((selected || focused).id);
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
      if (!repeat) document.querySelectorAll("button.number")[Number(key) - 1]?.click();
    } else if (key === "0" || key === "Backspace" || key === "Delete") {
      press("button.delete");
    } else if (MOVES[key]) {
      move(MOVES[key]);
    } else if ((key === "Enter" || key === " ") && isCell(document.activeElement)) {
      document.activeElement.click();
    } else if (lower === "p") {
      if (!repeat) press("button.pencil");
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
    const dialog = document.querySelector(".dialog");
    if (dialog) {
      // only the new game dialog answers while it is open; its level
      // buttons take Tab, Enter and Space like any button
      if (event.key === "Escape") {
        event.preventDefault();
        press(".dialog .keep");
      } else if (event.key === "Tab") {
        const buttons = [...dialog.querySelectorAll("button:enabled")];
        const from = buttons.indexOf(document.activeElement);
        if (from < 0 || (event.shiftKey ? from === 0 : from === buttons.length - 1)) {
          event.preventDefault();
          buttons[event.shiftKey ? buttons.length - 1 : 0].focus();
        }
      }
    } else if (board() && handle(event)) {
      event.preventDefault();
    }
  });

  // Keep the focus target aligned with the highlighted cell, including
  // when switching from a keypad button back to the board.
  addEventListener("mousedown", event => {
    if (isCell(event.target)) event.preventDefault();
  });
  let opener;
  addEventListener("click", event => {
    if (isCell(event.target)) event.target.focus({ preventScroll: true });
    const button = event.target.closest?.("button.new, .play-again");
    if (button) opener = event.detail ? button : document.activeElement;
  }, true);

  addEventListener("focusin", event => {
    if (isCell(event.target) && !board().querySelector(".selected")) {
      event.target.click();
    }
  });

  // Hint and Undo can move selection without a direct click on the cell.
  // Restore focus after the dialog disappears and main is no longer inert.
  let wasOpen = false;
  new MutationObserver(() => {
    const open = !!document.querySelector(".dialog");
    if (wasOpen && !open) {
      const target = opener?.isConnected && opener !== document.body && !opener.disabled
        ? opener : board()?.querySelector('[tabindex="0"]');
      target?.focus();
      opener = undefined;
    }
    wasOpen = open;
    const selected = board()?.querySelector(".selected");
    const focused = document.activeElement;
    if (selected && focused !== selected && isCell(focused)) selected.focus();
  }).observe(document.documentElement, { subtree: true, childList: true, attributeFilter: ["class"] });
})();
