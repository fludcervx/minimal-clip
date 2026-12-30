//! The tray app: hidden window, tray icon, global hotkeys, clip saving and
//! recordings.

use crate::prelude::*;

use alloc::sync::Arc;
use core::cell::RefCell;

use crate::rt::Mutex;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::config::Config;
use crate::jobs::Jobs;
use crate::pipeline::Pipeline;
use crate::record::{self, Recording};
use crate::ring::Ring;
use crate::rt::{self, UiCell, fs, path};
use crate::util::{copy_wide, hotkey_name, wide};
use crate::{clock, icon, log, mux, settings, theme, util};

const WM_TRAY: u32 = WM_APP + 1;
const WM_CLIP_SAVED: u32 = WM_APP + 2;
/// Posted by a second instance to ask us to show settings.
pub const WM_SHOW_SETTINGS: u32 = WM_APP + 3;
const WM_RECORDING_SAVED: u32 = WM_APP + 4;
pub const WM_STOP_CAPTURE: u32 = WM_APP + 5;
pub const WM_RESUME_CAPTURE: u32 = WM_APP + 6;
const WM_CAPTURE_STOPPED: u32 = WM_APP + 7;
#[cfg(test)]
const WM_TEST_CAPTURE_STATE: u32 = WM_APP + 100;
const TRAY_KEY_SELECT: u32 = NIN_SELECT | 1;
pub const WINDOW_CLASS: PCWSTR = w!("Minimal ClipTrayWindow");

const HOTKEY_SAVE: i32 = 1;
const HOTKEY_RECORD: i32 = 2;
const TIMER_STATUS: usize = 1;

const CMD_SAVE: usize = 100;
const CMD_OPEN_FOLDER: usize = 101;
const CMD_SETTINGS: usize = 102;
const CMD_QUIT: usize = 103;
const CMD_RECORD: usize = 104;
const CMD_CAPTURE: usize = 105;
const MAX_SAVES: usize = 2;
type ClipOutcome = Result<(String, u64), String>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaptureState {
    Active,
    Stopping,
    Stopped,
}

struct TrayIcons {
    ok: HICON,
    error: HICON,
    recording: HICON,
}

impl TrayIcons {
    /// Matched to the taskbar theme: white on a dark taskbar, near-black on a
    /// light one. Errors dim the mark; recording adds a red dot.
    fn new() -> Self {
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
        let rgb = if util::taskbar_is_light() { [0x1f, 0x1f, 0x1f] } else { [0xff, 0xff, 0xff] };
        Self {
            ok: util::icon_from_rgba(size, &icon::glyph(size, rgb, 1.0)),
            error: util::icon_from_rgba(size, &icon::glyph(size, rgb, 0.4)),
            recording: util::icon_from_rgba(size, &icon::glyph_recording(size, rgb)),
        }
    }
}

impl Drop for TrayIcons {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.ok);
            let _ = DestroyIcon(self.error);
            let _ = DestroyIcon(self.recording);
        }
    }
}

struct App {
    hwnd: HWND,
    cfg: Config,
    ring: Arc<Mutex<Ring>>,
    /// Dropped before the pipeline, so a recording gets everything up to the
    /// moment it's stopped.
    recording: Option<Recording>,
    pipeline: Option<Pipeline>,
    capture_state: CaptureState,
    capture_stop: Option<rt::thread::JoinHandle>,
    restart_after_stop: bool,
    checkpoint: Jobs<ClipOutcome>,
    pending_apply: Option<Config>,
    apply_completion: Option<Result<(Config, ApplyOutcome), String>>,
    icons: TrayIcons,
    showing_error: bool,
    taskbar_created: u32,
    hotkey_ok: bool,
    record_hotkey_ok: bool,
    last_clip: Option<String>,
    last_save_message: String,
    saves: Jobs<ClipOutcome>,
    quitting: bool,
    profile_selector: crate::profiles::Selector,
    next_profile_check: i64,
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(worker) = self.capture_stop.take() {
            worker.join();
        }
    }
}

static APP: UiCell<RefCell<Option<App>>> = UiCell::new(RefCell::new(None));

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.borrow_mut().as_mut().map(f))
}

pub fn current_config() -> Config {
    with_app(|a| a.cfg.clone()).unwrap_or_default()
}

pub fn capture_state() -> (CaptureState, bool) {
    with_app(|a| (a.capture_state, a.quitting)).unwrap_or((CaptureState::Stopped, false))
}

pub fn toggle_capture() {
    with_app(|a| {
        if a.capture_state == CaptureState::Stopped {
            a.resume_capture();
        } else {
            a.stop_capture();
        }
    });
}

pub fn save_from_dashboard(seconds: u32) {
    with_app(|a| a.save_clip_seconds(seconds));
}
pub fn save_feedback() -> String {
    with_app(|a| a.last_save_message.clone()).unwrap_or_default()
}
pub fn toggle_record_from_dashboard() {
    with_app(App::toggle_recording);
}
pub fn record_label() -> String {
    with_app(|a| match &a.recording {
        None => "Start recording".into(),
        Some(r) if r.stopping() => "Finishing recording...".into(),
        Some(_) => "Stop recording".into(),
    })
    .unwrap_or_else(|| "Start recording".into())
}
pub fn open_clips() {
    open_clips_with(open_folder);
}
fn open_clips_with(open: impl FnOnce(&str, Option<&String>)) {
    // ShellExecute can dispatch timer/UI messages. Release APP before calling it.
    if let Some((folder, clip)) = with_app(|a| (a.cfg.save_folder.clone(), a.last_clip.clone())) {
        open(&folder, clip.as_ref());
    }
}
pub fn open_library_clip(path: &str) -> rt::Result<()> {
    let file = wide(path);
    unsafe {
        let result = ShellExecuteW(None, w!("open"), PCWSTR(file.as_ptr()), None, None, SW_SHOWNORMAL);
        if result.0 as isize <= 32 {
            return Err(rt::error("Windows could not start the default player. Check the file and MP4 association."));
        }
    }
    Ok(())
}
pub fn open_latest() {
    let last = with_app(|a| a.last_clip.clone()).flatten();
    if let Some(file) = last {
        let file = wide(&file);
        unsafe {
            ShellExecuteW(None, w!("open"), PCWSTR(file.as_ptr()), None, None, SW_SHOWNORMAL);
        }
    }
}

pub struct DashboardState {
    pub status: String,
    pub source: String,
    pub shortcut: String,
    pub recording: String,
    pub can_save: bool,
    pub can_record: bool,
    pub has_latest: bool,
}

