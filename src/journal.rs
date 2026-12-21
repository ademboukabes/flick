//! Saves decisions as they are made, so that a closed session can be resumed.
//!
//! Each folder has its own file in the data directory of Flick, never next to the
//! photos. Every decision appends one line, handed to the system right away: it
//! survives Flick being killed, though the last ones may not survive a power cut.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::stamp::Stamp;
use crate::triage::{Decision, Verdict};

const VERSION: &str = "flick 1";
const KEEP: &str = "K";
const REJECT: &str = "X";
const UNDO: &str = "U";
const FORGET: &str = "F";
const NO_STAMP: &str = "-";

/// A saved decision that was not undone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// File name of the photo.
    pub name: String,
    /// What was decided, and on which version of the file.
    pub verdict: Verdict,
}

/// The saved decisions of one folder.
#[derive(Debug)]
pub struct Journal {
    path: PathBuf,
    header: String,
    /// Opened by the first decision: looking at photos leaves no trace.
    file: Option<File>,
}

impl Journal {
    /// Finds the journal of `folder` and returns its decisions, oldest first.
    ///
    /// # Errors
    ///
    /// Fails if the journal exists but cannot be read or understood. It is then left
    /// untouched.
    pub fn open(data_dir: &Path, folder: &Path) -> io::Result<(Self, Vec<Entry>)> {
        let folder = fs::canonicalize(folder)?;
        let id = fnv1a(folder.as_os_str().as_encoded_bytes());
        let journal = Self {
            path: data_dir.join("sessions").join(format!("{id:016x}.txt")),
            header: format!(
                "{VERSION}\t{}\n",
                folder.display().to_string().escape_debug()
            ),
            file: None,
        };
        let entries = match fs::read_to_string(&journal.path) {
            Ok(text) => journal.recover(&text)?,
            Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error),
        };
        Ok((journal, entries))
    }

    /// Saves a decision on the photo called `name`.
    ///
    /// # Errors
    ///
    /// Fails if the disk cannot be written or if the name cannot be stored. The
    /// journal must not be used anymore, as later lines could be misread.
    pub fn decide(&mut self, name: &OsStr, verdict: Verdict) -> io::Result<()> {
        let name = storable(name)?;
        let code = match verdict.decision {
            Decision::Keep => KEEP,
            Decision::Reject => REJECT,
        };
        let line = match verdict.stamp {
            Some(Stamp { size, modified }) => format!("{code}\t{size}\t{modified}\t{name}\n"),
            None => format!("{code}\t{NO_STAMP}\t{NO_STAMP}\t{name}\n"),
        };
        self.append(&line)
    }

    /// Saves that the last decision on the photo called `name` was undone.
    ///
    /// Naming the photo matters: the last line may be about one that was removed.
    ///
    /// # Errors
    ///
    /// Same as [`Journal::decide`].
    pub fn undo(&mut self, name: &OsStr) -> io::Result<()> {
        let name = storable(name)?;
        self.append(&format!("{UNDO}\t{name}\n"))
    }

    /// Saves that no decision stands anymore on the photo called `name`.
    ///
    /// Otherwise a photo restored from the Recycle Bin would still be rejected.
    ///
    /// # Errors
    ///
    /// Same as [`Journal::decide`].
    pub fn forget(&mut self, name: &OsStr) -> io::Result<()> {
        let name = storable(name)?;
        self.append(&format!("{FORGET}\t{name}\n"))
    }

    fn append(&mut self, line: &str) -> io::Result<()> {
        let file = match &mut self.file {
            Some(file) => file,
            None => self.file.insert(open_for_append(&self.path, &self.header)?),
        };
        // One call per line, so that a crash can only cut the last one.
        file.write_all(line.as_bytes())
    }

    /// Reads the decisions, after removing a last line cut by a crash.
    fn recover(&self, text: &str) -> io::Result<Vec<Entry>> {
        let complete = text.rfind('\n').map_or(0, |end| end + 1);
        if complete < text.len() {
            let file = OpenOptions::new().write(true).open(&self.path)?;
            file.set_len(complete as u64)?;
        }
        if complete == 0 {
            return Ok(Vec::new());
        }
        text[..complete]
            .strip_prefix(&self.header)
            .and_then(parse)
            .ok_or_else(|| ErrorKind::InvalidData.into())
    }
}

/// Refuses the rare names that would not be read back identically.
fn storable(name: &OsStr) -> io::Result<&str> {
    name.to_str()
        .filter(|name| !name.contains(['\n', '\r']))
        .ok_or_else(|| ErrorKind::InvalidFilename.into())
}

fn open_for_append(path: &Path, header: &str) -> io::Result<File> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    if file.metadata()?.len() == 0 {
        file.write_all(header.as_bytes())?;
    }
    Ok(file)
}

/// Replays the lines and returns the decisions still standing.
fn parse(lines: &str) -> Option<Vec<Entry>> {
    let mut entries: Vec<Entry> = Vec::new();
    for line in lines.lines() {
        match line.split_once('\t')? {
            (UNDO, name) => {
                let undone = entries.iter().rposition(|entry| entry.name == name)?;
                entries.remove(undone);
            }
            (FORGET, name) => entries.retain(|entry| entry.name != name),
            _ => entries.push(parse_decision(line)?),
        }
    }
    Some(entries)
}

