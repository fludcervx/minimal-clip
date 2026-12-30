//! Native dashboard and settings pages. Glass stays outside the solid capture controls.

use crate::prelude::*;

use core::cell::{Cell, RefCell};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, SystemParametersInfoForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, IsWindowEnabled, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, SetFocus,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    DefSubclassProc, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
    IShellItem, RemoveWindowSubclass, SHCreateItemFromParsingName, SIGDN_FILESYSPATH, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::app;
use crate::audio::{self, DeviceInfo};
use crate::capture::{self, MonitorInfo};
use crate::config::{AudioScope, Config, Theme};
use crate::rt::UiCell;
use crate::theme::Palette;
use crate::util::{hotkey_name, wide, window_text};

const TBM_GETPOS: u32 = WM_USER; // CommCtrl.h aliases this message to WM_USER.

const CLASS: PCWSTR = w!("Minimal ClipSettings");

const ID_HOTKEY: i32 = 100;
const ID_LENGTH: i32 = 101;
const ID_MONITOR: i32 = 102;
const ID_RESOLUTION: i32 = 103;
const ID_FPS: i32 = 104;
const ID_BITRATE: i32 = 105;
const ID_MEMORY: i32 = 106;
const ID_SYSTEM_AUDIO: i32 = 107;
const ID_MIC: i32 = 108;
const ID_MIC_DEVICE: i32 = 109;
const ID_FOLDER: i32 = 110;
const ID_BROWSE: i32 = 111;
const ID_SOUND: i32 = 112;
const ID_AUTOSTART: i32 = 113;
const ID_MIC_VOLUME: i32 = 114;
const ID_CURSOR: i32 = 115;
const ID_RECORD_HOTKEY: i32 = 116;
const ID_STRETCH: i32 = 117;
const ID_SYSTEM_DEVICE: i32 = 118;
const ID_SEPARATE: i32 = 119;
const ID_APP_TRACKS: i32 = 120;
const ID_ADD_APP: i32 = 121;
const ID_APP_HINT: i32 = 122;
const ID_SOUND_FILE: i32 = 123;
const ID_BROWSE_SOUND: i32 = 124;
const ID_NOTIFY: i32 = 125;
const ID_THEME: i32 = 126;
const ID_CLIP_LENGTH: i32 = 127;
const ID_APPLY: i32 = 128;
const ID_APPLIED: i32 = 129;
const ID_CAPTURE: i32 = 130;
const ID_EXIT: i32 = 131;
const ID_CAPTURE_STATUS: i32 = 132;
const ID_SAVE: i32 = 133;
const ID_OPEN: i32 = 134;
const ID_RESET: i32 = 135;
const ID_LIVE: i32 = 136;
const ID_TARGET_MODE: i32 = 137;
const ID_PROFILES: i32 = 199;
const ID_PROFILE_SAVE: i32 = 200;
const ID_PROFILE_USE: i32 = 201;
const ID_PROFILE_REMOVE: i32 = 202;
const ID_AUTO_PROFILE: i32 = 203;
const ID_SOURCE_LOCK: i32 = 204;
const ID_LIBRARY_REFRESH: i32 = 206;
const ID_LIBRARY_PLAY: i32 = 207;
const ID_LIBRARY_STATUS: i32 = 208;
const ID_LIBRARY_FOLDER: i32 = 209;
const ID_CARD: i32 = 220;
const ID_LIBRARY_PREV: i32 = 226;
const ID_LIBRARY_NEXT: i32 = 227;
const ID_LIBRARY_PAGE: i32 = 228;
const ID_APPEARANCE: i32 = 229;
const ID_PALETTE: i32 = 230;
const ID_MODE_CHOICE: i32 = 240;
const ID_SCOPE_CHOICE: i32 = 250;
const ID_HISTORY_SLIDER: i32 = 260;
const ID_SAVE_SLIDER: i32 = 261;
const ID_HISTORY_VALUE: i32 = 262;
const ID_SAVE_VALUE: i32 = 263;
const ID_CHOOSE_SOURCE: i32 = 264;
const ID_AUDIO_CARD: i32 = 270;
const ID_AUDIO_PREV: i32 = 273;
const ID_AUDIO_NEXT: i32 = 274;
const ID_AUDIO_MUTE: i32 = 275;
const ID_AUDIO_FOLLOW: i32 = 276;
const ID_AUDIO_DEVICES: i32 = 277;
const ID_AUDIO_BACK: i32 = 278;
const ID_MIC_SLIDER: i32 = 279;
const ID_MIC_LEVEL: i32 = 280;
const ID_TARGET_WINDOW: i32 = 138;
const ID_TARGET_REFRESH: i32 = 139;
const ID_TARGET_HINT: i32 = 140;
const ID_INSPECTOR: i32 = 141;
const ID_NEXT_METERS: i32 = 142;
const ID_SAVE_STATUS: i32 = 143;
const ID_RECORD: i32 = 144;
const ID_CHANGE_SAVE: i32 = 170;
const ID_CHANGE_RECORD: i32 = 171;
const ID_TARGET_LABEL: i32 = 172;
const ID_AUDIO_EXTRAS: i32 = 186;
const ID_AUDIO_SCOPE: i32 = 180;
const ID_SOURCE_VOLUME: i32 = 181;
const ID_SOURCE_LEVEL: i32 = 182;
const ID_REMOVE_APP: i32 = 183;
const ID_APP_VOLUME: i32 = 184;
const ID_APP_LEVEL: i32 = 185;
const ID_ACCENT: i32 = 187;
const ID_TINT: i32 = 188;
const ID_GUIDE: i32 = 189;
const ID_RESET_APPEARANCE: i32 = 190;
const ID_RECORD_STATUS: i32 = 191;
const ID_OPEN_LAST: i32 = 192;
const ID_CANCEL: i32 = 193;
const ID_CHANGE_SOURCE: i32 = 194;
const ID_ADJUST_AUDIO: i32 = 195;
const ID_SHORTCUT_STATUS: i32 = 196;
const ID_GUIDE_BACK: i32 = 197;
const ID_GUIDE_TEXT: i32 = 198;
const ID_NAV: i32 = 150;
const PAGE_ALL: usize = 99;
const PAGE_NEVER: usize = 98;
const NAV_PAGES: [usize; 6] = [0, 1, 2, 3, 5, 6];

/// Edit boxes, which get the field colours even when disabled.
const FIELDS: [i32; 9] = [
    ID_HOTKEY,
    ID_RECORD_HOTKEY,
    ID_BITRATE,
    ID_MIC_VOLUME,
    ID_FOLDER,
    ID_APP_TRACKS,
    ID_SOUND_FILE,
    ID_ACCENT,
    ID_TINT,
];

const LENGTHS: [(u32, &str); 10] = [
    (15, "15 seconds"),
    (30, "30 seconds"),
    (60, "1 minute"),
    (90, "1.5 minutes"),
    (120, "2 minutes"),
    (180, "3 minutes"),
    (300, "5 minutes"),
    (600, "10 minutes"),
    (1200, "20 minutes"),
    (1800, "30 minutes"),
];
const RESOLUTIONS: [(u32, &str); 5] = [(0, "Native"), (1440, "1440p"), (1080, "1080p"), (900, "900p"), (720, "720p")];
const FRAME_RATES: [u32; 8] = [30, 60, 90, 120, 144, 165, 240, 360];
const THEMES: [&str; 8] = [
    "Follow Windows",
    "Violet Glass",
    "Original Paper",
    "Ink",
    "Burnished Copper",
    "Deep Ink",
    "Paper After Dark",
    "Oxblood / Deep Red",
];

#[cfg(test)]
mod integration_tests {
    use super::*;

    #[test]
    #[ignore = "opens native pages and checks that tab redraw stays inside the content pane"]
    fn page_switch_preserves_shell_and_drafts() {
        let cfg = Config { theme: Theme::Ink, ..Config::default() };
        open(cfg.clone());
        let root = window().unwrap();
        for page in [1, 2, 3, 6, 0, 1, 0] {
            unsafe {
                let _ = UpdateWindow(root);
                let _ = ValidateRect(Some(root), None);
            }
            STATE.with(|state| {
                if let Some(form) = state.borrow().as_ref() {
                    for &(child, _) in form.controls.borrow().iter() {
                        unsafe {
                            let _ = ValidateRect(Some(child), None);
                        }
                    }
                }
            });
            STATE.with(|state| {
                let state = state.borrow();
                let form = state.as_ref().unwrap();
                form.show_page(page);
                assert_eq!(form.read(), cfg, "navigation must not alter settings");
                let mut dirty = RECT::default();
                assert!(unsafe { GetUpdateRect(root, Some(&mut dirty), false) }.as_bool());
                assert!(
                    dirty.left >= 200 * form.dpi as i32 / 96,
                    "sidebar must not be erased on a tab change: {dirty:?}"
                );
                assert!(
                    dirty.right <= 830 * form.dpi as i32 / 96,
                    "inspector must not be erased on a tab change: {dirty:?}"
                );
                assert!(unsafe { IsWindowVisible(item(root, ID_NAV)) }.as_bool());
                assert!(unsafe { IsWindowVisible(item(root, ID_INSPECTOR)) }.as_bool());
                let control = match page {
                    1 => ID_TARGET_LABEL,
                    2 => ID_SYSTEM_AUDIO,
                    3 => ID_FOLDER,
                    6 => ID_PALETTE,
                    _ => ID_SAVE,
                };
                assert!(
                    unsafe { GetUpdateRect(item(root, control), None, false) }.as_bool(),
                    "new page controls must receive their first repaint"
                );
            });
        }
        unsafe {
            let _ = UpdateWindow(root);
            let _ = ValidateRect(Some(root), None);
        }
        STATE.with(|state| state.borrow().as_ref().unwrap().show_page(0));
        assert!(
            !unsafe { GetUpdateRect(root, None, false) }.as_bool(),
            "reselecting the current page must not erase it"
        );
        unsafe {
            DestroyWindow(root).unwrap();
        }
    }

