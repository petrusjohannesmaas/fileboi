//! Turns markdown source into blocks. `page` lays the blocks out for a width, so a resize
//! never parses the file again.

use std::iter::Peekable;

use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::highlight;
use crate::table::{Cell, Table};
use crate::text;
use crate::theme::Theme;

/// Text on one flow line. A "\n" in it is a hard line break.
pub type Inline = Vec<Span<'static>>;

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading {
        level: usize,
        text: Inline,
    },
    Paragraph(Inline),
    Code(Vec<Line<'static>>),
    Quote {
        title: Option<&'static str>,
        body: Vec<Block>,
    },
    List {
        start: Option<u64>,
        /// Whether blank lines separate the items.
        loose: bool,
        items: Vec<Item>,
    },
    Table(Table),
    Footnote {
        label: String,
        body: Vec<Block>,
    },
    Rule,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// The state of a task list checkbox.
    pub task: Option<bool>,
    pub body: Vec<Block>,
}

/// Lists and quotes nested deeper than this become plain text, so no file can exhaust the stack.
const MAX_DEPTH: usize = 40;

pub fn parse(source: &str, theme: &Theme) -> Vec<Block> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_GFM
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut builder = Builder {
        events: Parser::new_ext(source, options).peekable(),
        theme,
        depth: 0,
        task: None,
    };
    let mut blocks = Vec::new();
    while builder.events.peek().is_some() {
        blocks.extend(builder.blocks());
        // Only a stray end tag stops `blocks` early at the top level. Step over it.
        builder.events.next();
    }
    blocks
}

struct Builder<'a> {
    events: Peekable<Parser<'a>>,
    theme: &'a Theme,
    depth: usize,
    task: Option<bool>,
}

fn is_block(tag: &Tag) -> bool {
    !matches!(
        tag,
        Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::Superscript
            | Tag::Subscript
            | Tag::Link { .. }
            | Tag::Image { .. }
    )
}

/// An open inline tag: the style outside it, and the address when it is a link.
struct Open {
    outer: Style,
    url: Option<String>,
    start: usize,
    image: bool,
}

