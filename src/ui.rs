//! Draws the model: a title line, the panes, a status line and a key bar that is always
//! visible. The panes are the folder above, the folder and a preview, or one file in the
//! reader. Help draws over them. Fits 80x24.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Padding, Paragraph};

use crate::app::{Mode, Model};
use crate::files::{Entry, human_bytes};
use crate::page::entry_span;
use crate::panes::Panes;
use crate::text;

const BROWSE_KEYS: &[(&str, &str)] = &[
    ("↑↓/jk", "move"),
    ("←→/hl", "open"),
    ("/", "filter"),
    (".", "hidden"),
    ("t", "tables"),
    ("e", "edit"),
    ("?", "help"),
    ("q", "quit"),
];
const FILTER_KEYS: &[(&str, &str)] = &[("↑↓", "move"), ("Enter", "keep the filter"), ("Esc", "clear it")];
const READER_KEYS: &[(&str, &str)] = &[
    ("↑↓/jk", "scroll"),
    ("Space/b", "page"),
    ("g/G", "ends"),
    ("t", "tables"),
    ("e", "edit"),
    ("?", "help"),
    ("q", "close"),
];
const HELP: &[(&str, &str)] = &[
    ("↑ ↓ or j k", "move, or scroll in the reader"),
    ("→ or l, Enter", "open a folder, or read a file"),
    ("← or h", "go up a folder, or leave the reader"),
    ("Space b", "a page down or up (also Ctrl-D Ctrl-U)"),
    ("g G", "first and last"),
    ("J K", "scroll the preview"),
    ("t", "show long table cells in full, or cut them"),
    ("/", "filter the folder by name"),
    (".", "show or hide hidden files"),
    ("e", "edit the file ($VISUAL, $EDITOR or hx)"),
    ("r", "read the folder and the file again"),
    ("q or Esc", "close, or quit. Ctrl-C always quits"),
];

pub fn view(frame: &mut Frame, model: &Model) {
    let panes = Panes::new((frame.area().width, frame.area().height), model.mode);
    let theme = &model.theme;

    let place = match (model.mode, model.selected_entry()) {
        (Mode::Reader, Some(entry)) => &entry.path,
        _ => &model.dir,
    };
    let title = text::span(&format!(" {}", place.display()), theme.title);
    let title = text::cut(&[title], panes.title.width as usize);
    frame.render_widget(Line::from(title), panes.title);

    if model.mode != Mode::Reader {
        let dir_name = model.dir.file_name().map(|n| n.to_string_lossy());
        let parents: Vec<&Entry> = model
            .parent
            .iter()
            .filter(|e| model.show_hidden || !e.is_hidden() || Some(e.name.as_str()) == dir_name.as_deref())
            .collect();
        let here = parents
            .iter()
            .position(|e| Some(e.name.as_str()) == dir_name.as_deref());
        entry_list(frame, model, &parents, here, panes.parent);
        let visible = model.visible();
        let selected = (!visible.is_empty()).then_some(model.selected);
        entry_list(frame, model, &visible, selected, panes.current);
    }

    let shown = model.page.lines.iter().skip(model.scroll);
    let lines: Vec<Line> = shown.take(panes.document.height as usize).cloned().collect();
    frame.render_widget(Paragraph::new(lines), panes.document);

    status_line(frame, model, panes);
    let keys = match model.mode {
        Mode::Browse => BROWSE_KEYS,
        Mode::Filter => FILTER_KEYS,
        Mode::Reader => READER_KEYS,
    };
    frame.render_widget(key_bar(model, keys), panes.keys);
    if model.help {
        help_dialog(frame, model);
    }
}

/// A column of names with a rule on its right. The selection stays near the middle.
fn entry_list(frame: &mut Frame, model: &Model, entries: &[&Entry], selected: Option<usize>, area: Rect) {
    let block = Block::new().borders(Borders::RIGHT).border_style(model.theme.border);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let height = inner.height as usize;
    let width = inner.width as usize;
    let first = selected
        .unwrap_or(0)
        .saturating_sub(height / 2)
        .min(entries.len().saturating_sub(height));
    let lines: Vec<Line> = entries
        .iter()
        .enumerate()
        .skip(first)
        .take(height)
        .map(|(i, entry)| {
            let mut spans = vec![Span::raw(" ")];
            spans.extend(text::cut(&[entry_span(entry, &model.theme)], width.saturating_sub(2)));
            let space = width.saturating_sub(text::width(&spans));
            spans.push(Span::raw(" ".repeat(space)));
            let line = Line::from(spans);
            if Some(i) == selected {
                line.patch_style(model.theme.selected)
            } else {
                line
            }
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

fn status_line(frame: &mut Frame, model: &Model, panes: Panes) {
    let theme = &model.theme;
    let mut spans = Vec::new();
    let mut add = |text: String, style| {
        spans.push(Span::raw(if spans.is_empty() { " " } else { "  " }));
        spans.push(text::span(&text, style));
    };
    if let Some(error) = &model.status {
        add(error.clone(), theme.error);
    } else if model.mode == Mode::Filter {
        add(format!("/{}█", model.filter), theme.key);
    } else if model.is_waiting() {
        add("Loading…".to_owned(), theme.dim);
    } else {
        if model.mode == Mode::Browse {
            let count = model.visible().len();
            add(format!("{}/{count}", (model.selected + 1).min(count)), theme.dim);
        }
        if let Some(entry) = model.selected_entry().filter(|e| !e.is_dir) {
            add(human_bytes(entry.bytes), theme.dim);
        }
        if model.mode == Mode::Browse && !model.filter.is_empty() {
            add(format!("filter: {}", model.filter), theme.key);
        }
        if let Some(percent) = (model.scroll * 100).checked_div(model.last_scroll()) {
            add(format!("{percent}%"), theme.dim);
        }
        if model.page.cut {
            add("Some table cells are cut. Press t to see them.".to_owned(), theme.key);
        }
    }
    let line = Line::from(text::cut(&spans, panes.status.width as usize));
    frame.render_widget(line, panes.status);
}

fn key_bar(model: &Model, keys: &[(&str, &str)]) -> Line<'static> {
    let mut spans = Vec::new();
    for (key, action) in keys {
        spans.push(Span::styled(format!(" {key}"), model.theme.key));
        spans.push(Span::styled(format!(" {action} "), model.theme.dim));
    }
    Line::from(spans)
}

fn help_dialog(frame: &mut Frame, model: &Model) {
    let height = HELP.len() as u16 + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(64), Constraint::Length(height));
    let lines: Vec<Line> = HELP
        .iter()
        .map(|(key, action)| {
            Line::from(vec![
                Span::styled(format!("{key:<15}"), model.theme.key),
                Span::raw(*action),
            ])
        })
        .collect();
    frame.render_widget(Clear, area);
    let block = Block::bordered()
        .title(" Help ")
        .title_style(model.theme.title)
        .border_style(model.theme.border)
        .padding(Padding::horizontal(1));
    frame.render_widget(Paragraph::new(lines).block(block), area);
}
