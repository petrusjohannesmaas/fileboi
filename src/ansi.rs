//! Styled lines as text with terminal colour codes, for `fileboi cat`.

use std::fmt::Write;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;

/// The line with colour codes. Text without a style gets none.
pub fn line(line: &Line) -> String {
    let mut out = String::new();
    for span in &line.spans {
        let codes = codes(line.style.patch(span.style));
        if codes.is_empty() {
            out.push_str(&span.content);
        } else {
            // Writing to a String cannot fail.
            let _ = write!(out, "\x1b[{}m{}\x1b[0m", codes.join(";"), span.content);
        }
    }
    out
}

fn codes(style: Style) -> Vec<String> {
    let mut codes = Vec::new();
    for (modifier, code) in [
        (Modifier::BOLD, "1"),
        (Modifier::ITALIC, "3"),
        (Modifier::UNDERLINED, "4"),
        (Modifier::REVERSED, "7"),
        (Modifier::CROSSED_OUT, "9"),
    ] {
        if style.add_modifier.contains(modifier) {
            codes.push(code.to_owned());
        }
    }
    let colour = match style.fg {
        Some(Color::Black) => "30".to_owned(),
        Some(Color::Red) => "31".to_owned(),
        Some(Color::Green) => "32".to_owned(),
        Some(Color::Yellow) => "33".to_owned(),
        Some(Color::Blue) => "34".to_owned(),
        Some(Color::Magenta) => "35".to_owned(),
        Some(Color::Cyan) => "36".to_owned(),
        Some(Color::DarkGray) => "90".to_owned(),
        Some(Color::Indexed(n)) => format!("38;5;{n}"),
        // theme.rs and the syntax theme use no other colours.
        _ => return codes,
    };
    codes.push(colour);
    codes
}

#[cfg(test)]
mod tests {
    use ratatui::text::Span;

    use super::*;

    #[test]
    fn styles_become_codes_and_plain_text_stays_plain() {
        let styled = Line::from(vec![Span::raw("a"), Span::styled("b", Style::new().red().bold())]);
        assert_eq!(line(&styled), "a\x1b[1;31mb\x1b[0m");
    }
}
