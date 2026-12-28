//! Start/stop recording. While a recording runs, the replay buffer queues every
//! new packet for it, and this thread streams them into an MP4 a few times a
//! second. Nothing piles up in memory, so recordings can run as long as the
//! disk allows.

use crate::prelude::*;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::rt::Mutex;
use crate::rt::thread::{self, JoinHandle};
use crate::rt::{fs, path};

use crate::clock::{self, SECOND};
use crate::log;
use crate::mux::Mp4Writer;
use crate::ring::Ring;

#[derive(Clone)]
pub struct Saved {
    pub path: String,
    pub size: u64,
    pub seconds: u32,
    /// The display mode or capture settings changed, which ended the recording
    /// early.
    pub cut_short: bool,
}

pub type Outcome = core::result::Result<Saved, String>;

pub struct Recording {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle>,
    result: Arc<Mutex<Option<Outcome>>>,
    /// When it started, on the shared clock.
    pub started: i64,
}

impl Recording {
    /// Start recording into `path`. `done` is called from the recording
    /// thread once the file is finished (or failed).
    #[allow(dead_code)] // Existing API; new callers should handle try_start errors.
    pub fn start(ring: Arc<Mutex<Ring>>, path: String, done: impl FnOnce(Outcome) + Send + 'static) -> Self {
        Self::try_start(ring, path, done).expect("couldn't start recording")
    }

    #[allow(dead_code)] // Exact-path API; app reserves a shared filename first.
    pub fn try_start(
        ring: Arc<Mutex<Ring>>,
        path: String,
        done: impl FnOnce(Outcome) + Send + 'static,
    ) -> crate::rt::Result<Self> {
        Self::start_output(ring, fs::PendingFile::reserve(&path)?, done)
    }

    pub fn start_output(
        ring: Arc<Mutex<Ring>>,
        output: fs::PendingFile,
        done: impl FnOnce(Outcome) + Send + 'static,
    ) -> crate::rt::Result<Self> {
        ring.lock().start_recording();
        let stop = Arc::new(AtomicBool::new(false));
        let result = Arc::new(Mutex::new(None));
        let thread = {
            let stop = stop.clone();
            let result = result.clone();
            let worker_ring = ring.clone();
            thread::try_spawn("record", move || {
                let outcome = write(&worker_ring, output, &stop);
                worker_ring.lock().stop_recording();
                match &outcome {
                    Ok(s) => log!("recorded {} ({} bytes, {} s)", s.path, s.size, s.seconds),
                    Err(e) => {
                        log!("recording failed: {e}");
                    }
                }
                *result.lock() = Some(outcome.clone());
                done(outcome);
            })
        };
        let thread = match thread {
            Ok(worker) => worker,
            Err(e) => {
                ring.lock().stop_recording();
                return Err(e);
            }
        };
        log!("recording started");
        Ok(Self { stop, thread: Some(thread), result, started: clock::now() })
    }

    /// Only takes a result after the worker exits; never blocks the UI.
    pub fn poll(&mut self) -> Option<Outcome> {
        if !self.thread.as_ref().is_some_and(|t| t.is_finished()) {
            return None;
        }
        self.thread.take().unwrap().join();
        self.result.lock().take()
    }

    /// Ask the recording to finish. The file is done when `done` is called.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub fn seconds(&self) -> u32 {
        ((clock::now() - self.started) / SECOND) as u32
    }
}

impl Drop for Recording {
    /// Finishes the file before returning.
    fn drop(&mut self) {
        self.stop();
        if let Some(t) = self.thread.take() {
            t.join();
        }
    }
}