/// Single lifecycle read for the dashboard. Recording and saving are independent
/// activities, so they must not hide whether the video source is actually live.
pub fn dashboard_state(requested: u32) -> DashboardState {
    with_app(|a| {
        let ring = a.ring.lock();
        let seconds = ring.seconds().min(a.cfg.replay_seconds);
        let recent = ring.video_recent() && a.pipeline.as_ref().is_some_and(|p| p.is_live());
        let recovery = a.pipeline.as_ref().and_then(|p| p.recovery_message());
        let active = a.capture_state == CaptureState::Active && !a.quitting;
        let mut status = if a.quitting {
            "Finishing files and closing...".into()
        } else {
            match a.capture_state {
                CaptureState::Stopped => "Stopped · screen/audio off; replay cleared".into(),
                CaptureState::Stopping => "Stopping capture · finishing files...".into(),
                CaptureState::Active if recovery.is_some() => recovery.unwrap(),
                CaptureState::Active if recent => {
                    format!("Live · buffering {seconds}s / {}s history", a.cfg.replay_seconds)
                }
                CaptureState::Active => "Waiting for source · open or restore the chosen window".into(),
            }
        };
        if active && seconds > 0 && requested > seconds {
            status.push_str(&format!(" · Save available ~{seconds}s"));
        }
        let recording = match &a.recording {
            Some(r) if r.stopping() => "Finishing recording...".into(),
            Some(r) => {
                let elapsed = r.seconds();
                format!(
                    "Recording · {}:{:02}{}",
                    elapsed / 60,
                    elapsed % 60,
                    if recent { "" } else { " · waiting for video" }
                )
            }
            None if a.saves.pending() > 0 => "Saving clip · capture continues".into(),
            None if a.cfg.record_hotkey_key != 0 && !a.record_hotkey_ok => "Record shortcut busy · Settings".into(),
            None => String::new(),
        };
        DashboardState {
            status,
            shortcut: if a.cfg.hotkey_key == 0 {
                "No save shortcut · Settings".into()
            } else if !a.hotkey_ok {
                "Save shortcut busy · Settings".into()
            } else {
                format!("Save shortcut: {}", hotkey_name(a.cfg.hotkey_modifiers, a.cfg.hotkey_key))
            },
            source: if !recent {
                "Video · waiting for a current source".into()
            } else if a.cfg.capture_program.is_empty() {
                format!("Video · screen {}", a.cfg.monitor + 1)
            } else if a.cfg.capture_title.is_empty() {
                format!("Video · program {}", a.cfg.capture_program)
            } else {
                format!("Video · {}", a.cfg.capture_title)
            },
            recording,
            can_save: active && seconds > 0 && a.saves.has_capacity(),
            can_record: active && a.recording.as_ref().map_or(recent, |r| !r.stopping()),
            has_latest: a.last_clip.is_some(),
        }
    })
    .unwrap_or_else(|| DashboardState {
        status: "Stopped".into(),
        source: "Choose video source".into(),
        shortcut: String::new(),
        recording: String::new(),
        can_save: false,
        can_record: false,
        has_latest: false,
    })
}
pub fn scope_summary() -> String {
    with_app(|a| {
        let mut source = if a.cfg.capture_program.is_empty() { format!("Whole display {}", a.cfg.monitor + 1) }
            else if a.cfg.capture_title.is_empty() { format!("Program window\r\n{}", a.cfg.capture_program) }
            else { format!("Selected window\r\n{}\r\n{}", a.cfg.capture_program, a.cfg.capture_title) };
        let live = a.ring.lock().video_recent() && a.pipeline.as_ref().is_some_and(|p| p.is_live());
        if !live {
            source = if a.capture_state == CaptureState::Stopped {"Capture off".into()} else {"Waiting for a current source".into()};
        }
        let pid = a.pipeline.as_ref().map_or(0, |p| p.target_pid());
        source.push_str(&if live { if pid != 0 { format!("\r\nLive · PID {pid}") } else { "\r\nLive display".into() } } else { "\r\nNot receiving video".into() });
        let audio=a.cfg.audio_config();
        let scope=if audio.target_track.is_some() {"Follows chosen app"} else if audio.system {"Whole system (all apps)"} else {"Selected apps only"};
        let extras=audio.apps.len().saturating_sub(audio.target_track.is_some() as usize);
        format!("VIDEO\r\n{}\r\n\r\n{} FPS / {} Mbps\r\n\r\nAUDIO\r\n{}\r\nSource level: {}%\r\nMicrophone: {}\r\nExtra apps: {}\r\n\r\n{}", source,a.cfg.fps,a.cfg.bitrate_mbps,scope,a.cfg.source_volume,if a.cfg.microphone {"on"} else {"off"},extras,if audio.system {"System mode can include chatter or music."} else {"Only chosen sources enter the recorded mix."})
    }).unwrap_or_default()
}
pub fn monitor_snapshot() -> (String, u32, Vec<crate::ring::AudioMeter>) {
    with_app(|a| {
        let status = a.pipeline.as_ref().map(|p| p.status()).unwrap_or_else(|| "Capture stopped".into());
        let ring = a.ring.lock();
        (
            match a.capture_state {
                CaptureState::Stopped => "Video capture off".into(),
                CaptureState::Stopping => "Stopping capture...".into(),
                CaptureState::Active if ring.video_recent() && a.pipeline.as_ref().is_some_and(|p| p.is_live()) => {
                    format!("Video capture active / {} FPS", a.cfg.fps)
                }
                CaptureState::Active => format!("Waiting for video. {status}"),
            },
            ring.seconds().min(a.cfg.replay_seconds),
            ring.audio_meters(),
        )
    })
    .unwrap_or_default()
}

pub fn request_exit() {
    with_app(App::request_quit);
}

pub fn run(first_run: bool, show_settings: bool) {
    run_config(first_run, Config::load(), show_settings);
}

fn run_config(first_run: bool, cfg: Config, show_settings: bool) {
    run_config_ready(first_run, cfg, show_settings, |_| {});
}

