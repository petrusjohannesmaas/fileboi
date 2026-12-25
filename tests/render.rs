//! Screen snapshots at 80x24 through ratatui's TestBackend. `make snapshots` writes them, and
//! a changed screen fails the test until the new snapshot is reviewed and committed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::Tool;
use fileboi::app::Message;

fn tool() -> Tool {
    Tool::with_files(&["docs/", "notes.md", "table.md"])
}

#[test]
fn a_folder_with_a_markdown_preview() {
    let mut tool = tool();
    tool.send(Message::Down);
    insta::assert_snapshot!(tool.screen());
}

#[test]
fn a_table_with_cut_cells() {
    let mut tool = tool();
    tool.send(Message::Bottom);
    tool.send(Message::Open);
    insta::assert_snapshot!(tool.screen());
}

#[test]
fn a_table_with_wrapped_cells() {
    let mut tool = tool();
    tool.send(Message::Bottom);
    tool.send(Message::Open);
    tool.send(Message::ToggleTables);
    insta::assert_snapshot!(tool.screen());
}

#[test]
fn the_help_dialog() {
    let mut tool = tool();
    tool.send(Message::ToggleHelp);
    insta::assert_snapshot!(tool.screen());
}

#[test]
fn small_and_odd_screens_draw_without_a_crash() {
    let mut tool = tool();
    tool.send(Message::Bottom);
    for width in 1..90 {
        for height in [1, 2, 3, 5, 24] {
            tool.send(Message::Resized(width, height));
            tool.draw(width, height);
            tool.send(Message::Open);
            tool.draw(width, height);
            tool.send(Message::Back);
        }
    }
}