    #[test]
    #[ignore = "opens native library and appearance controls with disposable files, without capture"]
    fn library_navigation_and_appearance_are_read_only_drafts() {
        unsafe {
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_STANDARD_CLASSES,
            });
        }
        let dir = crate::test_support::TestDir::new();
        std::fs::write(dir.file("sample.mp4"), b"fixture").unwrap();
        for i in 0..6 {
            std::fs::write(dir.file(&format!("clip-{i}.mp4")), b"fixture").unwrap();
        }
        if let Ok(path) = std::env::var("MINIMAL_CLIP_TEST_FILE") {
            std::fs::copy(&path, dir.file("sample.mp4")).unwrap();
            for i in 0..6 {
                std::fs::copy(&path, dir.file(&format!("clip-{i}.mp4"))).unwrap();
            }
        }
        let original_sample = std::fs::read(dir.file("sample.mp4")).unwrap();
        let cfg = Config { save_folder: dir.0.to_string_lossy().into_owned(), theme: Theme::Ink, ..Config::default() };
        open(cfg.clone());
        let root = window().unwrap();
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM((ID_NAV + 4) as usize)), None);
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            STATE.with(|state| state.borrow().as_ref().unwrap().poll_library());
            if STATE.with(|state| state.borrow().as_ref().unwrap().library_pending.borrow().is_none()) {
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(STATE.with(|state| state.borrow().as_ref().unwrap().library.borrow().len()), 7);
        assert!(unsafe { IsWindowVisible(item(root, ID_CARD)) }.as_bool());
        assert!(window_text(item(root, ID_CARD)).ends_with(".mp4"));
        assert!(!unsafe { IsWindowVisible(item(root, ID_FOLDER)) }.as_bool());
        assert!(unsafe { IsWindowEnabled(item(root, ID_LIBRARY_PLAY)) }.as_bool());
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_LIBRARY_NEXT as usize)), None);
        }
        assert!(unsafe { IsWindowEnabled(item(root, ID_CARD)) }.as_bool());
        assert!(!unsafe { IsWindowEnabled(item(root, ID_CARD + 1)) }.as_bool());
        assert!(!unsafe { IsWindowEnabled(item(root, ID_LIBRARY_NEXT)) }.as_bool());
        assert_eq!(STATE.with(|state| state.borrow().as_ref().unwrap().library_selected.get()), Some(6));
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_LIBRARY_PREV as usize)), None);
        }
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM((ID_NAV + 5) as usize)), None);
        }
        for (i, theme) in Theme::SELECTABLE.iter().enumerate() {
            unsafe {
                SendMessageW(root, WM_COMMAND, Some(WPARAM((ID_PALETTE + i as i32) as usize)), None);
            }
            STATE.with(|state| {
                let form = state.borrow();
                let form = form.as_ref().unwrap();
                assert_eq!(form.read().theme, *theme);
                assert_eq!(form.cfg, cfg);
            });
        }
        assert!(!unsafe { IsWindowVisible(item(root, ID_CARD)) }.as_bool());
        assert!(!unsafe { IsWindowVisible(item(root, ID_THEME)) }.as_bool());
        assert!(unsafe { IsWindowVisible(item(root, ID_PALETTE)) }.as_bool());
        for i in 0..3 {
            unsafe {
                SendMessageW(root, WM_COMMAND, Some(WPARAM((ID_MODE_CHOICE + i) as usize)), None);
            }
            assert_eq!(combo_index(root, ID_TARGET_MODE), i as usize);
            assert!(checked(root, ID_SOURCE_LOCK));
            unsafe {
                SendMessageW(root, WM_COMMAND, Some(WPARAM((ID_SCOPE_CHOICE + i) as usize)), None);
            }
            assert_eq!(combo_index(root, ID_AUDIO_SCOPE), i as usize);
        }
        if std::env::var_os("MINIMAL_CLIP_TEST_FILE").is_some() {
            STATE.with(|state| state.borrow().as_ref().unwrap().show_page(5));
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                let ready = STATE.with(|state| {
                    let state = state.borrow();
                    let form = state.as_ref().unwrap();
                    form.poll_library();
                    form.poll_thumbnails();
                    form.library_thumbnails.borrow().iter().any(|t| t.is_some())
                });
                if ready {
                    break;
                }
                assert!(std::time::Instant::now() < deadline, "gallery must receive the real fixture thumbnail");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        if let Ok(seconds) = std::env::var("MINIMAL_CLIP_UI_PREVIEW_SECONDS") {
            STATE.with(|state| state.borrow().as_ref().unwrap().show_page(5));
            let deadline = std::time::Instant::now()
                + std::time::Duration::from_secs(seconds.parse::<u64>().unwrap_or(30).min(180));
            while std::time::Instant::now() < deadline && window().is_some() {
                unsafe {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
        }
        unsafe {
            DestroyWindow(root).unwrap();
        }
        assert_eq!(std::fs::read(dir.file("sample.mp4")).unwrap(), original_sample);
    }

    #[test]
    fn glass_text_preserves_background_across_palettes_and_tints() {
        // Offscreen only: no window, focus change, capture or user settings.
        unsafe {
            let _ = BufferedPaintInit();
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, 320, 90);
            let _ = ReleaseDC(None, screen);
            let old = SelectObject(dc, bitmap.into());
            let rc = RECT { left: 0, top: 0, right: 320, bottom: 90 };
            for theme in Theme::ALL {
                for tint in [0, 28, 37, 100] {
                    let mut cfg = Config::default();
                    cfg.theme = theme;
                    cfg.glass_tint = tint;
                    let p = Palette::from_config(&cfg);
                    let mut paint_dc = dc;
                    let buffer = BeginBufferedPaint(dc, &rc, BPBF_TOPDOWNDIB, None, &mut paint_dc);
                    assert_ne!(buffer, 0);
                    let mut bits = core::ptr::null_mut();
                    let mut stride = 0;
                    GetBufferedPaintBits(buffer, &mut bits, &mut stride).unwrap();
                    let base = RGBQUAD {
                        rgbRed: ((p.background_color.0 & 255) * p.tint as u32 / 255) as u8,
                        rgbGreen: (((p.background_color.0 >> 8) & 255) * p.tint as u32 / 255) as u8,
                        rgbBlue: (((p.background_color.0 >> 16) & 255) * p.tint as u32 / 255) as u8,
                        rgbReserved: p.tint,
                    };
                    for y in 0..90 {
                        for x in 0..320 {
                            *bits.add((y * stride + x) as usize) = base;
                        }
                    }
                    let text: Vec<u16> = "Capture / replay".encode_utf16().collect();
                    let font = SelectObject(paint_dc, GetStockObject(DEFAULT_GUI_FONT));
                    paint_glass_text(buffer, paint_dc, &rc, &rc, &text, p.text, DT_NOPREFIX);
                    SelectObject(paint_dc, font);
                    let mut glyphs = 0;
                    for y in 0..90 {
                        for x in 0..320 {
                            let pixel = *bits.add((y * stride + x) as usize);
                            if pixel.rgbReserved != base.rgbReserved
                                || pixel.rgbRed != base.rgbRed
                                || pixel.rgbGreen != base.rgbGreen
                                || pixel.rgbBlue != base.rgbBlue
                            {
                                glyphs += 1;
                                assert!(x < 180 && y < 30, "Text changed pixels outside its glyph area");
                            }
                            assert!(
                                pixel.rgbRed <= pixel.rgbReserved
                                    && pixel.rgbGreen <= pixel.rgbReserved
                                    && pixel.rgbBlue <= pixel.rgbReserved,
                                "Invalid premultiplied alpha"
                            );
                        }
                    }
                    assert!(glyphs > 10, "Text must remain visible");
                    assert!(glyphs < 2000, "A label must not become an opaque rectangle");
                    let _ = EndBufferedPaint(buffer, false);
                }
            }
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            let _ = BufferedPaintUnInit();
        }
    }

    #[test]
    #[ignore = "opens a native settings fixture; verifies stopped status does not churn and appearance changes remain a draft"]
    fn stopped_status_and_appearance_draft() {
        unsafe {
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_STANDARD_CLASSES,
            });
        }
        let cfg = Config::default();
        open(cfg.clone());
        let root = window().unwrap();
        unsafe {
            SendMessageW(root, WM_TIMER, Some(WPARAM(1)), None);
        }
        let counter = core::sync::atomic::AtomicUsize::new(0);
        unsafe extern "system" fn count_text(
            hwnd: HWND,
            msg: u32,
            w: WPARAM,
            l: LPARAM,
            id: usize,
            data: usize,
        ) -> LRESULT {
            if msg == WM_SETTEXT {
                unsafe { &*(data as *const core::sync::atomic::AtomicUsize) }
                    .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
            if msg == WM_NCDESTROY {
                unsafe {
                    let _ = RemoveWindowSubclass(hwnd, Some(count_text), id);
                }
            }
            unsafe { DefSubclassProc(hwnd, msg, w, l) }
        }
        unsafe {
            SetWindowSubclass(item(root, ID_CAPTURE_STATUS), Some(count_text), 90, &counter as *const _ as usize)
                .unwrap();
        }
        for _ in 0..50 {
            update_capture_state(app::CaptureState::Stopped, false);
            unsafe {
                SendMessageW(root, WM_TIMER, Some(WPARAM(1)), None);
            }
        }
        assert_eq!(
            counter.load(core::sync::atomic::Ordering::Relaxed),
            0,
            "Stable stopped status must not repaint text every timer tick"
        );
        assert!(!unsafe { IsWindowEnabled(item(root, ID_SAVE)) }.as_bool());
        assert!(!unsafe { IsWindowEnabled(item(root, ID_RECORD)) }.as_bool());
        STATE.with(|state| state.borrow().as_ref().unwrap().show_page(3));
        unsafe {
            SendMessageW(root, WM_TIMER, Some(WPARAM(1)), None);
        }
        assert!(
            !unsafe { IsWindowVisible(item(root, ID_SAVE_STATUS)) }.as_bool(),
            "Updating hidden text must not reveal another page's controls"
        );
        assert!(!unsafe { IsWindowVisible(item(root, ID_RECORD_STATUS)) }.as_bool());
        set_text(item(root, ID_ACCENT), "#1155AA");
        pre_translate(&MSG { hwnd: root, message: WM_LBUTTONDOWN, ..Default::default() });
        assert!(!keyboard_focus_visible(root), "Pointer clicks must not leave focus boxes");
        pre_translate(&MSG {
            hwnd: root,
            message: WM_KEYDOWN,
            wParam: WPARAM(windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB.0 as usize),
            ..Default::default()
        });
        assert!(keyboard_focus_visible(root), "Keyboard navigation must retain a visible focus cue");
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_GUIDE as usize)), None);
        }
        assert!(unsafe { IsWindowVisible(item(root, ID_GUIDE_BACK)) }.as_bool());
        assert!(!unsafe { IsWindowVisible(item(root, ID_FOLDER)) }.as_bool());
        unsafe {
            let guide = item(root, ID_GUIDE_TEXT);
            let dc = GetDC(Some(guide));
            let font = HFONT(SendMessageW(guide, WM_GETFONT, None, None).0 as _);
            let old = SelectObject(dc, font.into());
            let mut bounds = RECT::default();
            GetClientRect(guide, &mut bounds).unwrap();
            let available = bounds.bottom;
            let mut text: Vec<u16> = window_text(guide).encode_utf16().collect();
            DrawTextW(dc, &mut text, &mut bounds, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(dc, old);
            let _ = ReleaseDC(Some(guide), dc);
            assert!(
                bounds.bottom <= available,
                "Quick guide must fit without clipping: {} > {}",
                bounds.bottom,
                available
            );
        }
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_GUIDE_BACK as usize)), None);
        }
        assert!(unsafe { IsWindowVisible(item(root, ID_FOLDER)) }.as_bool());
        set_text(item(root, ID_TINT), "22");
        STATE.with(|state| {
            let state = state.borrow();
            let s = state.as_ref().unwrap();
            assert_eq!(s.cfg, cfg);
            assert_eq!(s.read().accent, "#1155AA");
        });
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_RESET_APPEARANCE as usize)), None);
        }
        STATE.with(|state| {
            let state = state.borrow();
            let s = state.as_ref().unwrap();
            assert_eq!(s.read().theme, Theme::Paper);
            assert_eq!(s.read().glass_tint, 37);
            assert!(s.read().accent.is_empty());
            assert_eq!(s.cfg, cfg);
        });
        unsafe {
            DestroyWindow(root).unwrap();
        }
    }

    #[test]
    #[ignore = "opens native capture controls; verifies profile draft, source lock and Use/Forget without persistence"]
    fn saved_app_controls_are_explicit_drafts() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_STANDARD_CLASSES,
            });
        }
        open(Config::default());
        let root = window().unwrap();
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            let s = state.as_mut().unwrap();
            s.windows =
                vec![capture::WindowInfo { hwnd: 0, pid: 1, title: "Fixture".into(), program: "fixture.exe".into() }];
            s.show_page(1);
            send(root, ID_TARGET_MODE, CB_SETCURSEL, 2, 0);
            let mut selected = Config::default();
            selected.capture_program = "fixture.exe".into();
            s.populate_targets(&selected);
            send(root, ID_MIC, BM_SETCHECK, 1, 0);
        });
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_PROFILE_SAVE as usize)), None);
        }
        STATE.with(|state| {
            let state = state.borrow();
            let s = state.as_ref().unwrap();
            assert_eq!(s.read().app_profiles.len(), 1);
            assert!(s.cfg.app_profiles.is_empty(), "Remember must not persist before Apply");
        });
        send(root, ID_AUTO_PROFILE, BM_SETCHECK, 1, 0);
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_AUTO_PROFILE as usize)), None);
        }
        assert!(!checked(root, ID_SOURCE_LOCK));
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_PROFILE_USE as usize)), None);
        }
        STATE.with(|state| {
            let state = state.borrow();
            let s = state.as_ref().unwrap();
            let cfg = s.read();
            assert_eq!(cfg.capture_program, "fixture.exe");
            assert!(cfg.capture_title.is_empty());
            assert!(cfg.microphone);
            assert!(cfg.source_locked);
            assert_eq!(cfg.theme, s.cfg.theme);
            assert_eq!(cfg.save_folder, s.cfg.save_folder);
            assert!(s.cfg.app_profiles.is_empty());
        });
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_PROFILE_REMOVE as usize)), None);
        }
        STATE.with(|state| assert!(state.borrow().as_ref().unwrap().read().app_profiles.is_empty()));
        unsafe {
            DestroyWindow(root).unwrap();
        }
    }

    #[test]
    #[ignore = "opens native audio cards/devices to check add, mute, paging and draft isolation"]
    fn audio_cards_and_devices_keep_changes_in_draft() {
        let cfg = Config {
            app_tracks: vec!["Chat: discord.exe | volume=70".into(), "Music: music.exe | volume=50".into()],
            ..Config::default()
        };
        open(cfg.clone());
        let root = window().unwrap();
        STATE.with(|s| s.borrow().as_ref().unwrap().show_page(2));
        assert!(!unsafe { IsWindowVisible(item(root, ID_SYSTEM_DEVICE)) }.as_bool());
        assert!(unsafe { IsWindowVisible(item(root, ID_AUDIO_CARD)) }.as_bool());
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_AUDIO_MUTE as usize)), None);
        }
        STATE.with(|state| {
            let state = state.borrow();
            let s = state.as_ref().unwrap();
            assert_eq!(audio::AppTrack::parse(&s.read().app_tracks[0]).unwrap().volume, 0);
            assert_eq!(s.cfg, cfg);
        });
        choose_audio_source("third.exe");
        choose_audio_source("fourth.exe");
        STATE.with(|state| {
            let state = state.borrow();
            let s = state.as_ref().unwrap();
            assert_eq!(s.audio_card_page.get(), 1);
            assert_eq!(s.read().app_tracks.len(), 4);
        });
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_AUDIO_DEVICES as usize)), None);
        }
        assert!(unsafe { IsWindowVisible(item(root, ID_MIC_DEVICE)) }.as_bool());
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_AUDIO_BACK as usize)), None);
        }
        assert!(!unsafe { IsWindowVisible(item(root, ID_MIC_DEVICE)) }.as_bool());
        unsafe {
            DestroyWindow(root).unwrap();
        }
    }

    #[test]
    #[ignore = "opens the visual source picker and verifies cancellation and source-only drafts"]
    fn visual_source_picker_cancel_and_draft_are_explicit() {
        let cfg = Config { source_locked: false, theme: Theme::Copper, ..Config::default() };
        open(cfg.clone());
        let root = window().unwrap();
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_CHOOSE_SOURCE as usize)), None);
        }
        assert!(crate::source_picker::window().is_some());
        assert!(!unsafe { IsWindowEnabled(root) }.as_bool());
        crate::source_picker::close();
        assert!(unsafe { IsWindowEnabled(root) }.as_bool());
        STATE.with(|state| assert_eq!(state.borrow().as_ref().unwrap().read(), cfg));
        let target =
            capture::WindowInfo { hwnd: 0, pid: 1, title: "Disposable source".into(), program: "fixture.exe".into() };
        choose_source(Some(target.clone()), false, None);
        STATE.with(|state| {
            let state = state.borrow();
            let form = state.as_ref().unwrap();
            let draft = form.read();
            let mut expected = cfg.clone();
            expected.capture_program = target.program.clone();
            expected.capture_title = target.title.clone();
            expected.source_locked = true;
            assert_eq!(draft, expected);
            assert_eq!(form.cfg, cfg, "selection must not persist or start capture");
        });
        choose_source(Some(target), true, None);
        STATE.with(|state| assert!(state.borrow().as_ref().unwrap().read().capture_title.is_empty()));
        unsafe {
            DestroyWindow(root).unwrap();
        }
        assert!(crate::source_picker::window().is_none());
    }

    #[test]
    #[ignore = "opens native source controls and checks sorted window identity, program deduplication and screen visibility"]
    fn source_choices_keep_exact_identity() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_STANDARD_CLASSES,
            });
        }
        open(Config::default());
        let root = window().unwrap();
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            let form = state.as_mut().unwrap();
            form.show_page(1);
            assert!(!unsafe { IsWindowVisible(item(root, ID_MONITOR)).as_bool() });
            assert!(unsafe { IsWindowVisible(item(root, ID_CHOOSE_SOURCE)).as_bool() });
            assert!(!unsafe { IsWindowVisible(item(root, ID_TARGET_WINDOW)).as_bool() });
            form.windows = vec![
                capture::WindowInfo { hwnd: 0, pid: 1, title: "Zulu project".into(), program: "alpha.exe".into() },
                capture::WindowInfo { hwnd: 0, pid: 1, title: "Alpha document".into(), program: "alpha.exe".into() },
                capture::WindowInfo { hwnd: 0, pid: 2, title: "Beta show".into(), program: "beta.exe".into() },
            ];
            send(root, ID_TARGET_MODE, CB_SETCURSEL, 1, 0);
            form.populate_targets(&Config::default());
            send(root, ID_TARGET_WINDOW, CB_SETCURSEL, 0, 0);
            form.update_dependent();
            let chosen = form.read();
            assert_eq!(chosen.capture_program, "alpha.exe");
            assert_eq!(chosen.capture_title, "Alpha document", "sorted label must still map to the right window");
            assert!(!unsafe { IsWindowVisible(item(root, ID_MONITOR)).as_bool() });
            assert!(!unsafe { IsWindowVisible(item(root, ID_TARGET_WINDOW)).as_bool() });
            send(root, ID_TARGET_MODE, CB_SETCURSEL, 2, 0);
            form.populate_targets(&chosen);
            assert_eq!(send(root, ID_TARGET_WINDOW, CB_GETCOUNT, 0, 0), 2, "one row per program");
            assert_eq!(form.read().capture_program, "alpha.exe");
            assert!(form.read().capture_title.is_empty());
            send(root, ID_TARGET_MODE, CB_SETCURSEL, 0, 0);
            form.update_dependent();
            assert!(form.read().capture_program.is_empty());
            assert!(!unsafe { IsWindowVisible(item(root, ID_MONITOR)).as_bool() });
            form.windows.clear();
            send(root, ID_TARGET_MODE, CB_SETCURSEL, 1, 0);
            form.populate_targets(&Config::default());
            assert!(form.selected_window().is_none(), "unavailable placeholder must never select window zero");
        });
        assert!(!apply_form(root, false));
        assert!(window_text(item(root, ID_APPLIED)).starts_with("Choose a running window"));
        unsafe {
            DestroyWindow(root).unwrap();
        }
    }

    #[test]
    #[ignore = "opens native shortcut picker and checks cancellation, mouse-only binding and text focus"]
    fn shortcut_picker_and_mouse_focus_are_explicit() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_STANDARD_CLASSES,
            });
        }
        let cfg = Config::default();
        open(cfg.clone());
        let root = window().unwrap();
        STATE.with(|s| s.borrow().as_ref().unwrap().show_page(3));
        let target = item(root, ID_HOTKEY);
        let original = hotkey_box::value(target);
        unsafe {
            SendMessageW(target, WM_KEYDOWN, Some(WPARAM(0x43)), None);
        }
        assert_eq!(hotkey_box::value(target), original, "display must never capture typed keys");
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_CHANGE_SAVE as usize)), None);
        }
        let picker = shortcut_picker::window().expect("explicit Change opens picker");
        unsafe {
            SendMessageW(picker, WM_COMMAND, Some(WPARAM(202)), None);
        }
        assert_eq!(hotkey_box::value(target), original, "preset is not committed before Apply");
        unsafe {
            SendMessageW(picker, WM_COMMAND, Some(WPARAM(IDCANCEL.0 as usize)), None);
        }
        assert!(shortcut_picker::window().is_none());
        assert_eq!(hotkey_box::value(target), original);
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_CHANGE_SAVE as usize)), None);
        }
        let picker = shortcut_picker::window().unwrap();
        unsafe {
            SendMessageW(picker, WM_COMMAND, Some(WPARAM(202)), None);
            SendMessageW(picker, WM_ACTIVATE, Some(WPARAM(WA_INACTIVE as usize)), None);
        }
        assert!(shortcut_picker::window().is_none(), "outside activation cancels");
        assert_eq!(hotkey_box::value(target), original);
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_CHANGE_SAVE as usize)), None);
        }
        let picker = shortcut_picker::window().unwrap();
        unsafe {
            SendMessageW(picker, WM_COMMAND, Some(WPARAM(202)), None);
            SendMessageW(picker, WM_COMMAND, Some(WPARAM(IDOK.0 as usize)), None);
        }
        assert_eq!(
            hotkey_box::value(target),
            (MOD_CONTROL.0 | MOD_ALT.0, 0x43),
            "laptop binding works through mouse controls without pressing Fn or F keys"
        );
        STATE.with(|s| assert_eq!(s.borrow().as_ref().unwrap().cfg, cfg, "binding changes draft, not stored settings"));
        let edit = item(root, ID_FOLDER);
        unsafe {
            SetFocus(Some(edit)).unwrap();
            SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
        assert_ne!(unsafe { SendMessageW(edit, EM_GETSEL, None, None).0 }, 0);
        pre_translate(&MSG { hwnd: root, message: WM_LBUTTONDOWN, ..Default::default() });
        assert_eq!(unsafe { GetFocus() }, root);
        assert_eq!(unsafe { SendMessageW(edit, EM_GETSEL, None, None).0 }, 0);
        unsafe {
            SendMessageW(root, WM_COMMAND, Some(WPARAM(ID_CHANGE_RECORD as usize)), None);
        }
        assert!(shortcut_picker::window().is_some());
        unsafe {
            DestroyWindow(root).unwrap();
        }
        assert!(shortcut_picker::window().is_none(), "owner shutdown closes picker");
    }

    #[test]
    #[ignore = "opens the native settings window on the development desktop"]
    fn independent_duration_controls() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_STANDARD_CLASSES,
            });
        }
        let mut cfg = Config::default();
        cfg.replay_seconds = 600;
        cfg.clip_seconds = 30;
        open(cfg);
        let hwnd = window().expect("settings window created");
        STATE.with(|state| {
            let state = state.borrow();
            let form = state.as_ref().unwrap();
            assert_eq!(form.read().replay_seconds, 600);
            assert_eq!(form.read().clip_seconds, 30);
            send(hwnd, ID_CLIP_LENGTH, CB_SETCURSEL, 6, 0); // five minutes
            form.update_dependent();
            assert_eq!(form.read().clip_seconds, 300);
            assert_eq!(form.read().replay_seconds, 600);
            send(hwnd, ID_LENGTH, CB_SETCURSEL, 2, 0); // one-minute history
            form.update_dependent();
            assert_eq!(form.read().clip_seconds, 60);
            assert_eq!(combo_index(hwnd, ID_CLIP_LENGTH), 2);
        });
        unsafe {
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(ID_APPLY as usize)), None);
        }
        assert_eq!(window(), Some(hwnd), "Failed Apply must keep the draft open");
        STATE.with(|state| {
            let state = state.borrow();
            let form = state.as_ref().unwrap();
            // No App is running in this control test. Apply must fail instead
            // of pretending the form values were committed to the recorder.
            assert_eq!(form.cfg.replay_seconds, 600);
            assert_eq!(form.cfg.clip_seconds, 30);
            assert_eq!(form.read().replay_seconds, 60);
            assert!(window_text(item(hwnd, ID_APPLIED)).starts_with("Not saved"));
        });
        unsafe {
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(IDOK.0 as usize)), None);
        }
        assert_eq!(window(), Some(hwnd), "Save & close cannot close an unsuccessful draft");
        STATE.with(|state| {
            let state = state.borrow();
            let form = state.as_ref().unwrap();
            form.show_page(1);
            assert!(unsafe { IsWindowVisible(item(hwnd, ID_RESOLUTION)).as_bool() });
            assert!(!unsafe { IsWindowVisible(item(hwnd, ID_CLIP_LENGTH)).as_bool() });
            form.show_page(2);
            assert!(unsafe { IsWindowVisible(item(hwnd, ID_MIC)).as_bool() });
            assert!(!unsafe { IsWindowVisible(item(hwnd, ID_FOLDER)).as_bool() });
            form.show_page(3);
            assert!(unsafe { IsWindowVisible(item(hwnd, ID_FOLDER)).as_bool() });
        });
        unsafe { DestroyWindow(hwnd).unwrap() };
        let mut custom = Config::default();
        custom.replay_seconds = 777;
        custom.clip_seconds = 37;
        custom.fps = 55;
        custom.resolution = 864;
        custom.microphone_device = "missing-mic".into();
        custom.system_audio_device = "missing-output".into();
        open(custom.clone());
        STATE.with(|state| {
            assert_eq!(state.borrow().as_ref().unwrap().read(), custom);
        });
        load_defaults_draft(window().unwrap());
        STATE.with(|state| {
            let state = state.borrow();
            let form = state.as_ref().unwrap();
            let mut defaults = Config::default();
            defaults.save_folder = custom.save_folder.clone();
            assert_eq!(form.read(), defaults);
            assert_eq!(form.page.get(), 3);
        });
        unsafe { DestroyWindow(window().unwrap()).unwrap() };
    }
}

struct Settings {
    hwnd: HWND,
    dpi: u32,
    cfg: Config,
    monitors: Vec<MonitorInfo>,
    windows: Vec<capture::WindowInfo>,
    mics: Vec<DeviceInfo>,
    outputs: Vec<DeviceInfo>,
    font: HFONT,
    heading_font: HFONT,
    palette: Palette,
    page: Cell<usize>,
    controls: RefCell<Vec<(HWND, usize)>>,
    live: RefCell<(String, u32, Vec<crate::ring::AudioMeter>)>,
    audio_rules: RefCell<Vec<String>>,
    profile_rules: RefCell<Vec<String>>,
    meter_offset: Cell<usize>,
    last_target_refresh: Cell<i64>,
    library: RefCell<Vec<crate::library::Clip>>,
    library_pending: RefCell<Option<crate::library::Pending>>,
    library_page: Cell<usize>,
    library_selected: Cell<Option<usize>>,
    library_thumbnails: RefCell<Vec<Option<crate::thumbnails::Thumbnail>>>,
    thumbnail_batch: RefCell<Option<crate::thumbnails::Batch>>,
    thumbnail_ready: Cell<u8>,
    thumbnail_retry_at: Cell<i64>,
    close_after_apply: Cell<bool>,
    audio_card_page: Cell<usize>,
}

static STATE: UiCell<RefCell<Option<Settings>>> = UiCell::new(RefCell::new(None));

pub fn window() -> Option<HWND> {
    STATE.with(|s| s.borrow().as_ref().map(|s| s.hwnd))
}

pub fn update_capture_state(state: app::CaptureState, quitting: bool) {
    if let Some(hwnd) = window() {
        // The dashboard timer exclusively owns source status and action
        // readiness. Tray refreshes must never overwrite them with a generic
        // lifecycle label or enable saving while the source is unavailable.
        let text = match state {
            app::CaptureState::Active => "Stop capture",
            app::CaptureState::Stopping => "Keep capture stopped",
            app::CaptureState::Stopped => "Resume capture",
        };
        set_text(item(hwnd, ID_CAPTURE), text);
        set_text(item(hwnd, ID_EXIT), if quitting { "Finishing..." } else { "Exit app" });
        unsafe {
            let _ = EnableWindow(item(hwnd, ID_CAPTURE), !quitting);
            let _ = EnableWindow(item(hwnd, ID_EXIT), !quitting);
            if quitting || state != app::CaptureState::Active {
                let _ = EnableWindow(item(hwnd, ID_SAVE), false);
                let _ = EnableWindow(item(hwnd, ID_RECORD), false);
            }
        }
    }
}

fn send(hwnd: HWND, id: i32, msg: u32, wparam: usize, lparam: isize) -> isize {
    unsafe {
        let ctl = GetDlgItem(Some(hwnd), id).unwrap_or_default();
        SendMessageW(ctl, msg, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0
    }
}

fn item(hwnd: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(Some(hwnd), id).unwrap_or_default() }
}

fn checked(hwnd: HWND, id: i32) -> bool {
    send(hwnd, id, BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize
}

fn numeric_value(hwnd: HWND, id: i32) -> u32 {
    send(hwnd, id, CB_GETITEMDATA, combo_index(hwnd, id), 0).max(0) as u32
}
fn numeric_options(hwnd: HWND, id: i32, presets: &[u32], selected: u32, extras: &[u32]) {
    if matches!(id, ID_LENGTH | ID_CLIP_LENGTH) {
        let values = duration_choices(presets, selected, extras);
        send(hwnd, id, CB_RESETCONTENT, 0, 0);
        for (i, &value) in values.iter().enumerate() {
            let label = LENGTHS
                .iter()
                .find(|item| item.0 == value)
                .map(|item| item.1.to_string())
                .unwrap_or_else(|| format!("{value} seconds"));
            let text = wide(&label);
            send(hwnd, id, CB_ADDSTRING, 0, text.as_ptr() as isize);
            send(hwnd, id, CB_SETITEMDATA, i, value as isize);
        }
        send(hwnd, id, CB_SETCURSEL, values.iter().position(|&v| v == selected).unwrap_or(0), 0);
        return;
    }
    let mut values = presets.to_vec();
    for &value in extras.iter().chain(core::iter::once(&selected)) {
        if !values.contains(&value) {
            let text = wide(&format!("Custom: {value}"));
            send(hwnd, id, CB_ADDSTRING, 0, text.as_ptr() as isize);
            values.push(value);
        }
    }
    for (i, &value) in values.iter().enumerate() {
        send(hwnd, id, CB_SETITEMDATA, i, value as isize);
    }
    send(hwnd, id, CB_SETCURSEL, values.iter().position(|&v| v == selected).unwrap_or(0), 0);
}

fn duration_choices(presets: &[u32], selected: u32, extras: &[u32]) -> Vec<u32> {
    let mut values = presets.to_vec();
    values.extend_from_slice(extras);
    values.push(selected);
    values.sort_unstable();
    values.dedup();
    values
}

#[test]
fn custom_durations_follow_slider_order() {
    let choices = duration_choices(&[15, 30, 60, 90, 300], 5, &[777, 30, 5]);
    assert_eq!(choices, vec![5, 15, 30, 60, 90, 300, 777]);
}

fn combo_index(hwnd: HWND, id: i32) -> usize {
    send(hwnd, id, CB_GETCURSEL, 0, 0).max(0) as usize
}

fn set_text(ctl: HWND, text: &str) {
    if window_text(ctl) == text {
        return;
    }
    let t = wide(text);
    unsafe {
        let _ = SetWindowTextW(ctl, PCWSTR(t.as_ptr()));
        let mut class = [0u16; 16];
        let count = GetClassNameW(ctl, &mut class).max(0) as usize;
        if String::from_utf16_lossy(&class[..count]).eq_ignore_ascii_case("Static") {
            if let Ok(parent) = GetParent(ctl) {
                let mut rect = RECT::default();
                let _ = GetWindowRect(ctl, &mut rect);
                let mut points = [
                    windows::Win32::Foundation::POINT { x: rect.left, y: rect.top },
                    windows::Win32::Foundation::POINT { x: rect.right, y: rect.bottom },
                ];
                MapWindowPoints(None, Some(parent), &mut points);
                rect = RECT { left: points[0].x, top: points[0].y, right: points[1].x, bottom: points[1].y };
                let _ = InvalidateRect(Some(parent), Some(&rect), true);
            }
        }
    }
}

pub fn open(cfg: Config) {
    if let Some(hwnd) = window() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
        return;
    }
    unsafe {
        let instance = GetModuleHandleW(None).unwrap();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            ..Default::default()
        };
        RegisterClassW(&class); // fails harmlessly if already registered

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            CLASS,
            w!("Minimal Clip"),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            100,
            100,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        let small = crate::util::app_icon(GetSystemMetrics(SM_CXSMICON));
        let big = crate::util::app_icon(GetSystemMetrics(SM_CXICON));
        SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(small.0 as isize)));
        SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(big.0 as isize)));

        let system_dpi = GetDpiForWindow(hwnd);
        let dpi = system_dpi
            .min(((GetSystemMetrics(SM_CXSCREEN) - 32).max(1) * 96 / 1080) as u32)
            .min(((GetSystemMetrics(SM_CYSCREEN) - 100).max(1) * 96 / 752) as u32)
            .max(60);
        let mut ncm = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
        let _ =
            SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, ncm.cbSize, Some(&mut ncm as *mut _ as _), 0, dpi);
        ncm.lfMessageFont.lfHeight = -(15 * dpi as i32 / 96);
        // Native variable font when available; GDI substitutes on older Windows.
        let face = wide("Segoe UI Variable Text");
        ncm.lfMessageFont.lfFaceName.fill(0);
        ncm.lfMessageFont.lfFaceName[..face.len()].copy_from_slice(&face);
        let _ = BufferedPaintInit();
        let font = CreateFontIndirectW(&ncm.lfMessageFont);
        let mut heading = ncm.lfMessageFont;
        heading.lfWeight = 600;
        heading.lfHeight = heading.lfHeight * 4 / 3;
        let heading_font = CreateFontIndirectW(&heading);

        let palette = Palette::from_config(&cfg);
        palette.apply_to_window(hwnd, dpi);
        let mut mics = audio::list_microphones();
        let mut outputs = audio::list_outputs();
        for (devices, selected) in [(&mut mics, &cfg.microphone_device), (&mut outputs, &cfg.system_audio_device)] {
            if !selected.is_empty() && !devices.iter().any(|d| d.id == *selected) {
                devices.push(DeviceInfo { id: selected.clone(), name: "Selected device (unavailable)".into() });
            }
        }
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        });
        let audio_rules = RefCell::new(cfg.app_tracks.clone());
        let profile_rules = RefCell::new(cfg.app_profiles.clone());
        let state = Settings {
            hwnd,
            dpi,
            cfg,
            monitors: capture::list_monitors(),
            windows: capture::list_windows(),
            mics,
            outputs,
            font,
            heading_font,
            palette,
            page: Cell::new(PAGE_ALL),
            controls: RefCell::new(Vec::new()),
            live: RefCell::new(Default::default()),
            audio_rules,
            profile_rules,
            meter_offset: Cell::new(0),
            last_target_refresh: Cell::new(0),
            library: RefCell::new(Vec::new()),
            library_pending: RefCell::new(None),
            library_page: Cell::new(0),
            library_selected: Cell::new(None),
            library_thumbnails: RefCell::new((0..6).map(|_| None).collect()),
            thumbnail_batch: RefCell::new(None),
            thumbnail_ready: Cell::new(0),
            thumbnail_retry_at: Cell::new(0),
            close_after_apply: Cell::new(false),
            audio_card_page: Cell::new(0),
        };
        let (w, h) = state.build(dpi);

        // Size the window around the content and centre it on its monitor.
        let mut rect = RECT { left: 0, top: 0, right: w, bottom: h };
        let _ = AdjustWindowRectExForDpi(&mut rect, style, false, WS_EX_CONTROLPARENT, system_dpi);
        let (ww, wh) = (rect.right - rect.left, rect.bottom - rect.top);
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut mi);
        let work = mi.rcWork;
        let x = work.left + (work.right - work.left - ww) / 2;
        let y = work.top + (work.bottom - work.top - wh) / 2;
        let _ = SetWindowPos(hwnd, None, x, y.max(work.top), ww, wh, SWP_NOZORDER);

        STATE.with(|s| *s.borrow_mut() = Some(state));
        let (state, quitting) = app::capture_state();
        update_capture_state(state, quitting);
        SendMessageW(hwnd, WM_CHANGEUISTATE, Some(WPARAM(UIS_SET as usize | ((UISF_HIDEFOCUS as usize) << 16))), None);
        SetTimer(Some(hwnd), 1, 100, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(item(hwnd, ID_SAVE)));
    }
}

