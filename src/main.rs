//! The command line. With no subcommand the TUI opens. `list` and `cat` print the same things
//! without it, with --json for scripts and agents.

use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Context, bail};
use clap::{Parser, Subcommand, ValueEnum};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event};
use ratatui::crossterm::terminal;

use fileboi::app::{self, Command as AppCommand, Message, Model};
use fileboi::document;
use fileboi::files;
use fileboi::page::{self, Options};
use fileboi::table::TableMode;
use fileboi::theme::Theme;
use fileboi::{ansi, ui};

#[derive(Parser)]
#[command(
    version,
    about = "Browse files in the terminal and read markdown with its tables intact"
)]
struct Cli {
    /// The folder to browse, or a file to read
    #[arg(default_value = ".")]
    path: PathBuf,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Print a file as the reader shows it
    Cat {
        file: PathBuf,
        /// The width to lay it out for. The default is the terminal's width, or 80
        #[arg(long)]
        width: Option<u16>,
        /// Wrap long table cells instead of cutting them
        #[arg(long)]
        wrap_tables: bool,
        /// When to use colour
        #[arg(long, value_enum, default_value_t = When::Auto)]
        color: When,
        /// Print JSON with the plain lines
        #[arg(long)]
        json: bool,
    },
    /// List a folder, folders first
    List {
        #[arg(default_value = ".")]
        dir: PathBuf,
        /// Include hidden files
        #[arg(long)]
        all: bool,
        /// Print JSON
        #[arg(long)]
        json: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum When {
    Auto,
    Always,
    Never,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        None => run_tui(&cli.path),
        Some(Command::Cat {
            file,
            width,
            wrap_tables,
            color,
            json,
        }) => {
            let tables = if wrap_tables { TableMode::Wrap } else { TableMode::Cut };
            cat(&file, width, tables, color, json)
        }
        Some(Command::List { dir, all, json }) => list(&dir, all, json),
    }
}

fn cat(file: &Path, width: Option<u16>, tables: TableMode, color: When, json: bool) -> anyhow::Result<()> {
    let is_terminal = io::stdout().is_terminal();
    let theme = match color {
        When::Always => Theme::colour(),
        When::Auto if is_terminal && !json => Theme::from_env(),
        _ => Theme::plain(),
    };
    let codes = !json && (color == When::Always || (color == When::Auto && is_terminal));
    let document = document::load(file, &theme)?;
    let width = width
        .or_else(|| terminal::size().ok().filter(|_| is_terminal).map(|(w, _)| w))
        .unwrap_or(80);
    let options = Options {
        width: width.into(),
        tables,
        // Piped code stays clean, as bat does it.
        numbers: is_terminal,
    };
    let page = page::layout(&document, options, &theme);
    let mut out = String::new();
    if json {
        let lines: Vec<String> = page.lines.iter().map(ToString::to_string).collect();
        let value = serde_json::json!({
            "path": file.to_string_lossy(),
            "kind": document.body.kind(),
            "truncated": document.truncated,
            "cells_cut": page.cut,
            "lines": lines,
        });
        out = serde_json::to_string_pretty(&value)? + "\n";
    } else {
        for line in &page.lines {
            out += &if codes { ansi::line(line) } else { line.to_string() };
            out.push('\n');
        }
    }
    print(&out)
}

fn list(dir: &Path, all: bool, json: bool) -> anyhow::Result<()> {
    let mut entries = files::list(dir)?;
    entries.retain(|e| all || !e.is_hidden());
    let mut out = String::new();
    if json {
        out = serde_json::to_string_pretty(&entries)? + "\n";
    } else {
        for entry in &entries {
            let (size, slash) = if entry.is_dir {
                ("-".to_owned(), "/")
            } else {
                (files::human_bytes(entry.bytes), "")
            };
            out += &format!("{size:>12}  {}{slash}\n", fileboi::text::clean(&entry.name));
        }
    }
    print(&out)
}

/// Print, and end quietly when the reader has gone, as in `fileboi cat README.md | head`.
fn print(text: &str) -> anyhow::Result<()> {
    match io::stdout().lock().write_all(text.as_bytes()) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => Ok(result?),
    }
}

