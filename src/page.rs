//! Lays a document out as lines for a width. The preview, the reader and `fileboi cat` all
//! print these lines.

use ratatui::text::{Line, Span};

use crate::document::{Body, Document};
use crate::files::Entry;
use crate::markdown::{Block, Item};
use crate::table::{self, TableMode};
use crate::text;
use crate::theme::Theme;

/// Prose stops here on a wide screen, because long lines are hard to read. Tables and code use
/// the full width.
const PROSE_WIDTH: usize = 100;
const CODE_INDENT: usize = 4;

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub width: usize,
    pub tables: TableMode,
    /// Number the lines of a code file.
    pub numbers: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page {
    pub lines: Vec<Line<'static>>,
    /// The line each part starts on: a markdown block, a table row, or a source line of a code
    /// file. A new layout has the same parts, so it can keep the reader at the same place.
    pub starts: Vec<usize>,
    /// Whether a table cell was cut to fit.
    pub cut: bool,
}

pub fn layout(document: &Document, options: Options, theme: &Theme) -> Page {
    let mut page = Page::default();
    let width = options.width.max(1);
    match &document.body {
        Body::Markdown(blocks) => {
            let mut drawer = Drawer {
                theme,
                tables: options.tables,
                cut: false,
            };
            for (i, block) in blocks.iter().enumerate() {
                if i > 0 {
                    page.lines.push(Line::default());
                }
                let start = page.lines.len();
                page.starts.push(start);
                if let Block::Table(table) = block {
                    let drawn = table::layout(table, width, options.tables, theme);
                    page.starts.extend(drawn.rows.iter().map(|row| start + row));
                    page.cut |= drawn.cut;
                    page.lines.extend(drawn.lines);
                } else {
                    page.lines.extend(drawer.block(block, width, 0));
                }
            }
            page.cut |= drawer.cut;
        }
        Body::Code(code) => {
            let digits = code.len().to_string().len().max(3);
            let gutter = if options.numbers { digits + 3 } else { 0 };
            for (i, line) in code.iter().enumerate() {
                page.starts.push(page.lines.len());
                for (part, spans) in text::chunk(line, width.saturating_sub(gutter)).into_iter().enumerate() {
                    let mut out = Vec::new();
                    if options.numbers {
                        let number = if part == 0 { (i + 1).to_string() } else { String::new() };
                        out.push(Span::styled(format!("{number:>digits$} │ "), theme.dim));
                    }
                    out.extend(spans);
                    page.lines.push(Line::from(out));
                }
            }
        }
        Body::Folder(entries) => {
            for entry in entries {
                page.starts.push(page.lines.len());
                page.lines
                    .push(Line::from(text::cut(&[entry_span(entry, theme)], width)));
            }
            if entries.is_empty() {
                page.lines.push(Line::styled("Empty folder", theme.dim));
            }
        }
        Body::Note(note) => page.lines.push(Line::styled(text::clean(note), theme.dim)),
    }
    if document.truncated {
        page.lines.push(Line::default());
        page.lines.push(Line::styled(
            format!(
                "Only the first {} are shown.",
                crate::files::human_bytes(crate::document::MAX_BYTES)
            ),
            theme.error,
        ));
    }
    page
}

/// An entry's name, with a slash after a folder.
pub fn entry_span(entry: &Entry, theme: &Theme) -> Span<'static> {
    if entry.is_dir {
        text::span(&format!("{}/", entry.name), theme.folder)
    } else {
        Span::raw(text::clean(&entry.name))
    }
}

struct Drawer<'a> {
    theme: &'a Theme,
    tables: TableMode,
    cut: bool,
}

