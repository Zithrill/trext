# GUI/web Markdown previewers and editors, and editing models

Research date: 2026-12-19. Web research only; nothing was installed or run. Budget was 30 searches/page fetches, all used.

Evidence marking used throughout:

- **Y** / **N**: confirmed in a primary source (official docs, the project's README, source file or pull request) read in this session.
- **(Y)** / **(N)**: believed from general knowledge or from a search-result extract of the vendor's page, **unverified** in this session.
- **?**: not found, unknown.
- **n/a**: does not apply to that tool's model.

## 1. Summary

The benchmark set has converged on a common rendering core: GitHub-flavoured Markdown plus Mermaid, TeX maths (KaTeX or MathJax), footnotes, task lists and GitHub-style alerts/callouts. VS Code's built-in preview now renders Mermaid and KaTeX without an extension, GitHub renders Mermaid, MathJax, footnotes and five alert types in repository files, and Obsidian and Typora do all of these; even the two Neovim browser-preview plugins ship KaTeX and Mermaid. Three editing models exist: split source + preview with scroll sync (VS Code, Markdown Preview Enhanced, MacDown, iA Writer, the Neovim plugins), inline live preview where the block under the cursor shows its source (Obsidian Live Preview, Typora, MarkText, render-markdown.nvim and a few new Rust TUIs), and a pure previewer that follows a file edited elsewhere (Marked 2). Small edits made in a rendered view are narrower than people assume: ticking a task checkbox is the only one that is widespread (Obsidian Reading view, Typora, Zed's preview, GitHub issue/PR comments); table editing exists only in the inline-live-preview tools; list reordering by drag exists on GitHub comments. For a terminal viewer that already maps rendered lines to source lines and already live-reloads, the best value per effort is: (a) the Marked 2 model done well in both directions (jump to the editor at the current source line; let an editor drive the viewer's position through the existing control socket), then (b) checkbox ticking and a few other single-line "micro-edits" written straight to the file, and not (c) a built-in text editor.

## 2. Feature table

Columns: **VSC** VS Code built-in preview · **MPE** Markdown Preview Enhanced · **Obs** Obsidian · **Typ** Typora · **Mk2** Marked 2 · **MacD** MacDown · **MkT** MarkText · **Zed** Zed preview · **iAW** iA Writer · **GH** GitHub rendering · **mp.nv** markdown-preview.nvim · **peek** peek.nvim · **rmd.nv** render-markdown.nvim (in-buffer, in the terminal).

| Feature | VSC | MPE | Obs | Typ | Mk2 | MacD | MkT | Zed | iAW | GH | mp.nv | peek | rmd.nv |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Mermaid | Y (built in, pan/zoom) | Y | Y | Y (enable in prefs) | (Y) | (Y) | (Y) | (Y) release notes | ? | Y | Y | Y | not listed |
| Maths | Y KaTeX | Y | Y MathJax | Y MathJax | (Y) | Y "TeX-like" | Y KaTeX | ? | (Y) KaTeX | Y MathJax | Y KaTeX | Y KaTeX | Y (LaTeX blocks, needs external converter) |
| Footnotes | not in docs, (N) | (Y) | Y | Y (shown on hover) | (Y) | (Y) | (Y) | ? | (Y) | Y (not in wikis) | ? | ? | not listed |
| Callouts / alerts | not in docs, ? | (Y) | Y `> [!note]` | Y (enable in prefs) | ? | (N) | (N) | ? | ? | Y (NOTE, TIP, IMPORTANT, WARNING, CAUTION) | ? | ? | Y |
| Task lists rendered | (Y) | (Y) | Y | Y | (Y) | Y | (Y) | Y | (Y) | Y | Y | ? | Y (custom states) |
| Tick a task in the rendered view, writes source | (N) | (Y) | Y (Reading view) | Y | (N) | (N) | (Y) WYSIWYG | Y (list items and table cells) | ? | Y in issue/PR/discussion comments; (N) in repo files | (N) | (N) | n/a (it is the buffer) |
| Wiki links `[[x]]` | (N) | Y | Y | (N) | ? | (N) | (N) | ? | (Y) | (N) in repo files | ? | ? | ? |
| Backlinks | (N) | Y (plus graph view) | (Y) core plugin | (N) | (N) | (N) | (N) | (N) | (Y) | (N) | (N) | (N) | (N) |
| Embedded content | http images blocked in Strict mode | (Y) file import | Y `![[note]]`, block refs | Y iframe, `<video>` | (Y) file includes | ? | ? | ? | (Y) content blocks | GeoJSON/TopoJSON maps, STL models | ? | ? | ? |
| Table of contents / outline | Y Outline view (editor side) | Y sidebar TOC | (Y) Outline plugin | Y `[toc]` | (Y) | (Y) | (Y) | (Y) editor side | ? | Y Outline menu when 2+ headings | Y | ? | n/a |
| Front matter shown/handled | (hidden by default) | (Y) | (Y) Properties | Y | (Y) | Y Jekyll front matter | Y | ? | ? | (Y) table | ? | ? | ? |
| Code block copy button | (N) | ? | (Y) | ? | ? | (N) | ? | ? | ? | (Y) | ? | ? | n/a |
| Image / diagram zoom | Y for Mermaid only | ? | ? | ? | ? | ? | ? | (Y) Mermaid zoom, release notes | ? | (Y) | ? | ? | n/a |
| Export HTML / PDF | none documented | Y HTML, PDF, PNG, JPEG, pandoc | (Y) PDF | Y HTML, PDF, epub, docx (diagrams included) | (Y) | (Y) | Y HTML, PDF | (N) | (Y) PDF, Word | (N) | (N) | (N) | n/a |
| Scroll sync editor ↔ preview | Y both ways, each can be turned off | Y "automatic scroll sync" | docs silent | n/a | Y diff-based "scroll to first edit" | (Y) | n/a | no release note found | (Y) setting "Scroll Preview in sync with Editor" | (Y) changelog 2022-05-03 (title only) | Y cursor-driven, 3 modes | Y | n/a |
| Jump preview → source | Y double-click opens editor at nearest line | ? | n/a | n/a | (N) | ? | n/a | ? | ? | n/a | (N) | (N) | n/a |
| Editing model | split | split | inline live preview + source + reading | inline WYSIWYG | follows external editor | split | inline WYSIWYG + source mode | split | split | edit/preview tabs | split (browser) | split (webview) | inline, modal |

Notes on the table:

- The VS Code row is from the current official docs page, which now documents Mermaid as built in: `mermaid` fences render, large diagrams pan and zoom (Alt/Option + mouse), with a "Copy Diagram Source" context item. The same page does not mention footnotes, alerts, task lists or any export.
- GitHub: alerts "cannot be nested within other elements"; footnotes "are not supported in wikis"; diagrams and maths render in "GitHub Issues, GitHub Discussions, pull requests, wikis, and Markdown files".
- Typora: task state changes "by clicking on the checkbox before the item"; diagrams need "enable Diagrams in Preferences Panel → Markdown section"; inline maths, subscript, superscript and highlight are also opt-in.
- Obsidian documents one fidelity gap between its own modes: "Inline footnotes only work in reading view, not in Live Preview."
- Zed's official Markdown docs page covers editing (list continuation, Prettier) and says nothing about the preview; the preview facts come from a merged pull request (checkboxes) and from release-note extracts returned by search (Mermaid zoom), the latter unverified.
- iA Writer's cells come from search-result extracts of ia.net support pages; the pages themselves were not opened (the guessed URL returned 404). Treat the whole column as unverified.
- Marked 2: only the scroll-to-edit behaviour was read from its help pages. Its other cells are unverified.
- MarkText: last release date and maintenance status not checked. Unverified: believed to be inactive since 2022.
- Helix is not a column because it has nothing to tabulate: no built-in Markdown rendering. This is stated by the third-party `mpls` project ("(Neo)vim and Helix, which do not have built-in Markdown rendering"), not checked against Helix's own docs; unverified from a Helix primary source. Helix users rely on an external previewer that follows the file or an LSP-driven one (see 3.3).

## 3. Editing models

### 3.1 Split source + preview with scroll sync

Tools: VS Code built-in, Markdown Preview Enhanced, MacDown, iA Writer, Zed, markdown-preview.nvim and peek.nvim (preview in a browser or webview next to a terminal editor), and several small TUIs (mdt/mdtui, splitmark, markln, mdedit: seen in search results only, unverified).

How sync is implemented where documented:

- **VS Code (source read: `extensions/markdown-language-features/preview-src/scroll-sync.ts`).** The renderer stamps block elements with class `code-line` and a numeric `data-line` attribute holding the source line. The preview builds a cached list of these (rebuilt only when the document version changes), with a sentinel at line -1 for content before the first marker. Editor → preview (`scrollToRevealSourceLine`): find the marker at or before the target line and the next one, then interpolate pixels linearly between the two elements by `(line - previous.line) / (next.line - previous.line)`. Fenced code blocks get an end line computed by counting newlines, so sync is line-exact inside a code block (`progressInCodeBlock`), then interpolates over the gap after it. Preview → editor (`getEditorLineNumberForPageOffset`): binary-search the visible markers for the one at the scroll offset and interpolate back to a fractional source line. Elements inside a closed `<details>` or with zero size are skipped. `UL`/`OL`/`PRE` wrappers are skipped so the child with the same line is used.
- **VS Code user-facing behaviour (docs).** Both directions are on by default and separately switchable (`markdown.preview.scrollPreviewWithEditor`, `markdown.preview.scrollEditorWithPreview`). The editor's selected line is shown as a light grey bar in the preview margin. Double-clicking an element in the preview opens the editor at the nearest line. The preview follows the active file unless locked.
- **markdown-preview.nvim (README).** Sync is driven by the cursor, not the viewport. `sync_scroll_type`: `middle` ("the cursor position is always at the middle of the preview page"), `top` ("the Vim top viewport always shows up at the top of the preview page"), `relative` ("the cursor position is always at relative positon of the preview page"). Refresh is on every edit or cursor move by default, or only on save / leaving insert mode with `g:mkdp_refresh_slow`. Needs Node and a browser.
- **peek.nvim (README).** "live update", "synchronized scrolling", webview by default or a browser; needs Deno. Has a size threshold (`throttle_at = 200000` bytes) above which renders are throttled.
- **Markdown Preview Enhanced (README).** "automatic scroll sync"; mechanism not documented in the README (not checked further).
- **iA Writer.** A setting "Scroll Preview in sync with Editor: Keep Preview at the same position as Editor" (search extract, unverified).

What users like (my assessment unless a source is cited): the source stays plain and under the user's own editor and keybindings; the rendered view is exactly what will be published; any editor can be used.

What users dislike: half the width is spent on a second copy; proportional sync drifts around tall elements (images, diagrams, tables), which is why VS Code interpolates per block instead of by document percentage; for terminal editors the preview lives in a browser, with a Node or Deno runtime, outside the terminal. Position loss when switching between edit and preview is a recurring complaint (forum thread titles seen for Obsidian and GitLab; threads not read, unverified).

### 3.2 Inline live preview

Tools: Obsidian Live Preview, Typora, MarkText; in the terminal: render-markdown.nvim (and markview.nvim, not read), and new Rust TUIs (markdown-tui-explorer "hybrid live-preview", edamame; the latter from a search extract only).

- **Obsidian (docs).** Three states. Reading view "shows your note without Markdown syntax". Live Preview "shows formatted text inline while hiding most Markdown syntax"; when the cursor enters formatted content "the underlying syntax becomes visible for editing". Source mode "displays all Markdown syntax exactly as written". Live Preview is the default. A note can be opened in editing and reading view side by side (Ctrl/Cmd-click the view switcher); the docs do not say whether the two scroll together.
- **Typora (docs).** One view only; the document is always rendered and edited in place. Tables get a toolbar on focus ("resize, align, or delete the table") and a context menu for rows and columns; Typora writes the table's Markdown source itself.
- **MarkText (README).** "Realtime preview (WYSIWYG)", plus "Source Code mode, Typewriter mode, Focus mode".
- **render-markdown.nvim (README).** Proof that this model works in a terminal grid: "runs entirely inside Neovim with no external windows", drawn with extmarks (virtual text and virtual lines) and conceal over a Treesitter parse. "Modal rendering: changes between `rendered` and `raw` view based on mode": rendered in normal mode, raw in insert mode. "Anti-conceal" reveals the raw text on the cursor line (a configurable number of lines above/below). Renders headings, code blocks, tables, callouts, checkboxes, links, LaTeX blocks. Only the visible range is rendered and updates are debounced (100 ms). It gets the whole editor for free because it lives inside one.
- **markdown-tui-explorer (README on docs.rs).** A reader first; `i` enters a mode where "all blocks stay fully rendered, but the block under the cursor reveals its raw markdown source for editing (powered by edtui)". Tables "open a dedicated table editor"; Mermaid re-renders "on cursor-leave". It can also "jump from rendered view into a vim-style editor at the exact source line under the cursor". Mermaid and block maths are drawn as images through Kitty graphics, Sixel or iTerm2, with a note that inside tmux it falls back to source. It depends on about 17 crates, including an embedded editor widget, a Mermaid renderer and an SVG rasteriser.

What users like (assessment): one pane, no context switch, tables and checkboxes are directly manipulable, Obsidian's own docs say it "can reduce the need to switch to Reading view".

What users dislike (assessment, plus the one documented gap): text reflows as the cursor enters and leaves a block; the live view is not identical to the final rendering (Obsidian's inline-footnote note above); the tool must be a complete text editor and is judged against the user's real editor.

### 3.3 Previewer follows an external editor

Tools: Marked 2; any terminal viewer with live reload; `mpls` (an LSP server that feeds a browser preview from Helix/Neovim/Zed; seen in search results, unverified).

- **Marked 2 (help page "Scroll to Edit").** No cooperation from the editor at all. On each file update Marked compares the new text with the previous version to find the most recent change. "A small red line appears in the preview" at the first detected change, and with "Scroll to first edit" on, the view gently scrolls there. Marked tracks the edit point even when auto-scroll is off: pressing `e` in the preview jumps to the last stored edit point. Documented limits: some jerkiness on the first few updates; if all changes are inside "one very large element" the marker only gets close; a word or two added at the very end may leave the marker on the element above. A "Reverse diff order" setting treats the last difference in the document, not the first, as the most recent edit (search extract of the settings page). The marker can be hidden.
- Marked's help index now has a page titled "Using Marked with Agentic Coding" (title seen in search results; page not read). The follow-a-file model is being positioned for watching files that an agent writes.

What users like (assessment): works with every editor including ones with no plugin system (Helix); nothing to configure; the previewer cannot corrupt the file because it never writes.

What users dislike (assessment, plus the documented limits): position is known only at save time, not while moving the cursor; diff-based location is approximate inside large blocks; no way back from the preview to the editor position.

### 3.4 Small edits made directly in a rendered view

| Edit | Who allows it | Evidence |
|---|---|---|
| Tick a task checkbox | Obsidian Reading view | Y: "You can toggle a task in Reading view by selecting the checkbox." |
| | Typora | Y: "You can change the complete/incomplete state by clicking on the checkbox before the item." |
| | Zed Markdown preview | Y: pull request 54747 (merged 2026-04-24): clicking "flips the marker in the `.md` file"; release note "Made table-cell markdown checkboxes clickable in markdown preview, matching list-item checkbox behavior". Implemented as a callback given the marker's source range and the new state. |
| | GitHub issue/PR/discussion comments | Y: "each render on a separate line with a clickable checkbox". Repo `.md` files: (N), unverified. |
| | Markdown Preview Enhanced | (Y) unverified |
| | VS Code built-in, Marked 2, MacDown, the Neovim browser previews | (N) unverified |
| Edit table cells / rows / columns | Typora | Y: toolbar and context menu; source regenerated by the app |
| | Obsidian Live Preview (not Reading view) | Y: "In Live Preview, you can right-click a table to add or delete columns and rows", also sort and move |
| | markdown-tui-explorer | Y: dedicated table editor in its edit mode |
| | pure previews (VS Code, Zed, GitHub, Marked) | (N) unverified; none documents it |
| Reorder list items | GitHub comments | Y: drag handle (six dots); works across lists in one comment, not across comments |
| | Obsidian, Typora | (Y) by keyboard commands in the editing view, unverified; not in a read-only view |
| Rename a heading | inline-live-preview tools only (it is ordinary editing there) | no previewer documents it; Obsidian updates links to a renamed heading: (Y) unverified |
| Jump from preview to source instead of editing | VS Code | Y: double-click in the preview opens the editor at the nearest line |
| | markdown-tui-explorer | Y: opens its editor "at the exact source line under the cursor" |

Reading across: checkbox ticking is the one in-preview edit that read-only views commonly accept. It is cheap because it changes one character at a known source range and cannot change layout. Everything else is either reserved for tools that are full editors, or is handled by jumping to the editor at the right line.

### 3.5 Recommendation for a terminal viewer that maps every rendered line to its source line

Ranked by value per unit of effort. The viewer already has live reload, follow-the-change with a temporary mark, a control socket with `line`, `goto`, `search`, `open`, and link focus/navigation. The multiplexer already gives the user a real editor one pane away.

**1. Finish the "follows an external editor" model in both directions. Smallest effort, largest gain.**

- Viewer → editor: one key opens `$EDITOR` at the source line of the current position (`+N` form for vi-family and Helix `file:N`), in a neighbouring pane or the same pane. This is VS Code's double-click-to-source and markdown-tui-explorer's jump, and it needs only the existing line map plus a spawn.
- Editor → viewer: the control socket's `line N` already is the protocol. Document it as the sync interface and provide a few-line Neovim autocmd example (on cursor move or cursor hold) so the viewer tracks the cursor the way markdown-preview.nvim's `middle`/`top`/`relative` modes do. Add a placement option to `line` (centre/top) modelled on those modes. Editors without plugins get save-time follow, which exists.
- Borrow from Marked 2: keep the last edit point after the highlight fades and give it a key (`e`); offer first-difference versus last-difference as the target.
- Borrow from VS Code: when mapping a source line into a block that renders taller or shorter than its source (wrapped paragraphs, images, diagrams, tables), interpolate within the block instead of snapping to its first line; treat code blocks as line-exact.

**2. Micro-edits written straight to the file, starting with checkbox ticking.**

- Tick/untick the focused task item: replace one character at a source position the layout already knows. Reuse the link-focus mechanism so checkboxes are focusable by keyboard. This matches Obsidian Reading view, Typora, Zed and GitHub.
- Same machinery, low extra cost, in this order: heading promote/demote (change the `#` count on one line); move a list item or task up/down (swap two source line ranges, including nested children and continuation lines); delete or insert a task line. These are line-range operations with no in-terminal text entry.
- Table cell editing and heading renaming need a text-input field and, for tables, re-alignment of the source with wide characters and escaped pipes. Defer; send the user to the editor at that line instead.
- Also offer the same operations on the control socket (for example a `toggle <line>` command) so agents and scripts can use them.

**3. Do not build inline live preview or a built-in split editor now.**

Both require a full text editor (grapheme-aware cursor movement, undo/redo, selection, clipboard, paste handling, input-method composition, soft wrap, key decoding), which is likely larger than the present 4,000 lines and would be compared directly with Neovim or Helix. The one terminal reader that offers it does so by embedding an editor crate. render-markdown.nvim already covers users who want the inline model, inside their own editor.

What is hard in a terminal, by item:

- **Concurrent writers.** A micro-edit writes a file the user may have open with unsaved changes in an editor. Required: re-read and verify the target line is unchanged immediately before writing, write to a temporary file and rename, preserve line endings and the final newline, and refuse when the file changed since last render. The editor will then show its "file changed on disk" behaviour; that cannot be solved from the viewer.
- **Mouse.** Clicking a checkbox needs mouse reporting, which normally takes click-drag text selection away from the terminal, and the viewer currently keeps native selection. Keyboard focus avoids the conflict; whether the multiplexer offers a modifier to bypass reporting was not checked.
- **Granularity.** Scroll positions are whole rows. That makes sync simpler than pixel interpolation, but one source line can map to many rows (wrapped text, an image) and many source lines to few (a collapsed front matter block), so the map needs ranges on both sides, as VS Code's `line`/`endLine` pairs do.
- **Cursor tracking needs the editor's cooperation.** Without a plugin (Helix), only save-time diff location is available, with Marked 2's documented imprecision inside large blocks.
- **Maths and Mermaid without dependencies.** Every GUI tool uses a JavaScript engine (KaTeX, MathJax, Mermaid). A no-crate viewer can only shell out to an optional external renderer and display the PNG through Kitty graphics (the same pattern as the existing image conversion), and fall back to a labelled, highlighted source block. markdown-tui-explorer does the equivalent with crates and notes that it breaks under tmux; inline maths stays text even there.
- **In-terminal text entry** (if table cells or heading rename are ever added): input-method composition, wide characters, bracketed paste and undo are all the viewer's problem.

## 4. Expectations a terminal viewer should meet, ranked

Ranking is by how universal the feature is in the benchmark tools, weighted by fit for a terminal viewer. Items the viewer already has are marked.

1. **Live reload with scroll-to-change and a visible mark.** Marked 2's core feature. Have. Add a persistent last-edit point and a key to return to it.
2. **Two-way source-line sync with an editor**: jump to the editor at this line; follow the editor's cursor. VS Code, MPE, both Neovim plugins, iA Writer. Partly have (`ctl line`); the outward jump and a documented editor hook are missing.
3. **GitHub alerts / callouts.** GitHub's five types; Obsidian's `> [!type]` uses the same syntax family; Typora and render-markdown.nvim render them. README does not list them. Cheap: a block-quote variant.
4. **Footnotes.** GitHub, Obsidian, Typora. README does not list them. Cheap to moderate.
5. **Tickable task lists.** Obsidian, Typora, Zed, GitHub comments. Rendering: have. Ticking: missing.
6. **Mermaid and maths.** Now built into VS Code's preview and rendered by GitHub, Obsidian, Typora, MPE, markdown-preview.nvim and peek.nvim: the most universal features the viewer lacks (already on the "not yet" list). Expensive without dependencies; an optional external renderer plus a clean source fallback is the realistic form.
7. **Outline / table of contents, search, link navigation with history, front matter.** Universal. Have.
8. **Code block copy.** Common on the web (GitHub (Y), Obsidian (Y), both unverified). Terminal form: a key that copies the focused code block to the clipboard.
9. **The HTML that GitHub READMEs use** (`<details>`, `<picture>`, `<img width>`, `<kbd>`, comments). GitHub documents `<picture>` and comment hiding; VS Code's sync code special-cases `<details>`. Ranking here is my judgement, not a measured expectation.
10. **Wiki links, then backlinks.** Obsidian and MPE (and iA Writer, unverified). Expected by note-takers, not by people reading repository docs. Links first; backlinks need a directory index.
11. **Image and diagram zoom.** VS Code and Zed offer pan/zoom for Mermaid. Terminal form: show the focused image at full pane size.
12. **Export to HTML/PDF.** Typora, MarkText, MPE, Marked 2, iA Writer; not VS Code's built-in preview, GitHub or Zed. Low priority for a viewer; `--print` covers the text case.
13. **Embedded content** (iframes, video, note transclusion). Typora and Obsidian only. Lowest; out of character for a terminal and conflicts with the never-fetch-remote rule.
14. **Editing tables in place, inline live preview.** Only the full editors. Not expected of a viewer.

## 5. Sources

All accessed 2026-12-19. "Read" means the page content was fetched; "title/extract only" means only a search-result summary was seen and anything taken from it is marked unverified above.

Read:

- VS Code, Markdown docs: https://code.visualstudio.com/docs/languages/markdown
- VS Code source, preview scroll sync: https://raw.githubusercontent.com/microsoft/vscode/main/extensions/markdown-language-features/preview-src/scroll-sync.ts
- Markdown Preview Enhanced README: https://raw.githubusercontent.com/shd101wyy/markdown-preview-enhanced/master/README.md
- Obsidian help, views and editing modes: https://obsidian.md/help/edit-and-read
- Obsidian help, Obsidian Flavored Markdown: https://obsidian.md/help/obsidian-flavored-markdown
- Obsidian help, basic syntax (task toggling, footnotes): https://obsidian.md/help/syntax
- Obsidian help, advanced syntax (tables, maths, diagrams): https://obsidian.md/help/advanced-syntax
- Typora Markdown reference: https://support.typora.io/Markdown-Reference/
- Typora diagrams: https://support.typora.io/Draw-Diagrams-With-Markdown/
- Marked 2 help, Scroll to Edit: https://marked2app.com/help/Scroll_to_Edit.html
- MacDown features: https://macdown.uranusjr.com/features/
- MarkText README: https://raw.githubusercontent.com/marktext/marktext/develop/README.md
- Zed docs, Markdown (editing only, nothing on the preview): https://zed.dev/docs/languages/markdown
- Zed pull request 54747, clickable table-cell checkboxes in preview: https://github.com/zed-industries/zed/pull/54747
- GitHub docs, basic writing and formatting syntax: https://docs.github.com/en/get-started/writing-on-github/getting-started-with-writing-and-formatting-on-github/basic-writing-and-formatting-syntax
- GitHub docs, about tasklists: https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/about-tasklists
- GitHub docs, creating diagrams: https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/creating-diagrams
- GitHub docs, writing mathematical expressions: https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/writing-mathematical-expressions
- markdown-preview.nvim README: https://raw.githubusercontent.com/iamcco/markdown-preview.nvim/master/README.md
- peek.nvim README: https://raw.githubusercontent.com/toppair/peek.nvim/master/README.md
- render-markdown.nvim README: https://raw.githubusercontent.com/MeanderingProgrammer/render-markdown.nvim/main/README.md
- markdown-tui-explorer README: https://docs.rs/crate/markdown-tui-explorer/latest/source/README.md

Title/extract only (unverified):

- Marked 2 settings, Preview ("Scroll to first edit", "Reverse diff order"): https://marked2app.com/help/Settings_Preview
- Marked help, "Using Marked with Agentic Coding": https://markedapp.com/help/Using_Marked_with_Agentic_Coding
- Zed release notes (Mermaid zoom and scrolling in preview, checkbox fixes): https://zed.dev/releases/stable/1.1.5 and https://zed.dev/releases/preview/0.234.0
- iA Writer support, settings ("Scroll Preview in sync with Editor"): https://ia.net/writer/support/basics/settings
- iA Writer version history (KaTeX in Preview/PDF/Word, content blocks): https://ia.net/writer/support/help/version-history
- GitHub changelog 2022-05-03, "Markdown previews automatically scroll to your edit location": https://github.blog/changelog/2022-05-03-markdown-previews-automatically-scroll-to-your-edit-location
- mpls, LSP-based live preview for Helix/Neovim/Zed: https://zed.dev/extensions/mpls
- Other terminal editors with preview, not examined: splitmark https://github.com/splitmark/splitmark · mdtui https://docs.rs/mdtui/0.3.0/mdt · edamame https://docs.rs/crate/edamame/0.1.4 · mdedit https://pypi.org/project/mdedit/ · markview.nvim https://github.com/OXY2DEV/markview.nvim

Failed fetches (404): https://marked2app.com/help/Document_Navigation.html, https://ia.net/writer/support/basics/preview

Not checked at all, stated from general knowledge and marked unverified where used: Helix's own documentation, MarkText's release history, Marked 2's feature list beyond scroll-to-edit, Markdown Preview Enhanced's documentation site (task ticking, footnotes, alerts, front matter), VS Code's handling of footnotes, alerts and front matter.
