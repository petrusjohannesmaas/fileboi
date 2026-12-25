//! Lays out a markdown table in a given width. Borders always line up, because every cell is
//! measured by its width on screen and never by its number of characters.

use pulldown_cmark::Alignment;
use ratatui::text::{Line, Span};

use crate::text;
use crate::theme::Theme;

/// How a table that is wider than the pane fits in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TableMode {
    /// One line for each row. A long cell ends in an ellipsis.
    #[default]
    Cut,
    /// Long text wraps inside its own cell, so nothing is hidden.
    Wrap,
}

pub type Cell = Vec<Span<'static>>;

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub align: Vec<Alignment>,
    pub head: Vec<Cell>,
    pub rows: Vec<Vec<Cell>>,
}

/// A narrower column than this says nothing, so the table becomes a list of records instead.
const MIN_COLUMN: usize = 4;

/// A table as lines.
#[derive(Debug, Default)]
pub struct Drawn {
    pub lines: Vec<Line<'static>>,
    /// The line each row starts on. There is one for every row at any width.
    pub rows: Vec<usize>,
    /// Whether any cell was cut.
    pub cut: bool,
}

pub fn layout(table: &Table, width: usize, mode: TableMode, theme: &Theme) -> Drawn {
    let columns = table.head.len();
    if columns == 0 {
        return Drawn::default();
    }
    // The widest cell of each column, by the given measure.
    let widest = |measure: &dyn Fn(&Cell) -> usize| -> Vec<usize> {
        (0..columns)
            .map(|c| {
                let cells = std::iter::once(&table.head).chain(&table.rows);
                let widths = cells.filter_map(|row| row.get(c)).map(measure);
                widths.max().unwrap_or(0).max(1)
            })
            .collect()
    };
    let natural = widest(&|cell| match mode {
        TableMode::Cut => text::width(&text::cut(cell, usize::MAX)),
        TableMode::Wrap => text::widest_line(cell),
    });
    // Each column has a border on its left and a space on both sides, and one border ends the row.
    let available = width.saturating_sub(3 * columns + 1);
    let fits = natural.iter().sum::<usize>() <= available;
    if !fits && available < columns * MIN_COLUMN {
        return records(table, width, theme);
    }
    let widths = if fits {
        natural.clone()
    } else {
        let words = match mode {
            TableMode::Cut => vec![0; columns],
            TableMode::Wrap => widest(&|cell| text::longest_word(cell)),
        };
        let for_words: usize = words.iter().sum();
        if for_words <= available {
            // Every column gets its longest word, and they share the rest.
            let wanted: Vec<usize> = natural.iter().zip(&words).map(|(n, w)| n - w.min(n)).collect();
            let extra = share(&wanted, available - for_words);
            words.iter().zip(extra).map(|(w, e)| w + e).collect()
        } else {
            share(&natural, available)
        }
    };
    let was_cut = mode == TableMode::Cut && !fits;

    let head: Vec<Cell> = table
        .head
        .iter()
        .map(|cell| {
            cell.iter()
                .map(|s| Span::styled(s.content.clone(), s.style.patch(theme.table_head)))
                .collect()
        })
        .collect();
    let head = row_lines(&head, &widths, &table.align, mode, theme);
    let rows: Vec<Vec<Line>> = table
        .rows
        .iter()
        .map(|row| row_lines(row, &widths, &table.align, mode, theme))
        .collect();
    // Rows of more than one line need a rule between them to read as separate rows.
    let ruled = rows.iter().any(|row| row.len() > 1);

    let mut lines = vec![border(&widths, ["┌", "┬", "┐"], theme)];
    lines.extend(head);
    let mut starts = Vec::new();
    for (i, row) in rows.into_iter().enumerate() {
        if i == 0 || ruled {
            lines.push(border(&widths, ["├", "┼", "┤"], theme));
        }
        starts.push(lines.len());
        lines.extend(row);
    }
    lines.push(border(&widths, ["└", "┴", "┘"], theme));
    Drawn {
        lines,
        rows: starts,
        cut: was_cut,
    }
}

/// Divide the available width. Narrow columns keep their width, and the wide ones split what
/// is left evenly.
fn share(natural: &[usize], available: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..natural.len()).collect();
    order.sort_by_key(|&c| natural[c]);
    let mut widths = vec![0; natural.len()];
    let mut left = available;
    for (done, &column) in order.iter().enumerate() {
        let fair = left / (natural.len() - done);
        widths[column] = natural[column].min(fair);
        left -= widths[column];
    }
    widths
}

fn border(widths: &[usize], [left, middle, right]: [&str; 3], theme: &Theme) -> Line<'static> {
    let bars: Vec<String> = widths.iter().map(|w| "─".repeat(w + 2)).collect();
    Line::styled(format!("{left}{}{right}", bars.join(middle)), theme.border)
}

