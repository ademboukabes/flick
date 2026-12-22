//! A sorting session: the photos of a folder and the saved decisions on them.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::disposal::{Failure, Outcome, Rejected};
use crate::journal::{Entry, Journal};
use crate::photo_list::{OpenError, PhotoList};
use crate::stamp::Stamp;
use crate::triage::{Decision, Triage, Verdict};

/// Something the user should know about saved decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// Decisions are kept in memory only.
    NotSaved,
    /// Decisions were dropped because these many photos changed since.
    Changed(usize),
}

/// The photos of a folder and the decisions on them, saved as they are made.
#[derive(Debug)]
pub struct Session {
    paths: Arc<[PathBuf]>,
    triage: Triage,
    journal: Option<Journal>,
    notice: Option<Notice>,
}

impl Session {
    /// Opens a photo or a folder, and resumes the previous session if there is one.
    ///
    /// Decisions are saved in `data_dir`, or only kept in memory without one.
    ///
    /// # Errors
    ///
    /// Fails if there is no photo to sort. A problem with saved decisions is only
    /// reported by [`Session::notice`].
    pub fn open(path: &Path, data_dir: Option<&Path>) -> Result<Self, OpenError> {
        let list = PhotoList::open(path)?;
        let paths = Arc::clone(list.paths());
        let mut session = Self {
            triage: Triage::new(paths.len()),
            paths,
            journal: None,
            notice: Some(Notice::NotSaved),
        };
        if let (Some(data_dir), Some(folder)) = (data_dir, session.paths[0].parent())
            && let Ok((journal, entries)) = Journal::open(data_dir, folder)
        {
            session.journal = Some(journal);
            session.notice = None;
            session.resume(entries);
        }
        if let Some(opened) = list.opened() {
            session.triage.go_to(opened);
        }
        Ok(session)
    }

    /// Applies saved decisions, except on photos that changed or disappeared.
    fn resume(&mut self, entries: Vec<Entry>) {
        let indices: HashMap<&OsStr, usize> = self
            .paths
            .iter()
            .enumerate()
            .filter_map(|(index, path)| Some((path.file_name()?, index)))
            .collect();
        let mut stamps = HashMap::new();
        let mut outdated = HashSet::new();
        let mut next = 0;
        for Entry { name, verdict } in entries {
            let Some(&index) = indices.get(OsStr::new(&name)) else {
                continue;
            };
            let stamp = *stamps
                .entry(index)
                .or_insert_with(|| Stamp::of(&self.paths[index]));
            if stamp == verdict.stamp {
                outdated.remove(&index);
                self.triage.decide(index, verdict);
                next = index + 1;
            } else {
                outdated.insert(index);
            }
        }
        self.triage.go_to_undecided(next);
        let changed = outdated.len();
        if changed > 0 {
            self.notice = Some(Notice::Changed(changed));
        }
    }

    /// Returns the photo paths in display order.
    #[must_use]
    pub fn paths(&self) -> &Arc<[PathBuf]> {
        &self.paths
    }

    /// Returns the current photo and the decisions.
    #[must_use]
    pub fn triage(&self) -> &Triage {
        &self.triage
    }

    /// Returns what the user should know about saved decisions.
    #[must_use]
    pub fn notice(&self) -> Option<Notice> {
        self.notice
    }

    /// Moves to the next photo, or stays on the last one.
    pub fn go_next(&mut self) {
        self.triage.go_next();
    }

    /// Moves to the previous photo, or stays on the first one.
    pub fn go_previous(&mut self) {
        self.triage.go_previous();
    }

    /// Decides on the current photo, seen as `stamp`, then moves to the next one.
    pub fn decide(&mut self, decision: Decision, stamp: Option<Stamp>) {
        self.record(self.triage.position(), Verdict { decision, stamp });
        self.triage.go_next();
    }

    /// Decides on several photos at once, undone as one, then moves after the last one.
    ///
    /// Undoing returns to the first one listed.
    pub fn decide_together(&mut self, verdicts: &[(usize, Verdict)]) {
        self.triage.decide_together(verdicts);
        for &(index, verdict) in verdicts {
            self.save_verdict(index, verdict);
        }
        if let Some(last) = verdicts.iter().map(|(index, _)| index).max() {
            self.triage.go_to(last + 1);
        }
    }

    /// Changes the decision on a photo that already has one, without moving.
    pub fn revise(&mut self, index: usize, decision: Decision) {
        if let Some(verdict) = self.triage.verdict(index)
            && verdict.decision != decision
        {
            self.record(
                index,
                Verdict {
                    decision,
                    ..verdict
                },
            );
        }
    }

