//! Tracks the current photo and what the user decided for each one.

use crate::stamp::Stamp;

/// What the user wants to do with a photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Leave the photo where it is.
    Keep,
    /// Set the photo aside.
    Reject,
}

/// A decision, and the version of the file it was made on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict {
    /// What to do with the photo.
    pub decision: Decision,
    /// The file as the user saw it, if the system could describe it.
    pub stamp: Option<Stamp>,
}

/// Number of photos in each state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Photos to keep.
    pub kept: usize,
    /// Photos to set aside.
    pub rejected: usize,
    /// Photos without a decision.
    pub undecided: usize,
}

#[derive(Debug)]
struct Change {
    /// Changes made together share a number, and are undone together.
    step: usize,
    index: usize,
    previous: Option<Verdict>,
}

/// Decisions on the photos of a folder, with unlimited undo.
#[derive(Debug)]
pub struct Triage {
    verdicts: Vec<Option<Verdict>>,
    position: usize,
    history: Vec<Change>,
    /// Number of the next step.
    next_step: usize,
}

impl Triage {
    /// Starts on the first of `len` photos, without any decision.
    ///
    /// # Panics
    ///
    /// Panics if `len` is zero.
    #[must_use]
    pub fn new(len: usize) -> Self {
        assert!(len > 0, "there must be a photo to sort");
        Self {
            verdicts: vec![None; len],
            position: 0,
            history: Vec::new(),
            next_step: 0,
        }
    }

    /// Returns the index of the current photo.
    #[must_use]
    pub fn position(&self) -> usize {
        self.position
    }

    /// Returns the verdict on a photo.
    #[must_use]
    pub fn verdict(&self, index: usize) -> Option<Verdict> {
        self.verdicts[index]
    }

    /// Returns the decision on a photo.
    #[must_use]
    pub fn decision(&self, index: usize) -> Option<Decision> {
        self.verdict(index).map(|verdict| verdict.decision)
    }

    /// Counts the photos in each state.
    #[must_use]
    pub fn counts(&self) -> Counts {
        let mut counts = Counts::default();
        for verdict in &self.verdicts {
            match verdict.map(|verdict| verdict.decision) {
                Some(Decision::Keep) => counts.kept += 1,
                Some(Decision::Reject) => counts.rejected += 1,
                None => counts.undecided += 1,
            }
        }
        counts
    }

    /// Lists the rejected photos in display order.
    pub fn rejected(&self) -> impl Iterator<Item = usize> {
        (0..self.verdicts.len()).filter(|&index| self.decision(index) == Some(Decision::Reject))
    }

    /// Returns the total size of the rejected photos, in bytes.
    #[must_use]
    pub fn rejected_size(&self) -> u64 {
        self.rejected()
            .filter_map(|index| self.verdict(index)?.stamp)
            .map(|stamp| stamp.size)
            .sum()
    }

    /// Moves to a photo, or to the last one if `index` is too large.
    pub fn go_to(&mut self, index: usize) {
        self.position = index.min(self.verdicts.len() - 1);
    }

    /// Moves to the next photo, or stays on the last one.
    pub fn go_next(&mut self) {
        self.go_to(self.position + 1);
    }

    /// Moves to the first undecided photo from `index` on, then from the start.
    ///
    /// Moves to `index` when every photo has a decision.
    pub fn go_to_undecided(&mut self, index: usize) {
        let undecided = |index: &usize| self.verdicts[*index].is_none();
        let found = (index..self.verdicts.len())
            .find(undecided)
            .or_else(|| (0..self.verdicts.len()).find(undecided));
        self.go_to(found.unwrap_or(index));
    }

    /// Moves to the previous photo, or stays on the first one.
    pub fn go_previous(&mut self) {
        self.position = self.position.saturating_sub(1);
    }

    /// Records a verdict on a photo, without moving.
    pub fn decide(&mut self, index: usize, verdict: Verdict) {
        self.decide_together(&[(index, verdict)]);
    }

    /// Records verdicts on several photos, undone as one, without moving.
    pub fn decide_together(&mut self, verdicts: &[(usize, Verdict)]) {
        let step = self.next_step;
        self.next_step += 1;
        for &(index, verdict) in verdicts {
            let previous = self.verdicts[index].replace(verdict);
            self.history.push(Change {
                step,
                index,
                previous,
            });
        }
    }

    /// Forgets the decisions on a photo: they cannot be undone anymore.
    pub fn forget(&mut self, index: usize) {
        self.verdicts[index] = None;
        self.history.retain(|change| change.index != index);
    }

    /// Removes photos, listed in increasing order, along with their decisions.
    ///
    /// The current photo stays the same, or becomes the next one left.
    pub fn remove(&mut self, removed: &[usize]) {
        let new_index = |index: usize| index - removed.partition_point(|&other| other < index);
        let is_removed = |index: usize| removed.binary_search(&index).is_ok();
        self.history.retain(|change| !is_removed(change.index));
        for change in &mut self.history {
            change.index = new_index(change.index);
        }
        let mut index = 0;
        self.verdicts.retain(|_| {
            index += 1;
            !is_removed(index - 1)
        });
        self.position = new_index(self.position).min(self.verdicts.len().saturating_sub(1));
    }

