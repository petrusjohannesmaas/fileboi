//! The model and the pure update function (the Elm pattern). Keys become messages, `update`
//! changes the model and returns a command, and the event loop in main.rs runs the command.
//! Nothing here touches the terminal or the disk, so tests drive it directly.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::document::Document;
use crate::files::{Entry, Listing};
use crate::page::{self, Page};
use crate::panes::Panes;
use crate::table::TableMode;
use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Browse,
    /// Typing a filter for the names in the folder.
    Filter,
    /// One file on the whole screen.
    Reader,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Up,
    Down,
    PageUp,
    PageDown,
    Top,
    Bottom,
    ScrollUp,
    ScrollDown,
    Open,
    Back,
    Close,
    ToggleHidden,
    ToggleTables,
    ToggleHelp,
    StartFilter,
    FilterKey(char),
    FilterBackspace,
    FilterDone,
    FilterClear,
    Edit,
    Refresh,
    Resized(u16, u16),
    Listed(PathBuf, Result<Listing, String>),
    Loaded(PathBuf, Result<Document, String>),
    Quit,
}

/// What the event loop does after an update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    None,
    List(PathBuf),
    Load(PathBuf),
    Edit(PathBuf),
    Quit,
}

#[derive(Debug)]
pub struct Model {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub parent: Vec<Entry>,
    /// The place of the selection among the visible entries.
    pub selected: usize,
    pub mode: Mode,
    pub help: bool,
    pub filter: String,
    pub show_hidden: bool,
    pub tables: TableMode,
    pub document: Option<Document>,
    pub page: Page,
    pub scroll: usize,
    pub size: (u16, u16),
    pub status: Option<String>,
    pub theme: Theme,
    /// The folder we asked for and have not seen yet.
    wanted: Option<PathBuf>,
    /// The name last selected in each folder, to come back to.
    remembered: HashMap<PathBuf, String>,
    /// Started on a file, so closing the reader closes the tool.
    opened_on_file: bool,
}

impl Model {
    pub fn new(dir: PathBuf, theme: Theme) -> Self {
        Self {
            wanted: Some(dir.clone()),
            dir,
            entries: Vec::new(),
            parent: Vec::new(),
            selected: 0,
            mode: Mode::Browse,
            help: false,
            filter: String::new(),
            show_hidden: false,
            tables: TableMode::default(),
            document: None,
            page: Page::default(),
            scroll: 0,
            size: (80, 24),
            status: None,
            theme,
            remembered: HashMap::new(),
            opened_on_file: false,
        }
    }

    /// Start in the reader, on one file.
    pub fn reading(file: &Path, theme: Theme) -> Self {
        let dir = file.parent().unwrap_or(Path::new("/")).to_path_buf();
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut model = Self::new(dir.clone(), theme);
        model.show_hidden = name.starts_with('.');
        model.remembered.insert(dir, name);
        model.mode = Mode::Reader;
        model.opened_on_file = true;
        model
    }

    /// The entries that pass the hidden files setting and the filter.
    pub fn visible(&self) -> Vec<&Entry> {
        let filter = self.filter.to_lowercase();
        self.entries
            .iter()
            .filter(|e| self.show_hidden || !e.is_hidden())
            .filter(|e| e.name.to_lowercase().contains(&filter))
            .collect()
    }

    pub fn selected_entry(&self) -> Option<&Entry> {
        self.visible().get(self.selected).copied()
    }

    /// Whether an answer from a background thread is on its way.
    pub fn is_waiting(&self) -> bool {
        self.wanted.is_some() || (self.document.is_none() && self.status.is_none() && self.selected_entry().is_some())
    }

    pub fn last_scroll(&self) -> usize {
        let height = Panes::new(self.size, self.mode).document.height as usize;
        self.page.lines.len().saturating_sub(height)
    }