    /// Reverts the last decision and returns to its photo, if there is one.
    ///
    /// Returns `false` if there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        let undone = self.triage.undo();
        for &index in &undone {
            self.save(index, Journal::undo);
        }
        !undone.is_empty()
    }

    /// Lists the rejected photos, as they were when the user rejected them.
    #[must_use]
    pub fn rejected(&self) -> Vec<Rejected> {
        self.triage
            .rejected()
            .map(|index| Rejected {
                path: self.paths[index].clone(),
                stamp: self.triage.verdict(index).and_then(|verdict| verdict.stamp),
            })
            .collect()
    }

    /// Takes into account what happened to rejected photos.
    ///
    /// Photos that are gone leave the session, which may end up empty. Those that
    /// changed need a new decision, and the others stay rejected.
    pub fn settle(&mut self, outcomes: &[Outcome]) {
        let outcomes: HashMap<&Path, _> = outcomes
            .iter()
            .map(|(photo, result)| (photo.path.as_path(), result))
            .collect();
        let mut gone = Vec::new();
        for index in 0..self.paths.len() {
            match outcomes.get(self.paths[index].as_path()) {
                Some(Ok(()) | Err(Failure::Missing)) => gone.push(index),
                Some(Err(Failure::Changed)) => self.triage.forget(index),
                _ => continue,
            }
            self.save(index, Journal::forget);
        }
        self.triage.remove(&gone);
        self.paths = self
            .paths
            .iter()
            .enumerate()
            .filter(|(index, _)| gone.binary_search(index).is_err())
            .map(|(_, path)| path.clone())
            .collect();
    }

    fn record(&mut self, index: usize, verdict: Verdict) {
        self.triage.decide(index, verdict);
        self.save_verdict(index, verdict);
    }

    fn save_verdict(&mut self, index: usize, verdict: Verdict) {
        if let Some(Notice::Changed(_)) = self.notice {
            self.notice = None;
        }
        self.save(index, |journal, name| journal.decide(name, verdict));
    }

    /// Stops saving at the first failure: a journal with a gap would be misleading.
    fn save(&mut self, index: usize, write: impl FnOnce(&mut Journal, &OsStr) -> io::Result<()>) {
        let name = self.paths[index].file_name().unwrap_or_default();
        if let Some(journal) = &mut self.journal
            && write(journal, name).is_err()
        {
            self.journal = None;
            self.notice = Some(Notice::NotSaved);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    struct Fixture {
        data: TempDir,
        photos: TempDir,
    }

    impl Fixture {
        fn new(count: usize) -> Self {
            let photos = tempfile::tempdir().unwrap();
            for number in 1..=count {
                fs::write(photos.path().join(format!("{number}.jpg")), [0; 10]).unwrap();
            }
            Self {
                data: tempfile::tempdir().unwrap(),
                photos,
            }
        }

        fn open(&self) -> Session {
            Session::open(self.photos.path(), Some(self.data.path())).unwrap()
        }
    }

    fn decide(session: &mut Session, decision: Decision) {
        let stamp = Stamp::of(&session.paths()[session.triage().position()]);
        session.decide(decision, stamp);
    }

    fn decisions(session: &Session) -> Vec<Option<Decision>> {
        (0..session.paths().len())
            .map(|index| session.triage().decision(index))
            .collect()
    }

    #[test]
    fn a_session_resumes_after_its_last_decision() {
        let fixture = Fixture::new(4);
        let mut session = fixture.open();
        decide(&mut session, Decision::Keep);
        decide(&mut session, Decision::Reject);
        // Forgetting the session skips its destructor, like a killed process.
        std::mem::forget(session);

        let mut session = fixture.open();
        let expected = [Some(Decision::Keep), Some(Decision::Reject), None, None];
        assert_eq!(decisions(&session), expected);
        assert_eq!(session.triage().position(), 2);
        assert_eq!(session.triage().rejected_size(), 10);
        assert_eq!(session.notice(), None);

        assert!(session.undo());
        assert_eq!(fixture.open().triage().counts().undecided, 3);
    }

    #[test]
    fn opening_a_photo_shows_it_even_when_resuming() {
        let fixture = Fixture::new(4);
        decide(&mut fixture.open(), Decision::Keep);
        let photo = fixture.photos.path().join("4.jpg");
        let session = Session::open(&photo, Some(fixture.data.path())).unwrap();
        assert_eq!(session.triage().position(), 3);
        assert_eq!(session.triage().counts().kept, 1);
    }

    #[test]
    fn decisions_on_changed_or_missing_photos_are_dropped() {
        let fixture = Fixture::new(4);
        let mut session = fixture.open();
        for _ in 0..3 {
            decide(&mut session, Decision::Reject);
        }
        fs::write(fixture.photos.path().join("1.jpg"), [0; 11]).unwrap();
        fs::remove_file(fixture.photos.path().join("2.jpg")).unwrap();

        let mut session = fixture.open();
        let expected = [None, Some(Decision::Reject), None];
        assert_eq!(decisions(&session), expected);
        assert_eq!(session.notice(), Some(Notice::Changed(1)));
        decide(&mut session, Decision::Keep);
        assert_eq!(session.notice(), None);
    }

    #[test]
    fn undo_after_dropped_decisions_reverts_the_right_photo() {
        let fixture = Fixture::new(3);
        let mut session = fixture.open();
        decide(&mut session, Decision::Keep);
        decide(&mut session, Decision::Reject);
        fs::remove_file(fixture.photos.path().join("2.jpg")).unwrap();

        let mut session = fixture.open();
        assert_eq!(decisions(&session), [Some(Decision::Keep), None]);
        assert!(session.undo());
        assert_eq!(decisions(&fixture.open()), [None, None]);
    }

    #[test]
    fn a_new_decision_on_a_changed_photo_is_resumed() {
        let fixture = Fixture::new(1);
        decide(&mut fixture.open(), Decision::Reject);
        fs::write(fixture.photos.path().join("1.jpg"), [0; 11]).unwrap();
        decide(&mut fixture.open(), Decision::Keep);
        let session = fixture.open();
        assert_eq!(decisions(&session), [Some(Decision::Keep)]);
        assert_eq!(session.notice(), None);
    }

    #[test]
    fn a_revised_decision_is_saved_and_can_be_undone() {
        let fixture = Fixture::new(2);
        let mut session = fixture.open();
        decide(&mut session, Decision::Reject);
        session.revise(0, Decision::Keep);
        session.revise(1, Decision::Keep);
        let resumed = fixture.open();
        assert_eq!(decisions(&resumed), [Some(Decision::Keep), None]);
        assert_eq!(resumed.triage().position(), 1);
        assert!(session.undo());
        assert_eq!(decisions(&fixture.open()), [Some(Decision::Reject), None]);
    }

    #[test]
    fn decisions_made_together_are_saved_and_undone_together() {
        let fixture = Fixture::new(4);
        let mut session = fixture.open();
        let verdicts = [(1, Decision::Keep), (0, Decision::Reject)].map(|(index, decision)| {
            let stamp = Stamp::of(&session.paths()[index]);
            (index, Verdict { decision, stamp })
        });
        session.decide_together(&verdicts);
        assert_eq!(session.triage().position(), 2);
        let expected = [Some(Decision::Reject), Some(Decision::Keep), None, None];
        assert_eq!(decisions(&fixture.open()), expected);
        assert!(session.undo());
        assert_eq!(session.triage().position(), 1);
        assert_eq!(decisions(&fixture.open()), [None; 4]);
    }

    #[test]
    fn settling_keeps_only_the_photos_left_and_their_decisions() {
        let fixture = Fixture::new(5);
        let mut session = fixture.open();
        decide(&mut session, Decision::Keep);
        for _ in 0..4 {
            decide(&mut session, Decision::Reject);
        }
        let results = [
            Ok(()),
            Err(Failure::Changed),
            Err(Failure::NoRecycleBin),
            Err(Failure::Missing),
        ];
        let rejected = session.rejected();
        fs::remove_file(&rejected[0].path).unwrap();
        fs::remove_file(&rejected[3].path).unwrap();
        let outcomes: Vec<_> = rejected.iter().cloned().zip(results).collect();
        session.settle(&outcomes);

        let expected = [Some(Decision::Keep), None, Some(Decision::Reject)];
        assert_eq!(decisions(&session), expected);
        assert_eq!(session.rejected(), rejected[2..3]);
        // A photo restored from the Recycle Bin comes back without a decision.
        fs::write(&rejected[0].path, [0; 10]).unwrap();
        let resumed = fixture.open();
        let expected = [Some(Decision::Keep), None, None, Some(Decision::Reject)];
        assert_eq!(decisions(&resumed), expected);
        assert_eq!(resumed.notice(), None);
    }

    #[test]
    fn a_session_that_cannot_be_saved_still_works() {
        let fixture = Fixture::new(2);
        let file = fixture.photos.path().join("1.jpg");
        let mut session = Session::open(fixture.photos.path(), Some(&file)).unwrap();
        decide(&mut session, Decision::Keep);
        assert_eq!(session.notice(), Some(Notice::NotSaved));
        assert_eq!(session.triage().counts().kept, 1);
    }

    #[test]
    fn the_photo_folder_is_left_untouched() {
        let fixture = Fixture::new(2);
        let mut session = fixture.open();
        decide(&mut session, Decision::Reject);
        decide(&mut session, Decision::Reject);
        assert_eq!(fs::read_dir(fixture.photos.path()).unwrap().count(), 2);
        for path in session.paths().iter() {
            assert_eq!(fs::read(path).unwrap(), [0; 10]);
        }
    }
}
