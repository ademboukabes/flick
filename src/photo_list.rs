//! Lists the photos of a folder in natural order.

use std::cmp::Ordering;
use std::ffi::OsStr;
use std::fs::{self, DirEntry};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use thiserror::Error;

const EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "webp", "heic", "heif"];

/// Reasons a path cannot be opened as a set of photos.
#[derive(Debug, Error)]
pub enum OpenError {
    /// The folder could not be read.
    #[error("cannot read {}", path.display())]
    Unreadable {
        /// Path that failed.
        path: PathBuf,
        /// Underlying system error.
        source: io::Error,
    },
    /// The file is not in a format Flick supports.
    #[error("{} is not a supported photo", .0.display())]
    Unsupported(PathBuf),
    /// The folder holds no supported photo.
    #[error("no photo found in {}", .0.display())]
    Empty(PathBuf),
}

/// Photos of one folder, never empty, with the one that was opened.
#[derive(Debug, Clone)]
pub struct PhotoList {
    paths: Arc<[PathBuf]>,
    opened: Option<usize>,
}

impl PhotoList {
    /// Opens a folder, or the folder around a photo.
    ///
    /// Subfolders are ignored.
    ///
    /// # Errors
    ///
    /// Fails if the folder cannot be read or has no supported photo, or if `path`
    /// is a file in an unsupported format.
    pub fn open(path: &Path) -> Result<Self, OpenError> {
        let unreadable = |source| OpenError::Unreadable {
            path: path.to_owned(),
            source,
        };
        let path = std::path::absolute(path).map_err(unreadable)?;

        if fs::metadata(&path).map_err(unreadable)?.is_dir() {
            let paths = photos_in(&path).map_err(unreadable)?;
            if paths.is_empty() {
                return Err(OpenError::Empty(path));
            }
            return Ok(Self {
                paths: paths.into(),
                opened: None,
            });
        }

        let folder = path.parent().unwrap_or(&path);
        let paths = photos_in(folder).map_err(unreadable)?;
        let opened = paths
            .iter()
            .position(|photo| same_file_name(photo, &path))
            .ok_or(OpenError::Unsupported(path))?;
        Ok(Self {
            paths: paths.into(),
            opened: Some(opened),
        })
    }

    /// Returns the photo paths in display order.
    #[must_use]
    pub fn paths(&self) -> &Arc<[PathBuf]> {
        &self.paths
    }

    /// Returns the index of the photo that was opened, if it was not a folder.
    #[must_use]
    pub fn opened(&self) -> Option<usize> {
        self.opened
    }
}

fn photos_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut photos = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if is_supported(&entry.path()) && is_file(&entry) {
            let name = entry.file_name().to_string_lossy().into_owned();
            photos.push((name, entry.path()));
        }
    }
    photos.sort_unstable_by(|(a, _), (b, _)| natural_cmp(a, b));
    Ok(photos.into_iter().map(|(_, path)| path).collect())
}

fn is_supported(path: &Path) -> bool {
    path.extension().and_then(OsStr::to_str).is_some_and(|ext| {
        EXTENSIONS
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

/// Avoids a system call per photo: only symbolic links need to be followed.
fn is_file(entry: &DirEntry) -> bool {
    entry
        .file_type()
        .is_ok_and(|kind| kind.is_file() || (kind.is_symlink() && entry.path().is_file()))
}

/// Compares names without case, since Windows lets users type either.
fn same_file_name(a: &Path, b: &Path) -> bool {
    match (a.file_name(), b.file_name()) {
        (Some(a), Some(b)) => {
            a == b || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
        }
        _ => false,
    }
}

/// Orders names like Explorer does: no case, and `photo2` before `photo10`.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut rest_a, mut rest_b) = (a, b);
    loop {
        let (number_a, after_a) = split_number(rest_a);
        let (number_b, after_b) = split_number(rest_b);
        let order = if !number_a.is_empty() && !number_b.is_empty() {
            (rest_a, rest_b) = (after_a, after_b);
            cmp_numbers(number_a, number_b)
        } else {
            let (mut chars_a, mut chars_b) = (rest_a.chars(), rest_b.chars());
            let order = match (chars_a.next(), chars_b.next()) {
                // Equal so far: fall back to the raw names to keep the order total.
                (None, None) => return a.cmp(b),
                (Some(a), Some(b)) => a.to_lowercase().cmp(b.to_lowercase()),
                (a, b) => a.cmp(&b),
            };
            (rest_a, rest_b) = (chars_a.as_str(), chars_b.as_str());
            order
        };
        if order.is_ne() {
            return order;
        }
    }
}

fn split_number(text: &str) -> (&str, &str) {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text.split_at(end)
}

/// Compares digit runs of any length, so long timestamps cannot overflow.
fn cmp_numbers(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder_with(names: &[&str]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for name in names {
            fs::write(folder.path().join(name), []).unwrap();
        }
        folder
    }

    fn names(list: &PhotoList) -> Vec<&str> {
        list.paths()
            .iter()
            .map(|path| path.file_name().unwrap().to_str().unwrap())
            .collect()
    }

    #[test]
    fn numbers_are_ordered_by_value() {
        let folder = folder_with(&["photo10.jpg", "photo2.jpg", "Photo1.jpg"]);
        let list = PhotoList::open(folder.path()).unwrap();
        assert_eq!(names(&list), ["Photo1.jpg", "photo2.jpg", "photo10.jpg"]);
    }

    #[test]
    fn numbers_longer_than_any_integer_are_ordered() {
        let small = "1".repeat(50);
        let large = "2".repeat(50);
        assert_eq!(natural_cmp(&small, &large), Ordering::Less);
    }

    #[test]
    fn names_differing_only_by_case_or_zeros_are_not_equal() {
        assert_ne!(natural_cmp("a.jpg", "A.jpg"), Ordering::Equal);
        assert_ne!(natural_cmp("a01.jpg", "a1.jpg"), Ordering::Equal);
    }

    #[test]
    fn other_files_and_subfolders_are_ignored() {
        let folder = folder_with(&["a.JPG", "b.jpeg", "notes.txt", "no_extension"]);
        fs::create_dir(folder.path().join("album.jpg")).unwrap();
        let list = PhotoList::open(folder.path()).unwrap();
        assert_eq!(names(&list), ["a.JPG", "b.jpeg"]);
    }

    #[test]
    fn opening_a_photo_lists_its_folder() {
        let folder = folder_with(&["a.jpg", "b.jpg", "c.jpg"]);
        let list = PhotoList::open(&folder.path().join("b.jpg")).unwrap();
        assert_eq!(list.opened(), Some(1));
        assert_eq!(list.paths().len(), 3);
    }

    #[test]
    fn unusable_paths_are_reported() {
        let folder = folder_with(&["notes.txt"]);
        let open = |path: &Path| PhotoList::open(path).unwrap_err();
        assert!(matches!(open(folder.path()), OpenError::Empty(_)));
        assert!(matches!(
            open(&folder.path().join("notes.txt")),
            OpenError::Unsupported(_)
        ));
        assert!(matches!(
            open(&folder.path().join("missing.jpg")),
            OpenError::Unreadable { .. }
        ));
    }
}