    fn select(&mut self, name: Option<&str>) {
        let visible = self.visible();
        let found = name.and_then(|name| visible.iter().position(|e| e.name == name));
        self.selected = found.unwrap_or_else(|| self.selected.min(visible.len().saturating_sub(1)));
    }

    fn go(&mut self, dir: PathBuf) -> Command {
        self.wanted = Some(dir.clone());
        Command::List(dir)
    }

    /// Load the selected entry when the screen does not show it already.
    fn show_selected(&mut self) -> Command {
        let path = self.selected_entry().map(|e| e.path.clone());
        if path.is_some() && path.as_deref() == self.document.as_ref().map(|d| d.path.as_path()) {
            return Command::None;
        }
        self.document = None;
        self.page = Page::default();
        self.scroll = 0;
        self.status = None;
        path.map_or(Command::None, Command::Load)
    }

    fn move_to(&mut self, index: usize) -> Command {
        self.selected = index.min(self.visible().len().saturating_sub(1));
        self.show_selected()
    }

    /// Lay the document out again and keep the same text at the top of the screen.
    fn lay_out(&mut self) {
        let Some(document) = &self.document else { return };
        let old = &self.page.starts;
        let part = old.partition_point(|&start| start <= self.scroll).saturating_sub(1);
        let into = self.scroll - old.get(part).copied().unwrap_or(0).min(self.scroll);
        let options = page::Options {
            width: Panes::new(self.size, self.mode).document.width as usize,
            tables: self.tables,
            numbers: true,
        };
        self.page = page::layout(document, options, &self.theme);
        let starts = &self.page.starts;
        let start = starts.get(part).copied().unwrap_or(0);
        let next = starts.get(part + 1).copied().unwrap_or(self.page.lines.len());
        self.scroll = (start + into).min(next.saturating_sub(1)).min(self.last_scroll());
    }

    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.lay_out();
    }

    fn scroll_by(&mut self, lines: isize) {
        self.scroll = self.scroll.saturating_add_signed(lines).min(self.last_scroll());
    }
}

/// The message for a key, given what the screen shows. Arrow keys and hjkl both move.
pub fn message_for(model: &Model, key: KeyEvent) -> Option<Message> {
    if key.kind != KeyEventKind::Press {
        return None;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return match key.code {
            KeyCode::Char('c') => Some(Message::Quit),
            KeyCode::Char('d') if model.mode != Mode::Filter => Some(Message::PageDown),
            KeyCode::Char('u') if model.mode != Mode::Filter => Some(Message::PageUp),
            _ => None,
        };
    }
    if model.help {
        return match key.code {
            KeyCode::Char('?' | 'q') | KeyCode::Esc => Some(Message::ToggleHelp),
            _ => None,
        };
    }
    if model.mode == Mode::Filter {
        return match key.code {
            KeyCode::Enter => Some(Message::FilterDone),
            KeyCode::Esc => Some(Message::FilterClear),
            KeyCode::Backspace => Some(Message::FilterBackspace),
            KeyCode::Up => Some(Message::Up),
            KeyCode::Down => Some(Message::Down),
            KeyCode::Char(c) => Some(Message::FilterKey(c)),
            _ => None,
        };
    }
    let shared = match key.code {
        KeyCode::Up | KeyCode::Char('k') => Some(Message::Up),
        KeyCode::Down | KeyCode::Char('j') => Some(Message::Down),
        KeyCode::PageUp | KeyCode::Char('b') => Some(Message::PageUp),
        KeyCode::PageDown | KeyCode::Char(' ') => Some(Message::PageDown),
        KeyCode::Home | KeyCode::Char('g') => Some(Message::Top),
        KeyCode::End | KeyCode::Char('G') => Some(Message::Bottom),
        KeyCode::Left | KeyCode::Char('h') => Some(Message::Back),
        KeyCode::Char('t') => Some(Message::ToggleTables),
        KeyCode::Char('e') => Some(Message::Edit),
        KeyCode::Char('r') => Some(Message::Refresh),
        KeyCode::Char('?') => Some(Message::ToggleHelp),
        KeyCode::Char('q') => Some(Message::Close),
        _ => None,
    };
    if shared.is_some() || model.mode == Mode::Reader {
        return shared.or((key.code == KeyCode::Esc).then_some(Message::Close));
    }
    match key.code {
        KeyCode::Right | KeyCode::Enter | KeyCode::Char('l') => Some(Message::Open),
        KeyCode::Char('J') => Some(Message::ScrollDown),
        KeyCode::Char('K') => Some(Message::ScrollUp),
        KeyCode::Char('.') => Some(Message::ToggleHidden),
        KeyCode::Char('/') => Some(Message::StartFilter),
        KeyCode::Esc if !model.filter.is_empty() => Some(Message::FilterClear),
        KeyCode::Esc => Some(Message::Close),
        _ => None,
    }
}