fn row_lines(
    row: &[Cell],
    widths: &[usize],
    align: &[Alignment],
    mode: TableMode,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let cells: Vec<Vec<Cell>> = widths
        .iter()
        .enumerate()
        .map(|(c, &width)| match (row.get(c), mode) {
            (None, _) => vec![Vec::new()],
            (Some(cell), TableMode::Cut) => vec![text::cut(cell, width)],
            (Some(cell), TableMode::Wrap) => text::wrap(cell, width),
        })
        .collect();
    let height = cells.iter().map(Vec::len).max().unwrap_or(1);
    (0..height)
        .map(|y| {
            let mut spans = Vec::new();
            for (c, &width) in widths.iter().enumerate() {
                let cell = cells[c].get(y).cloned().unwrap_or_default();
                let space = width.saturating_sub(text::width(&cell));
                let before = match align.get(c) {
                    Some(Alignment::Right) => space,
                    Some(Alignment::Center) => space / 2,
                    _ => 0,
                };
                spans.push(Span::styled("│", theme.border));
                spans.push(Span::raw(" ".repeat(before + 1)));
                spans.extend(cell);
                spans.push(Span::raw(" ".repeat(space - before + 1)));
            }
            spans.push(Span::styled("│", theme.border));
            Line::from(spans)
        })
        .collect()
}

/// For a table with more columns than the pane can show: each row as "heading: value" lines.
fn records(table: &Table, width: usize, theme: &Theme) -> Drawn {
    let mut lines = Vec::new();
    let mut rows = Vec::new();
    for row in &table.rows {
        rows.push(lines.len());
        lines.push(Line::styled("─".repeat(width), theme.border));
        for (head, cell) in table.head.iter().zip(row) {
            let mut spans = vec![Span::styled(format!("{}: ", text::plain(head)), theme.table_head)];
            spans.extend(cell.iter().cloned());
            lines.extend(text::wrap(&spans, width).into_iter().map(Line::from));
        }
    }
    lines.push(Line::styled("─".repeat(width), theme.border));
    Drawn {
        lines,
        rows,
        cut: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[&[&str]]) -> Table {
        let row = |cells: &[&str]| cells.iter().map(|c| vec![Span::raw((*c).to_owned())]).collect();
        Table {
            align: vec![Alignment::None; rows[0].len()],
            head: row(rows[0]),
            rows: rows[1..].iter().map(|r| row(r)).collect(),
        }
    }

    fn draw(table: &Table, width: usize, mode: TableMode) -> (Vec<String>, bool) {
        let drawn = layout(table, width, mode, &Theme::plain());
        (drawn.lines.iter().map(ToString::to_string).collect(), drawn.cut)
    }

    #[test]
    fn a_table_that_fits_keeps_its_natural_width() {
        let (lines, cut) = draw(&table(&[&["Name", "Port"], &["web", "8115"]]), 80, TableMode::Cut);
        assert_eq!(
            lines,
            [
                "┌──────┬──────┐",
                "│ Name │ Port │",
                "├──────┼──────┤",
                "│ web  │ 8115 │",
                "└──────┴──────┘",
            ]
        );
        assert!(!cut);
    }

    #[test]
    fn a_wide_table_is_cut_and_says_so() {
        let t = table(&[&["Id", "Text"], &["1", "a long sentence in a cell"]]);
        let (lines, cut) = draw(&t, 20, TableMode::Cut);
        assert!(cut);
        assert_eq!(lines[3], "│ 1  │ a long sen… │");
    }

    #[test]
    fn wrapping_shows_every_word_and_rules_off_the_rows() {
        let t = table(&[&["Id", "Text"], &["1", "a long sentence"], &["2", "b"]]);
        let (lines, cut) = draw(&t, 20, TableMode::Wrap);
        assert!(!cut);
        assert_eq!(
            lines[3..],
            [
                "│ 1  │ a long      │",
                "│    │ sentence    │",
                "├────┼─────────────┤",
                "│ 2  │ b           │",
                "└────┴─────────────┘",
            ]
        );
    }

    #[test]
    fn wrapping_breaks_no_word_while_the_columns_have_room() {
        let t = table(&[
            &["Package", "Notes"],
            &["a-package-name", "many short words in a row here"],
        ]);
        let (lines, _) = draw(&t, 30, TableMode::Wrap);
        assert!(lines[3].starts_with("│ a-package-name │"), "{lines:?}");
    }

    #[test]
    fn every_line_is_equally_wide_with_emoji_and_cjk() {
        let t = table(&[
            &["Status", "Naam"],
            &["✅ done", "日本語のテキスト"],
            &["👩‍💻", "é and a rather long value"],
        ]);
        for mode in [TableMode::Cut, TableMode::Wrap] {
            for width in 15..60 {
                let lines = layout(&t, width, mode, &Theme::plain()).lines;
                let widest = lines[0].width();
                assert!(widest <= width, "{widest} is wider than {width}");
                assert!(lines.iter().all(|l| l.width() == widest), "ragged at {width}");
            }
        }
    }

    #[test]
    fn alignment_places_the_text() {
        let mut t = table(&[&["Left", "Middle", "Right"], &["a", "b", "c"]]);
        t.align = vec![Alignment::Left, Alignment::Center, Alignment::Right];
        let (lines, _) = draw(&t, 80, TableMode::Cut);
        assert_eq!(lines[3], "│ a    │   b    │     c │");
    }

    #[test]
    fn too_many_columns_become_records() {
        let t = table(&[&["Alpha", "Beta", "Gamma", "Delta"], &["1", "2", "3", "four"]]);
        let (lines, _) = draw(&t, 20, TableMode::Cut);
        assert!(lines.contains(&"Delta: four".to_owned()));
    }

    #[test]
    fn a_row_with_missing_cells_still_draws() {
        let mut t = table(&[&["A", "B"], &["1", "2"]]);
        t.rows[0].pop();
        assert_eq!(draw(&t, 80, TableMode::Cut).0[3], "│ 1 │   │");
    }
}