impl Settings {
    fn create(
        &self,
        class: PCWSTR,
        text: &str,
        style: u32,
        ex: WINDOW_EX_STYLE,
        (x, y, w, h): (i32, i32, i32, i32),
        id: i32,
        font: HFONT,
    ) -> HWND {
        unsafe {
            let text = wide(text);
            let ctl = CreateWindowExW(
                ex,
                class,
                PCWSTR(text.as_ptr()),
                WINDOW_STYLE(style) | WS_CHILD | WS_VISIBLE,
                x,
                y,
                w,
                h,
                Some(self.hwnd),
                Some(HMENU(id as isize as _)),
                None,
                None,
            )
            .unwrap_or_default();
            self.controls.borrow_mut().push((ctl, self.page.get()));
            SendMessageW(ctl, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            let class_name = class.to_string().unwrap_or_default();
            if class_name == "EDIT"
                || class_name == "COMBOBOX"
                || class_name == "LISTBOX"
                || (class_name == "BUTTON" && style & BS_TYPEMASK as u32 == BS_OWNERDRAW as u32)
            {
                let _ = SetWindowSubclass(ctl, Some(rounded_input_proc), 3, self.dpi as usize);
                round_input(ctl, self.dpi);
            }
            if class_name == "STATIC" && id != ID_LIVE {
                let _ = SetWindowSubclass(ctl, Some(glass_label_proc), 4, 0);
            }
            ctl
        }
    }

    /// Create all controls. Returns the client size.
    fn build(&self, dpi: u32) -> (i32, i32) {
        let s = |v: i32| v * dpi as i32 / 96;
        let (label_w, ctl_w, row_h, row) = (s(150), s(250), s(24), s(32));
        let col_w = label_w + ctl_w;

        let tab = WS_TABSTOP.0;
        let font = self.font;
        let p = &self.palette;

        let heading = |text: &str, x: i32, y: i32| {
            self.create(
                w!("STATIC"),
                text,
                0x80,
                Default::default(),
                (x, y, if x < s(200) { s(170) } else { col_w }, row_h),
                -1,
                self.heading_font,
            );
        };
        let label = |text: &str, x: i32, y: i32| {
            self.create(w!("STATIC"), text, 0, Default::default(), (x, y + s(4), label_w, row_h), -1, font);
        };
        let static_text = |id: i32, text: &str, rect: (i32, i32, i32, i32)| {
            self.create(w!("STATIC"), text, 0, Default::default(), rect, id, font);
        };
        let edit = |id: i32, text: &str, style: u32, rect: (i32, i32, i32, i32)| {
            let ctl = self.create(w!("EDIT"), text, style | tab, Default::default(), rect, id, font);
            unsafe {
                let _ = SetWindowSubclass(ctl, Some(edit_focus_proc), 2, 0);
            }
            let multiline = style & ES_MULTILINE as u32 != 0;
            p.apply_to_control(ctl, if multiline { w!("DarkMode_Explorer") } else { w!("DarkMode_CFD") });
            ctl
        };
        let button = |id: i32, text: &str, style: i32, rect: (i32, i32, i32, i32)| {
            let style = if style == BS_PUSHBUTTON { BS_OWNERDRAW } else { style };
            let ctl = self.create(w!("BUTTON"), text, (style | tab as i32) as u32, Default::default(), rect, id, font);
            p.apply_to_control(ctl, w!("DarkMode_Explorer"));
        };
        let checkbox = |id: i32, text: &str, x: i32, y: i32, w: i32, on: bool| {
            button(id, text, BS_AUTOCHECKBOX, (x, y, w, row_h));
            send(self.hwnd, id, BM_SETCHECK, on as usize, 0);
        };
        let combo = |id: i32, x: i32, y: i32, items: &[String], selected: usize| {
            let style = (CBS_DROPDOWNLIST | WS_VSCROLL.0 as i32) as u32 | tab;
            let ctl = self.create(w!("COMBOBOX"), "", style, Default::default(), (x, y, ctl_w, s(300)), id, font);
            for it in items {
                let t = wide(it);
                unsafe { SendMessageW(ctl, CB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize))) };
            }
            unsafe { SendMessageW(ctl, CB_SETCURSEL, Some(WPARAM(selected)), None) };
            p.apply_to_control(ctl, w!("DarkMode_CFD"));
            let mut info = COMBOBOXINFO { cbSize: size_of::<COMBOBOXINFO>() as u32, ..Default::default() };
            if unsafe { GetComboBoxInfo(ctl, &mut info) }.is_ok() {
                p.apply_to_control(info.hwndList, w!("DarkMode_Explorer"));
            }
            if matches!(id, ID_THEME | ID_TARGET_MODE | ID_AUDIO_SCOPE | ID_LENGTH | ID_CLIP_LENGTH) {
                if let Some((_, page)) = self.controls.borrow_mut().iter_mut().find(|(hwnd, _)| *hwnd == ctl) {
                    *page = PAGE_NEVER;
                }
            }
            if matches!(id, ID_LENGTH | ID_CLIP_LENGTH) {
                let slider = if id == ID_LENGTH { ID_HISTORY_SLIDER } else { ID_SAVE_SLIDER };
                let value = if id == ID_LENGTH { ID_HISTORY_VALUE } else { ID_SAVE_VALUE };
                self.create(w!("msctls_trackbar32"), "", tab, Default::default(), (x, y, ctl_w, s(24)), slider, font);
                self.create(w!("STATIC"), "", 0, Default::default(), (x, y + s(24), ctl_w, s(20)), value, font);
            }
            if matches!(id, ID_TARGET_MODE | ID_AUDIO_SCOPE) {
                let base = if id == ID_TARGET_MODE { ID_MODE_CHOICE } else { ID_SCOPE_CHOICE };
                let names = if id == ID_TARGET_MODE {
                    ["Screen", "Window", "Program"]
                } else {
                    ["Chosen app", "All sound", "Apps only"]
                };
                for (i, name) in names.iter().enumerate() {
                    self.create(
                        w!("BUTTON"),
                        name,
                        BS_OWNERDRAW as u32 | tab,
                        Default::default(),
                        (x + s(i as i32 * 118), y, s(110), s(28)),
                        base + i as i32,
                        font,
                    );
                }
            }
        };
        let hotkey = |id: i32, x: i32, y: i32, modifiers: u32, key: u32| {
            let ctl = self.create(w!("STATIC"), "", 0x280, Default::default(), (x, y, ctl_w, row_h), id, font);
            hotkey_box::attach(ctl, modifiers, key);
            button(
                if id == ID_HOTKEY { ID_CHANGE_SAVE } else { ID_CHANGE_RECORD },
                "Change...",
                BS_PUSHBUTTON,
                (x + ctl_w + s(12), y, s(110), row_h),
            );
        };
        let cfg = &self.cfg;

        self.page.set(PAGE_ALL);
        heading("Minimal Clip", s(20), s(24));
        static_text(-1, &format!("by Fludworks · {}", crate::VERSION), (s(20), s(58), s(160), row_h));
        for (i, title) in ["Dashboard", "Capture", "Audio", "Settings", "Library", "Appearance"].iter().enumerate() {
            button(ID_NAV + i as i32, title, BS_OWNERDRAW, (s(16), s(112 + i as i32 * 48), s(160), s(38)));
        }
        static_text(-1, "No overlay.\r\nClose returns to tray.", (s(20), s(566), s(155), s(50)));
        button(ID_CAPTURE, "Stop capture", BS_PUSHBUTTON, (s(16), s(620), s(160), s(38)));
        button(ID_OPEN, "Open folder", BS_PUSHBUTTON, (s(862), s(500), s(190), s(36)));
        button(ID_OPEN_LAST, "Open latest", BS_PUSHBUTTON, (s(862), s(548), s(190), s(36)));
        button(ID_EXIT, "Exit app", BS_PUSHBUTTON, (s(16), s(668), s(160), s(38)));
        static_text(ID_APPLIED, "Apply saves pending changes from every page.", (s(230), s(708), s(580), s(30)));
        button(ID_APPLY, "Apply changes", BS_OWNERDRAW, (s(652), s(660), s(160), s(36)));
        button(ID_CANCEL, "Undo changes", BS_PUSHBUTTON, (s(494), s(660), s(145), s(36)));
        static_text(ID_CAPTURE_STATUS, "Starting capture...", (s(210), s(66), s(602), s(48)));

        heading("Capture summary", s(862), s(24));
        static_text(ID_INSPECTOR, "", (s(862), s(114), s(190), s(360)));
        static_text(
            -1,
            "Source selection limits what is captured. It is not a privacy guarantee.",
            (s(862), s(610), s(190), s(90)),
        );
        self.page.set(0);
        heading("Ready for the moment", s(210), s(24));
        heading("Save a moment", s(230), s(122));
        static_text(-1, "Save last", (s(230), s(162), s(140), row_h));
        let lengths: Vec<String> = LENGTHS.iter().map(|l| l.1.to_string()).collect();
        combo(
            ID_CLIP_LENGTH,
            s(230),
            s(190),
            &lengths,
            LENGTHS.iter().position(|l| l.0 >= cfg.clip_seconds).unwrap_or(2),
        );
        static_text(-1, "Replay buffer", (s(510), s(162), s(250), row_h));
        combo(ID_LENGTH, s(510), s(190), &lengths, LENGTHS.iter().position(|l| l.0 >= cfg.replay_seconds).unwrap_or(2));
        button(ID_SAVE, "Save clip", BS_OWNERDRAW, (s(230), s(236), s(250), s(38)));
        static_text(
            ID_SHORTCUT_STATUS,
            &format!("Save shortcut: {}", hotkey_name(cfg.hotkey_modifiers, cfg.hotkey_key)),
            (s(230), s(282), s(270), row_h),
        );
        static_text(ID_SAVE_STATUS, "Ready to save a local MP4.", (s(230), s(310), s(550), row_h));
        button(ID_RECORD, "Start recording", BS_PUSHBUTTON, (s(510), s(236), s(250), s(38)));
        static_text(ID_RECORD_STATUS, "", (s(510), s(282), s(280), row_h));
        button(ID_CHANGE_SOURCE, "Choose video source", BS_OWNERDRAW, (s(230), s(352), s(550), s(54)));
        heading("Recorded audio", s(230), s(430));
        button(ID_ADJUST_AUDIO, "Adjust audio", BS_PUSHBUTTON, (s(650), s(430), s(130), s(28)));
        button(ID_NEXT_METERS, "Next sources", BS_PUSHBUTTON, (s(650), s(610), s(130), s(26)));
        self.create(w!("STATIC"), "", 0x000d, Default::default(), (s(230), s(466), s(550), s(140)), ID_LIVE, font);
        static_text(-1, "Meters show recorded sound, not playback volume.", (s(230), s(614), s(410), row_h));

        self.page.set(1);
        let x = s(230);
        let cx = s(430);
        let mut y = s(24);
        heading("Capture / replay", x, y);
        y = s(112);
        label("Record from", x, y);
        combo(
            ID_TARGET_MODE,
            cx,
            y,
            &["Entire screen".into(), "One window".into(), "Program (one available window)".into()],
            if cfg.capture_program.is_empty() {
                0
            } else if cfg.capture_title.is_empty() {
                2
            } else {
                1
            },
        );
        static_text(ID_TARGET_LABEL, "Screen to capture", (x, s(152), s(450), row_h));
        combo(ID_TARGET_WINDOW, x, s(182), &[], 0);
        let screens: Vec<String> =
            self.monitors.iter().map(|m| format!("{} — {} × {}", m.name, m.width, m.height)).collect();
        combo(ID_MONITOR, x, s(182), &screens, 0);
        for id in [ID_TARGET_WINDOW, ID_MONITOR] {
            unsafe {
                let _ = SetWindowPos(item(self.hwnd, id), None, 0, 0, s(565), s(300), SWP_NOMOVE | SWP_NOZORDER);
            }
            send(self.hwnd, id, CB_SETDROPPEDWIDTH, s(760) as usize, 0);
        }
        button(ID_CHOOSE_SOURCE, "Choose screen or window...", BS_PUSHBUTTON, (x, s(182), s(565), row_h));
        button(ID_TARGET_REFRESH, "Refresh", BS_PUSHBUTTON, (s(700), s(112), s(95), row_h));
        static_text(ID_TARGET_HINT, "", (x, s(218), s(565), s(46)));
        y = s(276);
        static_text(-1, "Replay buffer and Save last are on the Dashboard.", (x, y, s(560), row_h));
        y = s(316);
        label("Resolution", x, y);
        let res: Vec<String> = RESOLUTIONS.iter().map(|r| r.1.to_string()).collect();
        combo(ID_RESOLUTION, s(350), y, &res, RESOLUTIONS.iter().position(|r| r.0 == cfg.resolution).unwrap_or(0));
        label("Frame rate", s(510), y);
        let rates: Vec<String> = FRAME_RATES.iter().map(|r| format!("{r} fps")).collect();
        combo(ID_FPS, s(610), y, &rates, FRAME_RATES.iter().position(|&r| r >= cfg.fps).unwrap_or(1));
        unsafe {
            let _ = SetWindowPos(item(self.hwnd, ID_RESOLUTION), None, 0, 0, s(140), s(300), SWP_NOMOVE | SWP_NOZORDER);
            let _ = SetWindowPos(item(self.hwnd, ID_FPS), None, 0, 0, s(185), s(300), SWP_NOMOVE | SWP_NOZORDER);
        }
        y = s(356);
        label("Bitrate (Mbps)", x, y);
        edit(ID_BITRATE, &cfg.bitrate_mbps.to_string(), (ES_NUMBER | ES_AUTOHSCROLL) as u32, (cx, y, s(60), row_h));
        static_text(ID_MEMORY, "", (cx + s(72), y + s(4), s(280), row_h));
        checkbox(ID_CURSOR, "Include mouse cursor", x, s(398), s(500), cfg.capture_cursor);
        checkbox(ID_STRETCH, "Keep stretched resolutions stretched", x, s(430), s(500), cfg.keep_stretched);
        static_text(-1, "Saved apps · highest priority first", (x, s(472), s(360), row_h));
        let mut profiles: Vec<String> =
            cfg.app_profiles.iter().filter_map(|p| cfg.profile_config(p)).map(|p| p.capture_program).collect();
        let has_profiles = !profiles.is_empty();
        if !has_profiles {
            profiles.push("No saved apps".into());
        }
        combo(ID_PROFILES, x, s(502), &profiles, 0);
        button(ID_PROFILE_USE, "Use", BS_PUSHBUTTON, (s(490), s(502), s(65), row_h));
        button(ID_PROFILE_SAVE, "Remember app", BS_PUSHBUTTON, (s(565), s(502), s(160), row_h));
        button(ID_PROFILE_REMOVE, "Forget", BS_PUSHBUTTON, (s(735), s(502), s(65), row_h));
        unsafe {
            let _ = EnableWindow(item(self.hwnd, ID_PROFILE_USE), has_profiles);
            let _ = EnableWindow(item(self.hwnd, ID_PROFILE_REMOVE), has_profiles);
        }
        checkbox(ID_AUTO_PROFILE, "Auto follow saved apps", x, s(540), s(275), cfg.auto_select_profiles);
        checkbox(ID_SOURCE_LOCK, "Lock current source", s(530), s(540), s(270), cfg.source_locked);
        static_text(
            -1,
            "Auto switching clears replay. Recording, saves and open settings defer it. Stop always wins.",
            (x, s(576), s(565), s(50)),
        );

        self.page.set(2);
        let x = s(230);
        let cx = s(430);
        let y = s(24);
        heading("Recorded audio", x, y);
        label("Audio source", x, s(118));
        combo(
            ID_AUDIO_SCOPE,
            cx,
            s(118),
            &["Follow chosen capture".into(), "Whole system (all apps)".into(), "Selected apps only".into()],
            AudioScope::ALL.iter().position(|v| *v == cfg.audio_scope).unwrap_or(0),
        );
        checkbox(ID_SYSTEM_AUDIO, "Record source audio", x, s(156), s(200), cfg.system_audio);
        static_text(-1, "Level", (s(450), s(160), s(80), row_h));
        let source = self.create(
            w!("msctls_trackbar32"),
            "",
            WS_TABSTOP.0,
            Default::default(),
            (s(510), s(154), s(220), s(28)),
            ID_SOURCE_VOLUME,
            font,
        );
        p.apply_to_control(source, w!("DarkMode_Explorer"));
        send(self.hwnd, ID_SOURCE_VOLUME, TBM_SETRANGE, 1, 200 << 16);
        send(self.hwnd, ID_SOURCE_VOLUME, TBM_SETPOS, 1, cfg.source_volume as isize);
        static_text(ID_SOURCE_LEVEL, "", (s(742), s(160), s(55), row_h));
        static_text(ID_AUDIO_FOLLOW, "", (x, s(190), s(565), row_h));
        self.page.set(7);
        heading("Audio devices", x, s(24));
        static_text(-1, "Defaults follow Windows. Change a device only when needed.", (x, s(120), s(565), s(46)));
        label("System output", x, s(190));
        let mut outputs = vec!["Default output".to_string()];
        outputs.extend(self.outputs.iter().map(|d| d.name.clone()));
        combo(
            ID_SYSTEM_DEVICE,
            cx,
            s(190),
            &outputs,
            self.outputs.iter().position(|d| d.id == cfg.system_audio_device).map_or(0, |i| i + 1),
        );
        self.page.set(2);
        checkbox(ID_MIC, "Record microphone", x, s(228), s(240), cfg.microphone);
        button(ID_AUDIO_DEVICES, "Devices...", BS_PUSHBUTTON, (s(650), s(228), s(130), row_h));
        self.page.set(7);
        label("Microphone device", x, s(228));
        let mut mics = vec!["Default microphone".to_string()];
        mics.extend(self.mics.iter().map(|d| d.name.clone()));
        combo(
            ID_MIC_DEVICE,
            cx,
            s(228),
            &mics,
            self.mics.iter().position(|d| d.id == cfg.microphone_device).map_or(0, |i| i + 1),
        );
        button(ID_AUDIO_BACK, "Back to Audio", BS_PUSHBUTTON, (x, s(614), s(200), s(36)));
        self.page.set(2);
        label("Mic level (%)", x, s(264));
        edit(
            ID_MIC_VOLUME,
            &cfg.microphone_volume.to_string(),
            (ES_NUMBER | ES_AUTOHSCROLL) as u32,
            (cx, s(264), s(60), row_h),
        );
        self.create(
            w!("msctls_trackbar32"),
            "",
            WS_TABSTOP.0,
            Default::default(),
            (s(430), s(264), s(300), s(28)),
            ID_MIC_SLIDER,
            font,
        );
        send(self.hwnd, ID_MIC_SLIDER, TBM_SETRANGE, 1, 400 << 16);
        send(self.hwnd, ID_MIC_SLIDER, TBM_SETPOS, 1, cfg.microphone_volume as isize);
        static_text(ID_MIC_LEVEL, "", (s(742), s(264), s(55), row_h));
        checkbox(ID_SEPARATE, "Save separate tracks for editing", x, s(578), s(500), cfg.separate_audio_tracks);
        checkbox(ID_AUDIO_EXTRAS, "Include optional apps", x, s(302), s(280), cfg.audio_extras_enabled);
        let list = self.create(
            w!("LISTBOX"),
            "",
            LBS_NOTIFY as u32 | WS_TABSTOP.0 | WS_VSCROLL.0,
            Default::default(),
            (x, s(332), s(565), s(78)),
            ID_APP_TRACKS,
            font,
        );
        p.apply_to_control(list, w!("DarkMode_Explorer"));
        for slot in 0..3 {
            button(ID_AUDIO_CARD + slot, "", BS_OWNERDRAW, (x + s(slot * 190), s(332), s(180), s(78)));
        }
        button(ID_ADD_APP, "Add app...", BS_PUSHBUTTON, (x, s(420), s(100), s(28)));
        button(ID_REMOVE_APP, "Remove", BS_PUSHBUTTON, (s(342), s(420), s(90), s(28)));
        static_text(-1, "Level", (s(448), s(426), s(55), row_h));
        let slider = self.create(
            w!("msctls_trackbar32"),
            "",
            WS_TABSTOP.0,
            Default::default(),
            (s(500), s(420), s(230), s(28)),
            ID_APP_VOLUME,
            font,
        );
        p.apply_to_control(slider, w!("DarkMode_Explorer"));
        send(self.hwnd, ID_APP_VOLUME, TBM_SETRANGE, 1, 200 << 16);
        static_text(ID_APP_LEVEL, "", (s(742), s(426), s(55), row_h));
        static_text(ID_APP_HINT, "", (x, s(454), s(565), s(42)));
        button(ID_AUDIO_PREV, "Previous", BS_PUSHBUTTON, (x, s(508), s(110), row_h));
        button(ID_AUDIO_MUTE, "Mute selected", BS_PUSHBUTTON, (s(360), s(508), s(200), row_h));
        button(ID_AUDIO_NEXT, "Next", BS_PUSHBUTTON, (s(680), s(508), s(110), row_h));

