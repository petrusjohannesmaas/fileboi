//! Measures, wraps and cuts styled text by its width on screen, so wide characters and emoji
//! keep their place.

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// One character as a reader sees it. `symbol` is "\n" for a line break inside the text.
#[derive(Clone, Copy)]
struct Glyph<'a> {
    symbol: &'a str,
    style: Style,
    width: usize,
}

impl Glyph<'_> {
    fn is_break(&self) -> bool {
        self.symbol == "\n"
    }
}

/// Text that is safe to print: a tab becomes four spaces, and other control characters go, so
/// a file cannot send escape codes to the terminal. Line breaks stay.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\t' => out.push_str("    "),
            '\n' => out.push('\n'),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

pub fn span(text: &str, style: Style) -> Span<'static> {
    Span::styled(clean(text), style)
}

pub fn width(spans: &[Span]) -> usize {
    spans.iter().map(Span::width).sum()
}

fn glyphs<'a>(spans: &'a [Span<'_>]) -> Vec<Glyph<'a>> {
    spans
        .iter()
        .flat_map(|span| {
            span.content.graphemes(true).map(|symbol| Glyph {
                symbol,
                style: span.style,
                width: if symbol == "\n" { 0 } else { symbol.width() },
            })
        })
        .collect()
}

/// Glyphs back to spans, one span for each run of the same style.
fn join(glyphs: &[Glyph]) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = Vec::new();
    for glyph in glyphs {
        match out.last_mut() {
            Some(last) if last.style == glyph.style => last.content.to_mut().push_str(glyph.symbol),
            _ => out.push(Span::styled(glyph.symbol.to_owned(), glyph.style)),
        }
    }
    out
}

/// Wrap at spaces. A word longer than the line breaks where the line ends.
pub fn wrap(spans: &[Span], width: usize) -> Vec<Vec<Span<'static>>> {
    let width = width.max(1);
    let all = glyphs(spans);
    let mut lines = Vec::new();
    let mut line: Vec<Glyph> = Vec::new();
    let mut used = 0;
    let mut after_wrap = false;
    for glyph in all {
        if glyph.is_break() {
            lines.push(join(&line));
            line.clear();
            used = 0;
            after_wrap = false;
            continue;
        }
        let is_space = glyph.symbol == " ";
        if is_space && line.is_empty() && after_wrap {
            continue;
        }
        while used + glyph.width > width && !line.is_empty() {
            after_wrap = true;
            if is_space {
                lines.push(join(&line));
                line.clear();
            } else if let Some(space) = line.iter().rposition(|g| g.symbol == " ") {
                let rest = line.split_off(space + 1);
                line.pop();
                lines.push(join(&line));
                line = rest;
            } else {
                lines.push(join(&line));
                line.clear();
            }
            used = line.iter().map(|g| g.width).sum();
        }
        if is_space && line.is_empty() && after_wrap {
            continue;
        }
        used += glyph.width;
        line.push(glyph);
    }
    lines.push(join(&line));
    lines
}

/// Break a line of code wherever it reaches the width, and keep every space.
pub fn chunk(line: &Line<'static>, width: usize) -> Vec<Vec<Span<'static>>> {
    let width = width.max(1);
    if line.width() <= width {
        return vec![line.spans.clone()];
    }
    let all = glyphs(&line.spans);
    let mut lines = Vec::new();
    let mut start = 0;
    let mut used = 0;
    for (i, glyph) in all.iter().enumerate() {
        if used + glyph.width > width && i > start {
            lines.push(join(&all[start..i]));
            start = i;
            used = 0;
        }
        used += glyph.width;
    }
    lines.push(join(&all[start..]));
    lines
}

/// Text on one line, cut with an ellipsis when it is wider than `width`.
pub fn cut(spans: &[Span], width: usize) -> Vec<Span<'static>> {
    let mut all = glyphs(spans);
    for glyph in &mut all {
        if glyph.is_break() {
            glyph.symbol = " ";
            glyph.width = 1;
        }
    }
    if all.iter().map(|g| g.width).sum::<usize>() <= width {
        return join(&all);
    }
    let mut used = 0;
    let mut kept: Vec<Glyph> = all
        .into_iter()
        .take_while(|glyph| {
            used += glyph.width;
            used < width
        })
        .collect();
    while kept.last().is_some_and(|g| g.symbol == " ") {
        kept.pop();
    }
    if width > 0 {
        let style = kept.last().map_or(Style::new(), |g| g.style);
        kept.push(Glyph {
            symbol: "…",
            style,
            width: 1,
        });
    }
    join(&kept)
}

