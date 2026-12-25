//! The tool without a terminal: real files, the real model and a TestBackend at 80x24.
// Each test binary uses only some of these methods.
#![allow(dead_code)]

use std::fs;

use fileboi::app::{self, Command, Message, Model};
use fileboi::theme::Theme;
use fileboi::{document, files, ui};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyEvent;
use tempfile::TempDir;

#[derive(Debug)]
pub struct Tool {
    pub model: Model,
    /// Deleted when this is dropped.
    files: TempDir,
}

impl Tool {
    /// A folder named `work` with these entries. A name that ends in a slash is a folder, and a
    /// file in tests/files/ with the same name gives the contents.
    pub fn with_files(names: &[&str]) -> Self {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("work");
        fs::create_dir(&dir).unwrap();
        for name in names {
            if name.ends_with('/') {
                fs::create_dir(dir.join(name)).unwrap();
            } else {
                let source = format!("{}/tests/files/{name}", env!("CARGO_MANIFEST_DIR"));
                fs::write(dir.join(name), fs::read(source).unwrap_or_default()).unwrap();
            }
        }
        let mut tool = Self {
            model: Model::new(dir.clone(), Theme::plain()),
            files: root,
        };
        tool.run(Command::List(dir));
        tool
    }

    pub fn press(&mut self, key: KeyEvent) {
        if let Some(message) = app::message_for(&self.model, key) {
            self.send(message);
        }
    }

    pub fn send(&mut self, message: Message) {
        let command = app::update(&mut self.model, message);
        self.run(command);
    }

    fn run(&mut self, command: Command) {
        match command {
            Command::List(dir) => {
                let result = files::listing(&dir).map_err(|e| e.to_string());
                self.send(Message::Listed(dir, result));
            }
            Command::Load(path) => {
                let result = document::load(&path, &self.model.theme).map_err(|e| e.to_string());
                self.send(Message::Loaded(path, result));
            }
            Command::None | Command::Edit(_) | Command::Quit => {}
        }
    }

    /// The screen, with the temporary folder's random name replaced.
    pub fn screen(&self) -> String {
        let root = self.files.path().display().to_string();
        let blank = " ".repeat(root.len() - "/tmp".len());
        self.draw(80, 24)
            .lines()
            .map(|line| match line.split_once(&root) {
                Some((before, after)) => {
                    let after = after.trim_end_matches('"');
                    format!("{before}/tmp{after}{blank}\"\n")
                }
                None => format!("{line}\n"),
            })
            .collect()
    }

    pub fn draw(&self, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| ui::view(frame, &self.model)).unwrap();
        terminal.backend().to_string()
    }
}
