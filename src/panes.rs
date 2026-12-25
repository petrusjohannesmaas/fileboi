//! Where everything goes on the screen. `ui` draws into these areas, and `app` uses the same
//! ones to know how wide and how tall the document is.

use ratatui::layout::{Constraint, Layout, Rect};

use crate::app::Mode;

/// Below this width the folder above is not shown.
const NARROW: u16 = 70;

#[derive(Debug, Clone, Copy)]
pub struct Panes {
    pub title: Rect,
    pub parent: Rect,
    pub current: Rect,
    /// The document's text, inside its margins.
    pub document: Rect,
    pub status: Rect,
    pub keys: Rect,
}

impl Panes {
    pub fn new((width, height): (u16, u16), mode: Mode) -> Self {
        let [title, body, status, keys] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(Rect::new(0, 0, width, height));
        let shares = match mode {
            Mode::Reader => [0, 0, 1],
            _ if width < NARROW => [0, 1, 2],
            _ => [1, 2, 4],
        };
        let [parent, current, document] = Layout::horizontal(shares.map(Constraint::Fill)).areas(body);
        // One column on the left for the rule or the margin, and one on each side for air.
        let document = Rect {
            x: document.x + 2.min(document.width),
            width: document.width.saturating_sub(3),
            ..document
        };
        Self {
            title,
            parent,
            current,
            document,
            status,
            keys,
        }
    }
}
