//! fileboi, a file explorer that renders markdown. `files`, `document` and `markdown` read,
//! `page`, `table` and `text` lay out lines for a width, `app` holds the model and the pure
//! update function, and `ui` draws it.

pub mod ansi;
pub mod app;
pub mod document;
pub mod files;
pub mod highlight;
pub mod markdown;
pub mod page;
pub mod panes;
pub mod table;
pub mod text;
pub mod theme;
pub mod ui;
