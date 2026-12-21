//! Moves rejected photos away. No other module touches the files of the user.
//!
//! A photo is moved only if it is still the one that was rejected, and is never deleted
//! permanently: when the Recycle Bin cannot take it, it stays where it is.

use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use thiserror::Error;

use crate::stamp::Stamp;

/// Folder for the photos that the Recycle Bin cannot take, next to them.
pub const FOLDER_NAME: &str = "_Flick_a_supprimer";

/// Where rejected photos go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    /// The Recycle Bin of the system.
    RecycleBin,
    /// The folder called [`FOLDER_NAME`].
    Folder,
}

/// Why a photo stayed where it was.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Failure {
    /// The file is not the one the user rejected anymore.
    #[error("changed since you rejected it")]
    Changed,
    /// Someone else moved or deleted the file.
    #[error("no longer in the folder")]
    Missing,
    /// The drive has no Recycle Bin, or the file does not fit in it.
    #[error("the Recycle Bin cannot take it")]
    NoRecycleBin,
    /// Any other error, in the words of the system.
    #[error("{0}")]
    System(String),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::System(error.to_string())
    }
}

/// A photo to move away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    /// File to move.
    pub path: PathBuf,
    /// The file as the user saw it.
    pub stamp: Option<Stamp>,
}

/// What happened to one photo.
pub type Outcome = (Rejected, Result<(), Failure>);

/// Photos being moved on a background thread, one at a time.
#[derive(Debug)]
pub struct Disposal {
    results: Receiver<Result<(), Failure>>,
    photos: Vec<Rejected>,
    done: Vec<Result<(), Failure>>,
}

impl Disposal {
    /// Starts moving `photos`, and calls `notify` after each one.
    pub fn start(
        photos: Vec<Rejected>,
        destination: Destination,
        notify: impl Fn() + Send + 'static,
    ) -> Self {
        let (sender, results) = mpsc::channel();
        let queue = photos.clone();
        thread::spawn(move || {
            for photo in queue {
                let result = dispose(&photo.path, photo.stamp, destination);
                if sender.send(result).is_err() {
                    // Nobody could be told about the next ones: leave them.
                    return;
                }
                notify();
            }
        });
        Self {
            results,
            done: Vec::with_capacity(photos.len()),
            photos,
        }
    }

    /// Returns how many photos were handled, and how many there are.
    #[must_use]
    pub fn progress(&self) -> (usize, usize) {
        (self.done.len(), self.photos.len())
    }

    /// Returns each photo with its result, once all of them were handled.
    pub fn poll(&mut self) -> Option<Vec<Outcome>> {
        while self.done.len() < self.photos.len() {
            match self.results.try_recv() {
                Ok(result) => self.done.push(result),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    let interrupted = Failure::System("interrupted".to_owned());
                    self.done.push(Err(interrupted));
                }
            }
        }
        let photos = std::mem::take(&mut self.photos);
        Some(photos.into_iter().zip(self.done.drain(..)).collect())
    }
}

/// Moves the photo at `path` away if it is still the one seen as `stamp`.
///
/// # Errors
///
/// Fails if the photo changed or could not be moved. It is then left where it is.
pub fn dispose(path: &Path, stamp: Option<Stamp>, destination: Destination) -> Result<(), Failure> {
    if !exists(path)? {
        return Err(Failure::Missing);
    }
    // Without a stamp, nothing proves that this is the photo the user saw.
    if stamp.is_none() || Stamp::of(path) != stamp {
        return Err(Failure::Changed);
    }
    match destination {
        Destination::RecycleBin => recycle(path)?,
        Destination::Folder => set_aside(path)?,
    }
    if exists(path)? {
        return Err(Failure::System("the system left it in place".to_owned()));
    }
    Ok(())
}

fn exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Relies on a call that can only recycle. The usual one, `IFileOperation::DeleteItem`,
/// deletes permanently what the Recycle Bin cannot take.
fn recycle(path: &Path) -> Result<(), Failure> {
    #[cfg_attr(not(target_os = "macos"), expect(unused_mut))]
    let mut context = trash::TrashContext::new();
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        // The default asks for the permission to control Finder.
        context.set_delete_method(DeleteMethod::NsFileManager);
    }
    context.delete(path).map_err(|error| match error {
        trash::Error::Os { code, .. } if is_refusal(code) => Failure::NoRecycleBin,
        trash::Error::Os { description, .. } | trash::Error::Unknown { description } => {
            Failure::System(description)
        }
        other => Failure::System(other.to_string()),
    })
}

