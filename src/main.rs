#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// The `nostd` feature drops Rust's std (and, in build-tiny.ps1, the C
// runtime too): see rt.rs. Default builds and tests use std as usual; the
// code goes through rt's small wrappers either way.
#![cfg_attr(all(feature = "nostd", not(test)), no_std, no_main)]

// Without std, format!/vec! come from alloc.
#[cfg_attr(all(feature = "nostd", not(test)), macro_use)]
extern crate alloc;

mod app;
mod audio;
#[cfg(test)]
mod audio_acceptance;
mod capture;
mod capture_health;
mod clock;
mod config;
mod cursor;
mod encoder;
mod icon;
mod jobs;
mod library;
mod logging;
mod mux;
mod pipeline;
mod prelude;
mod profiles;
mod record;
mod ring;
mod rt;
mod settings;
mod source_picker;
#[cfg(test)]
mod test_support;
mod theme;
mod thumbnails;
mod util;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM};
use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFShutdown, MFStartup};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::{ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
use windows::core::w;

use config::Config;

/// CI sets BUFFERLESS_VERSION to the release being built (Cargo.toml's
/// version isn't bumped for every automatic release).
pub const VERSION: &str = match option_env!("BUFFERLESS_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

fn main() {
    unsafe {
        // The manifest already sets this; harmless if it fails.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // Explicit controls never launch another recorder or activate settings.
        #[cfg(not(feature = "nostd"))]
        if let Some(message) = std::env::args().find_map(|a| match a.as_str() {
            "--quit" => Some(windows::Win32::UI::WindowsAndMessaging::WM_CLOSE),
            "--stop-capture" => Some(app::WM_STOP_CAPTURE),
            "--resume-capture" => Some(app::WM_RESUME_CAPTURE),
            _ => None,
        }) {
            if let Ok(hwnd) = FindWindowW(app::WINDOW_CLASS, None) {
                let _ = PostMessageW(Some(hwnd), message, WPARAM(0), LPARAM(0));
            }
            return;
        }

        // Single instance: a second launch just opens the running one's settings.
        let _mutex = CreateMutexW(None, true, w!("Local\\Minimal Clip.SingleInstance"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(hwnd) = FindWindowW(app::WINDOW_CLASS, None) {
                let _ = PostMessageW(Some(hwnd), app::WM_SHOW_SETTINGS, WPARAM(0), LPARAM(0));
            }
            return;
        }

        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
            log!("Media Foundation unavailable: {e}");
            return;
        }
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES,
        });

        let dir = Config::dir();
        let _ = rt::fs::create_dir_all(&dir);
        let first_run = !rt::fs::exists(&rt::path::join(&dir, "config.toml"));
        logging::init(&rt::path::join(&dir, "minimal-clip.log"));
        log!("minimal-clip {VERSION} starting");

        // Explicit opt-in integration check; normal launches remain tray-only.
        #[cfg(not(feature = "nostd"))]
        if std::env::args().any(|a| a == "--capture-test") {
            capture_test();
            let _ = MFShutdown();
            return;
        }

        #[cfg(not(feature = "nostd"))]
        let show_settings = !std::env::args().any(|a| a == "--background");
        #[cfg(feature = "nostd")]
        let show_settings = first_run;
        app::run(first_run, show_settings);

        let _ = MFShutdown();
        log!("bye");
    }
}

/// Exercise the real capture/encode/mux path without interacting with a game.
/// Writes two overlapping clips so independent saved lengths can be inspected.
#[cfg(not(feature = "nostd"))]
fn capture_test() {
    use alloc::sync::Arc;
    let mut cfg = Config::default();
    if let Some(path) = std::env::args().skip_while(|a| a != "--test-output").nth(1) {
        cfg.save_folder = path;
    }
    cfg.replay_seconds = 60;
    cfg.start_with_windows = false;
    let ring = Arc::new(rt::Mutex::new(ring::Ring::new(cfg.replay_seconds)));
    let pipeline = pipeline::Pipeline::start(&cfg, ring.clone());
    std::thread::sleep(std::time::Duration::from_secs(35));
    let result = (|| -> Result<String, String> {
        rt::fs::create_dir_all(&cfg.save_folder).map_err(|e| e.to_string())?;
        let mut report = String::new();
        for seconds in [10, 30] {
            let clip = ring.lock().snapshot(seconds).ok_or("No encoded video captured")?;
            let path = rt::path::join(&cfg.save_folder, &format!("capture-test-{seconds}s.mp4"));
            let size = mux::write_mp4(&path, &clip).map_err(|e| e.to_string())?;
            let duration = (clip.video.last().unwrap().pts - clip.video[0].pts) as f64 / clock::SECOND as f64;
            report.push_str(&format!("{path}: {duration:.3}s, {size} bytes, {} audio tracks\n", clip.audio.len()));
            if duration < seconds as f64 || duration > seconds as f64 + 2.0 {
                return Err(format!("Unexpected captured duration: {duration}"));
            }
        }
        Ok(report)
    })();
    drop(pipeline);
    let report = match result {
        Ok(s) => format!("PASS\n{s}"),
        Err(e) => format!("FAIL\n{e}\n"),
    };
    log!("capture test: {report}");
    let _ = rt::fs::write(&rt::path::join(&cfg.save_folder, "capture-test.txt"), report.as_bytes());
}