fn parse_decision(line: &str) -> Option<Entry> {
    let mut fields = line.splitn(4, '\t');
    let decision = match fields.next()? {
        KEEP => Decision::Keep,
        REJECT => Decision::Reject,
        _ => return None,
    };
    let stamp = match (fields.next()?, fields.next()?) {
        (NO_STAMP, NO_STAMP) => None,
        (size, modified) => Some(Stamp {
            size: size.parse().ok()?,
            modified: modified.parse().ok()?,
        }),
    };
    Some(Entry {
        name: fields.next()?.to_owned(),
        verdict: Verdict { decision, stamp },
    })
}

/// Hashes a path the same way in every version of Flick, unlike the standard hasher.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    const KEPT: Verdict = Verdict {
        decision: Decision::Keep,
        stamp: Some(Stamp {
            size: 12,
            modified: -34,
        }),
    };
    const REJECTED: Verdict = Verdict {
        decision: Decision::Reject,
        stamp: None,
    };

    struct Fixture {
        data: TempDir,
        photos: TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                data: tempfile::tempdir().unwrap(),
                photos: tempfile::tempdir().unwrap(),
            }
        }

        fn open(&self) -> io::Result<(Journal, Vec<Entry>)> {
            Journal::open(self.data.path(), self.photos.path())
        }

        fn entries(&self) -> Vec<(String, Verdict)> {
            let (_, entries) = self.open().unwrap();
            entries
                .into_iter()
                .map(|entry| (entry.name, entry.verdict))
                .collect()
        }
    }

    #[test]
    fn decisions_are_read_back_in_order() {
        let fixture = Fixture::new();
        let (mut journal, entries) = fixture.open().unwrap();
        assert_eq!(entries, []);
        journal.decide(OsStr::new("été\t1.jpg"), KEPT).unwrap();
        journal.decide(OsStr::new("b.jpg"), REJECTED).unwrap();
        let expected = [
            ("été\t1.jpg".to_owned(), KEPT),
            ("b.jpg".to_owned(), REJECTED),
        ];
        assert_eq!(fixture.entries(), expected);
    }

    #[test]
    fn undone_decisions_are_forgotten() {
        let fixture = Fixture::new();
        let (mut journal, _) = fixture.open().unwrap();
        journal.decide(OsStr::new("a.jpg"), KEPT).unwrap();
        journal.decide(OsStr::new("b.jpg"), REJECTED).unwrap();
        journal.undo(OsStr::new("b.jpg")).unwrap();
        assert_eq!(fixture.entries(), [("a.jpg".to_owned(), KEPT)]);
    }

    #[test]
    fn forgotten_photos_lose_all_their_decisions() {
        let fixture = Fixture::new();
        let (mut journal, _) = fixture.open().unwrap();
        journal.decide(OsStr::new("a.jpg"), KEPT).unwrap();
        journal.decide(OsStr::new("b.jpg"), KEPT).unwrap();
        journal.decide(OsStr::new("a.jpg"), REJECTED).unwrap();
        journal.forget(OsStr::new("a.jpg")).unwrap();
        assert_eq!(fixture.entries(), [("b.jpg".to_owned(), KEPT)]);
    }

    #[test]
    fn a_line_cut_by_a_crash_is_dropped_and_writing_continues() {
        let fixture = Fixture::new();
        let (mut journal, _) = fixture.open().unwrap();
        journal.decide(OsStr::new("a.jpg"), KEPT).unwrap();
        journal.append("X\t12\t3").unwrap();
        drop(journal);

        let (mut journal, entries) = fixture.open().unwrap();
        assert_eq!(entries.len(), 1);
        journal.decide(OsStr::new("b.jpg"), REJECTED).unwrap();
        let expected = [("a.jpg".to_owned(), KEPT), ("b.jpg".to_owned(), REJECTED)];
        assert_eq!(fixture.entries(), expected);
    }

    #[test]
    fn an_unknown_journal_is_an_error_and_is_left_untouched() {
        let fixture = Fixture::new();
        let (mut journal, _) = fixture.open().unwrap();
        journal.append("something from the future\n").unwrap();
        let before = fs::read(&journal.path).unwrap();
        assert!(fixture.open().is_err());
        assert_eq!(fs::read(&journal.path).unwrap(), before);
    }

    #[test]
    fn folders_do_not_share_decisions() {
        let mut fixture = Fixture::new();
        let (mut journal, _) = fixture.open().unwrap();
        journal.decide(OsStr::new("a.jpg"), KEPT).unwrap();
        fixture.photos = tempfile::tempdir().unwrap();
        assert_eq!(fixture.entries(), []);
    }

    #[test]
    fn nothing_is_written_before_the_first_decision() {
        let fixture = Fixture::new();
        fixture.open().unwrap();
        assert_eq!(fs::read_dir(fixture.data.path()).unwrap().count(), 0);
    }
}