fn run_config_ready(first_run: bool, cfg: Config, show_settings: bool, ready: impl FnOnce(&mut App)) {
    unsafe {
        let instance = GetModuleHandleW(None).unwrap();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: WINDOW_CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        // A real (hidden) top-level window rather than a message-only one, so we
        // receive the TaskbarCreated broadcast when Explorer restarts.
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            WINDOW_CLASS,
            w!("Minimal Clip"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .unwrap();

        if cfg.start_with_windows {
            // Re-point the startup entry at this exe in case it was moved or
            // replaced by a newer build somewhere else.
            util::set_autostart(true);
        }
        if first_run {
            let _ = cfg.save();
        }
        theme::set_menu_theme(theme::is_dark(cfg.theme));
        let ring = Arc::new(Mutex::new(Ring::new(cfg.replay_seconds)));
        let pipeline = Pipeline::start(&cfg, ring.clone());
        let mut app = App {
            hwnd,
            ring,
            recording: None,
            pipeline: Some(pipeline),
            capture_state: CaptureState::Active,
            capture_stop: None,
            restart_after_stop: false,
            checkpoint: Jobs::new(1),
            pending_apply: None,
            apply_completion: None,
            icons: TrayIcons::new(),
            showing_error: false,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            hotkey_ok: false,
            record_hotkey_ok: false,
            last_clip: None,
            last_save_message: "Ready to save a local MP4.".into(),
            saves: Jobs::new(MAX_SAVES),
            quitting: false,
            profile_selector: Default::default(),
            next_profile_check: 0,
            cfg,
        };
        ready(&mut app);
        APP.with(|a| *a.borrow_mut() = Some(app));

        with_app(|a| {
            a.add_tray_icon();
            a.register_hotkeys();
            if first_run && a.hotkey_ok {
                a.notify(
                    "Minimal Clip is running",
                    &format!(
                        "Press {} to save the last {} seconds. Right-click the tray icon for settings.",
                        hotkey_name(a.cfg.hotkey_modifiers, a.cfg.hotkey_key),
                        a.cfg.clip_seconds
                    ),
                );
            }
        });
        SetTimer(Some(hwnd), TIMER_STATUS, 2000, None);
        if show_settings {
            let _ = PostMessageW(Some(hwnd), WM_SHOW_SETTINGS, WPARAM(0), LPARAM(0));
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if settings::pre_translate(&msg) {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // Close settings outside APP's borrow; destruction sends native messages.
        if let Some(hwnd) = settings::window() {
            let _ = DestroyWindow(hwnd);
        }
        // Dropping the app finishes any recording, then stops the pipeline
        // and joins its threads.
        if let Some(app) = APP.with(|a| a.borrow_mut().take()) {
            app.remove_tray_icon();
            if app.recording.is_some() {
                log!("finishing the recording before quitting");
            }
        }
    }
}

impl App {
    fn tray_data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, ..Default::default() }
    }

    fn current_icon(&self) -> HICON {
        if self.recording.is_some() {
            self.icons.recording
        } else if self.showing_error || self.capture_state != CaptureState::Active {
            self.icons.error
        } else {
            self.icons.ok
        }
    }

    fn add_tray_icon(&self) {
        let mut nid = self.tray_data();
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = self.current_icon();
        copy_wide(&mut nid.szTip, &self.tooltip());
        nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
        }
    }

    fn remove_tray_icon(&self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.tray_data());
        }
    }

    fn tooltip(&self) -> String {
        let status =
            self.pipeline.as_ref().map(|p| format!("{}{}", p.status(), p.continuity_hint())).unwrap_or_default();
        let (buffered, bytes) = {
            let ring = self.ring.lock();
            (ring.seconds(), ring.bytes())
        };
        // The ring keeps a few extra seconds so clips can start on a keyframe,
        // but a clip is never longer than the replay length.
        let buffered = buffered.min(self.cfg.replay_seconds);
        let mut tip = format!(
            "Minimal Clip\n{status}\n{buffered}s of {}s buffered ({} MB)",
            self.cfg.replay_seconds,
            bytes / 1_000_000
        );
        if let Some(r) = &self.recording {
            let s = r.seconds();
            tip = format!("{tip}\nRecording to a file: {}:{:02}", s / 60, s % 60);
        }
        if self.quitting {
            tip = format!(
                "Minimal Clip\nFinishing files before closing...\n{} clip save(s) pending",
                self.saves.pending()
            );
        } else if self.saves.pending() > 0 {
            tip = format!("{tip}\nSaving {} clip(s)...", self.saves.pending());
        }
        if !self.quitting && self.capture_state != CaptureState::Active {
            tip = match self.capture_state {
                CaptureState::Stopping => "Minimal Clip\nStopping screen and audio capture...".into(),
                CaptureState::Stopped => "Minimal Clip\nCapture stopped. Screen and audio off.\nReplay history cleared; resume to capture again.".into(),
                CaptureState::Active => tip,
            };
        }
        tip
    }

    fn refresh_tray(&mut self) {
        settings::update_capture_state(self.capture_state, self.quitting);
        let status = self.pipeline.as_ref().map(|p| p.status()).unwrap_or_default();
        self.showing_error =
            self.pipeline.as_ref().is_some_and(|p| p.recovery_message().is_some()) || status.contains("error");
        let mut nid = self.tray_data();
        nid.uFlags = NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        nid.hIcon = self.current_icon();
        copy_wide(&mut nid.szTip, &self.tooltip());
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn notify(&self, title: &str, text: &str) {
        let mut nid = self.tray_data();
        nid.uFlags = NIF_INFO;
        copy_wide(&mut nid.szInfoTitle, title);
        copy_wide(&mut nid.szInfo, text);
        nid.dwInfoFlags = NIIF_NONE | NIIF_NOSOUND;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    /// Notifications for things going as planned, which can be turned off.
    /// Problems are always shown.
    fn notify_success(&self, title: &str, text: &str) {
        if self.cfg.notifications {
            self.notify(title, text);
        }
    }

    fn register_hotkeys(&mut self) {
        let register = |id: i32, modifiers: u32, key: u32| unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd), id);
            key == 0 || RegisterHotKey(Some(self.hwnd), id, HOT_KEY_MODIFIERS(modifiers) | MOD_NOREPEAT, key).is_ok()
        };
        self.hotkey_ok = register(HOTKEY_SAVE, self.cfg.hotkey_modifiers, self.cfg.hotkey_key);
        self.record_hotkey_ok = register(HOTKEY_RECORD, self.cfg.record_hotkey_modifiers, self.cfg.record_hotkey_key);
        let mut taken = Vec::new();
        if !self.hotkey_ok {
            taken.push(hotkey_name(self.cfg.hotkey_modifiers, self.cfg.hotkey_key));
        }
        if !self.record_hotkey_ok {
            taken.push(hotkey_name(self.cfg.record_hotkey_modifiers, self.cfg.record_hotkey_key));
        }
        if !taken.is_empty() {
            let names = taken.join(" and ");
            log!("hotkey {names} is taken");
            let verb = if taken.len() > 1 { "are" } else { "is" };
            self.notify(
                "Hotkey unavailable",
                &format!("{names} {verb} already used by another app. Pick a different one in Settings."),
            );
        }
    }

    fn save_clip(&mut self) {
        self.save_clip_seconds(self.cfg.clip_seconds);
    }

    fn save_clip_seconds(&mut self, seconds: u32) {
        self.last_save_message = "Save not accepted: capture is stopping or off.".into();
        if self.quitting {
            return;
        }
        if self.capture_state != CaptureState::Active {
            self.notify("Capture is stopped", "Choose Resume capture in Minimal Clip before saving new footage.");
            return;
        }
        if !self.saves.has_capacity() {
            self.last_save_message = "Two clips are still saving. Please wait.".into();
            self.notify("Clips are still saving", "Two clips are already saving. Wait for one to finish.");
            return;
        }
        let Some(clip) = self.ring.lock().snapshot(seconds.min(self.cfg.replay_seconds)) else {
            util::play_error_sound();
            self.last_save_message = "Nothing to save yet. Waiting for video frames.".into();
            self.notify("Nothing to save yet", "The replay buffer is still empty.");
            return;
        };
        let folder = self.cfg.save_folder.clone();
        let stem = format!(
            "{} {}",
            if self.cfg.capture_program.is_empty() {
                util::foreground_app_name()
            } else {
                path::file_stem(&self.cfg.capture_program).to_string()
            },
            util::timestamp()
        );
        let hwnd = self.hwnd.0 as usize;
        let started = self.saves.spawn(
            move || {
                let start = clock::now();
                let result = fs::create_dir_all(&folder)
                    .and_then(|_| {
                        let output = record::reserve_path(&folder, &stem)?;
                        mux::write_mp4_to(output, &clip)
                    })
                    .map_err(|e| e.to_string());
                match &result {
                    Ok((p, size)) => log!("saved {p} ({size} bytes) in {} ms", (clock::now() - start) / 10_000),
                    Err(e) => log!("save failed: {e}"),
                }
                result
            },
            move || wake(hwnd, WM_CLIP_SAVED),
        );
        if let Err(e) = started {
            self.last_save_message = format!("Save could not start: {e}");
            self.notify("Couldn't start clip save", &e.to_string());
        } else {
            self.last_save_message = "Saving clip... Capture continues.".into();
        }
        self.refresh_tray();
    }

    fn play_saved_sound(&self) {
        if self.cfg.save_sound {
            util::play_saved_sound(&self.cfg.save_sound_file);
        }
    }

    fn on_clip_saved(&mut self, result: Result<(String, u64), String>) {
        match result {
            Ok((path, size)) => {
                self.play_saved_sound();
                self.notify_success("Clip saved", &format!("{} ({})", path::file_name(&path), megabytes(size)));
                self.last_save_message = format!("Saved: {}", path::file_name(&path));
                self.last_clip = Some(path);
            }
            Err(e) => {
                util::play_error_sound();
                self.last_save_message = format!("Save failed: {e}");
                self.notify("Couldn't save clip", &e);
            }
        }
    }

    fn toggle_recording(&mut self) {
        if self.quitting {
            return;
        }
        if self.capture_state != CaptureState::Active {
            self.notify("Capture is stopped", "Choose Resume capture before starting a recording.");
            return;
        }
        match &self.recording {
            Some(r) if r.stopping() => {} // still finishing the file
            Some(r) => {
                log!("recording stopping");
                r.stop();
            }
            None => self.start_recording(),
        }
        self.refresh_tray();
    }

    fn start_recording(&mut self) {
        if !self.ring.lock().video_recent() || !self.pipeline.as_ref().is_some_and(|p| p.is_live()) {
            self.last_save_message = "Recording not started: waiting for the chosen video source.".into();
            self.notify("Waiting for video", "Open or restore the chosen source before starting a recording.");
            return;
        }
        let folder = self.cfg.save_folder.clone();
        if let Err(e) = fs::create_dir_all(&folder) {
            util::play_error_sound();
            self.notify("Couldn't start recording", &e.to_string());
            return;
        }
        let stem = format!("{} {}", util::foreground_app_name(), util::timestamp());
        let output = match record::reserve_path(&folder, &stem) {
            Ok(output) => output,
            Err(e) => {
                self.notify("Couldn't start recording", &e.to_string());
                return;
            }
        };
        let hwnd = self.hwnd.0 as usize;
        match Recording::start_output(self.ring.clone(), output, move |_| wake(hwnd, WM_RECORDING_SAVED)) {
            Ok(recording) => self.recording = Some(recording),
            Err(e) => {
                self.notify("Couldn't start recording", &e.to_string());
                return;
            }
        }
        if self.cfg.save_sound {
            util::play_recording_sound();
        }
        let key = hotkey_name(self.cfg.record_hotkey_modifiers, self.cfg.record_hotkey_key);
        let how =
            if self.cfg.record_hotkey_key != 0 { format!("Press {key} again") } else { "Use the tray menu".into() };
        self.notify_success("Recording", &format!("{how} to stop and save it."));
    }

    fn on_recording_saved(&mut self, outcome: record::Outcome) {
        // The thread is done, so this doesn't block.
        self.recording = None;
        match outcome {
            Ok(saved) => {
                self.play_saved_sound();
                let (m, s) = (saved.seconds / 60, saved.seconds % 60);
                let summary = format!("{} ({m}:{s:02}, {})", path::file_name(&saved.path), megabytes(saved.size));
                if saved.cut_short {
                    // Always worth knowing about, even with notifications off.
                    self.notify("Recording stopped", &format!("The display or capture settings changed. {summary}"));
                } else {
                    self.notify_success("Recording saved", &summary);
                }
                self.last_clip = Some(saved.path);
                self.last_save_message = format!("Recording saved: {summary}");
            }
            Err(e) => {
                util::play_error_sound();
                self.last_save_message = format!("Recording failed: {e}");
                self.notify("Couldn't save the recording", &e);
            }
        }
        self.refresh_tray();
    }

    fn poll_work(&mut self) {
        for result in self.checkpoint.poll() {
            let pending = self.pending_apply.take();
            match result {
                Ok(saved) => {
                    self.on_clip_saved(Ok(saved));
                    if let Some(cfg) = pending {
                        let result = self.apply(cfg.clone()).map(|outcome| (cfg, outcome));
                        self.apply_completion = Some(result);
                    }
                }
                Err(e) => {
                    self.last_save_message =
                        format!("Replay preservation failed: {e}. Settings unchanged; history kept.");
                    self.apply_completion = Some(Err(self.last_save_message.clone()));
                }
            }
        }
        for result in self.saves.poll() {
            self.on_clip_saved(result);
        }
        if let Some(result) = self.recording.as_mut().and_then(Recording::poll) {
            self.on_recording_saved(result);
        }
        if self.cfg.auto_select_profiles && clock::now() >= self.next_profile_check {
            self.next_profile_check = clock::now() + clock::SECOND;
            let blocked = self.quitting
                || self.capture_state != CaptureState::Active
                || self.recording.is_some()
                || self.saves.pending() > 0
                || self.pending_apply.is_some()
                || settings::window().is_some()
                || self.cfg.source_locked
                || self.cfg.app_profiles.is_empty();
            let windows = if blocked { Vec::new() } else { crate::capture::list_windows() };
            if let Some(next) = self.profile_selector.poll(&self.cfg, &windows, clock::now(), blocked) {
                match self.apply(next) {
                    Ok(_) => {
                        self.last_save_message =
                            "Following a saved app profile. Replay restarted for the chosen source.".into()
                    }
                    Err(e) => {
                        log!("Automatic profile not applied: {e}");
                        self.next_profile_check = clock::now() + 10 * clock::SECOND;
                    }
                }
            }
        }
        // Finish the normal file before stopping its capture producers. Joining
        // the pipeline happens on an owned worker, not inside the UI callback.
        if self.capture_state == CaptureState::Stopping && self.recording.is_none() {
            if let Some(pipeline) = self.pipeline.take() {
                let hwnd = self.hwnd.0 as usize;
                match rt::thread::try_spawn("stop capture", move || {
                    drop(pipeline);
                    wake(hwnd, WM_CAPTURE_STOPPED);
                }) {
                    Ok(worker) => self.capture_stop = Some(worker),
                    // Failed spawn drops the closure/pipeline synchronously;
                    // it still stops the workers, rather than detaching them.
                    Err(e) => log!("capture stop worker unavailable: {e}"),
                }
            }
            if self.capture_stop.as_ref().is_some_and(|t| t.is_finished()) {
                self.capture_stop.take().unwrap().join();
            }
            if self.pipeline.is_none() && self.capture_stop.is_none() {
                self.ring.lock().clear();
                self.capture_state = CaptureState::Stopped;
                if core::mem::take(&mut self.restart_after_stop) && !self.quitting {
                    self.resume_capture();
                }
            }
        }
        if self.quitting
            && self.saves.pending() == 0
            && self.checkpoint.pending() == 0
            && self.recording.is_none()
            && self.capture_state == CaptureState::Stopped
        {
            // Do not destroy a window while APP is mutably borrowed: native
            // destruction sends nested messages. Exit only after owned work.
            unsafe {
                PostQuitMessage(0);
            }
        } else {
            self.refresh_tray();
        }
    }

    fn request_quit(&mut self) {
        self.cancel_pending_apply();
        if !self.quitting {
            self.quitting = true;
            if self.capture_state == CaptureState::Active {
                self.capture_state = CaptureState::Stopping;
            }
            if let Some(recording) = &self.recording {
                recording.stop();
            }
            if let Some(hwnd) = settings::window() {
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
        self.poll_work();
    }

    fn stop_capture(&mut self) {
        self.cancel_pending_apply();
        if self.quitting || self.capture_state != CaptureState::Active {
            return;
        }
        self.capture_state = CaptureState::Stopping;
        if let Some(recording) = &self.recording {
            recording.stop();
        }
        self.poll_work();
    }

    fn resume_capture(&mut self) {
        if self.quitting || self.capture_state != CaptureState::Stopped {
            return;
        }
        self.pipeline = Some(Pipeline::start(&self.cfg, self.ring.clone()));
        self.capture_state = CaptureState::Active;
        self.refresh_tray();
    }
}

/// "12.3 MB". Integer math on purpose: float formatting costs ~5 KB in the
/// tiny build.
fn megabytes(bytes: u64) -> String {
    let tenths = (bytes + 50_000) / 100_000;
    format!("{}.{} MB", tenths / 10, tenths % 10)
}

/// Data-free wakeup. A forged/replayed LPARAM is never interpreted as memory.
fn wake(hwnd: usize, msg: u32) {
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as _)), msg, WPARAM(0), LPARAM(0));
    }
}

