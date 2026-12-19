# Agent and terminal integration: competitive notes

Research date: 2026-12-19. Web research only; nothing was installed or run. Budget used: 30 searches/fetches.
"Unverified" means I did not confirm it from a primary source (the vendor's own docs, spec or README) in this pass.

## 1. Summary

Every agent-oriented terminal now has a "show the plan file beside the agent" feature (cmux `cmux markdown open`, Warp's Markdown viewer, Wave preview blocks, Zed's panel), so live-reloading rendered Markdown is table stakes and v0.1 already matches it. What none of them does well in a terminal is the return path: the browser tool Plannotator and the diff TUIs revdiff and tuicr let a reader annotate and send comments back to the agent, but they work on diffs or in a browser, not on a rendered document that stays open. The open ground for a viewer inside Rex is therefore (a) commenting on rendered Markdown and delivering the comment to the agent's pane, (b) a persistent "what changed since I last looked" view, (c) following the agent's writes through Claude Code hooks, (d) reporting task-list progress and "unseen changes" through OSC 7501 so Rex's tab header and session picker show it, and (e) insert-only runnable code blocks aimed at a neighbouring shell pane. Runnable blocks are the riskiest of these because the documents are agent-written and must be treated as untrusted input: insert, never execute.

## 2. Findings

### A. How terminals and agent tools show Markdown today

**Warp** ([Markdown viewer docs](https://docs.warp.dev/terminal/more-features/markdown-viewer.md))
- Opens local `.md`/`.markdown` files in a pane; rendered/raw toggle (Cmd+E). Running `cat`, `glow` or `less` on a Markdown file shows a banner with an open button. Cmd-click on a Markdown link in a block opens it.
- Fenced blocks with no language or `sh`, `shell`, `bash`, `fish`, `zsh`, `warp-runnable-command` are runnable (see B). All code blocks have a copy button.
- `mermaid` fences render as SVG with a per-block raw/rendered toggle.
- Stated limitation: "Remote files are currently not supported." The page says nothing about live reload or images (not confirmed either way).

**cmux** ([README](https://raw.githubusercontent.com/manaflow-ai/cmux/main/README.md), [cmux-markdown skill page](https://www.skills.sh/manaflow-ai/cmux/cmux-markdown))
- Native macOS terminal on libghostty. Notification rings on panes when an agent needs attention, driven by OSC 9 / 99 / 777 and a `cmux notify` CLI; `cmux hooks setup` installs agent hooks. Sidebar shows branch, PR, cwd, ports, latest notification text. CLI and Unix socket: create workspaces, split panes, send input, read screen.
- `cmux markdown open plan.md` opens a file in a split beside the terminal and re-renders on every change, including atomic replaces. The skill tells agents to write the complete plan first, then open it, then overwrite freely. The agent opens the viewer itself; this is the pattern to match.
- Session restore keeps layout, cwd and scrollback, but "arbitrary live processes are not preserved"; only supported agents resume, through hooks that saved a session id. A viewer in Rex with OSC 7577 can do better than this.
- The README does not mention the Markdown viewer; rendered feature list (tables, images, diagrams) not confirmed.

**Wave Terminal** ([wsh docs](https://docs.waveterm.dev/wsh), found by search)
- `wsh view <file-or-dir>` opens a preview block (`-m` magnified). Preview covers Markdown, images, video, PDF, CSV and directories: unverified (the widgets page did not load its body; this is from search summaries). GitHub-style alert blocks supported per release notes: unverified.

**Zed** ([agent panel docs](https://zed.dev/docs/ai/agent-panel))
- Edited files are listed above the message box; "Review Changes" opens one multi-buffer with every change, accept/reject per hunk or all. Optional single-file inline review.
- "Follow" (crosshair icon): the editor jumps to each file the agent touches.
- Selection in a buffer or terminal can be added to the thread (`agent: add selection to thread`); a thread can be opened as Markdown.
- No commenting on a plan document as such; the docs page does not cover plans or to-do lists.
- Zed's separate Markdown preview: not read in this pass (unverified).

**Kitty and Ghostty protocols**
- Kitty text sizing protocol ([spec](https://sw.kovidgoyal.net/kitty/text-sizing-protocol/)): `OSC 66 ; metadata ; text ST`. Keys: `s` scale 1 to 7 (text occupies `s*w` by `s` cells), `w` width 0 to 7, `n`/`d` fractional scale, `v`/`h` alignment. Added in kitty 0.40.0. Detection: CR, cursor position report, `ESC]66;w=2; BEL`, report, `ESC]66;s=2; BEL`, report, then compare positions. This gives real large headings without drawing them as images.
- Ghostty: Kitty graphics and OSC 8 supported; OSC 66 "parsed but not rendered"; OSC 52 present. All unverified: from a third-party capability table (terminfo-dev) and search summaries, not Ghostty's docs.
- Kitty graphics, OSC 8 hyperlinks and OSC 52 clipboard specs were not re-read; the README says the viewer already uses Kitty graphics. Whether Rex honours OSC 8, OSC 52 and OSC 66 should be answered by the probes in `scratch/`, not by this report. Rex does emit `terminal.url_clicked` and `terminal.clipboard_written` events ([events reference](https://www.superlogical.com/rex/docs/reference/events.md)), which suggests link clicks and clipboard writes are handled (inference).

**Claude Code** ([hooks reference](https://code.claude.com/docs/en/hooks))
- Hooks relevant to a viewer, all confirmed in the reference:
  - `PostToolUse` with matcher `Edit|Write`; input JSON has `tool_name`, `tool_input` (with `file_path` for Write/Edit), `cwd`, `session_id`. An `if` filter such as `"Edit(*.ts)"` narrows by file pattern. `async: true` runs the hook without blocking the agent.
  - `PermissionRequest` and `PreToolUse` can return allow/deny with a reason and `updatedInput`; this is how plan-review tools intercept `ExitPlanMode`.
  - `TaskCreated`, `TaskCompleted`, `Stop`, `Notification` (matchers include `permission_prompt`, `idle_prompt`), `FileChanged` (literal filenames), `SessionStart`, `UserPromptSubmit` (stdout is added as context).
  - Hook types: `command`, `http`, `mcp_tool`, `prompt`, `agent`.
- Plans are Markdown files under `~/.claude/plans/`, and Ctrl+G opens the plan in `$EDITOR`: unverified (tutorials, not the official docs).
- Complaints found (all via a third-party mirror of the issue tracker, so unverified): plans live in one global flat directory with generated names, can be overwritten across projects, and users ask for project-local or configurable locations ([example](https://claudeissues.com/issue/34217-feature-request-store-plan-mode-files-in-project-claude-plans-instead-of-claude), [example](https://claudeissues.com/issue/35943-bug-plan-mode-silently-overwrites-plan-files-across-projects-no-project-scoping)). I did not find a primary-source complaint specifically about plan readability in the terminal.

**Rex itself** ([agent skill](https://www.superlogical.com/rex/docs/automate/agent-skill.md))
- `rex skill setup` installs a skill (for Claude Code at `~/.claude/skills/rex`) and a session-start hook that tells the agent it is inside Rex and gives its session and terminal. Agents can already open tabs, split panes, read a screen and type into panes. So an agent can be taught to call `trext ctl open` with no new mechanism.

### B. Runnable Markdown and runbooks

| Tool | How a block is run | Where output goes | Safety measures found |
| --- | --- | --- | --- |
| Warp Markdown viewer ([docs](https://docs.warp.dev/terminal/more-features/markdown-viewer.md)) | Select a shell block (click or Cmd+Up/Down), then the run icon or Cmd+Enter. `{{param}}` becomes a fill-in argument. | Docs: the command is inserted into the terminal input. | Insert rather than execute, per the docs page. A Warp blog post says it executes; which is current is unconfirmed. No confirmation step documented. Only shell-tagged or untagged fences qualify. |
| Warp Drive notebooks ([docs](https://docs.warp.dev/knowledge-and-collaboration/warp-drive/notebooks)) | Same keys; text is "inserted into the developer's active terminal session, or a new session if none are active". Exports to and imports from `.md`; shell fences become runnable blocks. | The terminal session; not stored in the notebook as far as the page says. | Same as above. |
| Runme ([cell options](https://docs.runme.dev/configuration/cell-level)) | Notebook UI in an editor, plus a CLI and TUI (`runme`, `runme run <name>`: unverified, from preview copies of the docs). Options sit in the fence info string. | Under the cell, in an embedded terminal that hides on success (`closeTerminalOnSuccess`). | `promptEnv` asks for exported variables; `excludeFromRunAll`; `ignore`; `interactive`; `background`. `skipPrompts` turns prompts off. No general per-run confirmation documented. |
| mdsh ([README](https://raw.githubusercontent.com/zimbatm/mdsh/master/README.md)) | Batch tool: runs only blocks written in its own marker syntax (`$` runs a command, `<` includes a file). | Written back into the Markdown between `<!-- BEGIN mdsh -->` / `<!-- END mdsh -->`; `-o` redirects. | Explicit marker syntax is the only gate. `--frozen` fails if output would change (CI), `--clean` removes generated blocks. No confirmation. |
| euporie ([docs](https://euporie.readthedocs.io/)) | Jupyter notebooks and kernels in a terminal; images via sixel / iTerm / kitty. | Under the cell, saved in the `.ipynb`. | Not examined. Details from search summary: unverified. |

Not found: a glow-like terminal viewer with built-in run support. Glow itself has none (unverified; from memory, not checked).

Pattern across the tools: the careful ones put the command in front of the user in a real shell prompt and leave Enter to the user; the others rely on the document being trusted. None of them is designed for documents written seconds ago by an agent.

**Safety requirements if the viewer gets runnable blocks** (my conclusions, not taken from any one source):
1. Insert, never execute. Send the text to the target pane's input as a paste, with the trailing newline removed, and let the user press Enter there.
2. Treat the document as untrusted. Refuse or visibly escape blocks containing ESC or other control characters, the bracketed-paste end marker, bidi overrides or zero-width characters, so what is shown is what is sent.
3. Only fences tagged as shell. Never "run all".
4. The target must be a shell at a prompt, never the agent's pane or a full-screen program. Rex's `terminal.process_changed` event carries the foreground process.
5. Bind the action to the block's content, not its position: if the file reloads between selecting and sending, cancel. Otherwise the agent can change a command under the reader's finger.
6. Nothing runs as a side effect of opening, reloading or following a file.
7. Any child the viewer starts must not inherit `OSC7577_TOKEN` (see section 4). This already applies to the `sips` and Quick Look conversions.

### C. Review workflows for agent-written documents

**Plannotator** ([README](https://raw.githubusercontent.com/backnotprop/plannotator/main/README.md))
- Claude Code: a `PermissionRequest` hook matched on `ExitPlanMode` starts a local server and opens a browser UI. Approve lets the agent proceed; deny sends structured feedback and the agent revises.
- After a revision, a plan diff shows what changed between versions.
- `/plannotator-annotate` works on any Markdown file, folder or URL; `/plannotator-last` annotates the agent's last message; a code-review mode sends diff comments back.
- Fragility worth noting: "On Claude Code 2.1.287+, Claude ends its turn instead of waiting, and your decision arrives later as a message", with an environment switch to restore the blocking flow. The hook contract has already shifted once.
- Supports Claude Code, Codex, Copilot CLI, Gemini CLI, OpenCode, Kiro, Amp, Pi and others. Runs in a browser, not the terminal.

**revdiff** ([README](https://raw.githubusercontent.com/umputun/revdiff/master/README.md))
- TUI for diffs, files and documents with line annotations. On quit it prints annotations to stdout as `## path:LINE (+|-)` plus the comment; exit code 10 with `--exit-code-on-annotations`.
- Its Claude Code plugin launches it as an overlay in the surrounding terminal. Supported environments in priority order start with **Rex**, then tmux, Zellij, kitty, WezTerm, cmux, Ghostty, iTerm2 and others. So a terminal review tool already integrates with Rex.
- `revdiff-planning` hooks `ExitPlanMode`; annotate, the agent revises, repeat until no annotations. Running two plan-review hooks reviews the same plan twice.
- Markdown support is a table of contents pane and single-file "context-only" mode. Whether it renders Markdown or shows source lines: not stated (I read it as source lines; unverified).
- Comments containing "??" or starting with "explain" are treated as questions rather than change requests: a useful convention.
- Keeps a history copy of each review; mouse capture blocks plain drag-select (the viewer's README says trext keeps native selection, which is an advantage).

**tuicr** ([README](https://raw.githubusercontent.com/agavra/tuicr/main/README.md))
- Rust diff-review TUI. Comments on lines, ranges and files; `y` copies a numbered Markdown review, `--stdout` prints it. A bundled skill lets an agent open it in a split (cmux, **Rex**, tmux, Zellij, Herdr) and read the comments when the reader finishes. `tuicr review` lets scripts list and add comments without the TUI.
- `r` marks a file reviewed, `R` a hunk; marks and comments persist across sessions. Diffs only, not documents.

**Other patterns**
- Zed: accept/reject per hunk in a multi-buffer, and follow mode (see A). Review of code edits, not of plans.
- cmux: no review path found; the viewer is display only.
- Claude Code's own task list: `TaskCreated` and `TaskCompleted` hooks exist, so an outside tool can mirror the agent's task progress without parsing check boxes.
- Kiro spec files and Cursor plan mode: not examined (unverified).

**Gaps I could not find any tool filling**
- Commenting on a *rendered* Markdown document inside the terminal, with the document staying open afterwards.
- A persistent "changed since I last looked" state for a document: Plannotator diffs plan versions within one review; nothing found that keeps a per-reader baseline across sessions.
- Task-list progress surfaced in the multiplexer's own chrome.

## 3. Differentiators for a viewer inside a scriptable multiplexer next to an agent

Ranked by value. Effort assumes the crate stays standard-library only.

1. **Comment on the rendered document and deliver it to the agent.** Mark a line, block or heading, type a note, collect several, send once. Delivery options: paste a structured message (`path:line`, quoted text, note) into the agent pane's input through Rex's `block.method` (`write` / `input`); or print in revdiff's `## path:LINE` format for hook use; or write a sidecar file the agent is told to read.
   - Effort: medium. Needs block-to-source-line mapping, a one-line text editor, a comment store, and a Lua action or `rex` call for delivery. Rex's custom UI (actions that ask for text in the command palette, [index entry](https://www.superlogical.com/rex/docs.md)) may replace the in-viewer editor: not read in detail.
   - Risk: typing into the agent pane at the wrong moment (permission dialog, mid-prompt). Default to paste without Enter. Exact parameters of the terminal `write`/`input` methods were not in the part of the API page I could read.

2. **Changed since I last looked.** Keep a per-file baseline taken when the reader last viewed it; show change bars, added/removed/moved text, next/previous change keys, and "mark as read". v0.1 already marks the changed part for a few seconds; the gap is persistence and an unseen state.
   - Effort: medium. A line or block diff and a snapshot store, both hand-written.
   - Risk: low. Noise when the agent rewrites the whole file; diff on rendered blocks rather than raw lines to reduce it.

3. **Follow the agent's writes automatically.** A Claude Code `PostToolUse` hook (matcher `Edit|Write`, async, filtered to Markdown) calls `trext ctl open <file_path>`; optionally the same for plan files. Ship the hook snippet and a `trext hook` subcommand that reads the hook JSON from standard input.
   - Effort: low. The control socket exists; needs a minimal JSON field extractor.
   - Risk: stealing the view while the reader is mid-document. Needs a pin mode and a "2 new documents" indicator instead of a forced switch. Hooks only run in folders the user has trusted.

4. **Task progress and unseen changes in Rex's chrome via OSC 7501.** Count task-list items, report `working` with `progress`, `done` when a document finishes or has unseen changes, `blocked` when the document is waiting on the reader. Rex shows a spinner or symbol on unfocused tab headers and an indicator in the session picker; Lua can react to `terminal.program_status_changed`. Details in section 4.
   - Effort: low. One escape sequence and a base64 encoder.
   - Risk: a viewer is not the worker, so a permanent `working` spinner would mislead. Report `working` only while the file is actively changing.

5. **Plan approval in the pane.** On `ExitPlanMode`, show the plan in the viewer with approve and send-feedback keys, returning the decision through the hook. Builds on 1.
   - Effort: medium to high. A blocking hook process that waits on the control socket.
   - Risk: high coupling to Claude Code's hook behaviour, which changed in 2.1.287 according to Plannotator. revdiff already does this with Rex as a target, so this is parity, not a first.

6. **File references and links that go somewhere.** Agent documents are full of `src/foo.rs:120`. Emit them as OSC 8 links and route clicks (Rex `terminal.url_clicked` event, or the viewer's own link navigation) to an editor pane at that line.
   - Effort: low to medium. Risk: low. Depends on Rex honouring OSC 8 (check the probes).

7. **Insert-only runnable blocks aimed at a shell pane.** Warp's model with the safety rules in section 2B.
   - Effort: low to medium. Risk: the highest safety exposure of anything here; ship last and conservatively.

8. **Come back after a Rex restart (OSC 7577).** Same file, same position. cmux cannot do this for arbitrary programs. Details in section 4.
   - Effort: low to medium (SHA-256 and base64 by hand, a trust rule in `init.lua`). Risk: low.

9. **Large headings with OSC 66, Mermaid, copy code block with OSC 52.** Parity items: Warp renders Mermaid and has copy buttons; kitty has text sizing. Effort varies; depends on what Rex supports (probes).

## 4. Rex protocol notes

### Program Status Protocol, OSC 7501 ([spec](https://www.superlogical.com/rex/docs/build/program-status.md))

Facts from the page:
- Report: `ESC ] 7501 ; key=value:key=value... ST` (ST is `ESC \` or BEL). Keys are lowercase; values use `A-Za-z0-9_.,+/=-`.
- Keys: `state` (required: `idle`, `working`, `done`, `blocked`, `error`, `clear`), `id` (path of `/`-separated segments, each 1 to 32 characters, up to 8 levels; none means the root record), `kind` (`permission`, `question`, `auth`; only with `blocked`), `progress` (0 to 100; only with `working` or `blocked`), `app` (stable identifier, 1 to 32 characters), `title` and `msg` (base64 UTF-8, single line, no control characters; 192 and 2048 bytes decoded).
- Every report replaces its record, so `app` and `title` must be resent each time. Child records inherit `app`.
- Lifetimes: `working` and `blocked` are dropped when the process exits or a new shell prompt starts; `done` and `error` survive both. There is no heartbeat.
- Detection: send `OSC 7501 ; ? ST` followed by `CSI c`; if the device-attributes reply arrives first, the protocol is not supported. Reports may also be sent blind, since terminals ignore unknown OSC sequences.
- Records cannot be read back. Limit 4096 bytes per sequence, 256 records per terminal.
- In Rex today: an indicator in the session picker for sessions with `done` or `blocked` records; spinner and symbols on unfocused tab headers. Lua event `terminal.program_status_changed` (`id`, `record`, `reason`) and `terminal.program_status_removed`. Whether Rex displays the `progress` number or `msg` anywhere is not stated.

What a document viewer could report:
- Root record, always: `app=trext`, `title` = file name, `state=idle` while nothing is happening.
- Task progress: `state=working:progress=58` with `msg` = "7 of 12 tasks: Step 3, write the parser" (the first unchecked item). Send only while the file has changed recently; fall back to `idle` after a quiet period.
- Finished: `state=done` when every task box is checked. This survives the viewer exiting and shows in the session picker.
- Unseen changes: `state=done` with `msg` = "plan.md changed: 3 sections" when the file changes while the pane is not being looked at; back to `idle` once the reader scrolls or presses a key. This matches the spec's meaning of `done` ("finished; result not yet seen by the user").
- Waiting on the reader: `state=blocked:kind=question` when a plan is waiting for approval or there are unsent comments (differentiators 1 and 5).
- Missing or unreadable file: `state=error` with the reason in `msg`.
- Several documents or sections: child records such as `id=doc/plan` or `id=plan/phase-2`, each with its own `title` and `progress`; clear one with `state=clear:id=...`.
- On user quit: `state=clear`, so no stale record remains.

What it needs from the program: a base64 encoder; resending `app` and `title` in every report; sanitising `msg` (single line, no control characters, or the whole report is dropped); a rule for when `working` is honest; reporting only on change.

### Program Resume Protocol, OSC 7577 ([spec](https://www.superlogical.com/rex/docs/build/program-resume.md), [resume rules](https://www.superlogical.com/rex/docs/customize/resume-rules.md))

Facts from the pages:
- Report: `ESC ] 7577 ; key=value:...:mac=<hex> ST`. Required keys: `pid` (the owning process), `time` (Unix seconds), `mac` (must be last). Optional: `argv` (each element base64, joined with commas; the first element must be a bare command name or an absolute path), `cwd` (base64 absolute path), `clear=1`, `need`.
- **The keyed hash is plain SHA-256, not HMAC.** It is computed over the body bytes before `:mac=`, then a `:`, then the token, written as 64 lowercase hex characters.
- The token comes from the environment variable `OSC7577_TOKEN`, set by the terminal for the first process on each pseudo-terminal. Its presence is the feature test; there is no query and no reply.
- Parsing is strict: any malformed pair, repeated key or bad base64 rejects the whole report. A report that passes the hash check but is otherwise invalid removes that owner's existing records.
- No environment is carried over; everything the program needs must be in `argv`. Minimum guaranteed size is 2048 bytes and 64 `argv` elements.
- Report again whenever the resume command changes. Send `clear=1` when the user quits; do not clear on SIGHUP, SIGTERM or loss of the terminal.
- Remove `OSC7577_TOKEN` from the environment of child processes and never print it.
- Rex resumes a reported command only if a trust rule allows it. Built-in rules cover `claude`, `codex`, `copilot`, `crush`, `gemini`, `opencode`, `pi`; others need a rule such as `rex.set("resume.trust.lazygit", { command = { "lazygit" }, dir = "~/code" })`. Rex emits `terminal.program_resume_changed`.

What a document viewer could report:
- `argv` = the viewer with the absolute file path and position, for example `trext`, `--line`, `120`, `/abs/path/plan.md` (or `path#heading`). The README shows position only through `trext ctl line`; a start-up position option would be needed.
- `cwd` = the directory relative links and images resolve against.
- Re-report on: opening another document, following a link, back/forward, and scroll position (debounced, for example once a second after scrolling stops).
- Optional state worth carrying in `argv`: follow on/off, pin state, the path of the "last looked" baseline for differentiator 2.
- Piped input (`trext -`) cannot be resumed; send no report, or `clear=1`.
- On `q`: send `clear=1`.

What it needs from the program:
- SHA-256 and base64, both hand-written to keep the crate dependency-free (roughly 150 lines together).
- Reading `OSC7577_TOKEN`, and removing it from the environment of the `sips` / Quick Look children the viewer already starts.
- A `resume.trust.trext` rule in `~/.config/rex/init.lua`, since trext is not in the built-in list. The exact matcher syntax for a command with a path and flags should be checked against the resume-rules page (`rex.match.under(dir)`, `rex.match.any` and flag rules exist; I did not work out the precise rule).
- Open question: the control socket is named after the Rex pane. Whether a restored pane keeps its id (`REX_BLOCK`) is not stated; the socket name should be recomputed at start-up either way.

## 5. Sources

All accessed 2026-12-19.

Rex (primary)
- Docs index: https://www.superlogical.com/rex/docs.md
- Program Status Protocol: https://www.superlogical.com/rex/docs/build/program-status.md
- Program Resume Protocol: https://www.superlogical.com/rex/docs/build/program-resume.md
- Resume rules: https://www.superlogical.com/rex/docs/customize/resume-rules.md
- Events reference: https://www.superlogical.com/rex/docs/reference/events.md
- API reference (first 100,000 characters and a later part; terminal block methods not seen): https://www.superlogical.com/rex/docs/reference/api.md
- Agent skill: https://www.superlogical.com/rex/docs/automate/agent-skill.md

Terminals and agent tools (primary)
- Warp Markdown viewer: https://docs.warp.dev/terminal/more-features/markdown-viewer.md
- Warp Drive notebooks: https://docs.warp.dev/knowledge-and-collaboration/warp-drive/notebooks
- cmux README: https://raw.githubusercontent.com/manaflow-ai/cmux/main/README.md
- cmux-markdown skill: https://www.skills.sh/manaflow-ai/cmux/cmux-markdown
- Zed agent panel: https://zed.dev/docs/ai/agent-panel
- Kitty text sizing protocol: https://sw.kovidgoyal.net/kitty/text-sizing-protocol/
- Claude Code hooks reference (first 100,000 characters): https://code.claude.com/docs/en/hooks
- Wave widgets page (body did not load): https://docs.waveterm.dev/widgets ; wsh docs (search result only): https://docs.waveterm.dev/wsh

Runnable Markdown (primary)
- Runme cell-level options: https://docs.runme.dev/configuration/cell-level
- mdsh README: https://raw.githubusercontent.com/zimbatm/mdsh/master/README.md
- euporie docs (search result only): https://euporie.readthedocs.io/

Review tools (primary)
- Plannotator README: https://raw.githubusercontent.com/backnotprop/plannotator/main/README.md
- revdiff README: https://raw.githubusercontent.com/umputun/revdiff/master/README.md
- tuicr README: https://raw.githubusercontent.com/agavra/tuicr/main/README.md

Secondary, used only for items marked unverified
- Warp blog on Markdown utilities: https://www.warp.dev/blog/new-utilities-for-your-terminal-inspired-by-text-editors
- Terminal capability table (Ghostty, OSC 66): https://terminfo-dev.pages.dev/terminals/ghostty
- Claude Code issue mirror: https://claudeissues.com/issue/34217-feature-request-store-plan-mode-files-in-project-claude-plans-instead-of-claude and https://claudeissues.com/issue/35943-bug-plan-mode-silently-overwrites-plan-files-across-projects-no-project-scoping
- Plan mode commentary: https://lucumr.pocoo.org/2025/12/17/what-is-plan-mode/
