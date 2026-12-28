//! Owns the capture threads. Stopping joins them, so a restart with new
//! settings never has two encoders fighting over the GPU.

use crate::prelude::*;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::rt::Mutex;
use crate::rt::thread::{self, JoinHandle};

use crate::audio;
use crate::capture::{self, VideoConfig};
use crate::config::Config;
use crate::ring::Ring;

pub struct Pipeline {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle>,
    pub status: Arc<Mutex<String>>,
    audio_levels: Arc<Mutex<audio::Levels>>,
    target_pid: Arc<AtomicU32>,
    pub health: Arc<Mutex<crate::capture_health::Health>>,
}

impl Pipeline {
    pub fn start(cfg: &Config, ring: Arc<Mutex<Ring>>) -> Self {
        let audio = cfg.audio_config();
        let audio_tracks = audio.track_names();
        let audio_levels = Arc::new(Mutex::new(audio.levels()));
        let target_pid = Arc::new(AtomicU32::new(0));
        let health = Arc::new(Mutex::new(crate::capture_health::Health::default()));
        {
            let mut ring = ring.lock();
            ring.set_keep(cfg.replay_seconds);
            ring.set_audio_tracks(audio_tracks.clone());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new("Starting...".to_string()));
        let mut threads = Vec::new();

        let video = VideoConfig {
            monitor: cfg.monitor as usize,
            program: cfg.capture_program.clone(),
            title: cfg.capture_title.clone(),
            fps: cfg.fps,
            bitrate: cfg.bitrate_mbps * 1_000_000,
            height: cfg.resolution,
            cursor: cfg.capture_cursor,
            keep_stretched: cfg.keep_stretched,
        };
        {
            let (ring, stop, status) = (ring.clone(), stop.clone(), status.clone());
            let target_pid = target_pid.clone();
            let health = health.clone();
            threads.push(thread::spawn("video", move || capture::run(video, ring, stop, status, target_pid, health)));
        }

        if !audio_tracks.is_empty() {
            let (ring, stop) = (ring.clone(), stop.clone());
            let levels = audio_levels.clone();
            let audio_pid = target_pid.clone();
            threads.push(thread::spawn("audio", move || audio::run(audio, ring, stop, audio_pid, levels)));
        }

        Self { stop, threads, status, audio_levels, target_pid, health }
    }

    pub fn set_audio_levels(&self, cfg: &Config) {
        *self.audio_levels.lock() = cfg.audio_config().levels();
    }
    pub fn status(&self) -> String {
        self.status.lock().clone()
    }
    pub fn target_pid(&self) -> u32 {
        self.target_pid.load(Ordering::Acquire)
    }

    pub fn is_live(&self) -> bool {
        self.health.lock().phase == crate::capture_health::Phase::Live
    }

    pub fn recovery_message(&self) -> Option<String> {
        let h = self.health.lock();
        if h.phase != crate::capture_health::Phase::Recovering {
            return None;
        }
        let seconds = ((h.retry_at - crate::clock::now()).max(0) + crate::clock::SECOND - 1) / crate::clock::SECOND;
        Some(format!("Reconnecting capture · retry in {seconds}s"))
    }

    pub fn continuity_hint(&self) -> String {
        let h = self.health.lock();
        let mut text = if h.source_quiet(crate::clock::now()) {
            " · source quiet; capture continues".into()
        } else {
            String::new()
        };
        if h.dropped_frames > 0 {
            text.push_str(&format!(" · {} dropped frames", h.dropped_frames));
        }
        text
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for t in self.threads.drain(..) {
            let name = t.name();
            t.join();
            crate::log!("pipeline: {name} thread stopped");
        }
    }
}
