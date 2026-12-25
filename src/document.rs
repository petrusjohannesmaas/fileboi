//! Loads what the preview and the reader show for a path.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use ratatui::text::Line;

use crate::files::{self, Entry, ReadError, human_bytes};
use crate::highlight;
use crate::markdown::{self, Block};
use crate::theme::Theme;

/// A larger file shows only its first part, so a huge log opens at once.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    Markdown(Vec<Block>),
    Code(Vec<Line<'static>>),
    Folder(Vec<Entry>),
    /// One sentence in place of contents that cannot be shown.
    Note(String),
}

impl Body {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Markdown(_) => "markdown",
            Self::Code(_) => "text",
            Self::Folder(_) => "folder",
            Self::Note(_) => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub path: PathBuf,
    pub body: Body,
    /// Whether the file is larger than `MAX_BYTES`.
    pub truncated: bool,
}

pub fn load(path: &Path, theme: &Theme) -> Result<Document, ReadError> {
    let error = |source| ReadError {
        path: path.to_path_buf(),
        source,
    };
    let document = |body, truncated| Document {
        path: path.to_path_buf(),
        body,
        truncated,
    };
    let metadata = fs::metadata(path).map_err(error)?;
    if metadata.is_dir() {
        return Ok(document(Body::Folder(files::list(path)?), false));
    }
    // Opening a pipe or a device can wait for ever, so only regular files are read.
    if !metadata.is_file() {
        return Ok(document(Body::Note("Not a regular file".to_owned()), false));
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(error)?;
    let truncated = bytes.len() as u64 > MAX_BYTES;
    bytes.truncate(MAX_BYTES as usize);
    if bytes.is_empty() {
        return Ok(document(Body::Note("Empty file".to_owned()), false));
    }
    if bytes.iter().take(8192).any(|b| *b == 0) {
        let note = format!("Binary file, {}", human_bytes(metadata.len()));
        return Ok(document(Body::Note(note), false));
    }
    let source = String::from_utf8_lossy(&bytes);
    let source = source.strip_prefix('\u{feff}').unwrap_or(&source);
    let body = if is_markdown(path) {
        Body::Markdown(markdown::parse(source, theme))
    } else {
        Body::Code(highlight::file(source, path, theme))
    };
    Ok(document(body, truncated))
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["md", "markdown", "mdown", "mkd", "mdx"].contains(&e.to_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_bytes(name: &str, bytes: &[u8]) -> Document {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        fs::write(&path, bytes).unwrap();
        load(&path, &Theme::plain()).unwrap()
    }

    #[test]
    fn the_kind_follows_the_file() {
        assert_eq!(load_bytes("a.MD", b"# hi").body.kind(), "markdown");
        assert_eq!(load_bytes("a.rs", b"fn a() {}").body.kind(), "text");
        assert_eq!(load_bytes("a.md", b"").body, Body::Note("Empty file".into()));
        assert_eq!(
            load_bytes("a.png", b"\x89PNG\0").body,
            Body::Note("Binary file, 5 B".into())
        );
    }

    #[test]
    fn text_that_is_not_utf8_still_shows() {
        assert!(matches!(load_bytes("a.txt", b"caf\xe9").body, Body::Code(_)));
    }

    #[test]
    fn a_huge_file_shows_its_first_part() {
        let document = load_bytes("a.log", &vec![b'a'; MAX_BYTES as usize + 10]);
        assert!(document.truncated);
    }

    #[test]
    fn a_device_is_not_read() {
        let document = load(Path::new("/dev/zero"), &Theme::plain()).unwrap();
        assert_eq!(document.body, Body::Note("Not a regular file".into()));
    }
}
