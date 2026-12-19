# Contributing

Thanks for looking. Issues and pull requests are welcome.

## Ground rules

- **No third-party crates.** The crate uses the Rust standard library only. If a change seems to need a dependency, open an issue first and say why.
- **Documents are untrusted.** Nothing a document says may fetch from the network, read a file outside its folder, write a file, or run a command. See [SECURITY.md](SECURITY.md).
- **`unsafe` stays in `src/tty.rs`**, with a comment on each block saying why it is sound.

## Working on it

```sh
cargo build --release
cargo test
cargo fmt
```

Unit tests cover the parser, layout, diff, edits, fetch rules and export. For anything on screen, run it in a Rex pane:

```sh
rex do markdown_preview file=$PWD/demo/demo.md focus=false
trext ctl status          # ask the running viewer what it shows
rex capture -b <pane>     # read the pane as text
```

A running viewer keeps the binary it started with: after a rebuild, `trext ctl quit` and open it again.

`docs/probes/` holds small scripts that ask a terminal what it supports. Run one in a pane before relying on a terminal feature.

## Pull requests

- Say what you changed and how you checked it.
- Add a test when the change is in the parser, layout, diff, edit, fetch or export code.
- Keep the README's key list and the agent guide in `skill/SKILL.md` in step with the behaviour.