impl Drawer<'_> {
    fn blocks(&mut self, blocks: &[Block], width: usize, depth: usize, spaced: bool) -> Vec<Line<'static>> {
        let mut lines = Vec::new();
        for (i, block) in blocks.iter().enumerate() {
            if i > 0 && spaced {
                lines.push(Line::default());
            }
            lines.extend(self.block(block, width, depth));
        }
        lines
    }

    fn block(&mut self, block: &Block, width: usize, depth: usize) -> Vec<Line<'static>> {
        let theme = self.theme;
        let prose = width.min(PROSE_WIDTH);
        match block {
            Block::Heading { level, text: words } => {
                let mut spans = Vec::new();
                if *level > 2 {
                    spans.push(Span::raw(format!("{} ", "#".repeat(*level))));
                }
                spans.extend(words.iter().cloned());
                for span in &mut spans {
                    span.style = theme.heading.patch(span.style);
                }
                let mut lines = to_lines(text::wrap(&spans, prose));
                match level {
                    1 => lines.push(Line::styled("━".repeat(prose), theme.heading)),
                    2 => lines.push(Line::styled("─".repeat(prose), theme.border)),
                    _ => {}
                }
                lines
            }
            Block::Paragraph(words) => to_lines(text::wrap(words, prose)),
            Block::Code(code) => {
                let indent = CODE_INDENT.min(width / 4);
                code.iter()
                    .flat_map(|line| text::chunk(line, width.saturating_sub(indent)))
                    .map(|spans| prefixed(Span::raw(" ".repeat(indent)), Line::from(spans)))
                    .collect()
            }
            Block::Quote { title, body } => {
                let mut lines = Vec::new();
                if let Some(title) = title {
                    lines.push(Line::styled(*title, theme.key));
                }
                lines.extend(self.blocks(body, width.saturating_sub(2), depth, true));
                lines
                    .into_iter()
                    .map(|line| prefixed(Span::styled("▌ ", theme.border), line))
                    .collect()
            }
            Block::List { start, loose, items } => self.list(*start, *loose, items, width, depth),
            Block::Table(table) => {
                let drawn = table::layout(table, width, self.tables, theme);
                self.cut |= drawn.cut;
                drawn.lines
            }
            Block::Footnote { label, body } => {
                let marker = Span::styled(format!("[{label}] "), theme.link);
                self.hanging(marker, body, width, depth, true)
            }
            Block::Rule => vec![Line::styled("─".repeat(prose), theme.border)],
        }
    }

    fn list(
        &mut self,
        start: Option<u64>,
        loose: bool,
        items: &[Item],
        width: usize,
        depth: usize,
    ) -> Vec<Line<'static>> {
        let last = start.map(|s| s.saturating_add(items.len() as u64).saturating_sub(1));
        let digits = last.map_or(0, |n| n.to_string().len());
        let mut lines = Vec::new();
        for (i, item) in items.iter().enumerate() {
            if i > 0 && loose {
                lines.push(Line::default());
            }
            let marker = match (item.task, start) {
                (Some(true), _) => "[x] ".to_owned(),
                (Some(false), _) => "[ ] ".to_owned(),
                (None, Some(start)) => format!("{:>digits$}. ", start.saturating_add(i as u64)),
                (None, None) => ["• ", "◦ ", "▪ "][depth % 3].to_owned(),
            };
            let marker = Span::styled(marker, self.theme.key);
            lines.extend(self.hanging(marker, &item.body, width, depth + 1, loose));
        }
        lines
    }

    /// Blocks after a marker, with every later line indented to the marker's width.
    fn hanging(
        &mut self,
        marker: Span<'static>,
        body: &[Block],
        width: usize,
        depth: usize,
        spaced: bool,
    ) -> Vec<Line<'static>> {
        let indent = marker.width();
        let mut lines = self.blocks(body, width.saturating_sub(indent), depth, spaced);
        if lines.is_empty() {
            lines.push(Line::default());
        }
        lines
            .into_iter()
            .enumerate()
            .map(|(i, line)| {
                let first = if i == 0 {
                    marker.clone()
                } else {
                    Span::raw(" ".repeat(indent))
                };
                prefixed(first, line)
            })
            .collect()
    }
}

/// A line with a prefix in front. The line's own style moves onto its spans, so it does not
/// colour the prefix.
fn prefixed(prefix: Span<'static>, line: Line<'static>) -> Line<'static> {
    let under = line.style;
    let mut out = vec![prefix];
    out.extend(line.spans.into_iter().map(|span| {
        let style = under.patch(span.style);
        span.style(style)
    }));
    Line::from(out)
}

fn to_lines(lines: Vec<Vec<Span<'static>>>) -> Vec<Line<'static>> {
    lines.into_iter().map(Line::from).collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::markdown;

    fn draw(source: &str, width: usize) -> Vec<String> {
        page(source, width).lines.iter().map(ToString::to_string).collect()
    }

    fn page(source: &str, width: usize) -> Page {
        let theme = Theme::plain();
        let document = Document {
            path: PathBuf::from("a.md"),
            body: Body::Markdown(markdown::parse(source, &theme)),
            truncated: false,
        };
        let options = Options {
            width,
            tables: TableMode::Cut,
            numbers: true,
        };
        layout(&document, options, &theme)
    }

    #[test]
    fn list_text_hangs_under_its_marker() {
        assert_eq!(
            draw("- one two three\n  - four\n- [x] done\n", 11),
            ["• one two", "  three", "  ◦ four", "[x] done"]
        );
        assert_eq!(draw("9. a\n10. b\n", 20), [" 9. a", "10. b"]);
    }

    #[test]
    fn a_table_inside_a_list_fits_the_indent() {
        let lines = draw("- see\n\n  | A | B |\n  |---|---|\n  | a long value | b |\n", 20);
        assert_eq!(lines[2], "  ┌────────────┬───┐");
        assert!(lines.iter().all(|l| l.chars().count() <= 20));
    }

    #[test]
    fn quotes_have_a_bar_on_every_line() {
        assert_eq!(draw("> a\n>\n> b\n", 20), ["▌ a", "▌ ", "▌ b"]);
    }

    #[test]
    fn starts_point_at_each_block() {
        let page = page("# T\n\npara\n\n- a\n", 20);
        assert_eq!(page.starts, [0, 3, 5]);
        assert_eq!(page.lines[5].to_string(), "• a");
    }

    #[test]
    fn prose_stays_readable_on_a_wide_screen() {
        let longest = draw(&"word ".repeat(100), 200).iter().map(|l| l.len()).max();
        assert!(longest <= Some(PROSE_WIDTH));
    }

    #[test]
    fn any_width_draws_without_a_crash() {
        let source =
            "# T\n\n> - a\n>   1. b\n>\n>      ```\n>      code\n>      ```\n\n| a | b |\n|--|--|\n| 日本 | c |\n";
        for width in 0..30 {
            assert!(!draw(source, width).is_empty());
        }
    }
}
