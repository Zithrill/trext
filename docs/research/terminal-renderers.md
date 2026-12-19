# Terminal Markdown renderers: competitive feature analysis

Accessed 19 December 2026. Web research only, 30 page fetches. Scope: tools that render Markdown inside a terminal. GUI apps and web previewers are out of scope.

Marks used throughout:

- **Y**: confirmed in the project's own repo, docs or release notes.
- **N**: the project says it lacks it, or an open feature request on its tracker shows it is missing.
- **·**: not mentioned in the sources read. Not the same as "no".
- **?**: believed from prior knowledge but not confirmed this session. Treat as unverified.

## 1. Summary

The field split in 2026. The old guard (glow, mdcat, mdless, rich-cli, lowdown, frogmouth) renders text well but stops at tables and code; mdcat was archived on 19 June 2026 and frogmouth has open requests for basics such as search and reload. A newer group of Rust viewers (mdfried, mlux, markdown-reader, md-tui) and the Neovim renderers (render-markdown.nvim, markview.nvim) compete on Mermaid, maths, large headings, callouts and footnotes, mostly by leaning on the Kitty graphics protocol. glow 3.1.0 (1 December 2026) closed much of its gap in one release: inline images (Kitty and Sixel), OSC 8 hyperlinks, and large headings through Kitty's text sizing protocol. Our v0.1 is already ahead of every tool on live reload (scroll to the change and mark it), outside control over a socket, and back/forward history, and matches the best on search, outline and link following. What we lack is content coverage: GitHub alerts, footnotes, hyperlinks, Mermaid, maths and large headings. Mermaid is the single most requested feature across trackers (top open issue on glow), and the tools that do have it lose it inside multiplexers, which is our home ground.

## 2. Feature matrix

"Ours" is filled from the README. Cells marked † were not stated in the README and were checked by searching `src/` for the feature.

### 2a. Viewers