        self.page.set(3);
        let x = s(230);
        let cx = s(430);
        let mut y = s(24);
        heading("Settings", x, y);
        y = s(120);
        label("Save clip shortcut", x, y);
        hotkey(ID_HOTKEY, cx, y, cfg.hotkey_modifiers, cfg.hotkey_key);
        y += row;
        label("Record shortcut", x, y);
        hotkey(ID_RECORD_HOTKEY, cx, y, cfg.record_hotkey_modifiers, cfg.record_hotkey_key);
        y += row;
        label("Save clips to", x, y);
        edit(ID_FOLDER, &cfg.save_folder, ES_AUTOHSCROLL as u32, (cx, y, ctl_w - s(84), row_h));
        button(ID_BROWSE, "Browse...", BS_PUSHBUTTON, (cx + ctl_w - s(76), y, s(76), row_h));
        y += row;
        self.page.set(6);
        heading("Appearance", x, s(24));
        static_text(-1, "Choose a palette · Apply saves your choice", (x, s(112), s(550), row_h));
        for (i, name) in THEMES.iter().enumerate() {
            button(
                ID_PALETTE + i as i32,
                name,
                BS_OWNERDRAW,
                (x + s((i % 2) as i32 * 280), s(158 + (i / 2) as i32 * 58), s(265), s(46)),
            );
        }
        let themes: Vec<String> = THEMES.iter().map(|t| t.to_string()).collect();
        combo(ID_THEME, cx, y, &themes, Theme::SELECTABLE.iter().position(|&t| t == cfg.theme).unwrap_or(0));
        let settings_y = y;
        y = s(420);
        label("Accent / tint (%)", x, y);
        edit(ID_ACCENT, &cfg.accent, ES_AUTOHSCROLL as u32, (cx, y, s(125), row_h));
        let hint = wide("#RRGGBB");
        unsafe {
            SendMessageW(
                item(self.hwnd, ID_ACCENT),
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(hint.as_ptr() as isize)),
            );
        }
        edit(ID_TINT, &cfg.glass_tint.to_string(), ES_NUMBER as u32, (cx + s(140), y, s(50), row_h));
        static_text(
            -1,
            "Lower tint means more transparency. Custom accent overrides the preset.",
            (x, s(464), s(550), s(50)),
        );
        self.page.set(3);
        y = settings_y;
        button(ID_APPEARANCE, "Appearance and colors...", BS_PUSHBUTTON, (x, y, s(550), row_h));
        y += row;
        checkbox(ID_AUTOSTART, "Start with Windows", x, y, s(500), cfg.start_with_windows);
        y += row;
        checkbox(ID_SOUND, "Play a sound", x, y, col_w, cfg.save_sound);
        y += row;
        label("Sound file", x, y);
        let sound = edit(ID_SOUND_FILE, &cfg.save_sound_file, ES_AUTOHSCROLL as u32, (cx, y, ctl_w - s(84), row_h));
        let cue = wide("Built-in chime");
        unsafe { SendMessageW(sound, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize))) };
        button(ID_BROWSE_SOUND, "Browse...", BS_PUSHBUTTON, (cx + ctl_w - s(76), y - s(1), s(76), row_h + s(2)));
        y += row;
        checkbox(ID_NOTIFY, "Show a notification", x, y, col_w, cfg.notifications);

        button(ID_RESET, "Reset settings...", BS_PUSHBUTTON, (x, s(450), s(160), s(32)));
        button(ID_GUIDE, "Quick guide", BS_PUSHBUTTON, (s(610), s(450), s(160), s(32)));
        button(ID_RESET_APPEARANCE, "Reset appearance", BS_PUSHBUTTON, (s(410), s(450), s(180), s(32)));
        self.page.set(4);
        heading("Quick guide", x, s(24));
        static_text(
            ID_GUIDE_TEXT,
            "Capture: choose a window/app card or screen, then Use source and Apply. The Windows outline marks your window.\r\n\r\nSave last chooses clip length within Replay buffer. Save clip makes an MP4; Start recording runs until stopped.\r\n\r\nAudio follows the chosen app. Optional mic/apps and levels affect recordings, not playback volume.\r\n\r\nRemember app saves an app profile after Apply. Use loads it into the draft. Manual choices lock the source.\r\n\r\nAuto follow is optional: highest-priority approved app wins after 3 seconds. Switching clears replay; recording, saving and open settings defer it. Stop stays stopped.\r\n\r\nClose hides to tray. Exit finishes files and quits.\r\n\r\nNo video? Open/restore your source. No sound? Check Audio. Save failed? Check folder/free space.\r\n\r\nAppearance: preset, optional hex accent and tint 0–100. Apply saves locally.",
            (x, s(112), s(560), s(490)),
        );
        button(ID_GUIDE_BACK, "Back to Settings", BS_PUSHBUTTON, (x, s(614), s(200), s(36)));
        self.page.set(5);
        heading("Clip library", x, s(24));
        static_text(-1, "Local MP4s · newest first · no uploads", (x, s(120), s(550), row_h));
        for i in 0..6 {
            button(
                ID_CARD + i,
                "No clip",
                BS_OWNERDRAW | BS_NOTIFY,
                (x + s(i % 3 * 187), s(164 + i / 3 * 164), s(174), s(152)),
            );
        }
        button(ID_LIBRARY_PREV, "Previous", BS_PUSHBUTTON, (x, s(500), s(110), s(28)));
        static_text(ID_LIBRARY_PAGE, "", (x + s(126), s(502), s(290), row_h));
        button(ID_LIBRARY_NEXT, "Next", BS_PUSHBUTTON, (s(675), s(500), s(105), s(28)));
        static_text(ID_LIBRARY_STATUS, "Open Library to load clips.", (x, s(530), s(550), s(70)));
        button(ID_LIBRARY_PLAY, "Play selected", BS_PUSHBUTTON, (x, s(610), s(170), s(36)));
        button(ID_LIBRARY_REFRESH, "Refresh", BS_PUSHBUTTON, (s(415), s(610), s(120), s(36)));
        button(ID_LIBRARY_FOLDER, "Open folder", BS_PUSHBUTTON, (s(550), s(610), s(170), s(36)));
        unsafe {
            let _ = EnableWindow(item(self.hwnd, ID_LIBRARY_PLAY), false);
        }
        let durations: Vec<u32> = LENGTHS.iter().map(|l| l.0).collect();
        for (id, selected) in [(ID_LENGTH, cfg.replay_seconds), (ID_CLIP_LENGTH, cfg.clip_seconds)] {
            numeric_options(self.hwnd, id, &durations, selected, &[cfg.replay_seconds, cfg.clip_seconds]);
            let slider = if id == ID_LENGTH { ID_HISTORY_SLIDER } else { ID_SAVE_SLIDER };
            let count = send(self.hwnd, id, CB_GETCOUNT, 0, 0).max(1) as usize;
            send(self.hwnd, slider, TBM_SETRANGE, 1, ((count - 1) << 16) as isize);
            send(self.hwnd, slider, TBM_SETPOS, 1, combo_index(self.hwnd, id) as isize);
        }
        numeric_options(self.hwnd, ID_FPS, &FRAME_RATES, cfg.fps, &[]);
        let resolutions: Vec<u32> = RESOLUTIONS.iter().map(|r| r.0).collect();
        numeric_options(self.hwnd, ID_RESOLUTION, &resolutions, cfg.resolution, &[]);
        let monitors: Vec<u32> = (0..self.monitors.len() as u32).collect();
        numeric_options(self.hwnd, ID_MONITOR, &monitors, cfg.monitor, &[]);
        self.refresh_audio_list(0);
        self.populate_targets(&self.cfg);
        self.update_dependent();
        self.show_page(0);
        (s(1080), s(752))
    }

    fn show_page(&self, page: usize) {
        let previous = self.page.replace(page);
        if previous == page {
            if page == 5 {
                self.refresh_library();
            }
            return;
        }
        self.update_dependent();
        unsafe {
            for (index, nav_page) in NAV_PAGES.iter().enumerate() {
                if *nav_page == previous || *nav_page == page {
                    let _ = InvalidateRect(Some(item(self.hwnd, ID_NAV + index as i32)), None, false);
                }
            }
            let focus = GetFocus();
            if IsChild(self.hwnd, focus).as_bool() && !IsWindowVisible(focus).as_bool() {
                let _ = SetFocus(Some(self.hwnd));
            }
        }
        self.invalidate_page();
        if page == 5 {
            self.refresh_library();
        } else {
            self.thumbnail_batch.borrow_mut().take();
        }
        self.sync_choices();
    }

    fn apply_page_visibility(&self) {
        let page = self.page.get();
        let cards = self.library.borrow().len();
        let offset = self.library_page.get() * 6;
        let mut changes = Vec::new();
        for &(hwnd, group) in self.controls.borrow().iter() {
            unsafe {
                let id = GetDlgCtrlID(hwnd);
                let visible = match id {
                    ID_MONITOR | ID_TARGET_WINDOW | ID_TARGET_REFRESH => false,
                    ID_MODE_CHOICE..=242 => false,
                    ID_APP_TRACKS => false,
                    ID_MIC_VOLUME => false,
                    ID_AUDIO_CARD..=272 => {
                        page == 2
                            && self.audio_card_page.get() * 3 + ((id - ID_AUDIO_CARD) as usize)
                                < self.audio_rules.borrow().len()
                    }
                    ID_NEXT_METERS => page == 0 && self.live.borrow().2.len() > 3,
                    ID_CARD..=225 => page == 5 && offset + ((id - ID_CARD) as usize) < cards,
                    _ => group == PAGE_ALL || group == page,
                };
                let was_visible = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0;
                if was_visible != visible {
                    changes.push((hwnd, visible));
                }
            }
        }
        apply_visibility_changes(&changes);
    }

    fn invalidate_page(&self) {
        let scale = |v| v * self.dpi as i32 / 96;
        let content = RECT { left: scale(200), top: 0, right: scale(830), bottom: scale(752) };
        // Retain the surrounding acrylic and only recompose the changed page.
        // Erasing this region is still necessary to remove old child corners.
        unsafe {
            // SWP_NOREDRAW also suppresses newly shown children's first paint.
            // Include them in the same scoped invalidation, or stale old-page
            // text can remain under the new controls.
            let _ = RedrawWindow(Some(self.hwnd), Some(&content), None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
        }
    }

    fn refresh_library(&self) {
        if self.library_pending.borrow().is_some() {
            return;
        }
        let folder = self.cfg.save_folder.clone();
        set_text(item(self.hwnd, ID_LIBRARY_STATUS), "Reading clip folder...");
        unsafe {
            let _ = EnableWindow(item(self.hwnd, ID_LIBRARY_REFRESH), false);
        }
        match crate::library::start(folder) {
            Ok(pending) => *self.library_pending.borrow_mut() = Some(pending),
            Err(e) => {
                set_text(item(self.hwnd, ID_LIBRARY_STATUS), &format!("Cannot start library: {e}"));
                unsafe {
                    let _ = EnableWindow(item(self.hwnd, ID_LIBRARY_REFRESH), true);
                }
            }
        }
    }

    fn poll_library(&self) {
        let result = self.library_pending.borrow().as_ref().and_then(|pending| pending.lock().take());
        let Some(result) = result else { return };
        self.library_pending.borrow_mut().take();
        self.library.borrow_mut().clear();
        let status = match result {
            Ok(listing) => {
                let status = if listing.clips.is_empty() {
                    "No MP4 clips yet. Save a moment, then Refresh.".into()
                } else if listing.limited {
                    "Showing up to 100 clips from a bounded scan. Open folder for all files.".into()
                } else {
                    format!(
                        "{} {} · Select a card and Play, or double-click. Refresh after saving.",
                        listing.clips.len(),
                        if listing.clips.len() == 1 { "clip" } else { "clips" }
                    )
                };
                *self.library.borrow_mut() = listing.clips;
                status
            }
            Err(message) => message,
        };
        set_text(item(self.hwnd, ID_LIBRARY_STATUS), &status);
        unsafe {
            let _ = EnableWindow(item(self.hwnd, ID_LIBRARY_REFRESH), true);
            let _ = EnableWindow(item(self.hwnd, ID_LIBRARY_PLAY), !self.library.borrow().is_empty());
        }
        self.library_page.set(0);
        self.library_selected.set(if self.library.borrow().is_empty() { None } else { Some(0) });
        self.populate_gallery();
    }

    fn sync_choices(&self) {
        for (base, count, combo_id) in [
            (ID_PALETTE, THEMES.len(), ID_THEME),
            (ID_MODE_CHOICE, 3, ID_TARGET_MODE),
            (ID_SCOPE_CHOICE, 3, ID_AUDIO_SCOPE),
        ] {
            for i in 0..count {
                unsafe {
                    let _ = InvalidateRect(Some(item(self.hwnd, base + i as i32)), None, false);
                }
            }
            let _ = combo_id;
        }
    }
    fn populate_gallery(&self) {
        self.thumbnail_batch.borrow_mut().take();
        self.thumbnail_ready.set(0);
        *self.library_thumbnails.borrow_mut() = (0..6).map(|_| None).collect();
        let clips = self.library.borrow();
        let page_count = clips.len().div_ceil(6).max(1);
        self.library_page.set(self.library_page.get().min(page_count - 1));
        let offset = self.library_page.get() * 6;
        self.library_selected.set(if offset < clips.len() { Some(offset) } else { None });
        for i in 0..6 {
            let clip = clips.get(offset + i);
            set_text(item(self.hwnd, ID_CARD + i as i32), clip.map_or("No clip", |c| c.name.as_str()));
            unsafe {
                let _ = EnableWindow(item(self.hwnd, ID_CARD + i as i32), clip.is_some());
                let _ = ShowWindow(
                    item(self.hwnd, ID_CARD + i as i32),
                    if clip.is_some() && self.page.get() == 5 { SW_SHOW } else { SW_HIDE },
                );
                let _ = InvalidateRect(Some(item(self.hwnd, ID_CARD + i as i32)), None, false);
            }
        }
        set_text(item(self.hwnd, ID_LIBRARY_PAGE), &format!("Page {} / {}", self.library_page.get() + 1, page_count));
        unsafe {
            let _ = EnableWindow(item(self.hwnd, ID_LIBRARY_PREV), offset > 0);
            let _ = EnableWindow(item(self.hwnd, ID_LIBRARY_NEXT), self.library_page.get() + 1 < page_count);
        }
        let paths: Vec<String> = clips.iter().skip(offset).take(6).map(|c| c.path.clone()).collect();
        if self.page.get() == 5 && !paths.is_empty() {
            *self.thumbnail_batch.borrow_mut() = crate::thumbnails::Batch::start(paths).ok();
            self.thumbnail_retry_at.set(crate::clock::now() + crate::clock::SECOND);
        }
        // Hiding a clipped child does not erase the old rounded corner pixels
        // from an acrylic parent. Recompose the parent after page/scan changes.
        self.invalidate_page();
    }
    fn poll_thumbnails(&self) {
        if self.page.get() == 5
            && self.library_pending.borrow().is_none()
            && self.thumbnail_batch.borrow().is_none()
            && crate::clock::now() >= self.thumbnail_retry_at.get()
            && !self.library.borrow().is_empty()
        {
            let paths = self
                .library
                .borrow()
                .iter()
                .skip(self.library_page.get() * 6)
                .take(6)
                .map(|c| c.path.clone())
                .collect();
            *self.thumbnail_batch.borrow_mut() = crate::thumbnails::Batch::start(paths).ok();
            self.thumbnail_retry_at.set(crate::clock::now() + crate::clock::SECOND);
        }
        let results =
            self.thumbnail_batch.borrow().as_ref().map(|b| core::mem::take(&mut *b.results.lock())).unwrap_or_default();
        for (index, image) in results {
            self.library_thumbnails.borrow_mut()[index] = image;
            self.thumbnail_ready.set(self.thumbnail_ready.get() | (1 << index));
            unsafe {
                let _ = InvalidateRect(Some(item(self.hwnd, ID_CARD + index as i32)), None, false);
            }
        }
    }

    fn refresh_audio_list(&self, selected: usize) {
        let h = self.hwnd;
        send(h, ID_APP_TRACKS, LB_RESETCONTENT, 0, 0);
        for raw in self.audio_rules.borrow().iter() {
            let label = audio::AppTrack::parse(raw)
                .map(|a| format!("{} — {}%{}", a.name, a.volume, if a.volume == 0 { " (muted)" } else { "" }))
                .unwrap_or_else(|| format!("Invalid rule: {raw}"));
            let label = wide(&label);
            send(h, ID_APP_TRACKS, LB_ADDSTRING, 0, label.as_ptr() as isize);
        }
        if !self.audio_rules.borrow().is_empty() {
            send(h, ID_APP_TRACKS, LB_SETCURSEL, selected.min(self.audio_rules.borrow().len() - 1), 0);
        }
        self.refresh_audio_level();
        let count = self.audio_rules.borrow().len();
        self.audio_card_page.set(self.audio_card_page.get().min(count.saturating_sub(1) / 3));
        for slot in 0..3 {
            let index = self.audio_card_page.get() * 3 + slot;
            let label = self
                .audio_rules
                .borrow()
                .get(index)
                .and_then(|r| audio::AppTrack::parse(r))
                .map(|r| {
                    format!("{} · {}", r.name, if r.volume == 0 { "Muted".into() } else { format!("{}%", r.volume) })
                })
                .unwrap_or_default();
            set_text(item(h, ID_AUDIO_CARD + slot as i32), &label);
            unsafe {
                let _ = InvalidateRect(Some(item(h, ID_AUDIO_CARD + slot as i32)), None, false);
            }
        }
        unsafe {
            let _ = EnableWindow(item(h, ID_AUDIO_PREV), self.audio_card_page.get() > 0);
            let _ = EnableWindow(item(h, ID_AUDIO_NEXT), (self.audio_card_page.get() + 1) * 3 < count);
        }
        self.apply_page_visibility();
        if self.page.get() == 2 {
            self.invalidate_page();
        }
    }
    fn refresh_audio_level(&self) {
        let i = send(self.hwnd, ID_APP_TRACKS, LB_GETCURSEL, 0, 0);
        let rule = usize::try_from(i)
            .ok()
            .and_then(|i| self.audio_rules.borrow().get(i).and_then(|s| audio::AppTrack::parse(s)));
        let level = rule.as_ref().map_or(0, |r| r.volume);
        send(self.hwnd, ID_APP_VOLUME, TBM_SETPOS, 1, level as isize);
        set_text(item(self.hwnd, ID_APP_LEVEL), &format!("{level}%"));
        set_text(item(self.hwnd, ID_AUDIO_MUTE), if level == 0 { "Unmute to 100%" } else { "Mute selected" });
        unsafe {
            let _ = EnableWindow(item(self.hwnd, ID_APP_VOLUME), rule.is_some());
            let _ = EnableWindow(item(self.hwnd, ID_REMOVE_APP), i >= 0);
            let _ = EnableWindow(item(self.hwnd, ID_AUDIO_MUTE), i >= 0);
        }
    }

    fn selected_window(&self) -> Option<&capture::WindowInfo> {
        let data = send(self.hwnd, ID_TARGET_WINDOW, CB_GETITEMDATA, combo_index(self.hwnd, ID_TARGET_WINDOW), 0);
        usize::try_from(data).ok().and_then(|i| self.windows.get(i))
    }
    fn populate_targets(&self, preserve: &Config) {
        let h = self.hwnd;
        let program = combo_index(h, ID_TARGET_MODE) == 2;
        let mut choices: Vec<(usize, String)> = Vec::new();
        for (i, w) in self.windows.iter().enumerate() {
            if program && choices.iter().any(|(j, _)| self.windows[*j].program.eq_ignore_ascii_case(&w.program)) {
                continue;
            }
            choices.push((i, if program { w.program.clone() } else { format!("{}  [{}]", w.title, w.program) }));
        }
        choices.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        send(h, ID_TARGET_WINDOW, CB_RESETCONTENT, 0, 0);
        let mut selected = None;
        for (row, (index, text)) in choices.iter().enumerate() {
            let text = wide(text);
            send(h, ID_TARGET_WINDOW, CB_ADDSTRING, 0, text.as_ptr() as isize);
            send(h, ID_TARGET_WINDOW, CB_SETITEMDATA, row, *index as isize);
            let w = &self.windows[*index];
            if w.program.eq_ignore_ascii_case(&preserve.capture_program)
                && (program || preserve.capture_title.is_empty() || w.title == preserve.capture_title)
            {
                selected = Some(row);
            }
        }
        let row = selected.unwrap_or_else(|| {
            let text = wide(if program { "Choose a running program" } else { "Choose a current window" });
            send(h, ID_TARGET_WINDOW, CB_ADDSTRING, 0, text.as_ptr() as isize);
            send(h, ID_TARGET_WINDOW, CB_SETITEMDATA, choices.len(), -1);
            choices.len()
        });
        send(h, ID_TARGET_WINDOW, CB_SETCURSEL, row, 0);
    }

    /// Read the form into a Config.
    fn read(&self) -> Config {
        let h = self.hwnd;
        let mut cfg = self.cfg.clone();
        cfg.app_profiles = self.profile_rules.borrow().clone();
        cfg.auto_select_profiles = checked(h, ID_AUTO_PROFILE);
        cfg.source_locked = checked(h, ID_SOURCE_LOCK);

        (cfg.hotkey_modifiers, cfg.hotkey_key) = hotkey_box::value(item(h, ID_HOTKEY));
        (cfg.record_hotkey_modifiers, cfg.record_hotkey_key) = hotkey_box::value(item(h, ID_RECORD_HOTKEY));
        cfg.replay_seconds = numeric_value(h, ID_LENGTH);
        cfg.clip_seconds = numeric_value(h, ID_CLIP_LENGTH).min(cfg.replay_seconds);
        cfg.monitor = numeric_value(h, ID_MONITOR);
        let mode = combo_index(h, ID_TARGET_MODE);
        if mode == 0 {
            cfg.capture_program.clear();
            cfg.capture_title.clear();
        } else if let Some(target) = self.selected_window() {
            cfg.capture_program = target.program.clone();
            cfg.capture_title = if mode == 1 { target.title.clone() } else { String::new() };
        }
        cfg.resolution = numeric_value(h, ID_RESOLUTION);
        cfg.fps = numeric_value(h, ID_FPS);
        cfg.bitrate_mbps = window_text(item(h, ID_BITRATE)).parse::<u32>().unwrap_or(cfg.bitrate_mbps).clamp(1, 150);
        cfg.capture_cursor = checked(h, ID_CURSOR);
        cfg.keep_stretched = checked(h, ID_STRETCH);
        cfg.system_audio = checked(h, ID_SYSTEM_AUDIO);
        cfg.system_audio_device = match combo_index(h, ID_SYSTEM_DEVICE) {
            0 => String::new(),
            i => self.outputs.get(i - 1).map(|d| d.id.clone()).unwrap_or_default(),
        };
        cfg.microphone = checked(h, ID_MIC);
        cfg.microphone_device = match combo_index(h, ID_MIC_DEVICE) {
            0 => String::new(),
            i => self.mics.get(i - 1).map(|m| m.id.clone()).unwrap_or_default(),
        };
        cfg.microphone_volume =
            window_text(item(h, ID_MIC_VOLUME)).parse::<u32>().unwrap_or(cfg.microphone_volume).min(400);
        cfg.separate_audio_tracks = checked(h, ID_SEPARATE);
        cfg.app_tracks = self.audio_rules.borrow().clone();
        cfg.audio_extras_enabled = checked(h, ID_AUDIO_EXTRAS);
        cfg.audio_scope = AudioScope::ALL[combo_index(h, ID_AUDIO_SCOPE).min(2)];
        cfg.source_volume = send(h, ID_SOURCE_VOLUME, TBM_GETPOS, 0, 0).clamp(0, 200) as u32;
        let folder = window_text(item(h, ID_FOLDER));
        if !folder.trim().is_empty() {
            cfg.save_folder = folder.trim().to_string();
        }
        cfg.save_sound = checked(h, ID_SOUND);
        cfg.save_sound_file = window_text(item(h, ID_SOUND_FILE)).trim().to_string();
        cfg.notifications = checked(h, ID_NOTIFY);
        let choice = Theme::SELECTABLE[combo_index(h, ID_THEME).min(Theme::SELECTABLE.len() - 1)];
        cfg.theme = choice;
        cfg.accent = window_text(item(h, ID_ACCENT)).trim().to_string();
        cfg.glass_tint = window_text(item(h, ID_TINT)).trim().parse().unwrap_or(101);
        cfg.start_with_windows = checked(h, ID_AUTOSTART);
        cfg
    }

    /// Refresh the RAM estimate and enable/disable controls that depend on
    /// checkboxes.
    fn update_dependent(&self) {
        let h = self.hwnd;
        // A shorter save never discards history. A shorter history bounds the
        // save selector immediately so the displayed choice stays truthful.
        let history = numeric_value(h, ID_LENGTH);
        if numeric_value(h, ID_CLIP_LENGTH) > history {
            let count = send(h, ID_CLIP_LENGTH, CB_GETCOUNT, 0, 0).max(0) as usize;
            if let Some(i) = (0..count).find(|&i| send(h, ID_CLIP_LENGTH, CB_GETITEMDATA, i, 0) == history as isize) {
                send(h, ID_CLIP_LENGTH, CB_SETCURSEL, i, 0);
            }
        }
        let cfg = self.read();
        for (combo, slider, label) in
            [(ID_LENGTH, ID_HISTORY_SLIDER, ID_HISTORY_VALUE), (ID_CLIP_LENGTH, ID_SAVE_SLIDER, ID_SAVE_VALUE)]
        {
            if combo == ID_CLIP_LENGTH {
                let count = send(h, combo, CB_GETCOUNT, 0, 0).max(0) as usize;
                let last = (0..count)
                    .filter(|&i| send(h, combo, CB_GETITEMDATA, i, 0) <= history as isize)
                    .last()
                    .unwrap_or(0);
                send(h, slider, TBM_SETRANGE, 1, (last << 16) as isize);
            }
            send(h, slider, TBM_SETPOS, 1, combo_index(h, combo) as isize);
            let seconds = numeric_value(h, combo);
            set_text(item(h, label), &format!("{}:{:02}", seconds / 60, seconds % 60));
        }
        set_text(item(h, ID_MEMORY), &format!("uses ~{} MB of RAM", cfg.estimated_memory_mb()));
        let policy = cfg.audio_config();
        let apps = audio::app_capture_supported() && (!policy.system || cfg.separate_audio_tracks);
        set_text(item(h, ID_SOURCE_LEVEL), &format!("{}%", cfg.source_volume));
        set_text(item(h, ID_MIC_LEVEL), &format!("{}%", cfg.microphone_volume));
        set_text(
            item(h, ID_APP_HINT),
            if !cfg.audio_extras_enabled {
                "Optional apps are off. Turn on Include optional apps to record them."
            } else if !audio::app_capture_supported() {
                "Per-app capture requires a supported Windows build."
            } else if policy.system {
                "Whole-system audio includes Discord/music. Choose Selected apps only to filter; app faders affect separate tracks only."
            } else {
                "Only chosen apps enter the mix. Save settings applies levels to new audio; old buffered audio is unchanged."
            },
        );
        let window_mode = combo_index(h, ID_TARGET_MODE) != 0;
        set_text(
            item(h, ID_AUDIO_FOLLOW),
            &if window_mode {
                format!("Follows {} · optional apps are separate", cfg.capture_program)
            } else {
                "Screen audio includes all apps. Use Apps only to isolate sound.".into()
            },
        );
        set_text(
            item(h, ID_TARGET_LABEL),
            &if window_mode {
                self.selected_window()
                    .map(|w| format!("{} · {}", w.title, w.program))
                    .unwrap_or_else(|| "Selected app unavailable · choose a running source".into())
            } else {
                let i = combo_index(h, ID_MONITOR);
                self.monitors
                    .get(i)
                    .map(|m| format!("Screen {} · {} × {}", i + 1, m.width, m.height))
                    .unwrap_or_else(|| "Choose an available screen".into())
            },
        );
        set_text(
            item(h, ID_TARGET_HINT),
            match combo_index(h, ID_TARGET_MODE) {
                0 => "Records everything visible on the chosen screen. Audio is selected separately.",
                1 => "Records only the chosen window. No desktop fallback. Save settings to use your selection.",
                _ => "Follows one available window of this program. Audio is separate. Save settings to use it.",
            },
        );
        self.apply_page_visibility();
        let selected = send(h, ID_APP_TRACKS, LB_GETCURSEL, 0, 0);
        let selected_valid = usize::try_from(selected)
            .ok()
            .and_then(|i| self.audio_rules.borrow().get(i).and_then(|r| audio::AppTrack::parse(r)))
            .is_some();
        let enable = [
            (ID_MONITOR, !window_mode),
            (ID_TARGET_WINDOW, window_mode),
            (ID_TARGET_REFRESH, window_mode),
            (ID_SYSTEM_DEVICE, policy.system),
            (ID_SYSTEM_AUDIO, cfg.audio_scope != AudioScope::Apps),
            (ID_SOURCE_VOLUME, cfg.audio_scope != AudioScope::Apps && cfg.system_audio),
            (ID_MIC_DEVICE, cfg.microphone),
            (ID_MIC_VOLUME, cfg.microphone),
            (ID_MIC_SLIDER, cfg.microphone),
            (ID_APP_TRACKS, apps),
            (ID_ADD_APP, apps),
            (ID_REMOVE_APP, apps && selected >= 0),
            (ID_APP_VOLUME, apps && selected_valid),
            (ID_SOUND_FILE, cfg.save_sound),
            (ID_BROWSE_SOUND, cfg.save_sound),
        ];
        for (id, on) in enable {
            unsafe {
                let _ = EnableWindow(item(h, id), on);
            }
        }
    }
}

