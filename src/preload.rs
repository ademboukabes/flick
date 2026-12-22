//! Decodes photos on background threads, most urgent first.

use std::fs;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use crate::decode::{DecodeError, DecodedPhoto, decode_photo};
use crate::info::Info;
use crate::series::Look;
use crate::stamp::Stamp;

/// Photos decoded ahead of the current one.
const AHEAD: usize = 3;
/// More threads would decode photos nobody waits for and use more memory.
const MAX_WORKERS: usize = 4;

/// Lists the photos worth having in memory around `position`, most urgent first.
pub fn window(position: usize, len: usize) -> impl Iterator<Item = usize> {
    let ahead = (position..len).take(1 + AHEAD);
    ahead.chain(position.checked_sub(1))
}

/// A photo to decode at a given size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Job {
    /// Index of the photo in its folder.
    pub index: usize,
    /// Largest size to decode, in pixels.
    pub bounds: [usize; 2],
}

/// Outcome of a [`Job`].
#[derive(Debug)]
pub struct Loaded {
    /// The job that was run.
    pub job: Job,
    /// The file as it was just before decoding.
    pub stamp: Option<Stamp>,
    /// The photo, or why it cannot be shown.
    pub photo: Result<DecodedPhoto, DecodeError>,
    /// What the photo looks like, if it can be shown.
    pub look: Option<Look>,
    /// How the photo was taken.
    pub info: Info,
}

/// Pool of decoding threads for one folder. Dropping it stops them.
pub struct Preloader {
    shared: Arc<Shared>,
}

struct Shared {
    paths: Arc<[PathBuf]>,
    notify: Box<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
    work_available: Condvar,
}

#[derive(Default)]
struct State {
    /// Index of the photo on screen.
    current: usize,
    wanted: Vec<Job>,
    running: Vec<Job>,
    finished: Vec<Loaded>,
    stopped: bool,
}

impl Preloader {
    /// Starts the threads. `notify` is called whenever a photo is ready.
    #[must_use]
    pub fn new(paths: Arc<[PathBuf]>, notify: impl Fn() + Send + Sync + 'static) -> Self {
        let shared = Arc::new(Shared {
            paths,
            notify: Box::new(notify),
            state: Mutex::default(),
            work_available: Condvar::new(),
        });
        // Leave one core to the interface.
        let cores = thread::available_parallelism().map_or(1, NonZeroUsize::get);
        for _ in 0..cores.saturating_sub(1).clamp(1, MAX_WORKERS) {
            let shared = Arc::clone(&shared);
            thread::spawn(move || shared.work());
        }
        Self { shared }
    }

    /// Replaces the wanted jobs, most urgent first, and takes the finished ones.
    ///
    /// `current` is the photo on screen: no other job starts while it is decoding.
    ///
    /// Jobs that are no longer wanted are dropped, unless already decoding. Doing
    /// both under one lock guarantees that a job is never run twice.
    #[must_use]
    pub fn exchange(&self, current: usize, wanted: Vec<Job>) -> Vec<Loaded> {
        let mut state = self.shared.lock();
        let finished = std::mem::take(&mut state.finished);
        state.current = current;
        state.wanted = wanted;
        state
            .wanted
            .retain(|job| finished.iter().all(|loaded| loaded.job != *job));
        if !state.wanted.is_empty() {
            self.shared.work_available.notify_all();
        }
        finished
    }
}