impl Builder<'_> {
    /// The blocks up to the end of the container they are in. The caller takes the end tag.
    fn blocks(&mut self) -> Vec<Block> {
        let mut out = Vec::new();
        while let Some(event) = self.events.peek() {
            match event {
                Event::End(_) => break,
                Event::Rule => {
                    self.events.next();
                    out.push(Block::Rule);
                }
                Event::Start(tag) if is_block(tag) => {
                    if let Some(Event::Start(tag)) = self.events.next() {
                        out.extend(self.block(tag));
                        self.events.next();
                    }
                }
                _ => {
                    let text = self.inline(true);
                    if !text.is_empty() {
                        out.push(Block::Paragraph(text));
                    }
                }
            }
        }
        out
    }

    fn block(&mut self, tag: Tag) -> Option<Block> {
        if self.depth >= MAX_DEPTH {
            return Some(Block::Paragraph(self.flat()));
        }
        self.depth += 1;
        let block = match tag {
            Tag::Heading { level, .. } => Some(Block::Heading {
                level: level as usize,
                text: self.inline(false),
            }),
            Tag::CodeBlock(kind) => {
                let language = match &kind {
                    CodeBlockKind::Fenced(info) => info.split([' ', ',', '{']).next().unwrap_or_default(),
                    CodeBlockKind::Indented => "",
                };
                let code = self.raw();
                Some(Block::Code(highlight::block(&code, language, self.theme)))
            }
            Tag::MetadataBlock(_) => {
                let code = self.raw();
                Some(Block::Code(highlight::block(&code, "yaml", self.theme)))
            }
            Tag::HtmlBlock => {
                let text = html_text(&self.raw());
                (!text.is_empty()).then(|| Block::Paragraph(vec![text::span(&text, self.theme.dim)]))
            }
            Tag::BlockQuote(kind) => Some(Block::Quote {
                title: kind.map(|kind| match kind {
                    BlockQuoteKind::Note => "Note",
                    BlockQuoteKind::Tip => "Tip",
                    BlockQuoteKind::Important => "Important",
                    BlockQuoteKind::Warning => "Warning",
                    BlockQuoteKind::Caution => "Caution",
                }),
                body: self.blocks(),
            }),
            Tag::List(start) => Some(self.list(start)),
            Tag::FootnoteDefinition(label) => Some(Block::Footnote {
                label: text::clean(&label),
                body: self.blocks(),
            }),
            Tag::Table(align) => Some(self.table(align)),
            Tag::Paragraph => {
                let text = self.inline(true);
                (!text.is_empty()).then_some(Block::Paragraph(text))
            }
            _ => Some(Block::Paragraph(self.flat())),
        };
        self.depth -= 1;
        block
    }

    fn list(&mut self, start: Option<u64>) -> Block {
        let mut loose = false;
        let mut items = Vec::new();
        while let Some(Event::Start(Tag::Item)) = self.events.peek() {
            self.events.next();
            // The parser wraps an item's text in a paragraph only when the list is loose.
            loose |= matches!(self.events.peek(), Some(Event::Start(Tag::Paragraph)));
            let outer = self.task.take();
            let body = self.blocks();
            let task = std::mem::replace(&mut self.task, outer);
            items.push(Item { task, body });
            self.events.next();
        }
        Block::List { start, loose, items }
    }

    fn table(&mut self, align: Vec<pulldown_cmark::Alignment>) -> Block {
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        while let Some(Event::Start(Tag::TableHead | Tag::TableRow)) = self.events.peek() {
            self.events.next();
            let mut cells = Vec::new();
            while let Some(Event::Start(Tag::TableCell)) = self.events.peek() {
                self.events.next();
                cells.push(self.inline(false));
                self.events.next();
            }
            self.events.next();
            rows.push(cells);
        }
        let mut rows = rows.into_iter();
        Block::Table(Table {
            align,
            head: rows.next().unwrap_or_default(),
            rows: rows.collect(),
        })
    }

    /// Text up to the end of its container or the next block. With `urls`, a link to a website
    /// is followed by its address, because a terminal cannot show where a link goes.
    fn inline(&mut self, urls: bool) -> Inline {
        let mut out: Inline = Vec::new();
        let mut open: Vec<Open> = Vec::new();
        let mut style = Style::new();
        loop {
            match self.events.peek() {
                None | Some(Event::Rule) => break,
                Some(Event::End(_)) if open.is_empty() => break,
                Some(Event::Start(tag)) if is_block(tag) => break,
                Some(_) => {}
            }
            let Some(event) = self.events.next() else { break };
            match event {
                Event::Start(tag) => {
                    let mut frame = Open {
                        outer: style,
                        url: None,
                        start: out.len(),
                        image: false,
                    };
                    match tag {
                        Tag::Emphasis => style = style.add_modifier(Modifier::ITALIC),
                        Tag::Strong => style = style.add_modifier(Modifier::BOLD),
                        Tag::Strikethrough => style = style.add_modifier(Modifier::CROSSED_OUT),
                        Tag::Link { dest_url, .. } => {
                            style = style.patch(self.theme.link);
                            frame.url = Some(dest_url.into_string());
                        }
                        Tag::Image { .. } => {
                            style = style.patch(self.theme.dim);
                            frame.image = true;
                            out.push(Span::styled("[image: ", style));
                        }
                        _ => {}
                    }
                    open.push(frame);
                }
                Event::End(_) => {
                    let Some(frame) = open.pop() else { break };
                    if frame.image {
                        out.push(Span::styled("]", style));
                    }
                    style = frame.outer;
                    if let Some(url) = frame.url.filter(|_| urls)
                        && url.starts_with("http")
                        && text::plain(&out[frame.start..]) != url
                    {
                        out.push(text::span(&format!(" ({url})"), self.theme.dim));
                    }
                }
                Event::Text(t) => out.push(text::span(&t, style)),
                Event::Code(t) => out.push(text::span(&t, style.patch(self.theme.code))),
                Event::SoftBreak => out.push(Span::styled(" ", style)),
                Event::HardBreak => out.push(Span::raw("\n")),
                Event::InlineHtml(tag) if is_line_break(&tag) => out.push(Span::raw("\n")),
                Event::FootnoteReference(label) => {
                    out.push(text::span(&format!("[{label}]"), self.theme.link));
                }
                Event::TaskListMarker(done) => self.task = Some(done),
                // Other inline tags, such as <kbd>, only style the text between them.
                _ => {}
            }
        }
        out
    }

    /// The text of a block that has no markup in it, such as code.
    fn raw(&mut self) -> String {
        let mut out = String::new();
        while let Some(event) = self.events.peek() {
            match event {
                Event::End(_) => break,
                Event::Text(t) | Event::Html(t) => out.push_str(t),
                _ => {}
            }
            self.events.next();
        }
        out
    }

    /// Everything up to the matching end tag as plain text, without recursion.
    fn flat(&mut self) -> Inline {
        let mut out = Vec::new();
        let mut open = 0;
        while let Some(event) = self.events.peek() {
            match event {
                Event::End(_) if open == 0 => break,
                Event::End(_) => open -= 1,
                Event::Start(_) => open += 1,
                Event::Text(t) | Event::Code(t) => out.push(text::span(t, Style::new())),
                Event::SoftBreak | Event::HardBreak => out.push(Span::raw(" ")),
                _ => {}
            }
            self.events.next();
        }
        out
    }
}

