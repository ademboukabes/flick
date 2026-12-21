//! Tracks the current photo and what the user decided for each one.

/// What the user wants to do with a photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Leave the photo where it is.
    Keep,
    /// Set the photo aside.
    Reject,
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
    index: usize,
    previous: Option<Decision>,
}

/// A sorting session, with unlimited undo.
#[derive(Debug)]
pub struct Triage {
    decisions: Vec<Option<Decision>>,
    position: usize,
    history: Vec<Change>,
}

impl Triage {
    /// Starts a session at `position`.
    ///
    /// # Panics
    ///
    /// Panics if `position` is not the index of one of the `len` photos.
    #[must_use]
    pub fn new(len: usize, position: usize) -> Self {
        assert!(position < len, "position {position} out of {len} photos");
        Self {
            decisions: vec![None; len],
            position,
            history: Vec::new(),
        }
    }

    /// Returns the index of the current photo.
    #[must_use]
    pub fn position(&self) -> usize {
        self.position
    }

    /// Returns the decision for the current photo.
    #[must_use]
    pub fn current(&self) -> Option<Decision> {
        self.decisions[self.position]
    }

    /// Counts the photos in each state.
    #[must_use]
    pub fn counts(&self) -> Counts {
        self.decisions
            .iter()
            .fold(Counts::default(), |mut counts, decision| {
                match decision {
                    Some(Decision::Keep) => counts.kept += 1,
                    Some(Decision::Reject) => counts.rejected += 1,
                    None => counts.undecided += 1,
                }
                counts
            })
    }

    /// Moves to the next photo, or stays on the last one.
    pub fn go_next(&mut self) {
        self.position = (self.position + 1).min(self.decisions.len() - 1);
    }

    /// Moves to the previous photo, or stays on the first one.
    pub fn go_previous(&mut self) {
        self.position = self.position.saturating_sub(1);
    }

    /// Records a decision for the current photo, then moves to the next one.
    pub fn decide(&mut self, decision: Decision) {
        let previous = self.decisions[self.position].replace(decision);
        self.history.push(Change {
            index: self.position,
            previous,
        });
        self.go_next();
    }

    /// Reverts the last decision and returns to its photo.
    pub fn undo(&mut self) {
        if let Some(Change { index, previous }) = self.history.pop() {
            self.decisions[index] = previous;
            self.position = index;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_stops_at_both_ends() {
        let mut triage = Triage::new(2, 0);
        triage.go_previous();
        assert_eq!(triage.position(), 0);
        triage.go_next();
        triage.go_next();
        assert_eq!(triage.position(), 1);
        assert_eq!(triage.counts().undecided, 2);
    }

    #[test]
    fn deciding_moves_to_the_next_photo() {
        let mut triage = Triage::new(3, 0);
        triage.decide(Decision::Keep);
        triage.decide(Decision::Reject);
        assert_eq!(triage.position(), 2);
        let expected = Counts {
            kept: 1,
            rejected: 1,
            undecided: 1,
        };
        assert_eq!(triage.counts(), expected);
    }

    #[test]
    fn undo_restores_the_previous_decision() {
        let mut triage = Triage::new(1, 0);
        triage.decide(Decision::Keep);
        triage.decide(Decision::Reject);
        triage.undo();
        assert_eq!(triage.current(), Some(Decision::Keep));
        triage.undo();
        assert_eq!(triage.current(), None);
    }

    #[test]
    fn a_hundred_decisions_can_be_undone() {
        let mut triage = Triage::new(100, 0);
        for index in 0..100 {
            triage.decide(if index % 3 == 0 {
                Decision::Reject
            } else {
                Decision::Keep
            });
        }
        assert_eq!(triage.counts().undecided, 0);
        for _ in 0..100 {
            triage.undo();
        }
        assert_eq!(triage.counts().undecided, 100);
        assert_eq!(triage.position(), 0);
        triage.undo();
        assert_eq!(triage.position(), 0);
    }
}
