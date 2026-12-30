use crate::prelude::*;
use crate::rt::{self, fs, path};

use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, VK_F9, VK_F10};
use windows::Win32::UI::Shell::{FOLDERID_RoamingAppData, FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Theme {
    System,
    Light,
    Dark,
    Paper,
    Ink,
    Copper,
    DeepInk,
    PaperDark,
    Oxblood,
}

impl Theme {
    pub const ALL: [Theme; 9] = [
        Theme::System,
        Theme::Light,
        Theme::Dark,
        Theme::Paper,
        Theme::Ink,
        Theme::Copper,
        Theme::DeepInk,
        Theme::PaperDark,
        Theme::Oxblood,
    ];
    // Legacy "light" configs remain readable; new selections use Windows appearance.
    pub const SELECTABLE: [Theme; 8] = [
        Theme::System,
        Theme::Dark,
        Theme::Paper,
        Theme::Ink,
        Theme::Copper,
        Theme::DeepInk,
        Theme::PaperDark,
        Theme::Oxblood,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
            Theme::Paper => "paper",
            Theme::Ink => "ink",
            Theme::Copper => "copper",
            Theme::DeepInk => "deep-ink",
            Theme::PaperDark => "paper-dark",
            Theme::Oxblood => "oxblood",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AudioScope {
    FollowCapture,
    System,
    Apps,
}
impl AudioScope {
    pub const ALL: [Self; 3] = [Self::FollowCapture, Self::System, Self::Apps];
    pub fn name(self) -> &'static str {
        match self {
            Self::FollowCapture => "follow",
            Self::System => "system",
            Self::Apps => "apps",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    /// RegisterHotKey modifier flags (MOD_ALT, MOD_CONTROL, ...).
    pub hotkey_modifiers: u32,
    /// Virtual key code.
    pub hotkey_key: u32,
    /// Start/stop recording hotkey; key 0 = none.
    pub record_hotkey_modifiers: u32,
    pub record_hotkey_key: u32,
    pub replay_seconds: u32,
    /// Default saved duration, independently bounded by retained history.
    pub clip_seconds: u32,
    pub monitor: u32,
    /// Empty program means monitor capture. Empty title follows a program window.
    pub capture_program: String,
    pub capture_title: String,
    /// Local-only profile documents, newest/explicitly prioritized first.
    pub app_profiles: Vec<String>,
    pub auto_select_profiles: bool,
    pub source_locked: bool,
    /// Output height in pixels, 0 = native.
    pub resolution: u32,
    pub fps: u32,
    pub bitrate_mbps: u32,
    pub capture_cursor: bool,
    /// Record at the desktop resolution when a game switches the display to
    /// another mode, so stretched resolutions stay stretched.
    pub keep_stretched: bool,
    pub system_audio: bool,
    pub audio_scope: AudioScope,
    pub source_volume: u32,
    pub audio_extras_enabled: bool,
    /// Output endpoint id, empty = default output.
    pub system_audio_device: String,
    pub microphone: bool,
    /// Endpoint id, empty = default microphone.
    pub microphone_device: String,
    pub microphone_volume: u32,
    /// Also give each audio source its own track after the mix.
    pub separate_audio_tracks: bool,
    /// Extra per-app tracks, each "Name: app.exe, other.exe".
    pub app_tracks: Vec<String>,
    pub save_folder: String,
    pub save_sound: bool,
    /// A .wav file to play instead of the built-in chime; empty = chime.
    pub save_sound_file: String,
    /// Show a notification when a clip or recording is saved.
    pub notifications: bool,
    pub theme: Theme,
    /// Empty means the preset's accent; otherwise a local #RRGGBB override.
    pub accent: String,
    pub glass_tint: u32,
    pub start_with_windows: bool,
}

fn known_folder(id: &windows::core::GUID) -> Option<String> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        s
    }
}

impl Default for Config {
    fn default() -> Self {
        let videos = known_folder(&FOLDERID_Videos).unwrap_or_else(|| ".".into());
        Self {
            hotkey_modifiers: MOD_CONTROL.0 | MOD_ALT.0,
            hotkey_key: VK_F10.0 as u32,
            // Ctrl+Alt: NVIDIA's overlay already owns Alt+F9 for its own recording.
            record_hotkey_modifiers: MOD_CONTROL.0 | MOD_ALT.0,
            record_hotkey_key: VK_F9.0 as u32,
            replay_seconds: 300,
            clip_seconds: 60,
            monitor: 0,
            capture_program: String::new(),
            capture_title: String::new(),
            app_profiles: Vec::new(),
            auto_select_profiles: false,
            source_locked: true,
            resolution: 0,
            fps: 60,
            bitrate_mbps: 20,
            capture_cursor: true,
            keep_stretched: true,
            system_audio: true,
            audio_scope: AudioScope::FollowCapture,
            source_volume: 100,
            audio_extras_enabled: true,
            system_audio_device: String::new(),
            microphone: false,
            microphone_device: String::new(),
            microphone_volume: 100,
            separate_audio_tracks: false,
            app_tracks: Vec::new(),
            save_folder: path::join(&videos, "Minimal Clip"),
            save_sound: true,
            save_sound_file: String::new(),
            notifications: false,
            theme: Theme::Paper,
            accent: String::new(),
            glass_tint: 37,
            start_with_windows: false,
        }
    }
}

impl Config {
    pub fn videos_dir() -> String {
        known_folder(&FOLDERID_Videos).unwrap_or_else(|| ".".into())
    }
    pub fn dir() -> String {
        path::join(&known_folder(&FOLDERID_RoamingAppData).unwrap_or_else(|| ".".into()), "minimal-clip")
    }

    fn path() -> String {
        path::join(&Self::dir(), "config.toml")
    }

    pub fn load() -> Self {
        let mut cfg = Self::default();
        if let Some(text) = fs::read_to_string(&Self::path()) {
            cfg.parse(&text);
        }
        cfg.sanitize();
        cfg
    }

    pub fn save(&self) -> rt::Result<()> {
        self.validate()?;
        fs::create_dir_all(&Self::dir())?;
        fs::atomic_write(&Self::path(), self.to_toml().as_bytes())
    }

    pub fn validate(&self) -> rt::Result<()> {
        if self.app_profiles.len() > 32
            || self.app_profiles.iter().any(|p| p.len() > 16_384 || self.profile_config(p).is_none())
        {
            return Err(rt::error("Keep up to 32 valid saved app profiles."));
        }
        if self.glass_tint > 100 || (!self.accent.is_empty() && crate::theme::parse_color(&self.accent).is_none()) {
            return Err(rt::error("Use an accent like #E17642 and a glass tint from 0 to 100."));
        }
        if self.save_folder.trim().is_empty() {
            return Err(rt::error("Choose a clips folder."));
        }
        if fs::exists(&self.save_folder) && !fs::is_dir(&self.save_folder) {
            return Err(rt::error("The clips folder points to a file. Choose a directory."));
        }
        if !(5..=1800).contains(&self.replay_seconds)
            || !(5..=self.replay_seconds).contains(&self.clip_seconds)
            || !(10..=360).contains(&self.fps)
            || !(1..=150).contains(&self.bitrate_mbps)
            || self.microphone_volume > 400
            || self.source_volume > 200
        {
            return Err(rt::error("Recording settings are outside the supported range."));
        }
        Ok(())
    }

    /// Persistence is the commit point. A rejected/failed commit cannot change
    /// active configuration. The returned previous config determines effects.
    pub fn commit_with(&mut self, new: Config, persist: impl FnOnce(&Config) -> rt::Result<()>) -> rt::Result<Config> {
        new.validate()?;
        persist(&new)?;
        Ok(core::mem::replace(self, new))
    }

    /// Read `key = value` lines (the flat subset of TOML this file uses).
    /// Unknown keys and malformed values are ignored and keep their defaults.
    fn parse(&mut self, text: &str) {
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            let num = || value.parse::<u32>().ok();
            let flag = || match value {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            };
            let text = || parse_string(value);
            match key.trim() {
                "hotkey_modifiers" => set(&mut self.hotkey_modifiers, num()),
                "hotkey_key" => set(&mut self.hotkey_key, num()),
                "record_hotkey_modifiers" => set(&mut self.record_hotkey_modifiers, num()),
                "record_hotkey_key" => set(&mut self.record_hotkey_key, num()),
                "replay_seconds" => set(&mut self.replay_seconds, num()),
                "clip_seconds" => set(&mut self.clip_seconds, num()),
                "capture_program" => set(&mut self.capture_program, text()),
                "capture_title" => set(&mut self.capture_title, text()),
                "app_profiles" => set(&mut self.app_profiles, parse_string_array(value)),
                "auto_select_profiles" => set(&mut self.auto_select_profiles, flag()),
                "source_locked" => set(&mut self.source_locked, flag()),
                "monitor" => set(&mut self.monitor, num()),
                "resolution" => set(&mut self.resolution, num()),
                "fps" => set(&mut self.fps, num()),
                "bitrate_mbps" => set(&mut self.bitrate_mbps, num()),
                "capture_cursor" => set(&mut self.capture_cursor, flag()),
                "keep_stretched" => set(&mut self.keep_stretched, flag()),
                "audio_scope" => {
                    set(&mut self.audio_scope, text().and_then(|s| AudioScope::ALL.into_iter().find(|v| v.name() == s)))
                }
                "audio_extras_enabled" => set(&mut self.audio_extras_enabled, flag()),
                "source_volume" => set(&mut self.source_volume, num()),
                "system_audio" => set(&mut self.system_audio, flag()),
                "system_audio_device" => set(&mut self.system_audio_device, text()),
                "microphone" => set(&mut self.microphone, flag()),
                "microphone_device" => set(&mut self.microphone_device, text()),
                "microphone_volume" => set(&mut self.microphone_volume, num()),
                "separate_audio_tracks" => set(&mut self.separate_audio_tracks, flag()),
                "app_tracks" => set(&mut self.app_tracks, parse_string_array(value)),
                "save_folder" => set(&mut self.save_folder, text()),
                "save_sound" => set(&mut self.save_sound, flag()),
                "save_sound_file" => set(&mut self.save_sound_file, text()),
                "notifications" => set(&mut self.notifications, flag()),
                "theme" => set(&mut self.theme, text().and_then(|t| Theme::ALL.into_iter().find(|v| v.name() == t))),
                "accent" => set(&mut self.accent, text()),
                "glass_tint" => set(&mut self.glass_tint, num()),
                "start_with_windows" => set(&mut self.start_with_windows, flag()),
                _ => {}
            }
        }
        if !text.lines().any(|line| line.split_once('=').is_some_and(|(key, _)| key.trim() == "audio_extras_enabled")) {
            self.audio_extras_enabled = self.separate_audio_tracks;
        }
    }

    fn to_toml(&self) -> String {
        let s = |v: &str| {
            format!(
                "\"{}\"",
                v.replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('\n', "\\n")
                    .replace('\r', "\\r")
                    .replace('\t', "\\t")
            )
        };
        let list = |v: &[String]| format!("[{}]", v.iter().map(|x| s(x)).collect::<Vec<_>>().join(", "));
        let mut out = String::new();
        let mut line = |key: &str, value: String| {
            out.push_str(key);
            out.push_str(" = ");
            out.push_str(&value);
            out.push('\n');
        };
        line("hotkey_modifiers", self.hotkey_modifiers.to_string());
        line("hotkey_key", self.hotkey_key.to_string());
        line("record_hotkey_modifiers", self.record_hotkey_modifiers.to_string());
        line("record_hotkey_key", self.record_hotkey_key.to_string());
        line("replay_seconds", self.replay_seconds.to_string());
        line("clip_seconds", self.clip_seconds.to_string());
        line("capture_program", s(&self.capture_program));
        line("capture_title", s(&self.capture_title));
        line("app_profiles", list(&self.app_profiles));
        line("auto_select_profiles", self.auto_select_profiles.to_string());
        line("source_locked", self.source_locked.to_string());
        line("monitor", self.monitor.to_string());
        line("resolution", self.resolution.to_string());
        line("fps", self.fps.to_string());
        line("bitrate_mbps", self.bitrate_mbps.to_string());
        line("capture_cursor", self.capture_cursor.to_string());
        line("keep_stretched", self.keep_stretched.to_string());
        line("audio_scope", s(self.audio_scope.name()));
        line("audio_extras_enabled", self.audio_extras_enabled.to_string());
        line("source_volume", self.source_volume.to_string());
        line("system_audio", self.system_audio.to_string());
        line("system_audio_device", s(&self.system_audio_device));
        line("microphone", self.microphone.to_string());
        line("microphone_device", s(&self.microphone_device));
        line("microphone_volume", self.microphone_volume.to_string());
        line("separate_audio_tracks", self.separate_audio_tracks.to_string());
        line("app_tracks", list(&self.app_tracks));
        line("save_folder", s(&self.save_folder));
        line("save_sound", self.save_sound.to_string());
        line("save_sound_file", s(&self.save_sound_file));
        line("notifications", self.notifications.to_string());
        line("theme", s(self.theme.name()));
        line("accent", s(&self.accent));
        line("glass_tint", self.glass_tint.to_string());
        line("start_with_windows", self.start_with_windows.to_string());
        out
    }

    fn sanitize(&mut self) {
        self.app_profiles.truncate(32);
        let profiles = core::mem::take(&mut self.app_profiles);
        self.app_profiles =
            profiles.into_iter().filter(|p| p.len() <= 16_384 && self.profile_config(p).is_some()).collect();
        self.glass_tint = self.glass_tint.min(100);
        if !self.accent.is_empty() && crate::theme::parse_color(&self.accent).is_none() {
            self.accent.clear();
        }
        self.replay_seconds = self.replay_seconds.clamp(5, 30 * 60);
        self.clip_seconds = self.clip_seconds.clamp(5, self.replay_seconds);
        self.fps = self.fps.clamp(10, 360);
        self.bitrate_mbps = self.bitrate_mbps.clamp(1, 150);
        self.microphone_volume = self.microphone_volume.min(400);
        self.source_volume = self.source_volume.min(200);
    }

    /// Settings that require restarting the capture pipeline when changed.
    pub fn capture_settings_differ(&self, other: &Config) -> bool {
        self.capture_program != other.capture_program
            || self.capture_title != other.capture_title
            || (self.capture_program.is_empty() && other.capture_program.is_empty() && self.monitor != other.monitor)
            || (self.resolution, self.fps, self.bitrate_mbps, self.capture_cursor, self.keep_stretched)
                != (other.resolution, other.fps, other.bitrate_mbps, other.capture_cursor, other.keep_stretched)
            || !self.audio_config().routing_eq(&other.audio_config())
    }

    pub fn audio_config(&self) -> crate::audio::AudioConfig {
        let follow = self.audio_scope == AudioScope::FollowCapture && !self.capture_program.is_empty();
        let system = self.system_audio
            && (self.audio_scope == AudioScope::System
                || (self.audio_scope == AudioScope::FollowCapture && self.capture_program.is_empty()));
        let mut apps = Vec::new();
        let target_track = if follow && self.system_audio {
            apps.push(crate::audio::AppTrack {
                name: format!("Selected app: {}", self.capture_program),
                exes: vec![self.capture_program.to_lowercase()],
                volume: self.source_volume,
            });
            Some(0)
        } else {
            None
        };
        if self.audio_extras_enabled && (!system || self.separate_audio_tracks) {
            for mut app in self.app_tracks.iter().filter_map(|t| crate::audio::AppTrack::parse(t)) {
                app.exes.retain(|exe| !apps.iter().any(|a| a.exes.contains(exe)));
                if !app.exes.is_empty() {
                    apps.push(app);
                }
            }
        }
        crate::audio::AudioConfig {
            system,
            system_volume: self.source_volume as f32 / 100.0,
            system_device: self.system_audio_device.clone(),
            mic: self.microphone,
            mic_device: self.microphone_device.clone(),
            mic_volume: self.microphone_volume as f32 / 100.0,
            separate: self.separate_audio_tracks,
            apps,
            target_track,
        }
    }

    /// Rough RAM needed for the replay buffer.
    pub fn estimated_memory_mb(&self) -> u32 {
        let tracks = self.audio_config().track_names().len() as u64;
        let bytes_per_sec = self.bitrate_mbps as u64 * 1_000_000 / 8 + tracks * crate::mux::AUDIO_BITRATE as u64 / 8;
        (bytes_per_sec * (self.replay_seconds as u64 + 3) / 1_000_000) as u32
    }
}

/// Profile v1 contains capture/audio choices only. Appearance, hotkeys, folders,
/// startup and automation policy never come from a per-app profile.
const PROFILE_KEYS: &[&str] = &[
    "capture_program",
    "capture_title",
    "replay_seconds",
    "clip_seconds",
    "resolution",
    "fps",
    "bitrate_mbps",
    "capture_cursor",
    "keep_stretched",
    "audio_scope",
    "audio_extras_enabled",
    "source_volume",
    "system_audio",
    "system_audio_device",
    "microphone",
    "microphone_device",
    "microphone_volume",
    "separate_audio_tracks",
    "app_tracks",
];

impl Config {
    pub fn profile_config(&self, blob: &str) -> Option<Self> {
        if blob.len() > 16_384 || !blob.lines().any(|l| l == "profile_version = 1") {
            return None;
        }
        let lines: Vec<_> =
            blob.lines().filter(|l| l.split_once('=').is_some_and(|(k, _)| PROFILE_KEYS.contains(&k.trim()))).collect();
        if PROFILE_KEYS
            .iter()
            .any(|key| lines.iter().filter(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == *key)).count() != 1)
        {
            return None;
        }
        let mut cfg = self.clone();
        cfg.app_profiles.clear();
        cfg.parse(&lines.join("\n"));
        if cfg.capture_program.is_empty() || cfg.validate().is_err() {
            return None;
        }
        cfg.app_profiles = self.app_profiles.clone();
        Some(cfg)
    }

    pub fn remember_app(&mut self) -> rt::Result<()> {
        if self.capture_program.is_empty() {
            return Err(rt::error("Choose a window or program first."));
        }
        let lines: Vec<_> = self
            .to_toml()
            .lines()
            .filter(|l| l.split_once('=').is_some_and(|(k, _)| PROFILE_KEYS.contains(&k.trim())))
            .map(String::from)
            .collect();
        let blob = format!("profile_version = 1\n{}\n", lines.join("\n"));
        if blob.len() > 16_384 {
            return Err(rt::error("This app profile is too large."));
        }
        let kept: Vec<_> = self
            .app_profiles
            .iter()
            .filter(|p| {
                self.profile_config(p).is_some_and(|c| !c.capture_program.eq_ignore_ascii_case(&self.capture_program))
            })
            .cloned()
            .collect();
        if kept.len() >= 32 {
            return Err(rt::error("Remove a saved app before adding another."));
        }
        self.app_profiles = kept;
        self.app_profiles.insert(0, blob);
        Ok(())
    }
}