fn is_line_break(tag: &str) -> bool {
    let name = tag.trim_start_matches('<').trim_end_matches('>').trim_end_matches('/');
    name.trim().eq_ignore_ascii_case("br")
}

/// The words of an HTML block, without its comments and tags.
fn html_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tag = &rest[start..];
        let end = if tag.starts_with("<!--") { "-->" } else { ">" };
        match tag.find(end) {
            Some(at) => rest = &tag[at + end.len()..],
            None => rest = "",
        }
    }
    out.push_str(rest);
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(source: &str) -> Vec<Block> {
        super::parse(source, &Theme::plain())
    }

    fn paragraph(block: &Block) -> String {
        match block {
            Block::Paragraph(text) => text::plain(text),
            other => panic!("not a paragraph: {other:?}"),
        }
    }

    #[test]
    fn tables_keep_their_cells_and_inline_text() {
        let blocks = parse("| A | B |\n|---|--:|\n| `x` **y** | one<br>two |\n| a \\| b | |\n");
        let [Block::Table(table)] = &blocks[..] else {
            panic!("{blocks:?}")
        };
        assert_eq!(table.align[1], pulldown_cmark::Alignment::Right);
        assert_eq!(text::plain(&table.head[0]), "A");
        assert_eq!(text::plain(&table.rows[0][0]), "x y");
        assert_eq!(text::plain(&table.rows[0][1]), "one\ntwo");
        assert_eq!(text::plain(&table.rows[1][0]), "a | b");
    }

    #[test]
    fn website_links_show_their_address_once() {
        assert_eq!(
            paragraph(&parse("[docs](https://a.test/x)")[0]),
            "docs (https://a.test/x)"
        );
        assert_eq!(paragraph(&parse("<https://a.test>")[0]), "https://a.test");
        assert_eq!(paragraph(&parse("[setup](docs/setup.md)")[0]), "setup");
    }

    #[test]
    fn task_lists_nest_without_mixing_up_their_boxes() {
        let blocks = parse("- [x] outer\n  - [ ] inner\n- plain\n");
        let [Block::List { items, loose, .. }] = &blocks[..] else {
            panic!("{blocks:?}")
        };
        assert!(!loose);
        assert_eq!(items[0].task, Some(true));
        assert_eq!(items[1].task, None);
        let Block::List { items: inner, .. } = &items[0].body[1] else {
            panic!("{items:?}")
        };
        assert_eq!(inner[0].task, Some(false));
    }

    #[test]
    fn a_blank_line_between_items_makes_a_loose_list() {
        assert!(matches!(parse("- a\n\n- b\n")[0], Block::List { loose: true, .. }));
    }

    #[test]
    fn html_shows_its_words_and_hides_comments() {
        assert_eq!(parse("<!-- a > b\n\nhidden -->\n"), []);
        assert_eq!(paragraph(&parse("<p align=\"center\">\nHello\n</p>\n")[0]), "Hello");
    }

    #[test]
    fn front_matter_is_code() {
        let blocks = parse("---\nname: x\n---\n\n# T\n");
        assert!(matches!(&blocks[0], Block::Code(lines) if lines[0].to_string() == "name: x"));
        assert!(matches!(&blocks[1], Block::Heading { level: 1, .. }));
    }

    #[test]
    fn alerts_have_a_title() {
        assert!(matches!(
            &parse("> [!WARNING]\n> hot\n")[0],
            Block::Quote {
                title: Some("Warning"),
                ..
            }
        ));
    }

    #[test]
    fn extreme_nesting_does_not_crash() {
        let quotes = format!("{} deep\n", ">".repeat(5_000));
        assert_eq!(parse(&quotes).len(), 1);
        let stars = format!("{}a{}", "*".repeat(5_000), "*".repeat(5_000));
        assert_eq!(parse(&stars).len(), 1);
    }
}
