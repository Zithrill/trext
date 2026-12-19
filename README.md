# T-Rext

[![CI](https://github.com/Zithrill/trext/actions/workflows/ci.yml/badge.svg)](https://github.com/Zithrill/trext/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Dependencies: none](https://img.shields.io/badge/dependencies-none-brightgreen.svg)

**A Markdown viewer for the [Rex terminal](https://www.superlogical.com/rex/docs).** It shows a file rendered in a pane, reloads it as the file changes, and is built to sit beside an AI coding agent: it shows what the agent writes, marks what changed since you last read it, and sends your comments back.

Written in Rust with no third-party crates. Images use the [Kitty graphics protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/), so other terminals that speak it should work too, but it has only been tested in Rex on macOS. The pane, tab and restart integration is for Rex.

What [`demo/sample.md`](demo/sample.md) looks like, as plain text (`trext --print`; in a pane it has colour, and `#` headings are drawn large):

```
Release plan
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Ship 0.1 once the checklist is done.

┃ ◆ Note
┃ Remote images stay off until you allow them.


Tasks
────────────────────────────────────────────────────────

☑ write the parser
☐ record a demo

Step   │ Owner │ Days
───────┼───────┼─────
Build  │ agent │    2
Review │ you   │    1

  ┌──────┐      ┌───────────┐ yes    ┌───────┐
  │ Plan │─────▶│ Approved? │───────▶│ Build │
  └──────┘      └───────────┘        └───────┘
```

## Install

You need a [Rust toolchain](https://rustup.rs) (1.85 or newer). Nothing else is downloaded: the crate has no dependencies.

```sh
cargo install --git https://github.com/Zithrill/trext
```

Or from a clone:

```sh
git clone https://github.com/Zithrill/trext
cd trext
cargo build --release
install -m 755 target/release/trext ~/.local/bin/trext
```

Then try it:

```sh
trext README.md              # view a file
cat notes.md | trext -       # view piped Markdown
trext https://host/page.md   # view a page from the network
trext --print README.md      # write the rendered text to standard output
trext --export README.md -o readme.html
```

Press `?` in the viewer for every key.

### Set up Rex

1. Paste [`rex/markdown_preview.lua`](rex/markdown_preview.lua) into `~/.config/rex/init.lua`, then run `rex config check && rex config reload`.
2. Press **Shift+Cmd+M** in any pane, or run "Markdown: Preview…" from the command palette. Pick a file and it opens beside you.

The same file holds the rule that lets Rex bring the viewer back after a restart. Rex's own guides: [custom actions](https://www.superlogical.com/rex/docs/customize/actions), [keyboard shortcuts](https://www.superlogical.com/rex/docs/customize/keyboard-shortcuts), [resume rules](https://www.superlogical.com/rex/docs/customize/resume-rules).

### Set up Claude Code (optional)

```sh
trext skill install    # teaches the agent how to use the viewer
```

To have the preview follow what the agent writes, add this hook to `~/.claude/settings.json`:

```json
{ "hooks": { "PostToolUse": [ { "matcher": "Write|Edit|MultiEdit",
    "hooks": [ { "type": "command", "command": "\"$HOME/.local/bin/trext\" hook 2>/dev/null || true", "timeout": 10 } ] } ] } }
```

## Reading

- Headings, lists, tables, block quotes, code with syntax colouring, front matter.
- GitHub callouts (`> [!NOTE]`), footnotes, emoji codes, `<details>`, and TeX maths shown as Unicode.
- Mermaid flowcharts and sequence diagrams, drawn as text. Other diagram kinds show as their source.
- The two top levels of heading drawn large, with a font from the system (set `big_headings = off` to keep them as text).
- Images drawn in the pane (Kitty graphics protocol). PNG is sent as it is; other formats are converted once with `sips` or Quick Look and cached.
- Colours come from the terminal's own palette, and follow it between light and dark.
- Search (`/`), heading outline (`o`), links between documents with back and forward, web links clickable.
- Wiki links (`[[Note]]`, `[[Note#Heading|label]]`), embedded notes (`![[Note]]`) and backlinks (`B`), within the folder that holds `.obsidian` or `.git`.
- `z` opens a wide table or code block at full width, scrolled sideways.

## Working with the document

`J` and `K` move a cursor from block to block. On the block under it:

| Key | Does |
| --- | --- |
| `x` or Return | ticks or unticks a task |
| `y` | copies the block (a code block's code, otherwise its Markdown) |
| `e` | opens your editor at that line, in a pane below |
| `c` | adds a comment for the agent; `C` sends them all |
| `E` | exports the document to HTML and opens it in the browser |

Ticking a task edits the file. The edit is refused if the file changed since the viewer read it, and the file is replaced in one step.

## Beside an agent

- **Follows the file.** On each change it scrolls to the part that changed.
- **Changed since you last read it.** A bar in the margin marks every changed line until you press `m`. `,` and `.` step between changes. A document you have not seen before starts with no marks.
- **Shows what the agent writes.** `trext hook` is a Claude Code hook: after the agent writes a Markdown file, the preview shows it. Press `p` to pin the document you are reading; new ones then wait, and `a` opens them.
- **Comments go back.** `C` pastes your comments into the agent's pane as text, with file and line, and does not press Return.
- **The Rex tab** shows task progress, and marks a document that changed while you were elsewhere.
- **After a restart** Rex brings the viewer back on the same file and line.
- **A skill for agents.** `trext skill install` teaches Claude Code how to use all of this.

The tab status and restart use Rex's [program status](https://www.superlogical.com/rex/docs/build/program-status) and [program resume](https://www.superlogical.com/rex/docs/build/program-resume) protocols.

## Steering a running viewer

Each viewer listens on a Unix socket named after its Rex pane.

```sh
trext ctl open docs/plan.md#next-steps
trext ctl goto "Installation"
trext ctl line 120
trext ctl toggle 14
trext ctl status
trext ctl changes
```

Without `--pane`, the command goes to the viewer started most recently. `trext --help` lists every command.

## Remote content and safety

Documents are treated as untrusted, including ones an agent wrote.

- **Nothing is fetched by default.** Remote images show as placeholders, and the status bar says how many there are. `R` loads them for the document on screen, and only that one.
- **Three levels of control**, all yours: the settings file, the command line (`--remote`, `--no-remote`), and `R` per document. Nothing a document, the control socket or a hook does can turn fetching on, and `trext ctl open` refuses addresses.
- **Fetching is defensive.** HTTPS only, standard port, no user names in addresses. The host is resolved first and refused if it is private, loopback or link-local, then the connection is pinned to the address that was checked. Redirects are followed by hand and checked again. Downloads have size and time limits, carry no cookies, and must be a PNG, JPEG, GIF or WebP image (no SVG).
- **A remote document can name only remote things.** It cannot show a local file, be edited, or be watched.
- **Embedded pages and media are never loaded.** `<iframe>`, `<video>` and the like become links.
- **Export is inert.** All text is escaped, raw HTML never passes through, links are limited to `http`, `https` and `mailto`, and the page forbids scripts. Local images are embedded; remote ones become links unless you pass `--remote-images`.
- **Code is never run.**

Settings, in `~/.config/trext/config`:

```
remote = ask            # never, ask (the default) or always
remote_hosts = example.com, .githubusercontent.com   # load without asking
remote_max_bytes = 8000000
big_headings = on       # draw # and ## headings large
heading_font = /path/to/font.ttf   # a TrueType font with glyph outlines
```

## No dependencies

The crate uses only the Rust standard library. The parser, layout, syntax colouring, diagram drawing, font rasteriser, diff, SHA-256, terminal handling and image protocol are all in `src/`.

- `tty.rs` is the only file with `unsafe`: it declares the four C library calls needed for raw mode and the pane's size.
- The terminal decodes PNG itself, so there is no image decoder.
- TLS cannot be done with the standard library, so downloads go through the system's `curl`, with the checks above done first.
- File changes, resizes and theme changes are picked up by a check a few times a second.

The parser covers the Markdown people write. It does not aim to pass the CommonMark conformance suite.

## Layout

| File | Contents |
| --- | --- |
| `src/md.rs` | Markdown to a tree of blocks and inlines |
| `src/layout.rs` | the tree to lines of styled text at a given width |
| `src/app.rs`, `src/app/` | the viewer: state and keys, drawing, actions |
| `src/ctl.rs` | the control socket and its client |
| `src/diff.rs`, `src/edit.rs` | changes since last read; guarded edits |
| `src/remote.rs`, `src/config.rs` | fetching, and the settings that allow it |
| `src/wiki.rs`, `src/export.rs` | wiki links and backlinks; HTML export |
| `src/rexio.rs`, `src/sha256.rs` | Rex's status and resume reports, clipboard, panes |
| `src/image.rs`, `src/highlight.rs`, `src/math.rs`, `src/emoji.rs` | images, syntax colouring, maths, emoji codes |
| `src/mermaid.rs`, `src/font.rs` | diagrams as text; TrueType outlines to heading images |
| `src/style.rs`, `src/tty.rs`, `src/width.rs` | theme, terminal, text width |
| `skill/SKILL.md` | the guide for agents, built into the binary |
| `rex/markdown_preview.lua` | the Rex action, key binding and resume rule |
| `demo/` | documents that exercise the renderer, and a small vault of linked notes |
| `docs/probes/` | scripts that ask a terminal what it supports |
| `docs/research/` | notes on other Markdown viewers and where this one fits |

## Not yet

- Other Mermaid diagram kinds (class, state, Gantt and so on), and maths as anything richer than Unicode.
- Search does not find text inside a heading that is drawn as an image; the outline (`o`) does.
- Remote sessions: the Rex action lists and opens files on this machine only.
- A terminal editor outside Rex: `e` needs Rex, or an editor that opens its own window.

## Contributing, security, licence

See [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md). Released under the [MIT licence](LICENSE).

T-Rext is an independent project and is not affiliated with Superlogical, the makers of Rex.