/// The width of the widest line in the text.
pub fn widest_line(spans: &[Span]) -> usize {
    let mut widest = 0;
    let mut used = 0;
    for glyph in glyphs(spans) {
        if glyph.is_break() {
            used = 0;
        }
        used += glyph.width;
        widest = widest.max(used);
    }
    widest
}

/// The width of the longest word, which is the narrowest column that breaks no word.
pub fn longest_word(spans: &[Span]) -> usize {
    let mut longest = 0;
    let mut used = 0;
    for glyph in glyphs(spans) {
        used = if glyph.is_break() || glyph.symbol == " " {
            0
        } else {
            used + glyph.width
        };
        longest = longest.max(used);
    }
    longest
}

/// Every span's text, joined.
pub fn plain(spans: &[Span]) -> String {
    spans.iter().map(|s| s.content.as_ref()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrapped(text: &str, width: usize) -> Vec<String> {
        wrap(&[Span::raw(text.to_owned())], width)
            .iter()
            .map(|l| plain(l))
            .collect()
    }

    fn cut_text(text: &str, width: usize) -> String {
        plain(&cut(&[Span::raw(text.to_owned())], width))
    }

    #[test]
    fn wrapping_breaks_at_spaces() {
        assert_eq!(wrapped("the quick brown fox", 10), ["the quick", "brown fox"]);
        assert_eq!(wrapped("ab cd", 2), ["ab", "cd"]);
        assert_eq!(wrapped("", 5), [""]);
    }

    #[test]
    fn a_long_word_breaks_at_the_edge() {
        assert_eq!(wrapped("a abcdefgh", 4), ["a", "abcd", "efgh"]);
    }

    #[test]
    fn wide_characters_count_as_two() {
        assert_eq!(wrapped("日本語", 4), ["日本", "語"]);
        assert_eq!(cut_text("日本語", 5), "日本…");
        assert_eq!(wrapped("日", 1), ["日"], "too narrow for the character, but it ends");
    }

    #[test]
    fn a_line_break_in_the_text_starts_a_line() {
        assert_eq!(wrapped("a\nb", 10), ["a", "b"]);
        assert_eq!(widest_line(&[Span::raw("abc\nde")]), 3);
    }

    #[test]
    fn cutting_adds_an_ellipsis_only_when_needed() {
        assert_eq!(cut_text("hello", 5), "hello");
        assert_eq!(cut_text("hello!", 5), "hell…");
        assert_eq!(cut_text("ab cdef", 4), "ab…", "no space before the ellipsis");
        assert_eq!(cut_text("a\nb", 9), "a b");
        assert_eq!(cut_text("abc", 1), "…");
        assert_eq!(cut_text("abc", 0), "");
    }

    #[test]
    fn styles_survive_a_wrap() {
        let bold = Style::new().bold();
        let lines = wrap(&[Span::raw("one "), Span::styled("two three", bold)], 7);
        assert_eq!(lines[0], [Span::raw("one "), Span::styled("two", bold)]);
        assert_eq!(lines[1], [Span::styled("three", bold)]);
    }

    #[test]
    fn escape_codes_in_a_file_do_not_reach_the_terminal() {
        assert_eq!(clean("a\x1b[31mb\tc\r\n"), "a[31mb    c\n");
    }

    #[test]
    fn code_keeps_its_spaces_when_it_breaks() {
        let lines = chunk(&Line::raw("a  b  c"), 3);
        assert_eq!(lines.iter().map(|l| plain(l)).collect::<Vec<_>>(), ["a  ", "b  ", "c"]);
    }
}