fn write(ring: &Mutex<Ring>, output: fs::PendingFile, stop: &AtomicBool) -> Outcome {
    let file = output.path().to_string();
    let names = ring.lock().audio_names();
    let mut w = Mp4Writer::create_output(output, names).map_err(|e| e.to_string())?;
    let mut stop_at = None;
    let mut cut_short = false;
    loop {
        if stop_at.is_none() && stop.load(Ordering::Relaxed) {
            stop_at = Some(clock::now());
            // Audio is mixed a little behind real time; let it catch up.
            thread::sleep_ms(300);
        }
        let batch = ring.lock().take_recorded();
        // After an early end the ring may already hold the next format.
        if !batch.ended {
            if let Some(f) = batch.format {
                w.set_format(f);
            }
        }
        let wanted = |pts: i64| stop_at.is_none_or(|t| pts <= t);
        for p in batch.video.iter().filter(|p| wanted(p.pts)) {
            w.video(p).map_err(|e| e.to_string())?;
        }
        for (track, p) in batch.audio.iter().filter(|(_, p)| wanted(p.pts)) {
            w.audio(*track, p).map_err(|e| e.to_string())?;
        }
        if stop_at.is_some() {
            break;
        }
        if batch.ended {
            cut_short = true;
            break;
        }
        for _ in 0..5 {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            thread::sleep_ms(50);
        }
    }
    let seconds = w.seconds();
    let size = w.finish().map_err(|e| e.to_string())?;
    Ok(Saved { path: file, size, seconds, cut_short })
}

/// A file name in `folder` that isn't taken yet: "stem.mp4", "stem (2).mp4"...
#[allow(dead_code)] // Compatibility preview only: never use it as a reservation.
pub fn unused_path(folder: &str, stem: &str) -> String {
    (1..)
        .map(|n| path::join(folder, &if n == 1 { format!("{stem}.mp4") } else { format!("{stem} ({n}).mp4") }))
        .find(|p| !fs::exists(p))
        .unwrap()
}

/// Atomically reserve a free stem. Both clips and normal recordings use this
/// same namespace, including .part reservations held by other writers.
pub fn reserve_path(folder: &str, stem: &str) -> crate::rt::Result<fs::PendingFile> {
    for n in 1..=10_000 {
        let name = if n == 1 { format!("{stem}.mp4") } else { format!("{stem} ({n}).mp4") };
        match fs::PendingFile::reserve(&path::join(folder, &name)) {
            Ok(output) => return Ok(output),
            Err(e) if fs::is_exists_error(&e) => continue,
            Err(e) => return Err(e),
        }
    }
    Err(crate::rt::error("too many clips with the same name"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    #[test]
    fn concurrent_clip_and_recording_reservations_do_not_collide() {
        let dir = TestDir::new();
        std::fs::write(dir.file("same second.mp4"), b"preexisting").unwrap();
        let gate = Arc::new(std::sync::Barrier::new(2));
        let mut workers = Vec::new();
        for data in [b"clip".as_slice(), b"recording".as_slice()] {
            let folder = dir.0.to_string_lossy().into_owned();
            let gate = gate.clone();
            workers.push(std::thread::spawn(move || {
                let mut output = reserve_path(&folder, "same second").unwrap();
                gate.wait(); // both reservations must coexist
                let mut file = output.take_file();
                file.write_all(data).unwrap();
                file.sync_all().unwrap();
                drop(file);
                output.commit().unwrap()
            }));
        }
        let paths: Vec<_> = workers.into_iter().map(|t| t.join().unwrap()).collect();
        assert_ne!(paths[0], paths[1]);
        assert_eq!(fs::read(&paths[0]).unwrap(), b"clip");
        assert_eq!(fs::read(&paths[1]).unwrap(), b"recording");
        assert_eq!(fs::read(&dir.file("same second.mp4")).unwrap(), b"preexisting");
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 3);
    }

    #[test]
    fn failed_empty_recording_removes_only_its_owned_partial_output() {
        let dir = TestDir::new();
        let path = dir.file("record.mp4");
        let ring = Arc::new(Mutex::new(Ring::new(60)));
        let mut recording = Recording::try_start(ring, path.clone(), |_| {}).unwrap();
        recording.stop();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let result = loop {
            if let Some(result) = recording.poll() {
                break result;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert!(result.is_err());
        assert!(!fs::exists(&path));
        assert!(!fs::exists(&format!("{path}.part")));
    }
}
