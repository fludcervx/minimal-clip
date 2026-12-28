//! Optional approved-app selection. No foreground/window manipulation.
use crate::prelude::*;
use crate::{capture::WindowInfo, clock::SECOND, config::Config};

#[derive(Default)]
pub struct Selector {
    candidate: Option<(String, i64)>,
}

impl Selector {
    pub fn poll(&mut self, cfg: &Config, windows: &[WindowInfo], now: i64, blocked: bool) -> Option<Config> {
        if blocked || !cfg.auto_select_profiles || cfg.source_locked {
            self.candidate = None;
            return None;
        }
        let chosen = cfg.app_profiles.iter().filter_map(|p| cfg.profile_config(p)).find(|p| {
            let matching: Vec<_> = windows
                .iter()
                .filter(|w| {
                    w.program.eq_ignore_ascii_case(&p.capture_program)
                        && (p.capture_title.is_empty() || w.title == p.capture_title)
                })
                .collect();
            matching.first().is_some_and(|first| {
                if p.capture_title.is_empty() {
                    matching.iter().all(|w| w.pid == first.pid)
                } else {
                    matching.len() == 1
                }
            })
        });
        let Some(chosen) = chosen else {
            self.candidate = None;
            return None;
        };
        if chosen.capture_program.eq_ignore_ascii_case(&cfg.capture_program)
            && chosen.capture_title == cfg.capture_title
        {
            self.candidate = None;
            return None;
        }
        let key = format!("{}\n{}", chosen.capture_program.to_lowercase(), chosen.capture_title);
        match &self.candidate {
            Some((current, since)) if *current == key && now - since >= 3 * SECOND => {
                self.candidate = None;
                Some(chosen)
            }
            Some((current, _)) if *current == key => None,
            _ => {
                self.candidate = Some((key, now));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ambiguous_instances_are_not_automatically_selected() {
        let mut cfg = Config::default();
        cfg.capture_program = "same.exe".into();
        cfg.remember_app().unwrap();
        cfg.capture_program.clear();
        cfg.auto_select_profiles = true;
        cfg.source_locked = false;
        let windows = [
            WindowInfo { hwnd: 1, pid: 1, title: "One".into(), program: "same.exe".into() },
            WindowInfo { hwnd: 2, pid: 2, title: "Two".into(), program: "same.exe".into() },
        ];
        let mut selector = Selector::default();
        assert!(selector.poll(&cfg, &windows, 0, false).is_none());
        assert!(selector.poll(&cfg, &windows, 10 * SECOND, false).is_none());
    }
    #[test]
    fn most_recently_prioritized_available_app_carries_its_audio() {
        let mut cfg = Config::default();
        cfg.capture_program = "first.exe".into();
        cfg.remember_app().unwrap();
        cfg.capture_program = "second.exe".into();
        cfg.microphone = true;
        cfg.source_volume = 50;
        cfg.remember_app().unwrap();
        cfg.capture_program = "manual.exe".into();
        cfg.microphone = false;
        cfg.source_volume = 100;
        cfg.auto_select_profiles = true;
        cfg.source_locked = false;
        let windows = [
            WindowInfo { hwnd: 1, pid: 1, title: "First".into(), program: "first.exe".into() },
            WindowInfo { hwnd: 2, pid: 2, title: "Second".into(), program: "second.exe".into() },
        ];
        let mut selector = Selector::default();
        assert!(selector.poll(&cfg, &windows, 0, false).is_none());
        let next = selector.poll(&cfg, &windows, 4 * SECOND, false).unwrap();
        assert_eq!(next.capture_program, "second.exe");
        assert!(next.microphone);
        assert_eq!(next.source_volume, 50);
        assert_eq!(next.audio_config().target_track, Some(0));
        assert!(selector.poll(&next, &windows, 8 * SECOND, false).is_none());
        assert!(selector.poll(&next, &windows[..1], 9 * SECOND, false).is_none());
        assert_eq!(selector.poll(&next, &windows[..1], 13 * SECOND, false).unwrap().capture_program, "first.exe");
    }
    #[test]
    fn approved_priority_debounce_lock_and_busy_contract() {
        let mut cfg = Config::default();
        cfg.capture_program = "game.exe".into();
        cfg.remember_app().unwrap();
        cfg.capture_program = "other.exe".into();
        cfg.auto_select_profiles = true;
        cfg.source_locked = false;
        let windows = vec![WindowInfo { hwnd: 1, pid: 1, title: "Game".into(), program: "GAME.EXE".into() }];
        let mut s = Selector::default();
        assert!(s.poll(&cfg, &windows, 0, false).is_none());
        assert!(s.poll(&cfg, &windows, 4 * SECOND, true).is_none());
        assert!(s.poll(&cfg, &windows, 5 * SECOND, false).is_none());
        let selected = s.poll(&cfg, &windows, 9 * SECOND, false).unwrap();
        assert_eq!(selected.capture_program, "game.exe");
        cfg.source_locked = true;
        assert!(s.poll(&cfg, &windows, 20 * SECOND, false).is_none());
        cfg.source_locked = false;
        assert!(s.poll(&cfg, &[], 30 * SECOND, false).is_none());
    }
    #[test]
    fn profiles_round_trip_without_global_or_private_folder_overrides() {
        let mut cfg = Config::default();
        cfg.capture_program = "game.exe".into();
        cfg.capture_title = "Pinned window".into();
        cfg.microphone = true;
        cfg.remember_app().unwrap();
        let mut blob = cfg.app_profiles[0].clone();
        blob.push_str("theme = \"dark\"\nstart_with_windows = true\nsave_folder = \"not-a-folder\"\n");
        let selected = cfg.profile_config(&blob).unwrap();
        assert_eq!(selected.theme, cfg.theme);
        assert!(!selected.start_with_windows);
        assert_eq!(selected.save_folder, cfg.save_folder);
        assert!(selected.microphone);
        let mut selector = Selector::default();
        cfg.auto_select_profiles = true;
        cfg.source_locked = false;
        cfg.capture_program = "other.exe".into();
        let windows =
            [WindowInfo { hwnd: 1, pid: 1, title: "Different private window".into(), program: "game.exe".into() }];
        assert!(selector.poll(&cfg, &windows, 0, false).is_none());
        assert!(selector.poll(&cfg, &windows, 10 * SECOND, false).is_none());
    }
}
