//! The one palette. Named terminal colours follow the user's terminal theme, and NO_COLOR
//! (https://no-color.org) turns colour off and keeps only bold, underline and reverse.

use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub title: Style,
    pub selected: Style,
    pub dim: Style,
    pub key: Style,
    pub error: Style,
    pub border: Style,
    pub folder: Style,
    pub heading: Style,
    pub table_head: Style,
    pub code: Style,
    pub link: Style,
    /// Whether code gets syntax colours.
    pub syntax: bool,
}

impl Theme {
    pub fn from_env() -> Self {
        match std::env::var_os("NO_COLOR") {
            Some(value) if !value.is_empty() => Self::plain(),
            _ => Self::colour(),
        }
    }

    pub fn colour() -> Self {
        Self {
            title: Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            selected: Style::new().add_modifier(Modifier::REVERSED),
            dim: Style::new().fg(Color::DarkGray),
            key: Style::new().fg(Color::Cyan),
            error: Style::new().fg(Color::Red),
            border: Style::new().fg(Color::DarkGray),
            folder: Style::new().fg(Color::Blue).add_modifier(Modifier::BOLD),
            heading: Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            table_head: Style::new().add_modifier(Modifier::BOLD),
            code: Style::new().fg(Color::Yellow),
            link: Style::new().fg(Color::Blue).add_modifier(Modifier::UNDERLINED),
            syntax: true,
        }
    }

    pub fn plain() -> Self {
        let bold = Style::new().add_modifier(Modifier::BOLD);
        Self {
            title: bold,
            selected: Style::new().add_modifier(Modifier::REVERSED),
            dim: Style::new(),
            key: bold,
            error: bold,
            border: Style::new(),
            folder: bold,
            heading: bold,
            table_head: bold,
            code: Style::new(),
            link: Style::new().add_modifier(Modifier::UNDERLINED),
            syntax: false,
        }
    }
}