fn apply_visibility_changes(changes: &[(HWND, bool)]) {
    if changes.is_empty() {
        return;
    }
    let flags = |visible| {
        SWP_NOMOVE
            | SWP_NOSIZE
            | SWP_NOZORDER
            | SWP_NOACTIVATE
            | SWP_NOREDRAW
            | if visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW }
    };
    unsafe {
        let mut deferred = BeginDeferWindowPos(changes.len() as i32).ok();
        for &(hwnd, visible) in changes {
            deferred = deferred.and_then(|batch| DeferWindowPos(batch, hwnd, None, 0, 0, 0, 0, flags(visible)).ok());
            if deferred.is_none() {
                break;
            }
        }
        if deferred.is_some_and(|batch| EndDeferWindowPos(batch).is_ok()) {
            return;
        }
        // Keep the final visibility correct if Windows cannot allocate a batch.
        // Painting stays deferred until the caller invalidates the page once.
        for &(hwnd, visible) in changes {
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags(visible));
        }
    }
}

fn keyboard_focus_visible(hwnd: HWND) -> bool {
    unsafe {
        let root = GetAncestor(hwnd, GA_ROOT);
        SendMessageW(root, WM_QUERYUISTATE, None, None).0 as u32 & UISF_HIDEFOCUS == 0
    }
}

fn round_input(hwnd: HWND, dpi: u32) {
    unsafe {
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let mut class = [0u16; 16];
        let count = GetClassNameW(hwnd, &mut class).max(0) as usize;
        let button = String::from_utf16_lossy(&class[..count]).eq_ignore_ascii_case("button");
        let gallery = (ID_CARD..ID_CARD + 6).contains(&GetDlgCtrlID(hwnd));
        let diameter = if button && !gallery { rc.bottom } else { (18 * dpi / 96) as i32 };
        let region = CreateRoundRectRgn(0, 0, rc.right + 1, rc.bottom + 1, diameter, diameter);
        if SetWindowRgn(hwnd, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
        }
    }
}

unsafe extern "system" fn rounded_input_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    if matches!(msg, CB_RESETCONTENT | CB_ADDSTRING | CB_INSERTSTRING | CB_DELETESTRING | CB_SETCURSEL) {
        // COMBOBOX can paint its selection immediately during list refresh,
        // bypassing our borderless WM_PAINT renderer (even without focus).
        unsafe {
            let mut class = [0u16; 16];
            let count = GetClassNameW(hwnd, &mut class).max(0) as usize;
            if String::from_utf16_lossy(&class[..count]).eq_ignore_ascii_case("combobox") {
                let visible = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0;
                if visible {
                    DefSubclassProc(hwnd, WM_SETREDRAW, WPARAM(0), LPARAM(0));
                }
                let result = DefSubclassProc(hwnd, msg, w, l);
                if visible {
                    DefSubclassProc(hwnd, WM_SETREDRAW, WPARAM(1), LPARAM(0));
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return result;
            }
        }
    }
    if msg == WM_PAINT {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            FillRect(hdc, &rc, HBRUSH(GetStockObject(BLACK_BRUSH).0));
            let mut dc = hdc;
            let buffer = BeginBufferedPaint(hdc, &rc, BPBF_TOPDOWNDIB, None, &mut dc);
            let mut class = [0u16; 16];
            let count = GetClassNameW(hwnd, &mut class).max(0) as usize;
            let combo = String::from_utf16_lossy(&class[..count]).eq_ignore_ascii_case("combobox");
            let custom_combo = combo
                && STATE.with(|state| {
                    let Ok(state) = state.try_borrow() else { return false };
                    let Some(s) = state.as_ref() else { return false };
                    FillRect(dc, &rc, s.palette.field);
                    let font = HFONT(SendMessageW(hwnd, WM_GETFONT, None, None).0 as _);
                    let old = SelectObject(dc, font.into());
                    let color = if IsWindowEnabled(hwnd).as_bool() { s.palette.text } else { s.palette.dim_text };
                    text_at(dc, &window_text(hwnd), RECT { left: rc.left + 10, right: rc.right - 24, ..rc }, color);
                    text_at(dc, "▾", RECT { left: rc.right - 22, ..rc }, color);
                    if GetFocus() == hwnd && keyboard_focus_visible(hwnd) {
                        let b = CreateSolidBrush(s.palette.accent);
                        FillRect(
                            dc,
                            &RECT { left: 10, top: rc.bottom - 2, right: rc.right - 10, bottom: rc.bottom - 1 },
                            b,
                        );
                        let _ = DeleteObject(b.into());
                    }
                    SelectObject(dc, old);
                    true
                });
            let result = if custom_combo {
                LRESULT(0)
            } else {
                DefSubclassProc(
                    hwnd,
                    WM_PRINTCLIENT,
                    WPARAM(dc.0 as usize),
                    LPARAM((PRF_CLIENT | PRF_ERASEBKGND) as isize),
                )
            };
            if buffer != 0 {
                let _ = BufferedPaintSetAlpha(buffer, None, 255);
                // The outer native control must not reintroduce an opaque
                // rectangular backing around its rounded content.
                STATE.with(|state| {
                    let Ok(state) = state.try_borrow() else { return };
                    let Some(s) = state.as_ref() else { return };
                    let p = &s.palette;
                    let mut class = [0u16; 16];
                    let count = GetClassNameW(hwnd, &mut class).max(0) as usize;
                    let button = String::from_utf16_lossy(&class[..count]).eq_ignore_ascii_case("button");
                    let gallery = (ID_CARD..ID_CARD + 6).contains(&GetDlgCtrlID(hwnd));
                    let radius = if button && !gallery { rc.bottom / 2 } else { (9 * s.dpi / 96) as i32 }
                        .min(rc.right / 2)
                        .min(rc.bottom / 2);
                    let control_id = GetDlgCtrlID(hwnd);
                    let sidebar = p.paper
                        && ((ID_NAV..=ID_NAV + 5).contains(&control_id) || matches!(control_id, ID_CAPTURE | ID_EXIT));
                    let color =
                        if sidebar { windows::Win32::Foundation::COLORREF(0x001d2120) } else { p.background_color };
                    let alpha = if p.glass.get() { p.tint } else { 255 };
                    let mut bits = core::ptr::null_mut();
                    let mut stride = 0;
                    if GetBufferedPaintBits(buffer, &mut bits, &mut stride).is_ok()
                        && !bits.is_null()
                        && stride >= rc.right
                    {
                        for y in 0..rc.bottom {
                            for x in 0..rc.right {
                                let dx = if x < radius {
                                    radius - x
                                } else if x >= rc.right - radius {
                                    x - (rc.right - radius - 1)
                                } else {
                                    0
                                };
                                let dy = if y < radius {
                                    radius - y
                                } else if y >= rc.bottom - radius {
                                    y - (rc.bottom - radius - 1)
                                } else {
                                    0
                                };
                                if dx * dx + dy * dy > radius * radius {
                                    *bits.add((y * stride + x) as usize) = RGBQUAD {
                                        rgbBlue: (((color.0 >> 16) & 255) * alpha as u32 / 255) as u8,
                                        rgbGreen: (((color.0 >> 8) & 255) * alpha as u32 / 255) as u8,
                                        rgbRed: ((color.0 & 255) * alpha as u32 / 255) as u8,
                                        rgbReserved: alpha,
                                    };
                                }
                            }
                        }
                    }
                });
                let _ = EndBufferedPaint(buffer, true);
            }
            let _ = EndPaint(hwnd, &ps);
            return result;
        }
    }
    let result = unsafe { DefSubclassProc(hwnd, msg, w, l) };
    if matches!(msg, WM_ENABLE | WM_SETFOCUS | WM_KILLFOCUS | WM_THEMECHANGED | WM_SETTEXT) {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
    if msg == WM_SIZE {
        round_input(hwnd, data as u32);
    }
    if msg == WM_NCDESTROY {
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(rounded_input_proc), id);
        }
    }
    result
}

/// Draw glyph coverage into a separate mask, then composite only those pixels.
/// No themed-text failure can turn an entire label into an opaque rectangle.
fn paint_glass_text(
    buffer: isize,
    dc: HDC,
    surface: &RECT,
    rect: &RECT,
    text: &[u16],
    color: windows::Win32::Foundation::COLORREF,
    flags: DRAW_TEXT_FORMAT,
) {
    if text.is_empty() {
        return;
    }
    unsafe {
        let mut mask_dc = dc;
        let mask = BeginBufferedPaint(dc, surface, BPBF_TOPDOWNDIB, None, &mut mask_dc);
        let mut dest = core::ptr::null_mut();
        let mut dest_stride = 0;
        let mut coverage = core::ptr::null_mut();
        let mut mask_stride = 0;
        if buffer != 0
            && mask != 0
            && GetBufferedPaintBits(buffer, &mut dest, &mut dest_stride).is_ok()
            && GetBufferedPaintBits(mask, &mut coverage, &mut mask_stride).is_ok()
            && !dest.is_null()
            && !coverage.is_null()
            && dest_stride >= surface.right - surface.left
            && mask_stride >= surface.right - surface.left
        {
            FillRect(mask_dc, surface, HBRUSH(GetStockObject(BLACK_BRUSH).0));
            let font = GetCurrentObject(dc, OBJ_FONT);
            let old = SelectObject(mask_dc, font);
            SetTextColor(mask_dc, windows::Win32::Foundation::COLORREF(0xffffff));
            SetBkMode(mask_dc, TRANSPARENT);
            let mut copy = text.to_vec();
            let mut bounds = *rect;
            DrawTextW(mask_dc, &mut copy, &mut bounds, flags);
            let _ = GdiFlush();
            SelectObject(mask_dc, old);
            for y in 0..surface.bottom - surface.top {
                for x in 0..surface.right - surface.left {
                    let m = &*coverage.add((y * mask_stride + x) as usize);
                    let amount = m.rgbRed.max(m.rgbGreen).max(m.rgbBlue);
                    if amount != 0 {
                        composite_glyph(&mut *dest.add((y * dest_stride + x) as usize), color, amount);
                    }
                }
            }
        } else {
            // Buffered painting unavailable: keep the existing background;
            // never replace a whole label with a solid fallback surface.
            let mut copy = text.to_vec();
            let mut bounds = *rect;
            SetTextColor(dc, color);
            SetBkMode(dc, TRANSPARENT);
            DrawTextW(dc, &mut copy, &mut bounds, flags);
        }
        if mask != 0 {
            let _ = EndBufferedPaint(mask, false);
        }
    }
}

fn composite_glyph(pixel: &mut RGBQUAD, color: windows::Win32::Foundation::COLORREF, coverage: u8) {
    let amount = coverage as u32;
    let blend = |base: u8, foreground: u32| ((foreground * amount + base as u32 * (255 - amount) + 127) / 255) as u8;
    pixel.rgbRed = blend(pixel.rgbRed, color.0 & 255);
    pixel.rgbGreen = blend(pixel.rgbGreen, (color.0 >> 8) & 255);
    pixel.rgbBlue = blend(pixel.rgbBlue, (color.0 >> 16) & 255);
    pixel.rgbReserved = blend(pixel.rgbReserved, 255);
}

unsafe extern "system" fn glass_label_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_SETTEXT {
        // STATIC can draw immediately inside WM_SETTEXT, bypassing the
        // composited paint path. Keep its stored text/accessibility behavior,
        // suppress that immediate draw, then schedule our complete repaint.
        unsafe {
            let visible = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0;
            if visible {
                DefSubclassProc(hwnd, WM_SETREDRAW, WPARAM(0), LPARAM(0));
            }
            let result = DefSubclassProc(hwnd, msg, w, l);
            if visible {
                DefSubclassProc(hwnd, WM_SETREDRAW, WPARAM(1), LPARAM(0));
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            return result;
        }
    }
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    if msg == WM_PAINT {
        let painted = STATE.with(|state| {
            let state = state.try_borrow().ok()?;
            let s = state.as_ref()?;
            let p = &s.palette;
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                // EndBufferedPaint alpha-blends; clear the old destination
                // first so changing labels cannot accumulate old glyphs.
                FillRect(hdc, &rc, HBRUSH(GetStockObject(BLACK_BRUSH).0));
                let mut dc = hdc;
                let buffer = BeginBufferedPaint(hdc, &rc, BPBF_TOPDOWNDIB, None, &mut dc);
                let mut position = RECT::default();
                let _ = GetWindowRect(hwnd, &mut position);
                let mut point = [windows::Win32::Foundation::POINT { x: position.left, y: position.top }];
                MapWindowPoints(None, Some(s.hwnd), &mut point);
                let sidebar = p.paper && point[0].x < (200 * s.dpi / 96) as i32;
                let control_id = GetDlgCtrlID(hwnd);
                let field = FIELDS.contains(&control_id) && !matches!(control_id, ID_HOTKEY | ID_RECORD_HOTKEY);
                let background = if sidebar {
                    windows::Win32::Foundation::COLORREF(0x001d2120)
                } else if field {
                    p.field_color
                } else {
                    p.background_color
                };
                let alpha = if p.glass.get() && !field { p.tint } else { 255 };
                let premul = |shift: u32| (((background.0 >> shift) & 255u32) * alpha as u32 / 255u32) << shift;
                let brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(premul(0) | premul(8) | premul(16)));
                FillRect(dc, &rc, brush);
                let _ = DeleteObject(brush.into());
                if buffer != 0 {
                    let _ = BufferedPaintSetAlpha(buffer, None, alpha);
                }
                let color = if sidebar { windows::Win32::Foundation::COLORREF(0x00e4edf0) } else { p.text };
                let font = HFONT(SendMessageW(hwnd, WM_GETFONT, None, None).0 as _);
                let old = SelectObject(dc, font.into());
                let text: Vec<u16> = window_text(hwnd).encode_utf16().collect();
                paint_glass_text(buffer, dc, &rc, &rc, &text, color, DT_WORDBREAK | DT_NOPREFIX);
                SelectObject(dc, old);
                if buffer != 0 {
                    let _ = EndBufferedPaint(buffer, true);
                }
                let _ = EndPaint(hwnd, &ps);
            }
            Some(())
        });
        if painted.is_some() {
            return LRESULT(0);
        }
    }
    if msg == WM_NCDESTROY {
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(glass_label_proc), id);
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

/// A file or folder picker. Returns the chosen path.
fn browse(owner: HWND, current: &str, folders: bool) -> Option<String> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dialog.GetOptions().ok()?;
        let kind = if folders { FOS_PICKFOLDERS } else { FOS_FILEMUSTEXIST };
        dialog.SetOptions(opts | kind | FOS_FORCEFILESYSTEM).ok()?;
        if !folders {
            let filter = [COMDLG_FILTERSPEC { pszName: w!("Sounds (*.wav)"), pszSpec: w!("*.wav") }];
            let _ = dialog.SetFileTypes(&filter);
        }
        let videos = Config::videos_dir();
        let start = if folders {
            if crate::rt::fs::is_dir(current) { current } else { &videos }
        } else {
            current.rsplit_once('\\').map_or("", |(dir, _)| dir)
        };
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide(start).as_ptr()), None) {
            let _ = dialog.SetFolder(&item);
        }
        dialog.Show(Some(owner)).ok()?;
        let result = dialog.GetResult().ok()?;
        let path = result.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        s
    }
}