fn run_tui(path: &Path) -> anyhow::Result<()> {
    let path = path
        .canonicalize()
        .with_context(|| format!("cannot open {}", path.display()))?;
    if !io::stdout().is_terminal() {
        bail!("the explorer needs a terminal. For a pipe, use fileboi cat or fileboi list");
    }
    let theme = Theme::from_env();
    let model = if path.is_dir() {
        Model::new(path, theme)
    } else {
        Model::reading(&path, theme)
    };
    // init() also installs a panic hook that restores the terminal before the message prints.
    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal, model);
    ratatui::restore();
    result
}

/// A thread for slow work, so the screen stays live. When requests pile up it answers only the
/// newest, so holding down a key never leaves a queue of old files to load.
struct Worker {
    requests: Sender<PathBuf>,
    thread: JoinHandle<()>,
}

impl Worker {
    fn start(replies: Sender<Message>, work: impl Fn(PathBuf) -> Message + Send + 'static) -> Self {
        let (requests, waiting) = mpsc::channel::<PathBuf>();
        let thread = thread::spawn(move || {
            while let Ok(mut path) = waiting.recv() {
                while let Ok(newer) = waiting.try_recv() {
                    path = newer;
                }
                if replies.send(work(path)).is_err() {
                    break;
                }
            }
        });
        Self { requests, thread }
    }
}

fn event_loop(terminal: &mut DefaultTerminal, mut model: Model) -> anyhow::Result<()> {
    let (sender, receiver): (Sender<Message>, Receiver<Message>) = mpsc::channel();
    let theme = model.theme;
    let lister = Worker::start(sender.clone(), |dir| {
        let result = files::listing(&dir).map_err(|e| e.to_string());
        Message::Listed(dir, result)
    });
    let loader = Worker::start(sender, move |path| {
        let result = document::load(&path, &theme).map_err(|e| e.to_string());
        Message::Loaded(path, result)
    });
    lister.requests.send(model.dir.clone())?;
    let size = terminal.size()?;
    app::update(&mut model, Message::Resized(size.width, size.height));

    loop {
        terminal.draw(|frame| ui::view(frame, &model))?;
        // Look for an answer often while one is due, so a preview shows without a delay.
        let wait = Duration::from_millis(if model.is_waiting() { 10 } else { 100 });
        let mut messages: Vec<Message> = receiver.try_iter().collect();
        if messages.is_empty() && event::poll(wait)? {
            match event::read()? {
                Event::Key(key) => messages.extend(app::message_for(&model, key)),
                Event::Resize(width, height) => messages.push(Message::Resized(width, height)),
                _ => {}
            }
        }
        for message in messages {
            match app::update(&mut model, message) {
                AppCommand::None => {}
                AppCommand::List(dir) => lister.requests.send(dir)?,
                AppCommand::Load(path) => loader.requests.send(path)?,
                AppCommand::Edit(path) => {
                    let edited = edit(&path);
                    *terminal = ratatui::init();
                    let size = terminal.size()?;
                    app::update(&mut model, Message::Resized(size.width, size.height));
                    if let AppCommand::List(dir) = app::update(&mut model, Message::Refresh) {
                        lister.requests.send(dir)?;
                    }
                    model.status = edited.err().map(|e| format!("{e:#}"));
                }
                AppCommand::Quit => return Ok(()),
            }
        }
        if lister.thread.is_finished() || loader.thread.is_finished() {
            bail!("a background thread stopped");
        }
    }
}

/// Give the terminal to the editor until it closes.
fn edit(path: &Path) -> anyhow::Result<()> {
    let editor = ["VISUAL", "EDITOR"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "hx".to_owned());
    let mut words = editor.split_whitespace();
    let program = words.next().unwrap_or("hx");
    ratatui::restore();
    let status = std::process::Command::new(program)
        .args(words)
        .arg(path)
        .status()
        .with_context(|| format!("cannot start {program}"))?;
    if !status.success() {
        bail!("{program} ended with {status}");
    }
    Ok(())
}
