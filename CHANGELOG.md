# Changelog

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