fn set<T>(field: &mut T, value: Option<T>) {
    if let Some(v) = value {
        *field = v;
    }
}

/// A TOML basic ("...") or literal ('...') string.
fn parse_string(value: &str) -> Option<String> {
    let (s, rest) = take_string(value)?;
    rest.trim().is_empty().then_some(s)
}

/// Parse a string at the start of `value`, returning it and what follows.
fn take_string(value: &str) -> Option<(String, &str)> {
    if let Some(inner) = value.strip_prefix('\'') {
        let end = inner.find('\'')?;
        return Some((inner[..end].to_string(), &inner[end + 1..]));
    }
    let inner = value.strip_prefix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &inner[i + 1..])),
            '\\' => match chars.next()?.1 {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            },
            _ => out.push(c),
        }
    }
    None
}

/// A one-line TOML array of strings: `["a", 'b']`.
fn parse_string_array(value: &str) -> Option<Vec<String>> {
    let mut rest = value.strip_prefix('[')?.trim_start();
    let mut out = Vec::new();
    loop {
        if let Some(after) = rest.strip_prefix(']') {
            return after.trim().is_empty().then_some(out);
        }
        let (s, after) = take_string(rest)?;
        out.push(s);
        rest = after.trim_start();
        if let Some(after) = rest.strip_prefix(',') {
            rest = after.trim_start();
        } else if !rest.starts_with(']') {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_and_inactive_monitor_do_not_restart_window_capture() {
        let mut a = Config { capture_program: "game.exe".into(), capture_title: "Game".into(), ..Config::default() };
        let mut b = a.clone();
        b.theme = Theme::Copper;
        b.accent = "#8B7CFF".into();
        b.glass_tint = 25;
        b.monitor = 99;
        assert!(!a.capture_settings_differ(&b));
        a.capture_program.clear();
        b.capture_program.clear();
        assert!(a.capture_settings_differ(&b), "screen capture still needs a monitor change restart");
    }

    #[test]
    fn saved_profiles_persist_and_do_not_restart_capture_by_themselves() {
        let mut cfg = Config::default();
        cfg.capture_program = "game.exe".into();
        cfg.capture_title = "Title with \"quotes\" and\r\nline".into();
        let old = cfg.clone();
        cfg.remember_app().unwrap();
        cfg.auto_select_profiles = true;
        cfg.source_locked = false;
        assert!(!old.capture_settings_differ(&cfg));
        let mut restored = Config::default();
        restored.parse(&cfg.to_toml());
        restored.sanitize();
        assert_eq!(cfg, restored);
        assert_eq!(restored.profile_config(&restored.app_profiles[0]).unwrap().capture_title, cfg.capture_title);
        restored.app_profiles.push("malformed".into());
        assert!(restored.validate().is_err());
        restored.sanitize();
        assert_eq!(restored.app_profiles.len(), 1);
    }

    #[test]
    fn recording_levels_do_not_restart_capture_but_routes_do() {
        let mut original = Config::default();
        original.capture_program = "game.exe".into();
        original.microphone = true;
        original.app_tracks = vec!["Discord: discord.exe | volume=100".into()];
        let mut changed = original.clone();
        changed.source_volume = 70;
        changed.microphone_volume = 40;
        changed.app_tracks = vec!["Discord: discord.exe | volume=0".into()];
        assert!(!original.capture_settings_differ(&changed));
        changed.app_tracks.clear();
        assert!(original.capture_settings_differ(&changed));
        changed = original.clone();
        changed.audio_scope = AudioScope::System;
        assert!(original.capture_settings_differ(&changed));
    }

    #[test]
    fn audio_policy_preserves_legacy_inactive_rules_and_deduplicates_sources() {
        let mut legacy = Config::default();
        legacy.parse("app_tracks = [\"Discord: discord.exe\"]\nseparate_audio_tracks = false\n");
        assert!(!legacy.audio_extras_enabled);
        assert_eq!(legacy.app_tracks.len(), 1);
        let mut cfg = Config::default();
        cfg.capture_program = "game.exe".into();
        cfg.app_tracks = vec!["Duplicate: game.exe".into(), "Discord: discord.exe".into(), "Again: discord.exe".into()];
        let audio = cfg.audio_config();
        assert_eq!(audio.apps.len(), 2);
        assert_eq!(audio.apps[0].exes, vec!["game.exe"]);
        assert_eq!(audio.apps[1].exes, vec!["discord.exe"]);
        cfg.audio_scope = AudioScope::Apps;
        cfg.source_volume = 37;
        let mut back = Config::default();
        back.parse(&cfg.to_toml());
        assert_eq!(back, cfg);
    }

    #[test]
    fn capture_target_round_trips_and_restarts_only_when_changed() {
        let original = Config::default();
        let mut selected = original.clone();
        selected.capture_program = "game.exe".into();
        selected.capture_title = "Game \"one\"\twindow\nline".into();
        assert!(original.capture_settings_differ(&selected));
        let mut back = Config::default();
        back.parse(&selected.to_toml());
        assert_eq!(back, selected);
        assert!(!back.capture_settings_differ(&selected));
    }

    #[test]
    fn failed_commit_keeps_active_settings_and_success_round_trips_to_disk() {
        let dir = crate::test_support::TestDir::new();
        let file = dir.file("config.toml");
        let mut active = Config::default();
        let before = active.clone();
        let mut draft = active.clone();
        draft.clip_seconds = 30;
        assert!(active.commit_with(draft.clone(), |_| Err(rt::error("injected write failure"))).is_err());
        assert_eq!(active, before);
        assert!(!fs::exists(&file));
        let previous =
            active.commit_with(draft.clone(), |cfg| fs::atomic_write(&file, cfg.to_toml().as_bytes())).unwrap();
        assert_eq!(previous, before);
        let mut back = Config::default();
        back.parse(&fs::read_to_string(&file).unwrap());
        assert_eq!(back, draft);
        assert_eq!(active, draft);
    }

    #[test]
    fn invalid_draft_is_rejected_before_persistence() {
        let mut active = Config::default();
        let before = active.clone();
        let mut invalid = active.clone();
        invalid.save_folder.clear();
        assert!(active.commit_with(invalid, |_| panic!("invalid input must not be persisted")).is_err());
        assert_eq!(active, before);
    }

    #[test]
    fn round_trips() {
        let mut cfg = Config::default();
        cfg.save_folder = r#"C:\Users\x\Vids "quoted""#.into();
        cfg.microphone = true;
        cfg.capture_cursor = false;
        cfg.fps = 144;
        cfg.replay_seconds = 600;
        cfg.clip_seconds = 30;
        cfg.theme = Theme::Dark;
        cfg.app_tracks = vec!["Discord: discord.exe".into(), r#"Odd "name": a.exe, b.exe"#.into()];
        let mut back = Config::default();
        back.parse(&cfg.to_toml());
        assert_eq!(back, cfg);
    }

    #[test]
    fn clip_duration_is_bounded_without_restarting_capture() {
        let original = Config::default();
        let mut changed = original.clone();
        changed.clip_seconds = 120;
        assert!(!original.capture_settings_differ(&changed));
        changed.replay_seconds = 30;
        changed.sanitize();
        assert_eq!(changed.clip_seconds, 30);
        assert!(!original.capture_settings_differ(&changed));
        changed.clip_seconds = 0;
        changed.sanitize();
        assert_eq!(changed.clip_seconds, 5);
    }

    #[test]
    fn reads_files_written_by_the_toml_crate() {
        let mut cfg = Config::default();
        cfg.parse(
            r"hotkey_modifiers = 3
save_folder = 'C:\Users\you\Videos\Minimal Clip'
bogus = 1
fps = nope
",
        );
        assert_eq!(cfg.hotkey_modifiers, 3);
        assert_eq!(cfg.save_folder, r"C:\Users\you\Videos\Minimal Clip");
        assert_eq!(cfg.fps, Config::default().fps);
    }

    #[test]
    fn parses_string_arrays() {
        let parsed = parse_string_array(r#"["a", 'b\c' ,"d\"e"]"#);
        assert_eq!(parsed, Some(vec!["a".into(), r"b\c".into(), "d\"e".into()]));
        assert_eq!(parse_string_array("[]"), Some(vec![]));
        assert_eq!(parse_string_array(r#"["a" "b"]"#), None);
        assert_eq!(parse_string_array(r#"["a""#), None);
    }
}
#[test]
fn appearance_round_trip_legacy_and_invalid_drafts() {
    for theme in Theme::ALL {
        let mut source = Config::default();
        source.theme = theme;
        let mut roundtrip = Config::default();
        roundtrip.parse(&source.to_toml());
        assert_eq!(source, roundtrip);
    }
    let mut cfg = Config::default();
    assert_eq!(cfg.theme, Theme::Paper);
    assert_eq!(cfg.glass_tint, 37);
    cfg.accent = "#1278ab".into();
    let mut back = Config::default();
    back.parse(&cfg.to_toml());
    assert_eq!(back, cfg);
    assert!(!cfg.capture_settings_differ(&back));
    let mut legacy = Config::default();
    legacy.parse("theme = 'dark'\nfps = 60");
    assert_eq!(legacy.theme, Theme::Dark);
    assert_eq!(legacy.glass_tint, 37);
    cfg.accent = "#oops".into();
    assert!(cfg.validate().is_err());
    cfg.accent.clear();
    cfg.glass_tint = 101;
    assert!(cfg.validate().is_err());
    cfg.sanitize();
    assert_eq!(cfg.glass_tint, 100);
}