/// Open the clips folder, optionally with a file selected. Called without the
/// app borrowed, since ShellExecute can pump messages.
fn open_folder(folder: &str, select: Option<&String>) {
    let _ = fs::create_dir_all(folder);
    let (file, params) = match select {
        Some(p) => (wide("explorer.exe"), wide(&format!("/select,\"{p}\""))),
        None => (wide(folder), vec![0]),
    };
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(file.as_ptr()), PCWSTR(params.as_ptr()), None, SW_SHOWNORMAL);
    }
}

impl App {
    fn cancel_pending_apply(&mut self) {
        self.restart_after_stop = false;
        if self.pending_apply.take().is_some() {
            self.apply_completion =
                Some(Err("Settings change canceled by Stop/Exit. Accepted replay save will finish.".into()));
        }
    }

    fn apply_preserving(&mut self, new: Config) -> Result<ApplyOutcome, String> {
        if self.pending_apply.is_some() || self.checkpoint.pending() > 0 {
            return Err("A replay is already being preserved. Please wait.".into());
        }
        if self.quitting || self.capture_state == CaptureState::Stopping {
            return Err("Capture is finishing. Please wait.".into());
        }
        new.validate().map_err(|e| e.to_string())?;
        if self.capture_state != CaptureState::Active || !self.cfg.capture_settings_differ(&new) {
            return self.apply(new);
        }
        let clip = self.ring.lock().snapshot(self.cfg.replay_seconds);
        let Some(clip) = clip else {
            return self.apply(new);
        };
        let folder = self.cfg.save_folder.clone();
        let stem = format!("Replay before change {}", util::timestamp());
        self.checkpoint
            .spawn(
                move || {
                    fs::create_dir_all(&folder)
                        .and_then(|_| {
                            let output = record::reserve_path(&folder, &stem)?;
                            mux::write_mp4_to(output, &clip)
                        })
                        .map_err(|e| e.to_string())
                },
                || {},
            )
            .map_err(|e| e.to_string())?;
        self.pending_apply = Some(new);
        self.last_save_message = "Saving available replay before changing capture...".into();
        Ok(ApplyOutcome { capture_restarting: false, warning: None, pending: true })
    }
    /// Apply settings from the settings window.
    fn apply(&mut self, new: Config) -> Result<ApplyOutcome, String> {
        if self.quitting || self.capture_state == CaptureState::Stopping || self.pending_apply.is_some() {
            return Err("Minimal Clip is finishing files. Settings were not changed.".into());
        }
        let old = self.cfg.commit_with(new, Config::save).map_err(|e| format!("Settings were not saved: {e}"))?;
        let capture_restarting = self.capture_state == CaptureState::Active && old.capture_settings_differ(&self.cfg);
        if capture_restarting {
            log!("capture settings changed, restarting pipeline");
            // The recording keeps what it has so far and ends there.
            if let Some(r) = &self.recording {
                r.stop();
            }
            // poll_work owns the stop worker; never join a driver on the UI thread.
            self.restart_after_stop = true;
            self.capture_state = CaptureState::Stopping;
            self.poll_work();
        } else if old.replay_seconds != self.cfg.replay_seconds {
            self.ring.lock().set_keep(self.cfg.replay_seconds);
        }
        if let Some(p) = self.pipeline.as_ref().filter(|_| !capture_restarting) {
            p.set_audio_levels(&self.cfg);
        }
        let hotkeys = |c: &Config| (c.hotkey_modifiers, c.hotkey_key, c.record_hotkey_modifiers, c.record_hotkey_key);
        if hotkeys(&old) != hotkeys(&self.cfg) || !self.hotkey_ok || !self.record_hotkey_ok {
            self.register_hotkeys();
        }
        let warning = if old.start_with_windows != self.cfg.start_with_windows {
            util::try_set_autostart(self.cfg.start_with_windows)
                .err()
                .map(|e| format!("Settings saved, but Windows startup could not be updated: {e}"))
        } else {
            None
        };
        if old.theme != self.cfg.theme {
            theme::set_menu_theme(theme::is_dark(self.cfg.theme));
        }
        self.refresh_tray();
        Ok(ApplyOutcome { capture_restarting, warning, pending: false })
    }
}