/// Recognizes the `COPYENGINE_E_RECYCLE_*` errors of Windows.
fn is_refusal(code: i32) -> bool {
    matches!(
        code.cast_unsigned(),
        0x8027_0035..=0x8027_0038 | 0x8027_003A
    )
}

/// Moves a photo to the folder next to it, which is instantaneous on any drive.
fn set_aside(path: &Path) -> io::Result<()> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(ErrorKind::InvalidFilename.into());
    };
    let folder = parent.join(FOLDER_NAME);
    fs::create_dir_all(&folder)?;
    let mut target = folder.join(name);
    let mut number = 2;
    // Renaming replaces an existing file, so first take the name with an empty one.
    while let Err(error) = File::create_new(&target) {
        if error.kind() != ErrorKind::AlreadyExists {
            return Err(error);
        }
        target = folder.join(numbered(path, number));
        number += 1;
    }
    fs::rename(path, &target).inspect_err(|_| {
        // Only removes the empty file created above.
        let _ = fs::remove_file(&target);
    })
}

/// Names a copy like Explorer does: `photo (2).jpg`.
fn numbered(path: &Path, number: u32) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(format!(" ({number})"));
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    name.into()
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    fn photo(folder: &TempDir, name: &str, content: &str) -> (PathBuf, Option<Stamp>) {
        let path = folder.path().join(name);
        fs::write(&path, content).unwrap();
        let stamp = Stamp::of(&path);
        (path, stamp)
    }

    #[test]
    fn set_aside_photos_keep_their_content_and_never_replace_another() {
        let folder = tempfile::tempdir().unwrap();
        for content in ["first", "second", "third"] {
            let (path, stamp) = photo(&folder, "a.jpg", content);
            assert_eq!(dispose(&path, stamp, Destination::Folder), Ok(()));
            assert!(!path.exists());
        }
        let read = |name| fs::read_to_string(folder.path().join(FOLDER_NAME).join(name)).unwrap();
        assert_eq!(read("a.jpg"), "first");
        assert_eq!(read("a (2).jpg"), "second");
        assert_eq!(read("a (3).jpg"), "third");
    }

    #[test]
    fn changed_photos_are_left_in_place() {
        let folder = tempfile::tempdir().unwrap();
        let (path, stamp) = photo(&folder, "a.jpg", "before");
        fs::write(&path, "edited since").unwrap();
        for destination in [Destination::RecycleBin, Destination::Folder] {
            assert_eq!(dispose(&path, stamp, destination), Err(Failure::Changed));
            assert_eq!(dispose(&path, None, destination), Err(Failure::Changed));
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "edited since");
        assert!(!folder.path().join(FOLDER_NAME).exists());
    }

    #[test]
    fn missing_photos_are_reported() {
        let folder = tempfile::tempdir().unwrap();
        let (path, stamp) = photo(&folder, "a.jpg", "a");
        fs::remove_file(&path).unwrap();
        let result = dispose(&path, stamp, Destination::RecycleBin);
        assert_eq!(result, Err(Failure::Missing));
    }

    #[test]
    fn a_photo_that_cannot_be_set_aside_stays() {
        let folder = tempfile::tempdir().unwrap();
        let (path, stamp) = photo(&folder, "a.jpg", "a");
        fs::write(folder.path().join(FOLDER_NAME), "a file, not a folder").unwrap();
        let result = dispose(&path, stamp, Destination::Folder);
        assert!(matches!(result, Err(Failure::System(_))));
        assert_eq!(fs::read_to_string(&path).unwrap(), "a");
    }

    #[test]
    fn one_failure_does_not_stop_the_others() {
        let folder = tempfile::tempdir().unwrap();
        let photos = ["a.jpg", "b.jpg", "c.jpg"].map(|name| photo(&folder, name, name));
        fs::write(&photos[1].0, "edited").unwrap();
        let rejected = photos
            .into_iter()
            .map(|(path, stamp)| Rejected { path, stamp })
            .collect();
        let mut disposal = Disposal::start(rejected, Destination::Folder, || {});
        assert_eq!(disposal.progress().1, 3);
        let outcomes = loop {
            if let Some(outcomes) = disposal.poll() {
                break outcomes;
            }
            thread::yield_now();
        };
        let results: Vec<_> = outcomes.into_iter().map(|(_, result)| result).collect();
        assert_eq!(results, [Ok(()), Err(Failure::Changed), Ok(())]);
    }
}
