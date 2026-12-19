# Changelog

## Unreleased

- Selecting with the mouse now follows the document, not the screen: wrapped lines copy as one, frames and borders are left out, tables copy with tabs, and a drag can scroll past the edge of the pane.
- Double-click selects a word and triple-click a block. A click follows a link, ticks a task or selects a picture. Right-click copies what is under the pointer.
- A picture is copied as a picture.
- Inside a table a selection goes by cells: text within one cell, or a block of whole cells.
- A diagram is selected whole; nested lists keep their indentation when copied; callout icons and embedded-note bars are left out.
- Selecting and copying work in the zoomed view.
- An open viewer says when a newer build is installed; `U` or `trext ctl restart` restarts it in place.
- `y` and `Y` copy the selection as text or as Markdown; `v` selects block by block from the keyboard.
- The pointer changes shape over links and text (OSC 22).
- `trext ctl selection`, `--no-mouse`, the `M` key, and the `mouse` and `copy_on_select` settings.

## 0.1.0 — 2026-12-19

First release.

- Markdown rendering in a terminal pane: headings, lists, tables, quotes, code with syntax colouring, front matter, callouts, footnotes, emoji codes, maths as Unicode.
- Images through the Kitty graphics protocol; Mermaid flowcharts and sequence diagrams as text; large headings drawn with a built-in TrueType rasteriser.
- Live reload that scrolls to the change, and marks for everything changed since the document was last read.
- Search, outline, link navigation with history, wiki links, embedded notes and backlinks.
- A block cursor for ticking tasks, copying, zooming wide tables and opening an editor at the line.
- A review loop with AI agents: a Claude Code hook that shows what the agent writes, comments pasted back to the agent's pane, and an agent skill built into the binary.
- Rex integration: tab status, coming back after a restart, and an action for `init.lua`.
- A control socket (`trext ctl`), HTML export, and remote images and documents that are off until allowed.