pub fn update(model: &mut Model, message: Message) -> Command {
    let reading = model.mode == Mode::Reader;
    let panes = Panes::new(model.size, model.mode);
    // A page keeps one line of the last one on screen.
    let page = (panes.document.height as usize).saturating_sub(1).max(1);
    match message {
        Message::Up if reading => model.scroll_by(-1),
        Message::Down if reading => model.scroll_by(1),
        Message::PageUp if reading => model.scroll_by(-(page as isize)),
        Message::PageDown if reading => model.scroll_by(page as isize),
        Message::Top if reading => model.scroll = 0,
        Message::Bottom if reading => model.scroll = model.last_scroll(),
        Message::Up => return model.move_to(model.selected.saturating_sub(1)),
        Message::Down => return model.move_to(model.selected + 1),
        Message::PageUp => return model.move_to(model.selected.saturating_sub(page)),
        Message::PageDown => return model.move_to(model.selected + page),
        Message::Top => return model.move_to(0),
        Message::Bottom => return model.move_to(usize::MAX),
        Message::ScrollUp => model.scroll_by(-3),
        Message::ScrollDown => model.scroll_by(3),
        Message::Open => {
            if let Some(entry) = model.selected_entry() {
                if entry.is_dir {
                    let path = entry.path.clone();
                    return model.go(path);
                }
                model.set_mode(Mode::Reader);
            }
        }
        Message::Back if reading => {
            model.opened_on_file = false;
            model.set_mode(Mode::Browse);
        }
        Message::Back => {
            if let Some(parent) = model.dir.parent().map(Path::to_path_buf) {
                return model.go(parent);
            }
        }
        Message::Close if reading && !model.opened_on_file => model.set_mode(Mode::Browse),
        Message::Close | Message::Quit => return Command::Quit,
        Message::ToggleHidden => {
            let name = model.selected_entry().map(|e| e.name.clone());
            model.show_hidden = !model.show_hidden;
            model.select(name.as_deref());
            return model.show_selected();
        }
        Message::ToggleTables => {
            model.tables = match model.tables {
                TableMode::Cut => TableMode::Wrap,
                TableMode::Wrap => TableMode::Cut,
            };
            model.lay_out();
        }
        Message::ToggleHelp => model.help = !model.help,
        Message::StartFilter => model.mode = Mode::Filter,
        Message::FilterDone => model.mode = Mode::Browse,
        Message::FilterKey(_) | Message::FilterBackspace | Message::FilterClear => {
            let name = model.selected_entry().map(|e| e.name.clone());
            match message {
                Message::FilterKey(c) => model.filter.push(c),
                Message::FilterBackspace => {
                    model.filter.pop();
                }
                _ => {
                    model.filter.clear();
                    model.mode = Mode::Browse;
                }
            }
            model.select(name.as_deref());
            return model.show_selected();
        }
        Message::Edit => match model.selected_entry() {
            Some(entry) if !entry.is_dir => return Command::Edit(entry.path.clone()),
            Some(_) => model.status = Some("That is a folder. Press l to open it.".to_owned()),
            None => {}
        },
        Message::Refresh => {
            model.status = None;
            let dir = model.dir.clone();
            return model.go(dir);
        }
        Message::Resized(width, height) => {
            model.size = (width, height);
            model.lay_out();
        }
        Message::Listed(dir, result) => return listed(model, dir, result),
        Message::Loaded(path, result) => {
            // A slow load can finish after the selection has moved on.
            if model.selected_entry().map(|e| &e.path) == Some(&path) {
                match result {
                    Ok(document) => {
                        model.document = Some(document);
                        model.lay_out();
                    }
                    Err(error) => {
                        model.document = None;
                        model.page = Page::default();
                        model.status = Some(error);
                    }
                }
            }
        }
    }
    Command::None
}

