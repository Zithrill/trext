# T-Rext: competitive summary and ranked feature list

19 December 2026. Merged from three research reports in this folder and our own probes of Rex:

- [terminal-renderers.md](terminal-renderers.md): glow, mdcat, frogmouth, mdfried, mlux, markdown-reader, md-tui, the Neovim renderers and others
- [editors-and-previewers.md](editors-and-previewers.md): VS Code, Obsidian, Typora, Marked 2, Zed, GitHub, and the editing models
- [agent-and-terminal-integration.md](agent-and-terminal-integration.md): Warp, Wave, Zed, cmux, runnable Markdown, review tools, and the two Rex protocols

Each report marks what it could not confirm from a primary source. The editors report ran out of page fetches, so its iA Writer column and most of Marked 2 and Helix are unverified.

## Where v0.1 already leads

- **Outside control.** No terminal renderer in the research exposes a control interface; frogmouth has an open request for one.
- **Scroll to the change on reload.** None describes it. Marked 2 is the only tool built around it.
- **Palette-following colours.** Wrong light/dark guesses are an open complaint on glow and presenterm.
- **Images inside a multiplexer.** markdown-reader turns graphics off under tmux; ours work in Rex.

## Table stakes we lack

Ranked by how many tools have the feature and how cheap it is for us.

| # | Feature | Who has it | Cost |
| --- | --- | --- | --- |
| 1 | GitHub callouts (`> [!NOTE]`) | GitHub, Obsidian, Typora, lowdown, both Neovim renderers | small: a block-quote variant |
| 2 | Footnotes | GitHub, Obsidian, Typora, mdless, both Neovim renderers | small |
| 3 | Clickable links (OSC 8) | glow 3.1, mdcat, rich-cli | small; we emit none today |
| 4 | Open the editor at the current line | glow, VS Code, markdown-reader | small: the line map exists |
| 5 | Tick a task checkbox | Obsidian, Typora, Zed, GitHub | small to medium: needs a guarded write |
| 6 | Copy a code block | md-tui, web renderers | small (OSC 52), untested in Rex |
| 7 | Emoji shortcodes, `<details>` and other README HTML | GitHub, markview.nvim | small, table-driven |
| 8 | Wide tables | an open complaint on glow, glamour and mdcat; only markdown-reader has an answer (a full-width view) | medium |
| 9 | Mermaid | VS Code, GitHub, Obsidian, Typora, mdfried, mlux, presenterm; glow's top open request | large without dependencies |
| 10 | Maths | the same GUI tools, mlux, both Neovim renderers | medium as Unicode symbols, large as images |
| 11 | Large headings | glow 3.1, mdfried, mlux, presenterm | large for us (see the note below) |
| 12 | A config file | glow, mdless, mdfried, md-tui | small, low priority |

Note on large headings: glow and mdfried use the Kitty text-sizing protocol (OSC 66). Our probe (`../probes/probe.py`) shows Rex does not support it, so for us headings would have to be drawn as images, which needs a font rasteriser.

## What would make it stand out

These come from living in a scriptable multiplexer next to an agent. Live reload beside the agent is now common (cmux, Warp, Wave, Zed); the open ground is the way back to the agent.

| # | Feature | Why it stands out | Cost and risk |
| --- | --- | --- | --- |
| 1 | Comment on the rendered document and send it to the agent's pane | Plannotator does it in a browser, revdiff and tuicr for diffs; nothing found does it on rendered Markdown in a terminal | medium; paste without pressing Enter, so a comment never lands in a permission prompt |
| 2 | "Changed since I last looked" | a persistent baseline, change bars, next and previous change; mlux and bat show git markers only | medium, low risk |
| 3 | Auto-show what the agent writes | a Claude Code hook calls `trext ctl open` after each Markdown write | small; needs a pin mode so it does not take over the view |
| 4 | Task progress and unseen changes on the Rex tab | through Rex's status protocol (OSC 7501) | small; report "working" only while the file is changing |
| 5 | File references that open the editor | agent documents are full of `src/foo.rs:120` | small to medium |
| 6 | Come back after a Rex restart | Rex's resume protocol (OSC 7577): needs SHA-256, base64 and a trust rule in `init.lua` | small to medium |
| 7 | Editor cursor sync in both directions | `ctl line` already is the protocol; ship a Neovim snippet | small |
| 8 | Runnable code blocks | insert the command into a shell pane, never run it | small to medium; the highest safety exposure, so last |
| 9 | Plan approval in the pane | parity with revdiff, which already targets Rex | medium to high; tied to Claude Code hook behaviour that has changed before |

## Editing

All three sources agree.

1. **Hand-off, both ways.** A key opens `$EDITOR` at the source line; the editor's cursor drives the viewer through `ctl line`.
2. **Small edits written to the file.** Checkbox ticking first, then heading level and moving list items. Each write must re-read the file, check the target line is unchanged, write to a temporary file and rename, and refuse otherwise. Offer the same on the control socket.
3. **No built-in editor.** It would be larger than everything written so far and judged against Neovim and Helix. Table-cell editing is found only in full editors.

## Deliberately not doing

- Fetching remote images or pages. glow and mlux also keep this off by default.
- A built-in file browser. The Rex picker does this.
- Embedded content, and export beyond `--print`, until someone needs them.
- Wiki links and backlinks: expected by note-takers, not for reading project docs. Reconsider later.

## Suggested order

1. **Catch up cheaply:** callouts, footnotes, clickable links, emoji shortcodes, `<details>`.
2. **Editing tier 1 and 2:** open the editor at the line, tick checkboxes, copy a code block.
3. **Agent loop:** auto-show hook with pin mode, comments to the agent, changed since last looked, tab status.
4. **Durability:** restart survival, wide tables.
5. **Pixels:** Mermaid (a text renderer of our own for the common diagram types first), maths as Unicode, then image headings.
