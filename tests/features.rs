//! Runs the Gherkin scenarios in features/ against the model, drawn on a TestBackend. The
//! files are real ones in a temporary folder, and commands run at once instead of on a thread.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use cucumber::{World, given, then, when};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use common::Tool;

#[derive(Debug, Default, World)]
struct Screen {
    tool: Option<Tool>,
}

impl Screen {
    fn tool(&mut self) -> &mut Tool {
        self.tool.as_mut().unwrap()
    }
}

#[given(expr = "a folder with {string}")]
fn folder(screen: &mut Screen, names: String) {
    screen.tool = Some(Tool::with_files(&names.split(", ").collect::<Vec<_>>()));
}

#[when(expr = "I press {string}")]
fn press(screen: &mut Screen, key: String) {
    let code = match key.as_str() {
        "Esc" => KeyCode::Esc,
        "Enter" => KeyCode::Enter,
        single => KeyCode::Char(single.chars().next().unwrap()),
    };
    screen.tool().press(KeyEvent::from(code));
}

#[then(expr = "the selected entry is {string}")]
fn selected(screen: &mut Screen, name: String) {
    assert_eq!(screen.tool().model.selected_entry().unwrap().name, name);
}

#[then(expr = "the screen shows {string}")]
fn shows(screen: &mut Screen, text: String) {
    let screen = screen.tool().screen();
    assert!(screen.contains(&text), "{text:?} is not on the screen:\n{screen}");
}

#[then(expr = "the screen does not show {string}")]
fn does_not_show(screen: &mut Screen, text: String) {
    let screen = screen.tool().screen();
    assert!(!screen.contains(&text), "{text:?} is on the screen:\n{screen}");
}

fn main() {
    futures::executor::block_on(Screen::cucumber().fail_on_skipped().run_and_exit("features"));
}