/// Pop up the apps currently playing audio under the "Add app..." button and
/// add the chosen one to the app track list.
fn add_app(hwnd: HWND) {
    let args = STATE.with(|state| state.borrow().as_ref().map(|s| (s.read(), s.dpi, s.font)));
    if let Some((cfg, dpi, font)) = args {
        crate::source_picker::open_audio(hwnd, cfg, dpi, font);
    }
}
pub(crate) fn choose_audio_source(exe: &str) {
    STATE.with(|state| {
        let state = state.borrow();
        let Some(s) = state.as_ref() else { return };
        let draft = s.read();
        if draft.audio_scope == AudioScope::FollowCapture
            && draft.system_audio
            && draft.capture_program.eq_ignore_ascii_case(exe)
        {
            set_text(item(s.hwnd, ID_APPLIED), "Already following this app. Adjust Chosen app level.");
            return;
        }
        let existing = s.audio_rules.borrow().iter().position(|r| {
            audio::AppTrack::parse(r).is_some_and(|r| r.exes.iter().any(|e| e.eq_ignore_ascii_case(exe)))
        });
        let index = if let Some(i) = existing {
            i
        } else {
            s.audio_rules.borrow_mut().push(format!("{}: {}", crate::rt::path::file_stem(exe), exe));
            s.audio_rules.borrow().len() - 1
        };
        send(s.hwnd, ID_AUDIO_EXTRAS, BM_SETCHECK, 1, 0);
        s.audio_card_page.set(index / 3);
        s.refresh_audio_list(index);
        s.update_dependent();
        set_text(item(s.hwnd, ID_APPLIED), "Audio app added in draft. Apply changes to record it.");
    });
}
/// Checkboxes ignore the text colour they're given, so in dark mode they're
/// drawn here: the themed box, then the label in the palette's colours.
fn draw_checkbox(nm: &NMCUSTOMDRAW, p: &Palette, font: HFONT, dpi: u32) -> LRESULT {
    unsafe {
        let (ctl, rc) = (nm.hdr.hwndFrom, nm.rc);
        FillRect(nm.hdc, &rc, HBRUSH(GetStockObject(BLACK_BRUSH).0));
        let mut hdc = nm.hdc;
        let buffer = BeginBufferedPaint(nm.hdc, &rc, BPBF_TOPDOWNDIB, None, &mut hdc);
        let alpha = if p.glass.get() { p.tint } else { 255 };
        let premul = |shift: u32| (((p.background_color.0 >> shift) & 255) * alpha as u32 / 255) << shift;
        let background = CreateSolidBrush(windows::Win32::Foundation::COLORREF(premul(0) | premul(8) | premul(16)));
        FillRect(hdc, &rc, background);
        let _ = DeleteObject(background.into());
        if buffer != 0 {
            let _ = BufferedPaintSetAlpha(buffer, None, alpha);
        }
        let state = nm.uItemState;
        let on = SendMessageW(ctl, BM_GETCHECK, None, None).0 == BST_CHECKED.0 as isize;
        let disabled = state.0 & CDIS_DISABLED.0 != 0;
        let dpi = dpi as i32;
        let size = SIZE { cx: 32 * dpi / 96, cy: 18 * dpi / 96 };
        let top = rc.top + (rc.bottom - rc.top - size.cy) / 2;
        let glyph = RECT { left: rc.left, top, right: rc.left + size.cx, bottom: top + size.cy };
        let track = CreateSolidBrush(if disabled {
            p.field_color
        } else if on {
            p.accent
        } else {
            p.dim_text
        });
        let old_brush = SelectObject(hdc, track.into());
        let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
        let _ = RoundRect(hdc, glyph.left, glyph.top, glyph.right, glyph.bottom, size.cy, size.cy);
        let knob = CreateSolidBrush(if p.paper { windows::Win32::Foundation::COLORREF(0x00e4edf0) } else { p.text });
        SelectObject(hdc, knob.into());
        let inset = (2 * dpi / 96).max(1);
        let diameter = size.cy - 2 * inset;
        let left = if on { glyph.right - inset - diameter } else { glyph.left + inset };
        let _ = Ellipse(hdc, left, glyph.top + inset, left + diameter, glyph.bottom - inset);
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        let _ = DeleteObject(track.into());
        let _ = DeleteObject(knob.into());
        if buffer != 0 {
            let mut bits = core::ptr::null_mut();
            let mut stride = 0;
            if GetBufferedPaintBits(buffer, &mut bits, &mut stride).is_ok() && !bits.is_null() && stride >= rc.right {
                let radius = size.cy / 2;
                for y in glyph.top.max(0)..glyph.bottom.min(rc.bottom) {
                    for x in glyph.left.max(0)..glyph.right.min(rc.right) {
                        let dx = if x < glyph.left + radius {
                            glyph.left + radius - x
                        } else if x >= glyph.right - radius {
                            x - (glyph.right - radius - 1)
                        } else {
                            0
                        };
                        let dy = if y < glyph.top + radius {
                            glyph.top + radius - y
                        } else {
                            y - (glyph.bottom - radius - 1)
                        };
                        if dx * dx + dy * dy <= radius * radius {
                            (*bits.add((y * stride + x) as usize)).rgbReserved = 255;
                        }
                    }
                }
            }
        }

        let mut text: Vec<u16> = window_text(ctl).encode_utf16().collect();
        let text_rect = RECT { left: glyph.right + 5 * dpi / 96, ..rc };
        let old_font = SelectObject(hdc, font.into());
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, if disabled { p.dim_text } else { p.text });
        paint_glass_text(
            buffer,
            hdc,
            &rc,
            &text_rect,
            &text,
            if disabled { p.dim_text } else { p.text },
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        if state.0 & CDIS_FOCUS.0 != 0 && keyboard_focus_visible(ctl) {
            let mut focus = text_rect;
            DrawTextW(hdc, &mut text, &mut focus, DT_SINGLELINE | DT_NOPREFIX | DT_CALCRECT);
            let h = focus.bottom - focus.top;
            focus.top = rc.top + (rc.bottom - rc.top - h) / 2 - 1;
            focus.bottom = focus.top + h + 2;
            focus.left -= 1;
            focus.right += 1;
            let b = CreateSolidBrush(p.text);
            FillRect(hdc, &RECT { top: focus.bottom - 1, ..focus }, b);
            if buffer != 0 {
                let _ = BufferedPaintSetAlpha(buffer, Some(&RECT { top: focus.bottom - 1, ..focus }), 255);
            }
            let _ = DeleteObject(b.into());
        }
        SelectObject(hdc, old_font);
        if buffer != 0 {
            let _ = EndBufferedPaint(buffer, true);
        }
        LRESULT(CDRF_SKIPDEFAULT as isize)
    }
}

/// Colours for static and edit controls: the palette, with dimmed text for
/// hints and disabled controls.
fn control_colors(msg: u32, hdc: HDC, ctl: HWND) -> Option<LRESULT> {
    STATE.with(|s| {
        let s = s.try_borrow().ok()?;
        let s = s.as_ref()?;
        let p = &s.palette;
        let mut bounds = RECT::default();
        unsafe {
            let _ = GetWindowRect(ctl, &mut bounds);
            let mut points = [windows::Win32::Foundation::POINT { x: bounds.left, y: bounds.top }];
            MapWindowPoints(None, Some(s.hwnd), &mut points);
            bounds.left = points[0].x;
        }
        let sidebar = p.paper && bounds.left < (200 * s.dpi / 96) as i32;
        let id = unsafe { GetDlgCtrlID(ctl) };
        let field = msg != WM_CTLCOLORSTATIC || FIELDS.contains(&id);
        if !p.dark && !p.paper && field {
            return None; // the system's own look
        }
        let dim = matches!(id, ID_MEMORY | ID_APP_HINT) || !unsafe { IsWindowEnabled(ctl) }.as_bool();
        unsafe {
            SetTextColor(
                hdc,
                if sidebar {
                    windows::Win32::Foundation::COLORREF(0x00e4edf0)
                } else if dim {
                    p.dim_text
                } else {
                    p.text
                },
            );

            let on_glass = p.glass.get() && !field;
            SetBkColor(
                hdc,
                if field {
                    p.field_color
                } else if on_glass {
                    windows::Win32::Foundation::COLORREF(0)
                } else {
                    p.background_color
                },
            );
            if !field {
                SetBkMode(hdc, TRANSPARENT);
            }
            if on_glass {
                return Some(LRESULT(GetStockObject(NULL_BRUSH).0 as isize));
            }
        }
        Some(LRESULT(if field { p.field.0 } else { p.background.0 } as isize))
    })
}

/// Paint the entire slider surface on every draw. Native trackbar painting only
/// repairs the moving thumb region, which leaves stale pixels on acrylic.
fn draw_audio_slider(nm: &NMCUSTOMDRAW, s: &Settings) -> LRESULT {
    unsafe {
        let ctl = nm.hdr.hwndFrom;
        let mut rc = RECT::default();
        let _ = GetClientRect(ctl, &mut rc);
        let mut dc = nm.hdc;
        let buffer = BeginBufferedPaint(nm.hdc, &rc, BPBF_TOPDOWNDIB, None, &mut dc);
        FillRect(dc, &rc, s.palette.field);

        let mut thumb = RECT::default();
        SendMessageW(ctl, TBM_GETTHUMBRECT, None, Some(LPARAM(&mut thumb as *mut RECT as isize)));
        let mut channel = RECT::default();
        SendMessageW(ctl, TBM_GETCHANNELRECT, None, Some(LPARAM(&mut channel as *mut RECT as isize)));
        // Horizontal trackbar channel bounds include its native thumb travel.
        let center = (thumb.top + thumb.bottom) / 2;
        let thickness = (2 * s.dpi as i32 / 96).max(2);
        channel.top = center - thickness / 2;
        channel.bottom = channel.top + thickness;
        let muted = CreateSolidBrush(s.palette.dim_text);
        FillRect(dc, &channel, muted);
        let enabled = IsWindowEnabled(ctl).as_bool();
        let accent = CreateSolidBrush(if enabled { s.palette.accent } else { s.palette.dim_text });
        let filled = RECT { right: (thumb.left + thumb.right) / 2, ..channel };
        FillRect(dc, &filled, accent);
        let old_brush = SelectObject(dc, accent.into());
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let _ = RoundRect(
            dc,
            thumb.left,
            thumb.top,
            thumb.right,
            thumb.bottom,
            thumb.right - thumb.left,
            thumb.right - thumb.left,
        );
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        if GetFocus() == ctl && keyboard_focus_visible(ctl) {
            FillRect(
                dc,
                &RECT { left: thumb.left, top: thumb.bottom + 2, right: thumb.right, bottom: thumb.bottom + 3 },
                accent,
            );
        }
        let _ = DeleteObject(muted.into());
        let _ = DeleteObject(accent.into());
        if buffer != 0 {
            let _ = BufferedPaintSetAlpha(buffer, None, 255);
            let _ = EndBufferedPaint(buffer, true);
        }
        LRESULT(CDRF_SKIPDEFAULT as isize)
    }
}

fn apply_form(hwnd: HWND, close_after: bool) -> bool {
    let invalid_target = STATE.with(|s| {
        s.borrow().as_ref().is_some_and(|s| {
            combo_index(hwnd, ID_TARGET_MODE) != 0
                && s.selected_window().is_none()
                && (s.cfg.capture_program.is_empty()
                    || ((combo_index(hwnd, ID_TARGET_MODE) == 1) != !s.cfg.capture_title.is_empty()))
        })
    });
    if invalid_target {
        set_text(item(hwnd, ID_APPLIED), "Choose a running window first. Settings were not saved.");
        return false;
    }
    let Some(cfg) = STATE.with(|s| s.borrow().as_ref().map(|s| s.read())) else { return false };
    #[cfg(test)]
    let preserve = false;
    #[cfg(not(test))]
    let preserve =
        if app::capture_state().0 == app::CaptureState::Active && app::current_config().capture_settings_differ(&cfg) {
            let Some(choice) = confirm_capture_change(hwnd) else {
                return false;
            };
            choice
        } else {
            false
        };
    let result = if preserve { app::try_apply_preserving(cfg.clone()) } else { app::try_apply_config(cfg.clone()) };
    match result {
        Ok(outcome) => {
            if outcome.pending {
                STATE.with(|s| {
                    if let Some(s) = s.borrow().as_ref() {
                        s.close_after_apply.set(close_after);
                    }
                });
                set_text(item(hwnd, ID_APPLIED), "Saving replay first. Settings will change only after it is saved.");
                return true;
            }
            finish_apply_form(hwnd, cfg, outcome, close_after)
        }
        Err(e) => {
            crate::log!("settings apply failed: {e}");
            set_text(item(hwnd, ID_APPLIED), &format!("Not saved: {e}"));
            false
        }
    }
}

#[cfg(not(test))]
fn confirm_capture_change(hwnd: HWND) -> Option<bool> {
    let save = wide("Save replay and apply\nSave the full available buffer first.");
    let discard = wide("Apply without saving\nDiscard replay history and restart capture.");
    let buttons = [
        TASKDIALOG_BUTTON { nButtonID: 1001, pszButtonText: PCWSTR(save.as_ptr()) },
        TASKDIALOG_BUTTON { nButtonID: 1002, pszButtonText: PCWSTR(discard.as_ptr()) },
    ];
    let dialog = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: hwnd,
        dwFlags: TDF_USE_COMMAND_LINKS
            | TDF_ALLOW_DIALOG_CANCELLATION
            | TDF_POSITION_RELATIVE_TO_WINDOW
            | TDF_SIZE_TO_CONTENT,
        dwCommonButtons: TDCBF_CANCEL_BUTTON,
        pszWindowTitle: w!("Change capture?"),
        pszMainInstruction: w!("Keep your replay before changing capture?"),
        pszContent: w!(
            "Video/audio source or quality changes need a capture restart. Apply includes pending changes from every page. A full-session recording finishes normally.\n\nSaving keeps the history available now as a separate MP4 for later editing; it does not stitch clips or recover missing frames. No available footage means no file is created."
        ),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        nDefaultButton: 1001,
        ..Default::default()
    };
    let mut choice = 0;
    if unsafe { TaskDialogIndirect(&dialog, Some(&mut choice), None, None) }.is_err() {
        return None;
    }
    match choice {
        1001 => Some(true),
        1002 => Some(false),
        _ => None,
    }
}

fn finish_apply_form(hwnd: HWND, cfg: Config, outcome: app::ApplyOutcome, close_after: bool) -> bool {
    STATE.with(|s| {
        if let Some(state) = s.borrow_mut().as_mut() {
            state.palette = Palette::from_config(&cfg);
            state.palette.apply_to_window(hwnd, state.dpi);
            for &(ctl, _) in state.controls.borrow().iter() {
                unsafe {
                    let mut class = [0u16; 16];
                    let n = GetClassNameW(ctl, &mut class).max(0) as usize;
                    if String::from_utf16_lossy(&class[..n]) == "BUTTON"
                        && GetWindowLongW(ctl, GWL_STYLE) as u32 & BS_TYPEMASK as u32 == BS_OWNERDRAW as u32
                    {
                        round_input(ctl, state.dpi);
                        continue;
                    }
                    let _ = SetWindowTheme(
                        ctl,
                        if state.palette.dark { w!("DarkMode_Explorer") } else { w!("Explorer") },
                        PCWSTR::null(),
                    );
                }
            }
            state.cfg = cfg;
            unsafe {
                let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_ERASE);
            }
        }
    });
    let warning = outcome.warning.is_some();
    let message = outcome.warning.unwrap_or_else(|| {
        if outcome.capture_restarting {
            "Settings saved. Capture is restarting.".into()
        } else {
            "Settings saved.".into()
        }
    });
    set_text(item(hwnd, ID_APPLIED), &message);
    if warning {
        crate::log!("{message}");
    }
    if close_after && !warning {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
    true
}

/// Source chooser commits only the source fields to the settings draft.
pub(crate) fn choose_source(target: Option<capture::WindowInfo>, follow: bool, monitor: Option<usize>) {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        let Some(s) = state.as_mut() else { return };
        let mut draft = s.read();
        if let Some(target) = target {
            draft.capture_program = target.program.clone();
            draft.capture_title = if follow { String::new() } else { target.title.clone() };
            // Retain the freshly validated identity even if discovery races a title change.
            s.windows = capture::list_windows();
            s.windows.retain(|w| w.hwnd != target.hwnd);
            s.windows.push(target);
            send(s.hwnd, ID_TARGET_MODE, CB_SETCURSEL, if follow { 2 } else { 1 }, 0);
            s.populate_targets(&draft);
        } else if let Some(index) = monitor {
            s.monitors = capture::list_monitors();
            send(s.hwnd, ID_MONITOR, CB_RESETCONTENT, 0, 0);
            for (row, m) in s.monitors.iter().enumerate() {
                let label = wide(&format!("{} — {} × {}", m.name, m.width, m.height));
                send(s.hwnd, ID_MONITOR, CB_ADDSTRING, 0, label.as_ptr() as isize);
                send(s.hwnd, ID_MONITOR, CB_SETITEMDATA, row, row as isize);
            }
            send(s.hwnd, ID_TARGET_MODE, CB_SETCURSEL, 0, 0);
            send(s.hwnd, ID_MONITOR, CB_SETCURSEL, index, 0);
        } else {
            return;
        }
        send(s.hwnd, ID_SOURCE_LOCK, BM_SETCHECK, 1, 0);
        s.show_page(1);
        s.update_dependent();
        set_text(item(s.hwnd, ID_APPLIED), "Source chosen in draft. Apply changes to use it.");
    });
}

fn refresh_targets(_hwnd: HWND) {
    let windows = capture::list_windows();
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        let Some(s) = state.as_mut() else { return };
        let draft = s.read();
        s.windows = windows;
        s.populate_targets(&draft);
        s.update_dependent();
    });
}

fn refresh_profiles(s: &Settings) {
    send(s.hwnd, ID_PROFILES, CB_RESETCONTENT, 0, 0);
    for blob in s.profile_rules.borrow().iter() {
        if let Some(profile) = s.cfg.profile_config(blob) {
            let label = wide(&profile.capture_program);
            send(s.hwnd, ID_PROFILES, CB_ADDSTRING, 0, label.as_ptr() as isize);
        }
    }
    let has_profiles = !s.profile_rules.borrow().is_empty();
    if !has_profiles {
        let label = wide("No saved apps");
        send(s.hwnd, ID_PROFILES, CB_ADDSTRING, 0, label.as_ptr() as isize);
    }
    unsafe {
        let _ = EnableWindow(item(s.hwnd, ID_PROFILE_USE), has_profiles);
        let _ = EnableWindow(item(s.hwnd, ID_PROFILE_REMOVE), has_profiles);
    }
    send(s.hwnd, ID_PROFILES, CB_SETCURSEL, 0, 0);
}

fn load_profile_draft(hwnd: HWND) {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        let Some(s) = state.as_mut() else { return };
        let index = combo_index(hwnd, ID_PROFILES);
        let draft = s.read();
        let Some(mut profile) = draft.app_profiles.get(index).and_then(|p| draft.profile_config(p)) else { return };
        if !s.windows.iter().any(|w| {
            w.program.eq_ignore_ascii_case(&profile.capture_program)
                && (profile.capture_title.is_empty() || w.title == profile.capture_title)
        }) {
            set_text(item(hwnd, ID_APPLIED), "Open the saved app/window first, then choose Use.");
            return;
        }
        profile.source_locked = true;
        let applied = s.cfg.clone();
        s.cfg = profile;
        *s.audio_rules.borrow_mut() = s.cfg.app_tracks.clone();
        *s.profile_rules.borrow_mut() = s.cfg.app_profiles.clone();
        for (devices, selected) in
            [(&mut s.outputs, &s.cfg.system_audio_device), (&mut s.mics, &s.cfg.microphone_device)]
        {
            if !selected.is_empty() && !devices.iter().any(|d| d.id == *selected) {
                devices.push(DeviceInfo { id: selected.clone(), name: "Saved device (unavailable)".into() });
            }
        }
        let children = core::mem::take(&mut *s.controls.borrow_mut());
        for (child, _) in children {
            unsafe {
                let _ = DestroyWindow(child);
            }
        }
        s.build(s.dpi);
        s.cfg = applied;
        s.show_page(1);
        set_text(item(hwnd, ID_APPLIED), "Profile loaded in draft and source locked. Apply changes when ready.");
    });
}

fn reset_form(hwnd: HWND) {
    let confirmed = unsafe {
        MessageBoxW(
            Some(hwnd),
            w!(
                "Reset the settings draft to defaults? Your clip folder and saved clips are kept. Choose Save settings to apply."
            ),
            w!("Reset settings"),
            MB_YESNO | MB_ICONQUESTION,
        )
    };
    if confirmed != IDYES {
        return;
    }
    load_defaults_draft(hwnd);
}

fn load_defaults_draft(hwnd: HWND) {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        let Some(s) = state.as_mut() else { return };
        let applied = s.cfg.clone();
        let folder = s.cfg.save_folder.clone();
        s.cfg = Config::default();
        s.cfg.save_folder = folder;
        *s.audio_rules.borrow_mut() = s.cfg.app_tracks.clone();
        *s.profile_rules.borrow_mut() = s.cfg.app_profiles.clone();
        let children = core::mem::take(&mut *s.controls.borrow_mut());
        for (child, _) in children {
            unsafe {
                let _ = DestroyWindow(child);
            }
        }
        s.build(s.dpi);
        s.cfg = applied;
        s.show_page(3);
    });
    set_text(item(hwnd, ID_APPLIED), "Defaults loaded in draft. Save settings to apply.");
    let (state, quitting) = app::capture_state();
    update_capture_state(state, quitting);
}

fn text_at(hdc: HDC, text: &str, mut rect: RECT, color: windows::Win32::Foundation::COLORREF) {
    // DrawText may read the first code unit even when its count is zero.
    // An empty Vec has no readable storage; initial live snapshots are empty.
    if text.is_empty() {
        return;
    }
    let mut text: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        SetTextColor(hdc, color);
        SetBkMode(hdc, TRANSPARENT);
        DrawTextW(hdc, &mut text, &mut rect, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
    }
}

fn play_library_selection(hwnd: HWND) {
    let path = STATE.with(|state| {
        state.borrow().as_ref().and_then(|s| {
            s.library_selected.get().and_then(|index| s.library.borrow().get(index).map(|c| c.path.clone()))
        })
    });
    if let Some(path) = path {
        if let Err(error) = app::open_library_clip(&path) {
            set_text(item(hwnd, ID_LIBRARY_STATUS), &format!("Cannot open clip: {error}"));
        }
    }
}