| Feature | Ours v0.1 | glow 3.1 | mdcat | frogmouth | rich-cli | mdless | lowdown -Tterm | mdfried 0.22 | md-tui | mlux 2.4 | markdown-reader 1.36 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Tables | Y | Y | Y, no inline markup in cells | ? | ? | Y | Y | Y | ? | Y | Y |
| Wide tables | shrinks widest columns † | wraps; complaints (#531, glamour #144) | N: no wrapping in cells | · | · | · | wraps columns; `--term-no-tablewrap` | · | · | page layout by Typst | fair-share widths, cells cut with `…`, Enter opens full-width modal |
| Images | Kitty, local only | Kitty, Sixel; remote opt-in | Kitty, iTerm2, Terminology, WezTerm, VSCode, Ghostty; SVG via resvg | · | ? no | via `chafa` or `imgcat` | N (stated) | Kitty, Sixel, iTerm2; chafa fallback | optional, protocol not stated | whole page is a Kitty image | Kitty, Sixel, iTerm2, halfblock fallback |
| Mermaid | N | N (#342, top request) | · | N (#125) | · | · | N | Y: internal renderer or mermaid-cli | ? (#76 closed, outcome not checked) | Y | Y: pure-Rust raster, plus a text engine |
| Maths | N | · | · | · | · | · | N ("equations not supported") | · | · | Y, typeset | Y: Unicode by default; block maths as image optional |
| Footnotes | N † | · | N (stated) | · | · | Y, after paragraph or inline | parsed; terminal form not described | · | ? (#162 closed) | · | · |
| GitHub alerts | N † | N (glamour #300) | · | · | · | · | Y (callouts) | N (#189 open) | ? (#65 closed) | · | · |
| HTML | a few tags, comments † | · | · | · | · | · | · | · | · | · | · |
| Emoji shortcodes | N † | ? | · | · | ? | · | · | · | · | · | · |
| Front matter | Y | N (#316 open) | · | · | · | ? | Y (title, author, date; all with a flag) | · | · | · | Y: YAML and TOML in a labelled box |
| Code highlighting | Y, own | ? chroma | Y, syntect | ? | Y | Y, needs `pygmentize` | · | Y, arborium | Y, about 19 languages | Y | Y |
| Large headings | N (not yet) | Y: text sizing, 3x/2x/1.5x | N | N | N | N | N | Y: images or text sizing | N (#108 open) | Y, typeset | · |
| OSC 8 hyperlinks | N † | Y (3.1.0) | Y | · | Y (`--hyperlinks`) | · | · | · | N (#185 open) | · | · |
| Search in document | Y | N in TUI (#834, #183, #323) | via `less` | N (#16) | · | via `less` | n/a | Y | Y | Y, regex, plus `:grep` picker | Y, plus search across files |
| Outline / TOC | Y | N (#287) | iTerm2 jump marks | Y | `-l` lists, `-s` prints a section | · | n/a | · | · | Y (`t`) | Y (`o`) |
| Follow links to other docs | Y | N (#441) | n/a | Y | n/a | n/a | n/a | Y, plus `#anchor` | Y, plus `[[wiki]]` | Y | Y, click or `f` picker |
| Back / forward | Y | · | n/a | Y, plus bookmarks | n/a | n/a | n/a | · | · | back only (Ctrl-O) | previous tab only |
| File browser | N in app (terminal's picker) | Y, incl. git repo discovery | N | ? | N | N | N | · | Y, file tree | · | Y, tree with git status colours |
| Mouse | wheel; native selection kept | opt-in (`mouse: true`) | n/a | Y | pager scrollbar | n/a | n/a | · | · | · | Y: click links, tabs, tree |
| Live reload | Y: scrolls to change, marks it | Y (2.1.0) | N | N (#44) | N | N | N | ? (#30 closed) | ? | Y, opt-in `-w` | Y, keeps scroll |
| Outside control | Y: Unix socket | · | · | N (#44 asks for refresh call) | · | · | · | · | · | · | · |
| Theme | terminal palette, follows light/dark | dark, light, auto, JSON styles | · | · | `--theme` for code | YAML theme files | `NO_COLOR`, flags | `config.toml`, `code_theme` | `config.toml` | auto dark/light | 9 built-in palettes |
| Config file | N † (flags only) | `glow.yml` | · | · | env vars | `config.yml` | N | Y | Y, incl. key remap | · | Y |
| stdin | Y | Y | Y | N (#111) | Y | ? | Y | · | Y | Y | · |
| URL / GitHub sources | N | Y: GitHub, GitLab, HTTP | · | Y: URL, `gh owner/repo` | Y | · | N | Y: `github:owner/repo` | · | · | · |
| Print to stdout | Y (`--print`) | Y | Y | N | Y | Y | Y | · | · | PNG export | · |
| Open in `$EDITOR` | N † | Y, at current line | N | N (#11, top request) | N | N | N | · | ? (#104 closed) | · | built-in editor |
| Copy code / links | N † | `c` copies document | N | N (#22) | N | N | N | · | Y | · | · |

### 2b. Neovim in-buffer renderers

| Feature | render-markdown.nvim | markview.nvim |
|---|---|---|
| Tables | Y: borders, presets, alignment marks; `wrap = true` wraps cells | Y; wrap "limited due to technical limitations" |
| Callouts | Y: GitHub and Obsidian defaults, user-defined | Y: callouts with titles |
| Footnotes | Y, superscript | Y |
| Maths | Y: LaTeX to Unicode via external `utftex` or `latex2text` | Y: built-in, 2,056 symbol definitions, Unicode sub/superscripts, `\frac`, `\sqrt` |
| HTML | comments concealed; icons for chosen tags | Y: 13 inline tags, `hr`, `br`, 786 named entities |
| Emoji shortcodes | · | Y: 1,920 GitHub shorthands |
| Front matter | · | Y: YAML properties decorated |
| Images | · (? none built in) | listed; method not described |
| Mermaid | · | · |
| Raw text at cursor | Y: "anti-conceal" on the cursor line | Y: hybrid mode; split view with scroll sync |
| Other | wiki links, `==highlight==`, custom checkbox states, link icons by destination | Typst, Asciidoc and LaTeX previews |

### 2c. Others, briefly

| Tool | What matters |
|---|---|
| termimad (library) | States it is "not a generic Markdown renderer". No links, no syntax colouring, ordered lists not supported. Strong on wrapping and balancing tables to any width. `clima` was not mentioned on the page (unverified). |
| bat (baseline) | Does not render Markdown; colours the source. Git change markers in the gutter, automatic paging, theme picked from terminal background, `--theme-dark` / `--theme-light`. |
| presenterm 0.16.1 | Mermaid (via `mmdc`) and d2, LaTeX and Typst formulas, images incl. animated GIFs, Sixel on by default since 0.16.0, footnotes (0.15.0), alerts, column layouts, hot reload, font sizes "for terminals that support them", light/dark theme by terminal colour, snippet execution incl. in a pseudo-terminal, PDF and HTML export. |
| slides | Live reload, regex search, code execution (Ctrl+E), pre-processing of blocks through an external command (e.g. `graph-easy`) gated on the file having execute permission, front matter for config, serving over SSH. No image support described. |
| lookatme | Live reload, live terminals embedded in slides, external files loaded into code blocks, contrib extensions for images (ueberzug, Linux only), graphviz/Mermaid through an external program, QR codes. |
| mdp | Not researched this session (unverified: ncurses, minimal, old). |

## 3. Table stakes we lack, ranked

Ranked by how many peers have it, how often it is requested, and how cheaply it fits a no-dependency parser.

1. **GitHub alerts (`> [!NOTE]`).** Rendered by lowdown, render-markdown.nvim, markview.nvim and presenterm; open requests on glamour (#300) and mdfried (#189). Parser-only work.
2. **Footnotes.** Rendered by mdless, render-markdown.nvim, markview.nvim and presenterm (0.15.0); parsed by lowdown. mdcat lists them as unsupported. Parser-only work.
3. **OSC 8 hyperlinks.** glow (3.1.0), mdcat and rich-cli emit them; md-tui has an open request (#185). Needs a probe of what the host terminal supports.
4. **Mermaid.** The top open request on glow (#342), also requested on frogmouth (#125) and md-tui (#76). Done by mdfried, mlux, markdown-reader, presenterm and lookatme (extension). Already on our "not yet" list.
5. **Large headings.** glow (3.1.0), mdfried, mlux and presenterm have them; md-tui has an open request (#108). Already on our "not yet" list, as images; see idea 1 below for the cheaper route.
6. **Maths.** mlux, markdown-reader, both Neovim plugins and presenterm. Already on our "not yet" list.
7. **Hand-off actions: open in `$EDITOR` at the current line, copy a code block.** glow has the first; md-tui the second. Top request on frogmouth (#11) and also #22.
8. **Emoji shortcodes and HTML entities.** markview.nvim covers 1,920 shortcodes and 786 entities. Low cost, table-driven.
9. **A config file and key remapping.** glow, mdless, mdfried, md-tui and markdown-reader have one. Lower priority: following the terminal palette removes most of the need.
10. **Image conversion off macOS.** Our non-PNG path uses `sips` and Quick Look. Not a competitor finding, but every peer with images works on Linux.

Not counted as gaps: remote URL sources (a deliberate choice; glow and mlux both keep remote images off by default), and an in-app file browser (the terminal's picker covers it).

## 4. Ideas worth stealing

1. **Kitty text sizing protocol for headings instead of images.** `OSC 66 ; s=2 ; text BEL`, scale 1 to 7, fractional scale via `n`/`d`. Support is detected with three cursor-position reports. No font rasteriser or image encoder needed. glow 3.1.0 uses 3x/2x/1.5x for h1 to h3; mdfried uses it when available and falls back to images. Needs a probe of the host terminal. [protocol](https://sw.kovidgoyal.net/kitty/text-sizing-protocol/), [glow releases](https://github.com/charmbracelet/glow/releases), [mdfried](https://github.com/benjajaja/mdfried)
2. **Wide table escape hatch.** Fit the table to the pane, then Enter opens it full-width in a modal. [markdown-reader](https://docs.rs/crate/markdown-tui-explorer/latest/source/README.md). Related: sideways scrolling of wide code blocks with `h`/`l` in [md-tui](https://github.com/henriklovhaug/md-tui).
3. **Git diff markers on changed lines.** [mlux](https://docs.rs/crate/mlux/latest/source/README.md) and [bat](https://github.com/sharkdp/bat). Pairs with our reload highlight: show what changed since the last commit, not only since the last reload.
4. **Text-mode Mermaid.** markdown-reader ships a text engine covering 18 diagram types beside its raster one, and mdfried offers a fast internal renderer with an optional accurate external `mermaid-cli`. A text or own-raster engine works inside a multiplexer and fits a no-dependency build. [markdown-reader](https://docs.rs/crate/markdown-tui-explorer/latest/source/README.md), [mdfried](https://github.com/benjajaja/mdfried)
5. **Maths as Unicode from a symbol table.** markview.nvim does it with 2,056 built-in symbol definitions and Unicode sub/superscripts, no external tool. markdown-reader defaults to the same and offers block maths as an image. [markview.nvim](https://github.com/OXY2DEV/markview.nvim)
6. **Reveal raw source for the block under the cursor.** markdown-reader (`i`), render-markdown.nvim ("anti-conceal"), markview.nvim (hybrid mode). Useful for a viewer that sits beside an editor. [render-markdown.nvim](https://github.com/MeanderingProgrammer/render-markdown.nvim)
7. **Link pickers.** mlux: `[N]o` opens the link on line N, `O` opens a URL picker. markdown-reader: `f` opens an anchor picker. md-tui: a link selection mode. [mlux](https://docs.rs/crate/mlux/latest/source/README.md)
8. **Section addressing from the command line.** mdless `-l` lists headings and `-s N[,N]` prints only those sections. Fits our `--print` and `ctl`. [mdless](https://github.com/ttscoff/mdless)
9. **Images sliced into rows** so a tall image scrolls in and out of view a row at a time, plus Kitty Unicode placeholders and shared-memory transmission. [mdfried changelog](https://raw.githubusercontent.com/benjajaja/mdfried/master/assets/docs/CHANGELOG.md)
10. **Link checking mode.** `--check-links` validates links without opening the viewer. [markdown-reader](https://docs.rs/crate/markdown-tui-explorer/latest/source/README.md)
11. **Pre-process a fenced block through an external command**, gated on the file being executable. Gets diagrams without bundling a renderer. [slides](https://github.com/maaslalani/slides)
12. **Session restore of open documents and scroll positions.** [markdown-reader](https://docs.rs/crate/markdown-tui-explorer/latest/source/README.md). Relates to our "coming back after a restart" item.
13. **Regex search with a full-screen match picker** (`:grep`). [mlux](https://docs.rs/crate/mlux/latest/source/README.md)
14. **Footnote and link placement options.** mdless shows footnotes after the paragraph that uses them, and offers `--links=inline|reference|paragraph`. [mdless](https://github.com/ttscoff/mdless)
15. **Export.** rich-cli `--export-html`; mlux PNG export. [rich-cli](https://github.com/Textualize/rich-cli)

## 5. Common complaints nobody solves

1. **Diagrams inside a multiplexer.** Every Mermaid implementation found depends on a graphics protocol or an external browser-based tool. markdown-reader states that when `$TMUX` is set "graphics are unconditionally disabled", and shows a placeholder for a partly visible diagram. glow's request (#342) is still open.
2. **Wide tables.** glow #531, glamour #144 ("Don't wrap tables"), glamour #109 (code in table cells); mdcat cannot wrap cells; markview.nvim calls its table wrapping limited. Only markdown-reader offers a way out (a modal). Nobody scrolls a table sideways in place.
3. **Streaming input.** glow #601 and #772 ask for piped input to render as it arrives. Still open. None of the tools read claims it.
4. **Width and reflow.** glow #878 (TUI ignores `-w`), #942 (auto-detect width), #1035 (wrap to screen width). glamour defaults to 80 columns.
5. **Wrong light/dark guess.** glow #1022 (`style: "auto"` always dark). presenterm 0.15.1 disabled the background query inside tmux. Palette-following, as we do, avoids the problem.
6. **Search.** Open on glow (#183, #323, #834) and frogmouth (#16) for years.
7. **Reference-style links shown as clutter.** glow #418, glamour #183, md-tui #215.
8. **Fidelity on nested structure.** glamour #56, #167, #79, #172, #314 (lists and block quotes), #122 (CommonMark compliance).
9. **Maths.** Either a Unicode approximation, or an image that needs a graphics terminal. markdown-reader keeps inline maths as Unicode even in image mode.
10. **Outside control.** frogmouth #44 asks for a callable refresh. No tool read exposes a control interface. We already do.
11. **Abandonment.** mdcat was archived 19 June 2026 and points to a fork. frogmouth's tracker shows a crash on a newer Python (#123) and a broken Homebrew build (#112) still open.

## 6. Maturity

Stars as shown on 19 December 2026. Release dates from the projects' release pages or changelogs.

| Tool | Stars | Latest release | Notes |
|---|---|---|---|
| glow | 28.5k | v3.1.0, 1 Dec 2026 | 189 open issues. v3.0.0 (11 Aug, year inferred as 2026) moved to Bubble Tea v2 with no UX change. v2.0.0 removed the stash. |
| glamour (glow's renderer) | 3.8k | not shown; glow 3.1.0 uses v2.1.0 | 101 open issues |
| mdcat | 2.4k | not shown | Archived 19 Jun 2026; maintained fork named in README |
| frogmouth | 3.3k | not shown (? 0.9.x, 2023) | 39 open issues |
| rich-cli | 3.8k | not shown | |
| mdless | 983 | not shown | |
| lowdown | n/a | man page dated 20 Sep 2026 | |
| termimad | 1.2k | README shows `0.20` (? likely stale) | Library |
| mdfried | 563 | 0.22.8, 13 Oct 2026 | Active; 1 open issue in the top 20 by reactions |
| md-tui | 577 | not shown | 5 open issues, newest 1 Oct 2026 |
| mlux | not checked | 2.4.0 | |
| markdown-reader | not checked | 1.36.0 | Very fast release cadence (1.34.x to 1.36 seen in one index) |
| presenterm | 9.0k | v0.16.1, 20 Feb 2026 | |
| slides | 11.7k | not shown | 49 open issues, 30 open PRs |
| lookatme | 2.3k | not shown | |
| render-markdown.nvim | 5.3k | not shown | |
| markview.nvim | 3.7k | not shown | |
| bat | 61.9k | not shown | Baseline only |

## 7. Unverified items

- Every `?` cell above.
- Issue lists were fetched sorted by thumbs-up reactions, but the pages show comment counts, not reaction counts. The order is the ranking; no reaction numbers are quoted.
- Closed md-tui issues for Mermaid (#76), footnotes (#162) and note/important markers (#65): closed state seen, outcome not read.
- mdfried "Watch Mode" (#30) is closed; the README does not mention a watch option.
- glamour's element list, emoji option and chroma highlighting are not stated in its README.
- rich's Markdown element coverage (tables, images) was not read from a primary source.
- frogmouth's local file browser and its last release date.
- Years for glow v3.0.0, v2.1.2 and presenterm v0.16.0 / v0.15.1 are inferred from release order; the pages show day and month only.
- `tmdp` and `bmd` (two more Rust viewers with Mermaid and maths) appeared in search results only and were not read.
- Whether the host terminal supports OSC 66 or OSC 8 was not tested; that is for a probe, not this research.

## 8. Sources

All accessed 19 December 2026.

- glow: https://github.com/charmbracelet/glow , https://github.com/charmbracelet/glow/releases , https://github.com/charmbracelet/glow/issues?q=is%3Aissue+is%3Aopen+sort%3Areactions-%2B1-desc
- glamour: https://github.com/charmbracelet/glamour , https://github.com/charmbracelet/glamour/issues?q=is%3Aissue+is%3Aopen+sort%3Areactions-%2B1-desc
- mdcat: https://github.com/swsnr/mdcat
- frogmouth: https://github.com/Textualize/frogmouth , https://github.com/Textualize/frogmouth/issues?q=is%3Aissue+is%3Aopen+sort%3Areactions-%2B1-desc (PyPI page did not load)
- rich-cli: https://github.com/Textualize/rich-cli
- mdless: https://github.com/ttscoff/mdless
- termimad: https://github.com/Canop/termimad
- lowdown: https://kristaps.bsd.lv/lowdown/lowdown.1.html
- mdfried: https://github.com/benjajaja/mdfried , https://raw.githubusercontent.com/benjajaja/mdfried/master/assets/docs/CHANGELOG.md , https://github.com/benjajaja/mdfried/issues?q=is%3Aissue+sort%3Areactions-%2B1-desc
- md-tui: https://github.com/henriklovhaug/md-tui , https://github.com/henriklovhaug/md-tui/issues , https://github.com/henriklovhaug/md-tui/issues?q=is%3Aissue+sort%3Areactions-%2B1-desc
- mlux: https://docs.rs/crate/mlux/latest/source/README.md (repo: https://github.com/saka1/mlux)
- markdown-reader: https://docs.rs/crate/markdown-tui-explorer/latest/source/README.md (repo: https://github.com/leboiko/markdown-reader)
- presenterm: https://github.com/mfontanini/presenterm , https://github.com/mfontanini/presenterm/releases
- slides: https://github.com/maaslalani/slides
- lookatme: https://github.com/d0c-s4vage/lookatme
- render-markdown.nvim: https://github.com/MeanderingProgrammer/render-markdown.nvim
- markview.nvim: https://github.com/OXY2DEV/markview.nvim
- bat: https://github.com/sharkdp/bat
- Kitty text sizing protocol: https://sw.kovidgoyal.net/kitty/text-sizing-protocol/
- Search results only (not read): https://docs.rs/crate/bmd/0.6.0 , https://docs.rs/crate/tmdp/0.1.3/source/README.md