/// Called by the settings window when the user hits Save.
#[allow(dead_code)] // Compatibility wrapper; the UI uses the fallible API.
pub fn apply_config(cfg: Config) {
    if let Err(e) = try_apply_config(cfg) {
        log!("{e}");
    }
}

pub struct ApplyOutcome {
    pub capture_restarting: bool,
    pub warning: Option<String>,
    pub pending: bool,
}

pub fn try_apply_preserving(cfg: Config) -> Result<ApplyOutcome, String> {
    with_app(|a| a.apply_preserving(cfg)).unwrap_or_else(|| Err("Recorder unavailable.".into()))
}
pub fn take_apply_completion() -> Option<Result<(Config, ApplyOutcome), String>> {
    with_app(|a| a.apply_completion.take()).flatten()
}
pub fn apply_pending() -> bool {
    with_app(|a| a.pending_apply.is_some()).unwrap_or(false)
}

pub fn try_apply_config(cfg: Config) -> Result<ApplyOutcome, String> {
    with_app(|a| a.apply(cfg)).unwrap_or_else(|| Err("Recorder is unavailable. Settings were not saved.".into()))
}

fn handle_command(cmd: usize) {
    match cmd {
        CMD_SAVE => {
            with_app(|a| a.save_clip());
        }
        CMD_RECORD => {
            with_app(|a| a.toggle_recording());
        }
        CMD_OPEN_FOLDER => {
            if let Some(folder) = with_app(|a| a.cfg.save_folder.clone()) {
                open_folder(&folder, None);
            }
        }
        CMD_SETTINGS => settings::open(current_config()),
        CMD_CAPTURE => toggle_capture(),
        CMD_QUIT => {
            with_app(App::request_quit);
        }
        _ => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY if wparam.0 as i32 == HOTKEY_SAVE => {
            with_app(|a| a.save_clip());
            LRESULT(0)
        }
        WM_HOTKEY if wparam.0 as i32 == HOTKEY_RECORD => {
            with_app(|a| a.toggle_recording());
            LRESULT(0)
        }
        WM_STOP_CAPTURE => {
            with_app(App::stop_capture);
            LRESULT(0)
        }
        WM_RESUME_CAPTURE => {
            with_app(App::resume_capture);
            LRESULT(0)
        }
        #[cfg(test)]
        WM_TEST_CAPTURE_STATE => LRESULT(
            with_app(|a| match wparam.0 {
                1 => a.ring.lock().bytes() as isize,
                2 => (a.pipeline.is_some() || a.capture_stop.is_some() || a.recording.is_some()) as isize,
                _ => match a.capture_state {
                    CaptureState::Active => 0,
                    CaptureState::Stopping => 1,
                    CaptureState::Stopped => 2,
                },
            })
            .unwrap_or(-1),
        ),
        WM_TRAY => {
            // NOTIFYICON_VERSION_4: the event is in the low word of lparam.
            match (lparam.0 & 0xffff) as u32 {
                WM_CONTEXTMENU => {
                    // The menu runs a modal loop that dispatches messages back
                    // into this wndproc, so the app must not be borrowed meanwhile.
                    if let Some((hwnd, cfg, recording, capture, quitting)) = with_app(|a| {
                        (a.hwnd, a.cfg.clone(), a.recording.as_ref().map(|r| r.stopping()), a.capture_state, a.quitting)
                    }) {
                        handle_command(show_menu(hwnd, &cfg, recording, capture, quitting));
                    }
                }
                WM_LBUTTONDBLCLK | NIN_SELECT | TRAY_KEY_SELECT => settings::open(current_config()),
                NIN_BALLOONUSERCLICK => {
                    if let Some((folder, clip)) = with_app(|a| (a.cfg.save_folder.clone(), a.last_clip.clone())) {
                        open_folder(&folder, clip.as_ref());
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLIP_SAVED | WM_RECORDING_SAVED | WM_CAPTURE_STOPPED => {
            with_app(App::poll_work);
            LRESULT(0)
        }
        WM_SHOW_SETTINGS => {
            settings::open(current_config());
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_STATUS => {
            with_app(App::poll_work);
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            // Light/dark switches arrive as "ImmersiveColorSet"; just redraw.
            with_app(|a| {
                a.icons = TrayIcons::new();
                theme::set_menu_theme(theme::is_dark(a.cfg.theme));
                a.refresh_tray();
            });
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_CLOSE => {
            with_app(App::request_quit);
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => {
            let recreated = with_app(|a| msg == a.taskbar_created && msg != 0).unwrap_or(false);
            if recreated {
                with_app(|a| a.add_tray_icon());
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

/// `recording`: None when idle, Some(stopping) while recording.
fn show_menu(hwnd: HWND, cfg: &Config, recording: Option<bool>, capture: CaptureState, quitting: bool) -> usize {
    unsafe {
        let menu = CreatePopupMenu().unwrap();
        let with_key = |label: &str, modifiers: u32, key: u32| {
            if key == 0 { label.to_string() } else { format!("{label}\t{}", hotkey_name(modifiers, key)) }
        };
        let save_label = with_key("Save clip", cfg.hotkey_modifiers, cfg.hotkey_key);
        let (record_label, record_flags) = match recording {
            None => (with_key("Start recording", cfg.record_hotkey_modifiers, cfg.record_hotkey_key), MF_STRING),
            Some(false) => (with_key("Stop recording", cfg.record_hotkey_modifiers, cfg.record_hotkey_key), MF_STRING),
            Some(true) => ("Saving recording...".to_string(), MF_STRING | MF_GRAYED),
        };
        let capture_label = match capture {
            CaptureState::Active => "Stop capture",
            CaptureState::Stopping => "Stopping capture...",
            CaptureState::Stopped => "Resume capture",
        };
        let disabled = MF_STRING | MF_GRAYED;
        let active = capture == CaptureState::Active && !quitting;
        let items = [
            (CMD_SAVE, save_label.as_str(), if active { MF_STRING } else { disabled }),
            (CMD_RECORD, record_label.as_str(), if active { record_flags } else { disabled }),
            (
                CMD_CAPTURE,
                capture_label,
                if !quitting && capture != CaptureState::Stopping { MF_STRING } else { disabled },
            ),
            (CMD_OPEN_FOLDER, "Open clips folder", MF_STRING),
            (CMD_SETTINGS, "Settings...", MF_STRING),
            (0, "", MF_SEPARATOR),
            (
                CMD_QUIT,
                if quitting { "Finishing files..." } else { "Exit Minimal Clip" },
                if quitting { disabled } else { MF_STRING },
            ),
        ];
        for (id, label, flags) in items {
            if id == 0 {
                let _ = AppendMenuW(menu, flags, 0, None);
            } else {
                let text = wide(label);
                let _ = AppendMenuW(menu, flags, id, PCWSTR(text.as_ptr()));
            }
        }
        let _ = SetMenuDefaultItem(menu, CMD_SAVE as u32, 0);
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Required so the menu closes when clicking elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        cmd.0 as usize
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    fn transition_fixture() -> App {
        let cfg = Config::default();
        App {
            hwnd: HWND::default(),
            ring: Arc::new(Mutex::new(Ring::new(cfg.replay_seconds))),
            recording: None,
            pipeline: None,
            capture_state: CaptureState::Active,
            capture_stop: None,
            restart_after_stop: false,
            checkpoint: Jobs::new(1),
            pending_apply: None,
            apply_completion: None,
            icons: TrayIcons::new(),
            showing_error: false,
            taskbar_created: 0,
            hotkey_ok: false,
            record_hotkey_ok: false,
            last_clip: None,
            last_save_message: String::new(),
            saves: Jobs::new(MAX_SAVES),
            quitting: false,
            profile_selector: Default::default(),
            next_profile_check: 0,
            cfg,
        }
    }
    #[test]
    fn stopping_worker_does_not_block_owner_and_stop_cancels_restart() {
        let mut app = transition_fixture();
        app.capture_state = CaptureState::Stopping;
        app.restart_after_stop = true;
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        app.capture_stop = Some(
            rt::thread::try_spawn("blocked stop fixture", move || {
                let _ = rx.recv_timeout(std::time::Duration::from_secs(3));
            })
            .unwrap(),
        );
        let start = std::time::Instant::now();
        app.poll_work();
        assert!(
            start.elapsed() < std::time::Duration::from_millis(500),
            "owner waited on a running capture stop worker"
        );
        assert_eq!(app.capture_state, CaptureState::Stopping);
        app.stop_capture();
        assert!(!app.restart_after_stop);
        tx.send(()).unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while app.capture_state != CaptureState::Stopped && std::time::Instant::now() < end {
            app.poll_work();
            std::thread::yield_now();
        }
        assert_eq!(app.capture_state, CaptureState::Stopped);
    }
    #[test]
    fn failed_preservation_keeps_history_and_settings() {
        let mut app = transition_fixture();
        let before = app.cfg.clone();
        app.ring.lock().push_video(crate::ring::Packet { pts: 0, key: true, data: vec![1, 2, 3] });
        app.pending_apply = Some(Config { fps: 30, ..before.clone() });
        app.checkpoint.spawn(|| Err("disk unavailable".into()), || {}).unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while app.apply_completion.is_none() && std::time::Instant::now() < end {
            app.poll_work();
            std::thread::yield_now();
        }
        assert_eq!(app.cfg, before);
        assert_eq!(app.ring.lock().bytes(), 3);
        assert_eq!(app.capture_state, CaptureState::Active);
        assert!(!app.restart_after_stop);
        assert!(app.apply_completion.as_ref().is_some_and(|r| r.is_err()));
    }
    #[test]
    fn manual_stop_cancels_pending_restart() {
        let mut app = transition_fixture();
        app.pending_apply = Some(app.cfg.clone());
        app.restart_after_stop = true;
        app.stop_capture();
        assert!(app.pending_apply.is_none());
        assert!(!app.restart_after_stop);
        assert_eq!(app.capture_state, CaptureState::Stopped);
    }

    #[test]
    fn folder_action_releases_app_before_shell_reentry() {
        let cfg = Config::default();
        let app = App {
            hwnd: HWND::default(),
            ring: Arc::new(Mutex::new(Ring::new(cfg.replay_seconds))),
            recording: None,
            pipeline: None,
            capture_state: CaptureState::Stopped,
            capture_stop: None,
            restart_after_stop: false,
            checkpoint: Jobs::new(1),
            pending_apply: None,
            apply_completion: None,
            icons: TrayIcons::new(),
            showing_error: false,
            taskbar_created: 0,
            hotkey_ok: false,
            record_hotkey_ok: false,
            last_clip: Some("sample.mp4".into()),
            last_save_message: String::new(),
            saves: Jobs::new(MAX_SAVES),
            quitting: false,
            profile_selector: Default::default(),
            next_profile_check: 0,
            cfg,
        };
        APP.with(|slot| {
            assert!(slot.borrow().is_none());
            *slot.borrow_mut() = Some(app);
        });
        let mut called = false;
        open_clips_with(|folder, clip| {
            called = true;
            // Simulate the nested recorder-state read Windows can trigger during ShellExecute.
            assert!(APP.with(|slot| slot.try_borrow_mut().is_ok()));
            assert_eq!(current_config().save_folder, folder);
            assert_eq!(clip.map(String::as_str), Some("sample.mp4"));
        });
        APP.with(|slot| slot.borrow_mut().take());
        assert!(called);
    }

    #[test]
    #[ignore = "opens the full dashboard with live capture and optional preview duration"]
    fn dashboard_live_capture_lifecycle() {
        let seconds = std::env::var("MINIMAL_CLIP_PREVIEW_SECONDS")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(3)
            .min(180);
        let (tx, rx) = std::sync::mpsc::channel();
        let closer = std::thread::spawn(move || {
            let hwnd = HWND(rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap() as _);
            std::thread::sleep(std::time::Duration::from_secs(seconds));
            unsafe {
                PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
            }
        });
        unsafe {
            use windows::Win32::Media::MediaFoundation::*;
            use windows::Win32::System::Com::*;
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            windows::Win32::UI::Controls::InitCommonControlsEx(&windows::Win32::UI::Controls::INITCOMMONCONTROLSEX {
                dwSize: size_of::<windows::Win32::UI::Controls::INITCOMMONCONTROLSEX>() as u32,
                dwICC: windows::Win32::UI::Controls::ICC_STANDARD_CLASSES,
            })
            .unwrap();
            let cfg = Config {
                hotkey_key: 0,
                record_hotkey_key: 0,
                save_sound: false,
                notifications: false,
                theme: crate::config::Theme::Dark,
                ..Config::default()
            };
            run_config_ready(false, cfg, true, |a| tx.send(a.hwnd.0 as usize).unwrap());
            assert!(settings::window().is_none());
            MFShutdown().unwrap();
            CoUninitialize();
        }
        closer.join().unwrap();
    }

    #[test]
    #[ignore = "starts and stops real capture workers without writing recordings"]
    fn stop_resume_and_exit_release_capture_and_clear_history() {
        use std::sync::mpsc;
        use std::time::{Duration, Instant};
        let (ready_tx, ready_rx) = mpsc::channel();
        let (exited_tx, exited_rx) = mpsc::channel();
        let ui = std::thread::spawn(move || unsafe {
            use windows::Win32::Media::MediaFoundation::*;
            use windows::Win32::System::Com::*;
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            let cfg = Config {
                hotkey_key: 0,
                record_hotkey_key: 0,
                save_sound: false,
                notifications: false,
                ..Config::default()
            };
            run_config_ready(false, cfg, false, |app| {
                ready_tx.send(app.hwnd.0 as usize).unwrap();
            });
            MFShutdown().unwrap();
            CoUninitialize();
            exited_tx.send(()).unwrap();
        });
        let hwnd = HWND(ready_rx.recv_timeout(Duration::from_secs(5)).unwrap() as _);
        for _ in 0..2 {
            unsafe {
                PostMessageW(Some(hwnd), WM_STOP_CAPTURE, WPARAM(0), LPARAM(0)).unwrap();
            }
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                let state = unsafe { SendMessageW(hwnd, WM_TEST_CAPTURE_STATE, None, None).0 };
                if state == 2 {
                    break;
                }
                assert!(Instant::now() < deadline, "capture did not fully stop");
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(
                unsafe { SendMessageW(hwnd, WM_TEST_CAPTURE_STATE, Some(WPARAM(1)), None).0 },
                0,
                "stopped history must be cleared"
            );
            assert_eq!(
                unsafe { SendMessageW(hwnd, WM_TEST_CAPTURE_STATE, Some(WPARAM(2)), None).0 },
                0,
                "no owned capture/recording workers remain"
            );
            unsafe {
                PostMessageW(Some(hwnd), WM_RESUME_CAPTURE, WPARAM(0), LPARAM(0)).unwrap();
            }
            let deadline = Instant::now() + Duration::from_secs(5);
            while unsafe { SendMessageW(hwnd, WM_TEST_CAPTURE_STATE, None, None).0 } != 0 {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        unsafe {
            PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
        }
        exited_rx.recv_timeout(Duration::from_secs(8)).expect("exit completed after resuming");
        ui.join().unwrap();
    }

    #[test]
    #[ignore = "opens native recorder workers; uses only disposable synthetic save output"]
    fn quit_drains_accepted_save_and_wakeup_payloads_are_ignored() {
        use std::sync::mpsc;
        use std::time::Duration;
        let dir = crate::test_support::TestDir::new();
        let output_path = dir.file("accepted.test");
        let saved_path = output_path.clone();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (exited_tx, exited_rx) = mpsc::channel();
        let ui = std::thread::spawn(move || unsafe {
            use windows::Win32::Media::MediaFoundation::*;
            use windows::Win32::System::Com::*;
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            let cfg = Config {
                hotkey_key: 0,
                record_hotkey_key: 0,
                save_sound: false,
                notifications: false,
                ..Config::default()
            };
            run_config_ready(false, cfg, false, |app| {
                let hwnd = app.hwnd.0 as usize;
                app.saves
                    .spawn(
                        move || {
                            started_tx.send(hwnd).unwrap();
                            release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                            fs::atomic_write(&output_path, b"accepted work finished").unwrap();
                            Ok((output_path, 22))
                        },
                        move || wake(hwnd, WM_CLIP_SAVED),
                    )
                    .unwrap();
            });
            MFShutdown().unwrap();
            CoUninitialize();
            exited_tx.send(()).unwrap();
        });
        let hwnd = HWND(started_rx.recv_timeout(Duration::from_secs(5)).unwrap() as _);
        unsafe {
            // Wakeups carry NO data. Arbitrary/stale LPARAM values must never
            // be converted into Box or read as pointers.
            PostMessageW(Some(hwnd), WM_CLIP_SAVED, WPARAM(0), LPARAM(1)).unwrap();
            PostMessageW(Some(hwnd), WM_RECORDING_SAVED, WPARAM(0), LPARAM(-1)).unwrap();
            PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
        }
        assert!(exited_rx.recv_timeout(Duration::from_millis(150)).is_err());
        assert!(!fs::exists(&saved_path));
        release_tx.send(()).unwrap();
        exited_rx.recv_timeout(Duration::from_secs(8)).expect("graceful quit completed");
        ui.join().unwrap();
        assert_eq!(fs::read(&saved_path).unwrap(), b"accepted work finished");
    }

    #[test]
    #[ignore = "uses the development desktop and records a short local test clip"]
    fn tray_save_keeps_foreground() {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let folder = std::env::var("MINIMAL_CLIP_TEST_OUTPUT").expect("set isolated test output folder");
        std::fs::create_dir_all(&folder).unwrap();
        let before_files: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().map(|f| f.path()).collect();
        let mut cfg = Config::default();
        cfg.save_folder = folder.clone();
        cfg.save_sound = false;
        cfg.notifications = false;
        cfg.hotkey_key = 0;
        cfg.record_hotkey_key = 0;
        let ui = std::thread::spawn(move || unsafe {
            use windows::Win32::Media::MediaFoundation::*;
            use windows::Win32::System::Com::*;
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            run_config_ready(false, cfg, false, |app| {
                ready_tx.send(app.hwnd.0 as usize).unwrap();
            });
            MFShutdown().unwrap();
            CoUninitialize();
        });
        let hwnd = HWND(ready_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap() as _);
        std::thread::sleep(std::time::Duration::from_secs(8));
        unsafe {
            let before = GetForegroundWindow();
            PostMessageW(Some(hwnd), WM_HOTKEY, WPARAM(HOTKEY_SAVE as usize), LPARAM(0)).unwrap();
            PostMessageW(Some(hwnd), WM_HOTKEY, WPARAM(HOTKEY_RECORD as usize), LPARAM(0)).unwrap();
            std::thread::sleep(std::time::Duration::from_secs(3));
            let after = GetForegroundWindow();
            // Quit immediately after stop: it must await recording finalization.
            PostMessageW(Some(hwnd), WM_HOTKEY, WPARAM(HOTKEY_RECORD as usize), LPARAM(0)).unwrap();
            PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
            ui.join().unwrap();
            assert_eq!(before, after, "saving changed the foreground window");
        }
        let clips: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|e| e == "mp4"))
            .filter(|f| !before_files.contains(&f.path()))
            .collect();
        assert_eq!(clips.len(), 2, "clip and normal recording must both finalize");
        assert!(clips.iter().all(|f| f.metadata().unwrap().len() > 1000));
        assert!(
            std::fs::read_dir(&folder).unwrap().flatten().all(|f| f.path().extension().is_none_or(|e| e != "part"))
        );
    }
}
