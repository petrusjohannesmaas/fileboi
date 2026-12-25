//! Lists folders. fileboi only reads: nothing here creates, changes or removes a file.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub name: String,
    #[serde(skip)]
    pub path: PathBuf,
    pub is_dir: bool,
    pub bytes: u64,
}

impl Entry {
    pub fn is_hidden(&self) -> bool {
        self.name.starts_with('.')
    }
}

/// A folder and the folder above it, for the first two panes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub parent: Vec<Entry>,
}

#[derive(Debug, thiserror::Error)]
#[error("cannot read {path}: {source}")]
pub struct ReadError {
    pub path: PathBuf,
    pub source: std::io::Error,
}

/// The entries of `dir`, folders first, then by name without regard to case. A link counts as
/// what it points to.
pub fn list(dir: &Path) -> Result<Vec<Entry>, ReadError> {
    let error = |source| ReadError {
        path: dir.to_path_buf(),
        source,
    };
    let mut entries = Vec::new();
    for child in fs::read_dir(dir).map_err(error)? {
        let child = child.map_err(error)?;
        let path = child.path();
        // A broken link has no target, so it lists as an empty file.
        let target = fs::metadata(&path).ok();
        entries.push(Entry {
            name: child.file_name().to_string_lossy().into_owned(),
            is_dir: target.as_ref().is_some_and(fs::Metadata::is_dir),
            bytes: target.filter(fs::Metadata::is_file).map_or(0, |m| m.len()),
            path,
        });
    }
    entries.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase(), e.name.clone()));
    Ok(entries)
}

pub fn listing(dir: &Path) -> Result<Listing, ReadError> {
    Ok(Listing {
        entries: list(dir)?,
        // The folder above may be closed to us, which should not stop us from showing this one.
        parent: dir.parent().and_then(|p| list(p).ok()).unwrap_or_default(),
    })
}

/// A size for people: 1023 B, 1.0 KiB, 12.5 MiB.
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["KiB", "MiB", "GiB", "TiB", "PiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_in_binary_units() {
        assert_eq!(human_bytes(1023), "1023 B");
        assert_eq!(human_bytes(1024), "1.0 KiB");
        assert_eq!(human_bytes(1536 * 1024), "1.5 MiB");
    }

    #[test]
    fn folders_come_first_and_case_does_not_matter() {
        let dir = tempfile::tempdir().unwrap();
        for file in ["b.md", "A.md", ".env"] {
            fs::write(dir.path().join(file), b"hi").unwrap();
        }
        fs::create_dir(dir.path().join("zoo")).unwrap();
        std::os::unix::fs::symlink("zoo", dir.path().join("link")).unwrap();
        std::os::unix::fs::symlink("gone", dir.path().join("broken")).unwrap();
        let entries = list(dir.path()).unwrap();
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["link", "zoo", ".env", "A.md", "b.md", "broken"]);
        assert!(entries[0].is_dir, "a link to a folder opens as a folder");
        assert_eq!(entries[3].bytes, 2);
    }

    #[test]
    fn a_missing_folder_is_an_error_that_names_it() {
        let error = list(Path::new("/no/such/folder")).unwrap_err();
        assert!(error.to_string().contains("/no/such/folder"));
    }
}