fn listed(model: &mut Model, dir: PathBuf, result: Result<Listing, String>) -> Command {
    if model.wanted.as_ref() != Some(&dir) {
        return Command::None;
    }
    model.wanted = None;
    let listing = match result {
        Ok(listing) => listing,
        Err(error) => {
            model.status = Some(error);
            return Command::None;
        }
    };
    let before = model.selected_entry().map(|e| (e.name.clone(), e.path.clone()));
    let mut name = None;
    if dir == model.dir {
        name = before.as_ref().map(|(name, _)| name.clone());
    } else {
        if let Some((name, _)) = &before {
            model.remembered.insert(model.dir.clone(), name.clone());
        }
        // Going up selects the folder we came from.
        if model.dir.parent() == Some(&dir)
            && let Some(came_from) = model.dir.file_name()
        {
            model
                .remembered
                .insert(dir.clone(), came_from.to_string_lossy().into_owned());
        }
        model.filter.clear();
        model.selected = 0;
    }
    let name = name.or_else(|| model.remembered.get(&dir).cloned());
    model.dir = dir;
    model.entries = listing.entries;
    model.parent = listing.parent;
    // A hidden folder we came from has to stay visible to be selected.
    if name.as_ref().is_some_and(|n| n.starts_with('.')) {
        model.show_hidden = true;
    }
    model.select(name.as_deref());
    let selected = model.selected_entry().map(|e| (e.name.clone(), e.path.clone()));
    if model.mode == Mode::Reader && before.is_some() && before != selected {
        model.set_mode(Mode::Browse);
        model.status = Some("The file is gone.".to_owned());
        return selected.map_or(Command::None, |(_, path)| Command::Load(path));
    }
    if before == selected {
        // A refresh loads the same file again and keeps the place in it.
        return selected.map_or(Command::None, |(_, path)| Command::Load(path));
    }
    model.show_selected()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Body;
    use crate::markdown;

    fn entry(dir: &str, name: &str) -> Entry {
        let is_dir = name.ends_with('/');
        let name = name.trim_end_matches('/');
        Entry {
            name: name.to_owned(),
            path: Path::new(dir).join(name),
            is_dir,
            bytes: 1,
        }
    }

    fn list(model: &mut Model, dir: &str, names: &[&str]) -> Command {
        let listing = Listing {
            entries: names.iter().map(|n| entry(dir, n)).collect(),
            parent: Vec::new(),
        };
        update(model, Message::Listed(dir.into(), Ok(listing)))
    }

    fn load(model: &mut Model, path: &str, source: &str) {
        let document = Document {
            path: path.into(),
            body: Body::Markdown(markdown::parse(source, &Theme::plain())),
            truncated: false,
        };
        update(model, Message::Loaded(path.into(), Ok(document)));
    }

    fn model(names: &[&str]) -> Model {
        let mut model = Model::new("/srv".into(), Theme::plain());
        list(&mut model, "/srv", names);
        model
    }

    fn press(model: &mut Model, code: KeyCode) -> Command {
        message_for(model, KeyEvent::from(code)).map_or(Command::None, |m| update(model, m))
    }

    fn name(model: &Model) -> &str {
        model.selected_entry().map_or("", |e| e.name.as_str())
    }

    const LONG: &str = "one\n\ntwo\n\n| A | B |\n|---|---|\n| a very long cell that cannot fit on one line of the pane at all | b |\n\nafter\n";

    #[test]
    fn moving_loads_the_selected_entry_and_stops_at_the_ends() {
        let mut m = model(&["a.md", "b.md"]);
        assert_eq!(press(&mut m, KeyCode::Char('j')), Command::Load("/srv/b.md".into()));
        press(&mut m, KeyCode::Down);
        assert_eq!(name(&m), "b.md");
        press(&mut m, KeyCode::Up);
        press(&mut m, KeyCode::Char('k'));
        assert_eq!(name(&m), "a.md");
    }

    #[test]
    fn going_up_selects_the_folder_we_came_from_and_back_down_the_old_place() {
        let mut m = model(&["x.md", "y.md"]);
        press(&mut m, KeyCode::Down);
        assert_eq!(press(&mut m, KeyCode::Char('h')), Command::List("/".into()));
        list(&mut m, "/", &["etc/", "srv/"]);
        assert_eq!(name(&m), "srv");
        assert_eq!(press(&mut m, KeyCode::Char('l')), Command::List("/srv".into()));
        list(&mut m, "/srv", &["x.md", "y.md"]);
        assert_eq!(name(&m), "y.md");
    }

    #[test]
    fn a_folder_that_cannot_open_leaves_us_where_we_are() {
        let mut m = model(&["root/"]);
        press(&mut m, KeyCode::Enter);
        update(
            &mut m,
            Message::Listed("/srv/root".into(), Err("cannot read it".into())),
        );
        assert_eq!(m.dir, Path::new("/srv"));
        assert_eq!(m.status.as_deref(), Some("cannot read it"));
        assert!(!m.is_waiting());
    }

    #[test]
    fn late_answers_are_ignored() {
        let mut m = model(&["a.md", "b.md"]);
        press(&mut m, KeyCode::Down);
        load(&mut m, "/srv/a.md", "old");
        assert!(m.document.is_none());
        list(&mut m, "/other", &["c.md"]);
        assert_eq!(m.dir, Path::new("/srv"));
    }

    #[test]
    fn hidden_files_show_on_request_and_keep_the_selection() {
        let mut m = model(&[".env", "a.md", "b.md"]);
        press(&mut m, KeyCode::Down);
        press(&mut m, KeyCode::Char('.'));
        assert_eq!((m.visible().len(), name(&m)), (3, "b.md"));
    }

    #[test]
    fn typing_a_filter_narrows_the_list_and_letters_are_not_shortcuts() {
        let mut m = model(&["README.md", "queue.md", "q.txt"]);
        for key in ['/', 'q', 'U'] {
            press(&mut m, KeyCode::Char(key));
        }
        assert_eq!((m.visible().len(), name(&m)), (1, "queue.md"));
        press(&mut m, KeyCode::Enter);
        assert_eq!(m.mode, Mode::Browse);
        assert_eq!(press(&mut m, KeyCode::Esc), Command::Load("/srv/queue.md".into()));
        assert_eq!(m.visible().len(), 3, "Esc clears the filter before it quits");
        assert_eq!(press(&mut m, KeyCode::Esc), Command::Quit);
    }

    #[test]
    fn the_reader_scrolls_and_q_goes_back_to_the_folder() {
        let mut m = model(&["a.md"]);
        load(&mut m, "/srv/a.md", &"line\n\n".repeat(100));
        press(&mut m, KeyCode::Enter);
        assert_eq!(m.mode, Mode::Reader);
        press(&mut m, KeyCode::Char('G'));
        assert_eq!(m.scroll, m.last_scroll());
        press(&mut m, KeyCode::Down);
        assert_eq!(m.scroll, m.last_scroll(), "no scrolling past the end");
        assert_eq!(press(&mut m, KeyCode::Char('q')), Command::None);
        assert_eq!(m.mode, Mode::Browse);
    }

    #[test]
    fn started_on_a_file_q_quits_and_h_opens_its_folder() {
        let mut m = Model::reading(Path::new("/srv/.notes.md"), Theme::plain());
        list(&mut m, "/srv", &["z.md", ".notes.md"]);
        assert_eq!(name(&m), ".notes.md");
        assert_eq!(press(&mut m, KeyCode::Char('q')), Command::Quit);
        press(&mut m, KeyCode::Char('h'));
        assert_eq!(m.mode, Mode::Browse);
    }

    #[test]
    fn t_shows_the_cut_cells_and_keeps_the_place() {
        let mut m = model(&["a.md"]);
        load(&mut m, "/srv/a.md", LONG);
        assert!(m.page.cut);
        m.size = (80, 6);
        m.scroll = 4;
        press(&mut m, KeyCode::Char('t'));
        assert!(!m.page.cut);
        assert_eq!(m.scroll, 4);
        assert!(m.page.lines.iter().any(|l| l.to_string().contains("at all")));
    }

    #[test]
    fn t_in_a_long_table_stays_on_the_same_row() {
        let row = |n| format!("| row{n} | {} |\n", "many words that need a second line ".repeat(4));
        let table: String = (0..60).map(row).collect();
        let mut m = model(&["a.md"]);
        load(&mut m, "/srv/a.md", &format!("| A | B |\n|---|---|\n{table}"));
        m.scroll = 33;
        let top = |m: &Model| m.page.lines[m.scroll].to_string();
        assert!(top(&m).contains("row30"));
        for _ in 0..2 {
            press(&mut m, KeyCode::Char('t'));
            assert!(top(&m).contains("row30"), "{}", top(&m));
        }
    }

    #[test]
    fn a_refresh_keeps_the_place_in_the_file() {
        let mut m = model(&["a.md"]);
        load(&mut m, "/srv/a.md", &"line\n\n".repeat(100));
        m.scroll = 30;
        assert_eq!(press(&mut m, KeyCode::Char('r')), Command::List("/srv".into()));
        assert_eq!(list(&mut m, "/srv", &["a.md"]), Command::Load("/srv/a.md".into()));
        load(&mut m, "/srv/a.md", &"line\n\n".repeat(100));
        assert_eq!(m.scroll, 30);
    }

    #[test]
    fn a_file_that_vanished_closes_the_reader() {
        let mut m = model(&["a.md", "b.md"]);
        press(&mut m, KeyCode::Enter);
        press(&mut m, KeyCode::Char('r'));
        assert_eq!(list(&mut m, "/srv", &["b.md"]), Command::Load("/srv/b.md".into()));
        assert_eq!(m.mode, Mode::Browse);
    }

    #[test]
    fn only_files_open_in_the_editor() {
        let mut m = model(&["docs/", "a.md"]);
        assert_eq!(press(&mut m, KeyCode::Char('e')), Command::None);
        assert!(m.status.is_some());
        press(&mut m, KeyCode::Down);
        assert_eq!(press(&mut m, KeyCode::Char('e')), Command::Edit("/srv/a.md".into()));
    }

    #[test]
    fn ctrl_c_always_quits_and_q_closes_help_first() {
        let mut m = model(&[]);
        press(&mut m, KeyCode::Char('?'));
        assert_eq!(press(&mut m, KeyCode::Char('q')), Command::None);
        assert!(!m.help);
        for mode in [Mode::Browse, Mode::Filter, Mode::Reader] {
            m.mode = mode;
            let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
            assert_eq!(message_for(&m, ctrl_c), Some(Message::Quit));
        }
    }
}
