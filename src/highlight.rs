//! Syntax colours for code, with the grammars and the "ansi" theme that bat uses. That theme
//! names terminal colours, so code follows the terminal's own palette.

use std::path::Path;
use std::sync::LazyLock;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use syntect::easy::HighlightLines;
use syntect::highlighting::{FontStyle, Style as SyntaxStyle};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;
use two_face::theme::{EmbeddedLazyThemeSet, EmbeddedThemeName};

use crate::text;
use crate::theme::Theme;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);
static THEMES: LazyLock<EmbeddedLazyThemeSet> = LazyLock::new(two_face::theme::extra);

/// Above these limits the colours cost more time than they are worth, so the code stays plain.
const MAX_BYTES: usize = 512 * 1024;
const MAX_LINE: usize = 5_000;

/// The code of a fenced block. `language` is the word after the fence, such as `rust`.
pub fn block(code: &str, language: &str, theme: &Theme) -> Vec<Line<'static>> {
    lines(code, theme, || SYNTAXES.find_syntax_by_token(language))
}

/// The contents of a file. The language comes from its name, or else from its first line.
pub fn file(code: &str, path: &Path, theme: &Theme) -> Vec<Line<'static>> {
    lines(code, theme, || {
        let name = path.file_name()?.to_str()?;
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or(name);
        SYNTAXES
            .find_syntax_by_extension(name)
            .or_else(|| SYNTAXES.find_syntax_by_extension(extension))
            .or_else(|| SYNTAXES.find_syntax_by_first_line(code.lines().next()?))
    })
}

fn lines(code: &str, theme: &Theme, syntax: impl FnOnce() -> Option<&'static SyntaxReference>) -> Vec<Line<'static>> {
    let small = code.len() <= MAX_BYTES && code.lines().all(|l| l.len() <= MAX_LINE);
    let syntax = if theme.syntax && small { syntax() } else { None };
    let mut highlighter = syntax.map(|s| HighlightLines::new(s, THEMES.get(EmbeddedThemeName::Ansi)));
    LinesWithEndings::from(code)
        .map(|line| {
            let coloured = highlighter
                .as_mut()
                .and_then(|h| h.highlight_line(line, &SYNTAXES).ok());
            match coloured {
                Some(parts) => parts
                    .into_iter()
                    .map(|(style, part)| text::span(part.trim_end_matches(['\n', '\r']), convert(style)))
                    .filter(|span| !span.content.is_empty())
                    .collect::<Vec<Span>>()
                    .into(),
                None => Line::from(text::clean(line.trim_end_matches(['\n', '\r']))),
            }
        })
        .collect()
}

/// The "ansi" theme stores a terminal colour number in the red channel when alpha is 0, and
/// means the default colour when alpha is 1.
fn convert(style: SyntaxStyle) -> Style {
    let mut out = Style::new();
    if style.foreground.a == 0 {
        out = out.fg(Color::Indexed(style.foreground.r));
    }
    for (font, modifier) in [
        (FontStyle::BOLD, Modifier::BOLD),
        (FontStyle::ITALIC, Modifier::ITALIC),
        (FontStyle::UNDERLINE, Modifier::UNDERLINED),
    ] {
        if style.font_style.contains(font) {
            out = out.add_modifier(modifier);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_coloured(lines: &[Line]) -> bool {
        lines.iter().flat_map(|l| &l.spans).any(|s| s.style.fg.is_some())
    }

    #[test]
    fn known_languages_get_terminal_colours() {
        let theme = Theme::colour();
        for language in ["rust", "bash", "toml", "ts", "python", "go", "yaml"] {
            assert!(
                is_coloured(&block("let x = \"a\" # 1\nname: 'b'\n", language, &theme)),
                "{language}"
            );
        }
        assert!(is_coloured(&file("FROM debian\n", Path::new("/a/Dockerfile"), &theme)));
        assert!(is_coloured(&file(
            "#!/bin/bash\necho hi\n",
            Path::new("/a/run"),
            &theme
        )));
    }

    #[test]
    fn an_unknown_language_and_no_color_stay_plain() {
        assert!(!is_coloured(&block("let x = 1;", "no-such", &Theme::colour())));
        assert!(!is_coloured(&block("let x = 1;", "rust", &Theme::plain())));
    }

    #[test]
    fn the_text_is_unchanged() {
        let lines = block("fn a() {\n    b();\n}\n", "rust", &Theme::colour());
        let text: Vec<String> = lines.iter().map(ToString::to_string).collect();
        assert_eq!(text, ["fn a() {", "    b();", "}"]);
    }
}
