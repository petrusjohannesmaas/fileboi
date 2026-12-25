# AGENTS.md

fileboi is a terminal file explorer that renders markdown. It is written in Rust with ratatui and builds to one static binary. `README.md` says how to use it.

## Versions

- Rust 1.101.0, pinned in `rust-toolchain.toml` with the `x86_64-unknown-linux-musl` target.
- One release line per crate in `Cargo.toml`, with the exact versions in `Cargo.lock`.
- For a crate's API, read its source and doc comments at the locked version in `~/.cargo/registry/src/*/<crate>-<version>/`, not memory.

## This tool

- **It only reads.** No key and no subcommand changes a file. `e` starts the user's editor (`$VISUAL`, `$EDITOR`, then `hx`).
- **Tables are cut by default.** A long cell ends in an ellipsis, and `t` or `--wrap-tables` wraps it. A table with too many columns for the pane becomes a list of records (`src/table.rs`).
- **Measure by screen width.** Use the functions in `src/text.rs`, never `len()` or `chars().count()`, or borders stop lining up at emoji and CJK text.
- **File text goes through `text::clean`** before it is drawn or printed, so a file cannot send escape codes to the terminal.
- **`src/panes.rs` owns the screen areas.** `ui` draws in them and `app` reads the document's size from them.
- **Syntax colours use the pure-Rust regex engine** of syntect and two-face, because the default one is C and breaks the musl build.
- **Code colours** come from bat's "ansi" theme, which names terminal colours, so they follow the terminal's palette.

## Rules

- **The Elm pattern.** Keys become a `Message` in `message_for`, `update` changes the `Model` and returns a `Command`, and `view` draws the model. `update` and `view` never touch the terminal or the disk. The event loop in `main.rs` runs commands.
- **Slow work runs on a thread.** Spawn a `std::thread` and send the result back over the channel as a `Message`. There is no async runtime.
- **Use `ratatui::crossterm`.** Never add crossterm as its own dependency.
- **Every action is also a subcommand.** It takes `--json` for output and `--yes` where the TUI would ask, and never prompts.
- **UX rules.**
  - The key bar stays on screen. `?` opens help, `q` and `Esc` close or quit, and Ctrl-C always quits.
  - Arrow keys and `hjkl` both move.
  - The layout fits 80×24.
  - Errors go to the status line.
  - A destructive action asks in a dialog first.
  - Colours come from `theme.rs` only, and `NO_COLOR` must still work.
- **Tests.**
  - A new screen behaviour gets a Gherkin scenario in `features/`.
  - A screen change gets new snapshots, reviewed with `git diff` before you commit them.
  - A new subcommand gets an `assert_cmd` test in `tests/cli.rs`.
- **Code style.** No `unwrap` or `expect` outside tests, and no `unsafe`. Use `thiserror` in the library and `anyhow` only in `main.rs`.

## Commands

```bash
make lint && make test
make deny         # after a dependency change
make snapshots    # after a screen change, then review git diff
make bundle       # a static build in ~/bundles/fileboi/
```
