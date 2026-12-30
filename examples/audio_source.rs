//! Opt-in quiet audio fixture. Copy under a separate exe name to test isolation.
#![windows_subsystem = "windows"]
#[path = "support/tone.rs"]
mod tone;
fn main() {
    let hz = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(660.0);
    let _tone = tone::Tone::start(hz);
    std::thread::sleep(std::time::Duration::from_secs(120));
}