fn draw_gallery_card(draw: &DRAWITEMSTRUCT, s: &Settings) {
    unsafe {
        let mut dc = draw.hDC;
        let rc = draw.rcItem;
        let buffer = BeginBufferedPaint(draw.hDC, &rc, BPBF_TOPDOWNDIB, None, &mut dc);
        if buffer == 0 {
            dc = draw.hDC;
        }
        FillRect(dc, &rc, s.palette.field);
        let index = (draw.CtlID as i32 - ID_CARD) as usize;
        let offset = s.library_page.get() * 6 + index;
        let clips = s.library.borrow();
        let clip = clips.get(offset);
        let px = |v: i32| v * s.dpi as i32 / 96;
        let preview =
            RECT { left: rc.left + px(6), top: rc.top + px(6), right: rc.right - px(6), bottom: rc.top + px(103) };
        let images = s.library_thumbnails.borrow();
        if let Some(image) = images.get(index).and_then(|t| t.as_ref()) {
            let available_w = preview.right - preview.left;
            let available_h = preview.bottom - preview.top;
            let scale = (available_w as f64 / image.width as f64).min(available_h as f64 / image.height as f64);
            let w = (image.width as f64 * scale) as i32;
            let h = (image.height as f64 * scale) as i32;
            let memory = CreateCompatibleDC(Some(dc));
            let old = SelectObject(memory, image.bitmap.into());
            let _ = SetStretchBltMode(dc, HALFTONE);
            let _ = StretchBlt(
                dc,
                preview.left + (available_w - w) / 2,
                preview.top + (available_h - h) / 2,
                w,
                h,
                Some(memory),
                0,
                0,
                image.width,
                image.height,
                SRCCOPY,
            );
            SelectObject(memory, old);
            let _ = DeleteDC(memory);
        } else {
            let label = if clip.is_none() {
                "No clip"
            } else if s.thumbnail_ready.get() & (1 << index) == 0 {
                if s.thumbnail_batch.borrow().is_none() { "Preview queued..." } else { "Loading preview..." }
            } else {
                "Preview unavailable"
            };
            text_at(dc, label, preview, s.palette.dim_text);
        }
        let old = SelectObject(dc, s.font.into());
        text_at(
            dc,
            clip.map_or("", |c| c.name.as_str()),
            RECT { left: rc.left + px(8), top: rc.top + px(105), right: rc.right - px(8), bottom: rc.top + px(128) },
            s.palette.text,
        );
        if let Some(clip) = clip {
            text_at(
                dc,
                &if clip.bytes < 1_000_000 {
                    format!("{} KB · MP4", clip.bytes.div_ceil(1000))
                } else {
                    format!("{} MB · MP4", clip.bytes / 1_000_000)
                },
                RECT {
                    left: rc.left + px(8),
                    top: rc.top + px(127),
                    right: rc.right - px(8),
                    bottom: rc.bottom - px(4),
                },
                s.palette.dim_text,
            );
        }
        if s.library_selected.get() == Some(offset)
            || (GetFocus() == draw.hwndItem && keyboard_focus_visible(draw.hwndItem))
        {
            let brush = CreateSolidBrush(s.palette.accent);
            FillRect(
                dc,
                &RECT {
                    left: rc.left + px(8),
                    top: rc.bottom - px(3),
                    right: rc.right - px(8),
                    bottom: rc.bottom - px(1),
                },
                brush,
            );
            let _ = DeleteObject(brush.into());
        }
        SelectObject(dc, old);
        if buffer != 0 {
            let _ = BufferedPaintSetAlpha(buffer, None, 255);
            let _ = EndBufferedPaint(buffer, true);
        }
    }
}

fn peak_segments(peak: f32) -> i32 {
    const LEVELS: [f32; 24] = [
        0.001, 0.00133, 0.00178, 0.00237, 0.00316, 0.00422, 0.00562, 0.0075, 0.01, 0.0133, 0.0178, 0.0237, 0.0316,
        0.0422, 0.0562, 0.075, 0.1, 0.133, 0.178, 0.237, 0.316, 0.422, 0.562, 0.75,
    ];
    LEVELS.iter().filter(|&&level| peak > level).count() as i32
}

fn draw_control(draw: &DRAWITEMSTRUCT, s: &Settings) {
    if (ID_CARD..ID_CARD + 6).contains(&(draw.CtlID as i32)) {
        draw_gallery_card(draw, s);
        return;
    }
    unsafe {
        let rc = draw.rcItem;
        let live = draw.CtlID as i32 == ID_LIVE;
        let alpha = if s.palette.glass.get() { s.palette.tint } else { 255 };
        let premul = |shift: u32| (((s.palette.background_color.0 >> shift) & 255) * alpha as u32 / 255) << shift;
        let live_background = premul(0) | premul(8) | premul(16);
        if live {
            FillRect(draw.hDC, &rc, HBRUSH(GetStockObject(BLACK_BRUSH).0));
        }
        let mut hdc = draw.hDC;
        let buffer = BeginBufferedPaint(draw.hDC, &rc, BPBF_TOPDOWNDIB, None, &mut hdc);
        if buffer == 0 {
            hdc = draw.hDC;
        }
        let accent = s.palette.accent;
        let id = draw.CtlID as i32;
        let selected = if (ID_NAV..ID_NAV + 6).contains(&id) {
            s.page.get() == NAV_PAGES[(id - ID_NAV) as usize]
        } else if (ID_PALETTE..ID_PALETTE + THEMES.len() as i32).contains(&id) {
            combo_index(s.hwnd, ID_THEME) == (id - ID_PALETTE) as usize
        } else if (ID_MODE_CHOICE..ID_MODE_CHOICE + 3).contains(&id) {
            combo_index(s.hwnd, ID_TARGET_MODE) == (id - ID_MODE_CHOICE) as usize
        } else if (ID_SCOPE_CHOICE..ID_SCOPE_CHOICE + 3).contains(&id) {
            combo_index(s.hwnd, ID_AUDIO_SCOPE) == (id - ID_SCOPE_CHOICE) as usize
        } else if (ID_AUDIO_CARD..ID_AUDIO_CARD + 3).contains(&id) {
            send(s.hwnd, ID_APP_TRACKS, LB_GETCURSEL, 0, 0)
                == (s.audio_card_page.get() * 3 + (id - ID_AUDIO_CARD) as usize) as isize
        } else {
            false
        };
        let primary = matches!(draw.CtlID as i32, ID_SAVE | ID_APPLY);
        let disabled = !IsWindowEnabled(draw.hwndItem).as_bool();
        let sidebar = s.palette.paper
            && ((ID_NAV..=ID_NAV + 5).contains(&(draw.CtlID as i32))
                || matches!(draw.CtlID as i32, ID_CAPTURE | ID_EXIT));
        let brush = CreateSolidBrush(if !disabled && primary {
            if draw.itemState.0 & ODS_SELECTED.0 != 0 {
                let channel = |shift: u32| (((accent.0 >> shift) & 255) * 85 / 100) << shift;
                windows::Win32::Foundation::COLORREF(channel(0) | channel(8) | channel(16))
            } else {
                accent
            }
        } else {
            if sidebar { windows::Win32::Foundation::COLORREF(0x001d2120) } else { s.palette.field_color }
        });
        let backing = if live {
            CreateSolidBrush(windows::Win32::Foundation::COLORREF(live_background))
        } else if sidebar {
            CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x001d2120))
        } else {
            s.palette.background
        };
        FillRect(hdc, &rc, backing);
        if sidebar || live {
            let _ = DeleteObject(backing.into());
        }
        let old_brush = SelectObject(hdc, brush.into());
        let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
        let radius = if matches!(draw.CtlID as i32, ID_LIVE | ID_CHANGE_SOURCE) {
            (22 * s.dpi / 96) as i32
        } else {
            rc.bottom - rc.top
        };
        if !live {
            let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
        }
        if live && buffer != 0 {
            let _ = BufferedPaintSetAlpha(buffer, None, alpha);
        }
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        let _ = DeleteObject(brush.into());
        let old = SelectObject(hdc, s.font.into());
        if draw.CtlID as i32 == ID_LIVE {
            let snapshot = s.live.borrow();
            let scale = s.dpi as i32;
            let px = |v| v * scale / 96;
            let mut y = rc.top + px(8);
            let source_count = snapshot.2.len();
            let row = px(28);
            let offset = if source_count == 0 { 0 } else { s.meter_offset.get() % source_count };
            for meter in snapshot.2.iter().skip(offset).take(3) {
                let state = if !meter.connected {
                    "waiting"
                } else if meter.muted {
                    "muted"
                } else if meter.peak <= 0.001 {
                    "silent"
                } else {
                    "active"
                };
                text_at(
                    hdc,
                    &meter.name,
                    RECT { left: px(12), top: y, right: px(195), bottom: y + row },
                    s.palette.text,
                );
                text_at(
                    hdc,
                    state,
                    RECT { left: px(200), top: y, right: px(270), bottom: y + row },
                    s.palette.dim_text,
                );
                let lit = peak_segments(meter.peak);
                for i in 0..24 {
                    let color = if s.palette.paper {
                        if i < lit { if i > 21 { 0x004276e1 } else { 0x0050736d } } else { 0x00c7ccc8 }
                    } else if i < lit {
                        if i > 21 { 0x008ccaff } else { 0x00a8e49c }
                    } else {
                        0x00392c24
                    };
                    let b = CreateSolidBrush(windows::Win32::Foundation::COLORREF(color));
                    FillRect(
                        hdc,
                        &RECT { left: px(275 + i * 10), top: y + px(14), right: px(282 + i * 10), bottom: y + px(25) },
                        b,
                    );
                    let _ = DeleteObject(b.into());
                }
                y += row;
            }
            if source_count == 0 {
                text_at(
                    hdc,
                    "No audio sources active",
                    RECT { left: px(12), top: y, right: px(520), bottom: y + px(30) },
                    s.palette.dim_text,
                );
                y += px(35);
            }
            text_at(
                hdc,
                if source_count == 0 { "Choose sources in Audio." } else { "Live levels reflect the recorded mix." },
                RECT { left: px(12), top: y + px(6), right: px(530), bottom: y + px(35) },
                s.palette.dim_text,
            );
        } else {
            let mut r = rc;
            r.left += if selected || (ID_NAV..=ID_NAV + 5).contains(&(draw.CtlID as i32)) { 26 } else { 12 };
            if selected {
                let marker = CreateSolidBrush(accent);
                let old_marker = SelectObject(hdc, marker.into());
                let old_marker_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
                let center = (rc.top + rc.bottom) / 2;
                let _ = Ellipse(hdc, rc.left + 10, center - 3, rc.left + 16, center + 3);
                SelectObject(hdc, old_marker);
                SelectObject(hdc, old_marker_pen);
                let _ = DeleteObject(marker.into());
            }
            text_at(
                hdc,
                &window_text(draw.hwndItem),
                r,
                if disabled {
                    s.palette.dim_text
                } else if selected {
                    accent
                } else if primary {
                    s.palette.on_accent
                } else {
                    if sidebar { windows::Win32::Foundation::COLORREF(0x00e4edf0) } else { s.palette.text }
                },
            );
            if draw.itemState.0 & ODS_FOCUS.0 != 0 && keyboard_focus_visible(draw.hwndItem) {
                let b = CreateSolidBrush(if primary { s.palette.on_accent } else { accent });
                FillRect(
                    hdc,
                    &RECT { left: rc.left + 12, top: rc.bottom - 3, right: rc.right - 12, bottom: rc.bottom - 2 },
                    b,
                );
                let _ = DeleteObject(b.into());
            }
        }
        SelectObject(hdc, old);
        if buffer != 0 {
            if live {
                // Keep the meter surface at the selected tint. Only text and
                // bars written by GDI become opaque, rather than a solid box.
                let mut bits = core::ptr::null_mut();
                let mut stride = 0;
                let width = rc.right - rc.left;
                let height = rc.bottom - rc.top;
                if GetBufferedPaintBits(buffer, &mut bits, &mut stride).is_ok() && !bits.is_null() && stride >= width {
                    for y in 0..height {
                        for x in 0..width {
                            let pixel = &mut *bits.add((y * stride + x) as usize);
                            let rgb =
                                pixel.rgbRed as u32 | ((pixel.rgbGreen as u32) << 8) | ((pixel.rgbBlue as u32) << 16);
                            if pixel.rgbReserved == 0 && rgb != live_background {
                                pixel.rgbReserved = 255;
                            }
                        }
                    }
                }
            } else {
                let _ = BufferedPaintSetAlpha(buffer, None, 255);
            }
            let _ = EndBufferedPaint(buffer, true);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_HSCROLL => {
            STATE.with(|state| {
                if let Some(s) = state.borrow().as_ref() {
                    for (slider, combo) in [(ID_HISTORY_SLIDER, ID_LENGTH), (ID_SAVE_SLIDER, ID_CLIP_LENGTH)] {
                        if HWND(lparam.0 as _) == item(hwnd, slider) {
                            let position = send(hwnd, slider, TBM_GETPOS, 0, 0).max(0) as usize;
                            send(hwnd, combo, CB_SETCURSEL, position, 0);
                        }
                    }
                    if HWND(lparam.0 as _) == item(hwnd, ID_APP_VOLUME) {
                        let i = send(hwnd, ID_APP_TRACKS, LB_GETCURSEL, 0, 0);
                        if let Ok(i) = usize::try_from(i) {
                            let raw = s.audio_rules.borrow().get(i).cloned();
                            if let Some(mut rule) = raw.and_then(|r| audio::AppTrack::parse(&r)) {
                                rule.volume = send(hwnd, ID_APP_VOLUME, TBM_GETPOS, 0, 0).clamp(0, 200) as u32;
                                s.audio_rules.borrow_mut()[i] = rule.to_config_line();
                                s.refresh_audio_list(i);
                            }
                        }
                    }
                    if HWND(lparam.0 as _) == item(hwnd, ID_MIC_SLIDER) {
                        set_text(
                            item(hwnd, ID_MIC_VOLUME),
                            &send(hwnd, ID_MIC_SLIDER, TBM_GETPOS, 0, 0).clamp(0, 400).to_string(),
                        );
                    }
                    s.update_dependent();
                }
            });
            // The native trackbar otherwise invalidates only parts of its old
            // thumb. Our full-surface paint needs a full update region too.
            let slider = HWND(lparam.0 as _);
            if !slider.is_invalid() {
                unsafe {
                    let _ = InvalidateRect(Some(slider), None, false);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if unsafe { IsIconic(hwnd).as_bool() } {
                return LRESULT(0);
            }
            if let Some(completion) = app::take_apply_completion() {
                match completion {
                    Ok((cfg, outcome)) => {
                        let close_after =
                            STATE.with(|s| s.borrow().as_ref().is_some_and(|s| s.close_after_apply.replace(false)));
                        finish_apply_form(hwnd, cfg, outcome, close_after);
                        if close_after {
                            return LRESULT(0);
                        }
                    }
                    Err(error) => set_text(item(hwnd, ID_APPLIED), &error),
                }
            }
            STATE.with(|state| {
                if let Some(s) = state.borrow().as_ref() {
                    s.poll_library();
                    s.poll_thumbnails();
                }
            });
            let refresh = STATE.with(|state| {
                let state = state.borrow();
                let Some(s) = state.as_ref() else { return false };
                let now = crate::clock::now();
                let due = s.page.get() == 1
                    && now - s.last_target_refresh.get() > 2 * crate::clock::SECOND
                    && send(hwnd, ID_TARGET_WINDOW, CB_GETDROPPEDSTATE, 0, 0) == 0;
                if due {
                    s.last_target_refresh.set(now);
                }
                due
            });
            if refresh {
                refresh_targets(hwnd);
            }
            set_text(item(hwnd, ID_SAVE_STATUS), &app::save_feedback());
            set_text(item(hwnd, ID_RECORD), &app::record_label());
            let dashboard = app::dashboard_state(numeric_value(hwnd, ID_CLIP_LENGTH));
            set_text(item(hwnd, ID_SHORTCUT_STATUS), &dashboard.shortcut);
            set_text(item(hwnd, ID_RECORD_STATUS), &dashboard.recording);
            set_text(item(hwnd, ID_CHANGE_SOURCE), &format!("{}  ›", dashboard.source));
            let snapshot = app::monitor_snapshot();
            STATE.with(|state| {
                if let Some(s) = state.borrow().as_ref() {
                    let dirty = s.read() != s.cfg;
                    let pending_apply = app::apply_pending();
                    set_text(
                        item(hwnd, ID_APPLY),
                        if pending_apply {
                            "Saving replay..."
                        } else if dirty {
                            "Apply changes"
                        } else {
                            "Settings saved"
                        },
                    );
                    unsafe {
                        let _ = EnableWindow(item(hwnd, ID_APPLY), dirty && !pending_apply);
                        let _ = EnableWindow(item(hwnd, ID_CANCEL), dirty && !pending_apply);
                    }
                    unsafe {
                        let _ = ShowWindow(
                            item(hwnd, ID_NEXT_METERS),
                            if snapshot.2.len() > 3 && s.page.get() == 0 { SW_SHOW } else { SW_HIDE },
                        );
                    }
                    set_text(item(hwnd, ID_INSPECTOR), &app::scope_summary());
                    *s.live.borrow_mut() = snapshot;
                    // A stopped/stopping/quitting status has one writer below.
                    // Writing buffer text first caused two different labels and
                    // parent background erases on every 100ms timer tick.
                    set_text(item(hwnd, ID_CAPTURE_STATUS), &dashboard.status);
                    if s.page.get() == 0 {
                        unsafe {
                            let _ = InvalidateRect(Some(item(hwnd, ID_LIVE)), None, false);
                        }
                    }
                }
            });
            unsafe {
                let _ = EnableWindow(item(hwnd, ID_SAVE), dashboard.can_save);
                let _ = EnableWindow(item(hwnd, ID_RECORD), dashboard.can_record);
                let _ = EnableWindow(item(hwnd, ID_OPEN_LAST), dashboard.has_latest);
            }
            LRESULT(0)
        }
        WM_DRAWITEM if lparam.0 != 0 => {
            let draw = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
            STATE.with(|state| {
                if let Ok(state) = state.try_borrow() {
                    if let Some(s) = state.as_ref() {
                        draw_control(draw, s);
                    }
                }
            });
            LRESULT(1)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xffff) as i32;
            let code = ((wparam.0 >> 16) & 0xffff) as u32;
            match id {
                ID_CHANGE_SOURCE | ID_CHOOSE_SOURCE => {
                    let args = STATE.with(|state| state.borrow().as_ref().map(|s| (s.read(), s.dpi, s.font)));
                    if let Some((cfg, dpi, font)) = args {
                        crate::source_picker::open(hwnd, cfg, dpi, font);
                    }
                }
                ID_ADJUST_AUDIO => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        s.show_page(if id == ID_CHANGE_SOURCE { 1 } else { 2 });
                    }
                }),
                ID_AUDIO_DEVICES | ID_AUDIO_BACK => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        s.show_page(if id == ID_AUDIO_DEVICES { 7 } else { 2 });
                    }
                }),
                ID_AUDIO_CARD..=272 => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        let index = s.audio_card_page.get() * 3 + (id - ID_AUDIO_CARD) as usize;
                        send(hwnd, ID_APP_TRACKS, LB_SETCURSEL, index, 0);
                        s.refresh_audio_list(index);
                    }
                }),
                ID_AUDIO_PREV | ID_AUDIO_NEXT => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        let page = s.audio_card_page.get();
                        s.audio_card_page.set(if id == ID_AUDIO_PREV { page.saturating_sub(1) } else { page + 1 });
                        s.refresh_audio_list(s.audio_card_page.get() * 3);
                    }
                }),
                ID_AUDIO_MUTE => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        let index = send(hwnd, ID_APP_TRACKS, LB_GETCURSEL, 0, 0).max(0) as usize;
                        let raw = s.audio_rules.borrow().get(index).cloned();
                        if let Some(mut rule) = raw.and_then(|r| audio::AppTrack::parse(&r)) {
                            rule.volume = if rule.volume == 0 { 100 } else { 0 };
                            s.audio_rules.borrow_mut()[index] = rule.to_config_line();
                            s.refresh_audio_list(index);
                        }
                    }
                }),
                ID_CANCEL => {
                    let cfg = STATE.with(|s| s.borrow().as_ref().map(|s| s.cfg.clone()));
                    if let Some(cfg) = cfg {
                        unsafe {
                            let _ = DestroyWindow(hwnd);
                        }
                        open(cfg);
                    }
                }
                ID_GUIDE | ID_GUIDE_BACK => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        s.show_page(if id == ID_GUIDE { 4 } else { 3 });
                    }
                }),
                ID_RESET_APPEARANCE => {
                    send(hwnd, ID_THEME, CB_SETCURSEL, 2, 0);
                    set_text(item(hwnd, ID_ACCENT), "");
                    set_text(item(hwnd, ID_TINT), "37");
                    set_text(item(hwnd, ID_APPLIED), "Appearance reset in draft. Apply to save.");
                }
                ID_OPEN_LAST => app::open_latest(),
                ID_SAVE => {
                    let seconds = numeric_value(hwnd, ID_CLIP_LENGTH);
                    app::save_from_dashboard(seconds);
                    set_text(item(hwnd, ID_APPLIED), "Save requested. Capture continues; settings draft is unchanged.");
                }
                ID_RECORD => app::toggle_record_from_dashboard(),
                ID_NEXT_METERS => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        let count = s.live.borrow().2.len();
                        if count > 0 {
                            let next = s.meter_offset.get() + 3;
                            s.meter_offset.set(if next >= count { 0 } else { next });
                        }
                    }
                }),
                ID_OPEN => app::open_clips(),
                ID_LIBRARY_FOLDER => app::open_clips(),
                ID_LIBRARY_REFRESH => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        s.refresh_library();
                    }
                }),
                ID_LIBRARY_PREV | ID_LIBRARY_NEXT => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        s.library_page.set(if id == ID_LIBRARY_PREV {
                            s.library_page.get().saturating_sub(1)
                        } else {
                            s.library_page.get() + 1
                        });
                        s.populate_gallery();
                    }
                }),
                ID_CARD..=225 => {
                    STATE.with(|state| {
                        if let Some(s) = state.borrow().as_ref() {
                            let index = s.library_page.get() * 6 + (id - ID_CARD) as usize;
                            if index < s.library.borrow().len() {
                                s.library_selected.set(Some(index));
                                for i in 0..6 {
                                    unsafe {
                                        let _ = InvalidateRect(Some(item(hwnd, ID_CARD + i)), None, false);
                                    }
                                }
                            }
                        }
                    });
                    if code == BN_DBLCLK {
                        play_library_selection(hwnd);
                    }
                }
                ID_LIBRARY_PLAY => {
                    play_library_selection(hwnd);
                }
                ID_APPEARANCE => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        s.show_page(6);
                    }
                }),
                ID_PALETTE..=237 => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        send(hwnd, ID_THEME, CB_SETCURSEL, (id - ID_PALETTE) as usize, 0);
                        s.sync_choices();
                        set_text(item(hwnd, ID_APPLIED), "Palette chosen in draft. Apply changes to save.");
                    }
                }),
                ID_MODE_CHOICE..=242 => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        send(hwnd, ID_SOURCE_LOCK, BM_SETCHECK, 1, 0);
                        send(hwnd, ID_TARGET_MODE, CB_SETCURSEL, (id - ID_MODE_CHOICE) as usize, 0);
                        let cfg = s.read();
                        s.populate_targets(&cfg);
                        s.update_dependent();
                        s.sync_choices();
                    }
                }),
                ID_SCOPE_CHOICE..=252 => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        send(hwnd, ID_AUDIO_SCOPE, CB_SETCURSEL, (id - ID_SCOPE_CHOICE) as usize, 0);
                        s.update_dependent();
                        s.sync_choices();
                    }
                }),
                ID_RESET => reset_form(hwnd),
                ID_CHANGE_SAVE | ID_CHANGE_RECORD => {
                    let target = item(hwnd, if id == ID_CHANGE_SAVE { ID_HOTKEY } else { ID_RECORD_HOTKEY });
                    let appearance = STATE.with(|s| s.borrow().as_ref().map(|s| (s.font, s.dpi, s.palette.dark)));
                    if let Some((font, dpi, dark)) = appearance {
                        shortcut_picker::open(hwnd, target, font, dpi, dark);
                    }
                }
                ID_TARGET_REFRESH => refresh_targets(hwnd),
                ID_PROFILE_USE => load_profile_draft(hwnd),
                ID_PROFILE_SAVE => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        if combo_index(hwnd, ID_TARGET_MODE) == 0 || s.selected_window().is_none() {
                            set_text(
                                item(hwnd, ID_APPLIED),
                                "Choose a current window or program before remembering an app.",
                            );
                            return;
                        }
                        let mut draft = s.read();
                        match draft.remember_app() {
                            Ok(()) => {
                                *s.profile_rules.borrow_mut() = draft.app_profiles;
                                refresh_profiles(s);
                                set_text(
                                    item(hwnd, ID_APPLIED),
                                    "App remembered at highest priority in draft. Apply changes to keep it.",
                                );
                            }
                            Err(e) => set_text(item(hwnd, ID_APPLIED), &e.to_string()),
                        }
                    }
                }),
                ID_PROFILE_REMOVE => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        let index = combo_index(hwnd, ID_PROFILES);
                        if index < s.profile_rules.borrow().len() {
                            s.profile_rules.borrow_mut().remove(index);
                        }
                        refresh_profiles(s);
                    }
                }),
                ID_AUTO_PROFILE => {
                    let empty = STATE.with(|s| s.borrow().as_ref().is_none_or(|s| s.profile_rules.borrow().is_empty()));
                    if empty {
                        send(hwnd, ID_AUTO_PROFILE, BM_SETCHECK, 0, 0);
                        set_text(item(hwnd, ID_APPLIED), "Remember an app before enabling Auto follow.");
                    } else if checked(hwnd, ID_AUTO_PROFILE) {
                        send(hwnd, ID_SOURCE_LOCK, BM_SETCHECK, 0, 0);
                    }
                }
                ID_TARGET_WINDOW | ID_MONITOR if code == CBN_SELCHANGE => {
                    send(hwnd, ID_SOURCE_LOCK, BM_SETCHECK, 1, 0);
                }
                ID_TARGET_MODE if code == CBN_SELCHANGE => STATE.with(|state| {
                    send(hwnd, ID_SOURCE_LOCK, BM_SETCHECK, 1, 0);
                    if let Some(s) = state.borrow().as_ref() {
                        let preserve = s.read();
                        s.populate_targets(&preserve);
                        s.update_dependent();
                    }
                }),
                ID_NAV..=155 => STATE.with(|s| {
                    if let Some(s) = s.borrow().as_ref() {
                        s.show_page(NAV_PAGES[(id - ID_NAV) as usize]);
                    }
                }),
                ID_CAPTURE => app::toggle_capture(),
                ID_EXIT => app::request_exit(),
                ID_APPLY => {
                    apply_form(hwnd, false);
                }
                x if x == IDOK.0 => {
                    apply_form(hwnd, true);
                }
                x if x == IDCANCEL.0 => unsafe {
                    let _ = DestroyWindow(hwnd);
                },
                // Modal dialogs and menus below: no STATE borrow held.
                ID_BROWSE => {
                    if let Some(path) = browse(hwnd, &window_text(item(hwnd, ID_FOLDER)), true) {
                        set_text(item(hwnd, ID_FOLDER), &path);
                    }
                }
                ID_BROWSE_SOUND => {
                    if let Some(path) = browse(hwnd, &window_text(item(hwnd, ID_SOUND_FILE)), false) {
                        set_text(item(hwnd, ID_SOUND_FILE), &path);
                        crate::util::play_saved_sound(&path); // a preview
                    }
                }
                ID_ADD_APP => add_app(hwnd),
                ID_REMOVE_APP => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        let i = send(hwnd, ID_APP_TRACKS, LB_GETCURSEL, 0, 0);
                        if let Ok(i) = usize::try_from(i) {
                            let count = s.audio_rules.borrow().len();
                            if i < count {
                                s.audio_rules.borrow_mut().remove(i);
                                s.refresh_audio_list(i);
                            }
                        }
                    }
                }),
                ID_APP_TRACKS if code == LBN_SELCHANGE as u32 => STATE.with(|state| {
                    if let Some(s) = state.borrow().as_ref() {
                        s.refresh_audio_level();
                    }
                }),
                ID_AUDIO_EXTRAS | ID_AUDIO_SCOPE | ID_TARGET_WINDOW | ID_BITRATE | ID_LENGTH | ID_CLIP_LENGTH
                | ID_SYSTEM_AUDIO | ID_MIC | ID_SEPARATE | ID_SOUND
                    if matches!(code, EN_CHANGE | CBN_SELCHANGE | BN_CLICKED) =>
                {
                    STATE.with(|s| {
                        if let Ok(s) = s.try_borrow() {
                            if let Some(s) = s.as_ref() {
                                s.update_dependent();
                            }
                        }
                    });
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_NOTIFY if lparam.0 != 0 => {
            let nm = unsafe { &*(lparam.0 as *const NMCUSTOMDRAW) };
            if nm.hdr.code == NM_CUSTOMDRAW && nm.dwDrawStage == CDDS_PREPAINT {
                if matches!(nm.hdr.idFrom as i32, ID_APP_VOLUME | ID_SOURCE_VOLUME | ID_MIC_SLIDER) {
                    if let Some(result) = STATE.with(|state| {
                        let state = state.try_borrow().ok()?;
                        Some(draw_audio_slider(nm, state.as_ref()?))
                    }) {
                        return result;
                    }
                }
                let style = unsafe { GetWindowLongW(nm.hdr.hwndFrom, GWL_STYLE) } as u32;
                let is_checkbox = style & BS_TYPEMASK as u32 == BS_AUTOCHECKBOX as u32;
                let drawn = STATE.with(|s| {
                    let s = s.try_borrow().ok()?;
                    let s = s.as_ref().filter(|s| (s.palette.dark || s.palette.paper) && is_checkbox)?;
                    Some(draw_checkbox(nm, &s.palette, s.font, s.dpi))
                });
                if let Some(r) = drawn {
                    return r;
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            control_colors(msg, HDC(wparam.0 as _), HWND(lparam.0 as _))
                .unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) })
        }
        WM_ERASEBKGND => {
            let palette = STATE.with(|s| {
                s.try_borrow().ok().and_then(|s| {
                    s.as_ref().map(|s| {
                        (
                            s.palette.background,
                            s.palette.glass.get(),
                            s.palette.background_color,
                            s.palette.tint,
                            s.palette.paper,
                            s.dpi,
                        )
                    })
                })
            });
            let Some((brush, glass, color, alpha, paper, dpi)) = palette else {
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            };
            unsafe {
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                if glass {
                    let hdc = HDC(wparam.0 as _);
                    FillRect(hdc, &rc, HBRUSH(GetStockObject(BLACK_BRUSH).0));
                    let mut dc = hdc;
                    let mut dirty = rc;
                    let _ = GetClipBox(hdc, &mut dirty);
                    let buffer = BeginBufferedPaint(hdc, &dirty, BPBF_TOPDOWNDIB, None, &mut dc);
                    if buffer != 0 {
                        // Premultiply the chosen tint; alpha is restored after GDI writes.
                        let premul = |shift: u32| (((color.0 >> shift) & 255u32) * alpha as u32 / 255u32) << shift;
                        let tint =
                            CreateSolidBrush(windows::Win32::Foundation::COLORREF(premul(0) | premul(8) | premul(16)));
                        FillRect(dc, &dirty, tint);
                        let _ = DeleteObject(tint.into());
                        if paper {
                            let side_color = windows::Win32::Foundation::COLORREF(0x001d2120);
                            let premul_side =
                                |shift: u32| (((side_color.0 >> shift) & 255u32) * alpha as u32 / 255u32) << shift;
                            let side = CreateSolidBrush(windows::Win32::Foundation::COLORREF(
                                premul_side(0) | premul_side(8) | premul_side(16),
                            ));
                            FillRect(
                                dc,
                                &RECT { left: 0, top: 0, right: (200 * dpi / 96) as i32, bottom: rc.bottom },
                                side,
                            );
                            let _ = DeleteObject(side.into());
                        }
                        let _ = BufferedPaintSetAlpha(buffer, None, alpha);
                        let _ = EndBufferedPaint(buffer, true);
                    }
                } else {
                    FillRect(HDC(wparam.0 as _), &rc, brush);
                }
            }
            LRESULT(1)
        }
        WM_DESTROY => {
            crate::source_picker::close();
            if let Some(s) = STATE.with(|s| s.borrow_mut().take()) {
                unsafe {
                    let _ = DeleteObject(s.font.into());
                    let _ = DeleteObject(s.heading_font.into());
                    let _ = BufferedPaintUnInit();
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Shortcut labels are read-only. Only the explicit picker changes their value.
mod hotkey_box {
    use super::*;
    pub fn attach(ctl: HWND, modifiers: u32, key: u32) {
        set(ctl, modifiers, key);
    }
    pub fn value(ctl: HWND) -> (u32, u32) {
        let v = unsafe { GetWindowLongPtrW(ctl, GWLP_USERDATA) } as u32;
        (v >> 16, v & 0xffff)
    }
    pub fn set(ctl: HWND, modifiers: u32, key: u32) {
        unsafe {
            SetWindowLongPtrW(ctl, GWLP_USERDATA, (modifiers << 16 | key) as isize);
        }
        set_text(ctl, &hotkey_name(modifiers, key));
    }
}

/// Clearing focus is scoped to this application's message loop, never a mouse hook.
pub fn pre_translate(msg: &MSG) -> bool {
    if crate::source_picker::window().is_some() {
        return crate::source_picker::pre_translate(msg);
    }
    let mouse =
        matches!(msg.message, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN);
    let keyboard =
        msg.message == WM_KEYDOWN && msg.wParam.0 == windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB.0 as usize;
    if mouse || keyboard {
        if let Some(root) = window() {
            let operation = if mouse { UIS_SET } else { UIS_CLEAR };
            unsafe {
                SendMessageW(
                    root,
                    WM_CHANGEUISTATE,
                    Some(WPARAM(operation as usize | ((UISF_HIDEFOCUS as usize) << 16))),
                    None,
                );
            }
        }
    }
    if matches!(msg.message, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN) {
        if let Some(root) = window() {
            let focus = unsafe { GetFocus() };
            if FIELDS.iter().any(|&id| item(root, id) == focus) && msg.hwnd != focus {
                unsafe {
                    SendMessageW(focus, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(0)));
                    let _ = SetFocus(Some(root));
                }
            }
        }
    }
    unsafe {
        if let Some(picker) = shortcut_picker::window() {
            if (msg.hwnd == picker || IsChild(picker, msg.hwnd).as_bool() || GetForegroundWindow() == picker)
                && IsDialogMessageW(picker, msg).as_bool()
            {
                return true;
            }
        }
        window().is_some_and(|root| IsDialogMessageW(root, msg).as_bool())
    }
}

unsafe extern "system" fn edit_focus_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if msg == WM_KILLFOCUS {
            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(0)));
        }
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(edit_focus_proc), 2);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