    /// Reverts the last decision, or those made together, and returns to its photo.
    ///
    /// Lists the photos concerned: none if there is nothing to undo.
    pub fn undo(&mut self) -> Vec<usize> {
        let Some(step) = self.history.last().map(|change| change.step) else {
            return Vec::new();
        };
        let mut undone = Vec::new();
        while let Some(change) = self.history.pop_if(|change| change.step == step) {
            self.verdicts[change.index] = change.previous;
            self.position = change.index;
            undone.push(change.index);
        }
        undone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTHING: [usize; 0] = [];

    fn verdict(decision: Decision, size: u64) -> Verdict {
        let stamp = Some(Stamp { size, modified: 0 });
        Verdict { decision, stamp }
    }

    #[test]
    fn navigation_stops_at_both_ends() {
        let mut triage = Triage::new(2);
        triage.go_previous();
        assert_eq!(triage.position(), 0);
        triage.go_next();
        triage.go_next();
        assert_eq!(triage.position(), 1);
        triage.go_to(99);
        assert_eq!(triage.position(), 1);
    }

    #[test]
    fn undecided_photos_are_found_ahead_first() {
        let mut triage = Triage::new(4);
        triage.decide(1, verdict(Decision::Keep, 1));
        triage.go_to_undecided(1);
        assert_eq!(triage.position(), 2);
        triage.decide(2, verdict(Decision::Keep, 1));
        triage.decide(3, verdict(Decision::Keep, 1));
        triage.go_to_undecided(1);
        assert_eq!(triage.position(), 0);
        triage.decide(0, verdict(Decision::Keep, 1));
        triage.go_to_undecided(4);
        assert_eq!(triage.position(), 3);
    }

    #[test]
    fn counts_and_size_follow_decisions() {
        let mut triage = Triage::new(4);
        triage.decide(0, verdict(Decision::Keep, 1));
        triage.decide(1, verdict(Decision::Reject, 20));
        triage.decide(3, verdict(Decision::Reject, 300));
        let expected = Counts {
            kept: 1,
            rejected: 2,
            undecided: 1,
        };
        assert_eq!(triage.counts(), expected);
        assert_eq!(triage.rejected().collect::<Vec<_>>(), [1, 3]);
        assert_eq!(triage.rejected_size(), 320);
    }

    #[test]
    fn undo_restores_the_previous_decision() {
        let mut triage = Triage::new(1);
        triage.decide(0, verdict(Decision::Keep, 1));
        triage.decide(0, verdict(Decision::Reject, 1));
        assert_eq!(triage.undo(), [0]);
        assert_eq!(triage.decision(0), Some(Decision::Keep));
        assert_eq!(triage.undo(), [0]);
        assert_eq!(triage.decision(0), None);
        assert_eq!(triage.undo(), NOTHING);
    }

    #[test]
    fn removed_photos_leave_the_others_as_they_were() {
        let mut triage = Triage::new(5);
        triage.decide(1, verdict(Decision::Reject, 1));
        triage.decide(2, verdict(Decision::Keep, 1));
        triage.decide(4, verdict(Decision::Reject, 1));
        triage.go_to(3);
        triage.remove(&[1, 4]);
        assert_eq!(triage.position(), 2);
        assert_eq!(triage.decision(1), Some(Decision::Keep));
        assert_eq!(triage.counts().undecided, 2);
        assert_eq!(triage.undo(), [1]);
        assert_eq!(triage.position(), 1);
        assert_eq!(triage.counts().undecided, 3);
        assert_eq!(triage.undo(), NOTHING);
        triage.remove(&[0, 1, 2]);
        assert_eq!(triage.counts(), Counts::default());
    }

    #[test]
    fn forgotten_decisions_cannot_be_undone() {
        let mut triage = Triage::new(2);
        triage.decide(0, verdict(Decision::Keep, 1));
        triage.decide(0, verdict(Decision::Reject, 1));
        triage.forget(0);
        assert_eq!(triage.decision(0), None);
        assert_eq!(triage.undo(), NOTHING);
    }

    #[test]
    fn decisions_made_together_are_undone_together() {
        let mut triage = Triage::new(4);
        triage.decide(0, verdict(Decision::Keep, 1));
        let together = [2, 1, 3].map(|index| (index, verdict(Decision::Reject, 1)));
        triage.decide_together(&together);
        assert_eq!(triage.counts().rejected, 3);
        assert_eq!(triage.undo(), [3, 1, 2]);
        assert_eq!(triage.position(), 2);
        assert_eq!(triage.counts().kept, 1);
        // Losing a photo of a group must not tie the others to an earlier decision.
        triage.decide_together(&together);
        triage.forget(2);
        assert_eq!(triage.undo(), [3, 1]);
        assert_eq!(triage.counts().kept, 1);
    }

    #[test]
    fn a_hundred_decisions_can_be_undone() {
        let mut triage = Triage::new(100);
        for index in 0..100 {
            triage.decide(index, verdict(Decision::Reject, 1));
        }
        assert_eq!(triage.counts().undecided, 0);
        for index in (0..100).rev() {
            assert_eq!(triage.undo(), [index]);
        }
        assert_eq!(triage.counts().undecided, 100);
        assert_eq!(triage.position(), 0);
    }
}