impl Drop for Preloader {
    fn drop(&mut self) {
        self.shared.lock().stopped = true;
        self.shared.work_available.notify_all();
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Every update leaves the state valid, so a panic elsewhere is harmless.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn work(&self) {
        while let Some(job) = self.next_job() {
            let path = &self.paths[job.index];
            // Taken first, so that a change while reading is noticed later.
            let stamp = Stamp::of(path);
            let encoded = fs::read(path);
            // The user may have moved on during a slow read.
            if !self.keep_running(job) {
                continue;
            }
            let info = encoded.as_deref().map(Info::of_photo).unwrap_or_default();
            let photo = encoded
                .map_err(DecodeError::from)
                .and_then(|encoded| decode_photo(&encoded, job.bounds));
            let look = photo
                .as_ref()
                .ok()
                .map(|photo| Look::of(&photo.image, info.taken));
            self.finish(Loaded {
                job,
                stamp,
                photo,
                look,
                info,
            });
            (self.notify)();
        }
    }

    /// Waits for a job, or returns `None` once the preloader is dropped.
    fn next_job(&self) -> Option<Job> {
        let mut state = self.lock();
        loop {
            if state.stopped {
                return None;
            }
            if let Some(job) = state.start_next() {
                return Some(job);
            }
            state = self
                .work_available
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn keep_running(&self, job: Job) -> bool {
        let mut state = self.lock();
        let wanted = !state.stopped && state.wanted.contains(&job);
        if !wanted {
            state.running.retain(|running| *running != job);
            self.work_available.notify_all();
        }
        wanted
    }

    fn finish(&self, loaded: Loaded) {
        let mut state = self.lock();
        state.running.retain(|job| *job != loaded.job);
        state.wanted.retain(|job| *job != loaded.job);
        state.finished.push(loaded);
        // The other threads may have been waiting for the current photo.
        self.work_available.notify_all();
    }
}

impl State {
    fn start_next(&mut self) -> Option<Job> {
        if self.running.iter().any(|job| job.index == self.current) {
            return None;
        }
        let job = *self.wanted.iter().find(|job| !self.running.contains(job))?;
        self.running.push(job);
        Some(job)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    const BOUNDS: [usize; 2] = [100, 100];

    fn job(index: usize) -> Job {
        Job {
            index,
            bounds: BOUNDS,
        }
    }

    #[test]
    fn window_starts_with_the_current_photo_and_stays_in_the_folder() {
        let window = |position, len| window(position, len).collect::<Vec<_>>();
        assert_eq!(window(5, 10), [5, 6, 7, 8, 4]);
        assert_eq!(window(0, 10), [0, 1, 2, 3]);
        assert_eq!(window(9, 10), [9, 8]);
        assert_eq!(window(0, 1), [0]);
    }

    #[test]
    fn jobs_start_by_urgency_and_only_once() {
        let mut state = State {
            current: 4,
            wanted: vec![job(5), job(6)],
            ..State::default()
        };
        assert_eq!(state.start_next(), Some(job(5)));
        assert_eq!(state.start_next(), Some(job(6)));
        assert_eq!(state.start_next(), None);
    }

    #[test]
    fn nothing_competes_with_the_photo_on_screen() {
        let mut state = State {
            current: 5,
            wanted: vec![job(5), job(6)],
            ..State::default()
        };
        assert_eq!(state.start_next(), Some(job(5)));
        assert_eq!(state.start_next(), None);
        state.running.clear();
        state.wanted.remove(0);
        assert_eq!(state.start_next(), Some(job(6)));
    }

    #[test]
    fn unreadable_photos_are_reported_without_stopping_the_others() {
        let folder = tempfile::tempdir().unwrap();
        let paths: Vec<_> = ["a.jpg", "b.jpg", "missing.jpg"]
            .map(|name| folder.path().join(name))
            .into();
        fs::write(&paths[0], b"damaged").unwrap();
        fs::write(&paths[1], tiny_jpeg()).unwrap();

        let (sender, ready) = mpsc::channel();
        let preloader = Preloader::new(paths.into(), move || {
            // The receiver is gone once the test has ended.
            let _ = sender.send(());
        });
        let mut loaded = preloader.exchange(0, vec![job(0), job(1), job(2)]);
        while loaded.len() < 3 {
            ready.recv_timeout(Duration::from_secs(10)).unwrap();
            let missing = (0..3)
                .filter(|index| loaded.iter().all(|done| done.job.index != *index))
                .map(job)
                .collect();
            loaded.extend(preloader.exchange(0, missing));
        }

        loaded.sort_by_key(|done| done.job.index);
        let readable: Vec<_> = loaded.iter().map(|done| done.photo.is_ok()).collect();
        assert_eq!(readable, [false, true, false]);
    }

    fn tiny_jpeg() -> Vec<u8> {
        let image = turbojpeg::Image {
            pixels: [128; 8 * 8 * 3].as_slice(),
            width: 8,
            pitch: 8 * 3,
            height: 8,
            format: turbojpeg::PixelFormat::RGB,
        };
        turbojpeg::compress(image, 90, turbojpeg::Subsamp::None)
            .unwrap()
            .to_vec()
    }
}