mod shortcut_picker {
    use super::*;
    const CLASS: PCWSTR = w!("Minimal ClipShortcutPicker");
    const KEY: i32 = 201;
    const PRESET: i32 = 202;
    const CLEAR: i32 = 203;
    const PREVIEW: i32 = 204;
    const FLAGS: [(i32, u32, &str); 4] =
        [(210, MOD_CONTROL.0, "Ctrl"), (211, MOD_ALT.0, "Alt"), (212, MOD_SHIFT.0, "Shift"), (213, MOD_WIN.0, "Win")];
    struct Picker {
        hwnd: HWND,
        target: HWND,
        font: HFONT,
        dpi: u32,
        palette: Palette,
        closing: Cell<bool>,
    }
    static PICKER: UiCell<RefCell<Option<Picker>>> = UiCell::new(RefCell::new(None));
    pub fn window() -> Option<HWND> {
        PICKER.with(|p| p.borrow().as_ref().map(|p| p.hwnd))
    }
    fn close(hwnd: HWND) {
        let close = PICKER.with(|p| p.borrow().as_ref().is_some_and(|p| !p.closing.replace(true)));
        if close {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
    fn keys() -> Vec<u32> {
        let mut keys = vec![0];
        keys.extend(0x41..=0x5a);
        keys.extend(0x30..=0x39);
        keys.extend(0x70..=0x87);
        keys.extend([0x20, 0x2c, 0x24, 0x23, 0x21, 0x22, 0x2d, 0x2e, 0x25, 0x26, 0x27, 0x28, 0x13, 0x91]);
        keys.extend(0x60..=0x6f);
        keys
    }
    pub fn open(owner: HWND, target: HWND, font: HFONT, dpi: u32, dark: bool) {
        if let Some(old) = window() {
            close(old);
        }
        unsafe {
            let instance = GetModuleHandleW(None).unwrap();
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                lpszClassName: CLASS,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            });
            let s = |v: i32| v * dpi as i32 / 96;
            let mut parent = RECT::default();
            let _ = GetWindowRect(owner, &mut parent);
            let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
            let mut rc = RECT { left: 0, top: 0, right: s(460), bottom: s(300) };
            let _ = AdjustWindowRectExForDpi(&mut rc, style, false, WS_EX_DLGMODALFRAME, GetDpiForWindow(owner));
            let width = rc.right - rc.left;
            let height = rc.bottom - rc.top;
            let Ok(hwnd) = CreateWindowExW(
                WS_EX_DLGMODALFRAME,
                CLASS,
                w!("Change shortcut"),
                style,
                parent.left + (parent.right - parent.left - width) / 2,
                parent.top + (parent.bottom - parent.top - height) / 2,
                width,
                height,
                Some(owner),
                None,
                Some(instance.into()),
                None,
            ) else {
                return;
            };
            let palette = Palette::new(dark);
            let on = windows::core::BOOL(dark as i32);
            let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                hwnd,
                windows::Win32::Graphics::Dwm::DWMWA_USE_IMMERSIVE_DARK_MODE,
                &on as *const _ as _,
                size_of_val(&on) as u32,
            );
            PICKER.with(|p| {
                *p.borrow_mut() = Some(Picker { hwnd, target, font, dpi, palette, closing: Cell::new(false) })
            });
            let create = |class: PCWSTR, text: &str, id: i32, style: u32, x: i32, y: i32, w: i32, h: i32| {
                let text = wide(text);
                let ctl = CreateWindowExW(
                    Default::default(),
                    class,
                    PCWSTR(text.as_ptr()),
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                    s(x),
                    s(y),
                    s(w),
                    s(h),
                    Some(hwnd),
                    Some(HMENU(id as isize as _)),
                    None,
                    None,
                )
                .unwrap();
                SendMessageW(ctl, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
                PICKER.with(|p| {
                    if let Some(p) = p.borrow().as_ref() {
                        p.palette.apply_to_control(ctl, w!("DarkMode_Explorer"));
                    }
                });
                ctl
            };
            create(w!("STATIC"), "Choose a key and modifiers. No key listening stays active.", -1, 0, 20, 16, 420, 40);
            let key = create(
                w!("COMBOBOX"),
                "",
                KEY,
                CBS_DROPDOWNLIST as u32 | WS_TABSTOP.0 | WS_VSCROLL.0,
                20,
                60,
                420,
                300,
            );
            let mut choices = keys();
            let current = hotkey_box::value(target);
            if !choices.contains(&current.1) {
                choices.push(current.1);
            }
            for (i, &vk) in choices.iter().enumerate() {
                let text = wide(&hotkey_name(0, vk));
                SendMessageW(key, CB_ADDSTRING, None, Some(LPARAM(text.as_ptr() as isize)));
                SendMessageW(key, CB_SETITEMDATA, Some(WPARAM(i)), Some(LPARAM(vk as isize)));
            }
            for (i, (id, _, label)) in FLAGS.iter().enumerate() {
                create(
                    w!("BUTTON"),
                    label,
                    *id,
                    BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0,
                    20 + i as i32 * 105,
                    100,
                    100,
                    26,
                );
            }
            let preset = if GetDlgCtrlID(target) == ID_HOTKEY { "Use Ctrl+Alt+C" } else { "Use Ctrl+Alt+R" };
            create(w!("BUTTON"), preset, PRESET, WS_TABSTOP.0, 20, 140, 200, 30);
            create(w!("BUTTON"), "Remove shortcut", CLEAR, WS_TABSTOP.0, 240, 140, 200, 30);
            create(w!("STATIC"), "", PREVIEW, 0, 20, 181, 420, 24);
            create(
                w!("STATIC"),
                "Letter shortcuts avoid Fn keys. Apply updates the draft; Save settings makes it active.",
                -1,
                0,
                20,
                209,
                420,
                40,
            );
            create(w!("BUTTON"), "Apply", IDOK.0, BS_DEFPUSHBUTTON as u32 | WS_TABSTOP.0, 220, 260, 100, 28);
            create(w!("BUTTON"), "Cancel", IDCANCEL.0, WS_TABSTOP.0, 330, 260, 100, 28);
            choose(hwnd, current.0, current.1);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(key));
        }
    }
    fn choose(hwnd: HWND, mods: u32, vk: u32) {
        let count = send(hwnd, KEY, CB_GETCOUNT, 0, 0).max(0) as usize;
        if let Some(i) = (0..count).find(|&i| send(hwnd, KEY, CB_GETITEMDATA, i, 0) == vk as isize) {
            send(hwnd, KEY, CB_SETCURSEL, i, 0);
        }
        for (id, flag, _) in FLAGS {
            send(hwnd, id, BM_SETCHECK, (mods & flag != 0) as usize, 0);
        }
        refresh(hwnd);
    }
    fn candidate(hwnd: HWND) -> (u32, u32) {
        let vk = numeric_value(hwnd, KEY);
        let mods = FLAGS.iter().filter(|(id, _, _)| checked(hwnd, *id)).fold(0, |m, (_, flag, _)| m | flag);
        (if vk == 0 { 0 } else { mods }, vk)
    }
    fn valid(mods: u32, key: u32) -> bool {
        key == 0 || mods != 0 || (0x70..=0x87).contains(&key) || key == 0x2c
    }
    fn refresh(hwnd: HWND) {
        let (m, k) = candidate(hwnd);
        set_text(
            item(hwnd, PREVIEW),
            &if valid(m, k) {
                format!("New shortcut: {}", hotkey_name(m, k))
            } else {
                "Add a modifier to avoid taking over normal typing.".into()
            },
        );
        unsafe {
            let _ = EnableWindow(item(hwnd, IDOK.0), valid(m, k));
        }
    }
    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match msg {
            WM_COMMAND => {
                let id = (w.0 & 0xffff) as i32;
                match id {
                    PRESET => {
                        let key = PICKER
                            .with(|p| {
                                p.borrow()
                                    .as_ref()
                                    .map(|p| if unsafe { GetDlgCtrlID(p.target) } == ID_HOTKEY { 0x43 } else { 0x52 })
                            })
                            .unwrap_or(0x43);
                        choose(hwnd, MOD_CONTROL.0 | MOD_ALT.0, key);
                    }
                    CLEAR => choose(hwnd, 0, 0),
                    x if x == IDOK.0 => {
                        let (m, k) = candidate(hwnd);
                        if valid(m, k) {
                            let target = PICKER.with(|p| p.borrow().as_ref().map(|p| p.target));
                            if let Some(target) = target {
                                hotkey_box::set(target, m, k);
                                if let Ok(owner) = unsafe { GetParent(hwnd) } {
                                    set_text(
                                        item(owner, ID_APPLIED),
                                        "Shortcut updated in draft. Save settings to activate.",
                                    );
                                }
                            }
                            {
                                close(hwnd);
                            }
                        }
                    }
                    x if x == IDCANCEL.0 => {
                        close(hwnd);
                    }
                    _ => refresh(hwnd),
                }
                LRESULT(0)
            }
            WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize => {
                {
                    close(hwnd);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                {
                    close(hwnd);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PICKER.with(|p| {
                    p.borrow_mut().take();
                });
                LRESULT(0)
            }
            WM_NOTIFY if l.0 != 0 => {
                let nm = unsafe { &*(l.0 as *const NMCUSTOMDRAW) };
                if nm.hdr.code == NM_CUSTOMDRAW && nm.dwDrawStage == CDDS_PREPAINT {
                    let result = PICKER.with(|p| {
                        let p = p.try_borrow().ok()?;
                        let p = p.as_ref()?;
                        let style = unsafe { GetWindowLongW(nm.hdr.hwndFrom, GWL_STYLE) } as u32;
                        (p.palette.dark && style & BS_TYPEMASK as u32 == BS_AUTOCHECKBOX as u32)
                            .then(|| draw_checkbox(nm, &p.palette, p.font, p.dpi))
                    });
                    if let Some(result) = result {
                        return result;
                    }
                }
                unsafe { DefWindowProcW(hwnd, msg, w, l) }
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => PICKER.with(|p| {
                let p = p.borrow();
                let Some(p) = p.as_ref() else { return unsafe { DefWindowProcW(hwnd, msg, w, l) } };
                unsafe {
                    let dc = HDC(w.0 as _);
                    SetTextColor(dc, p.palette.text);
                    SetBkColor(dc, p.palette.background_color);
                    LRESULT(p.palette.background.0 as isize)
                }
            }),
            WM_ERASEBKGND => {
                PICKER.with(|p| {
                    if let Some(p) = p.borrow().as_ref() {
                        unsafe {
                            let mut rc = RECT::default();
                            let _ = GetClientRect(hwnd, &mut rc);
                            FillRect(HDC(w.0 as _), &rc, p.palette.background);
                        }
                    }
                });
                LRESULT(1)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
        }
    }
}
