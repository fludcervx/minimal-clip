//! An explicit, draft-only source chooser. DWM previews never start recording.
use crate::prelude::*;
use crate::{
    capture,
    config::Config,
    rt::UiCell,
    theme::Palette,
    util::{wide, window_text},
};
use core::cell::RefCell;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, IsWindowEnabled, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("Minimal ClipSourcePicker");
const CARD: i32 = 20;
const WINDOWS: i32 = 10;
const SCREENS: i32 = 11;
const SEARCH: i32 = 12;
const FOLLOW: i32 = 13;
const PREV: i32 = 14;
const NEXT: i32 = 15;
const STATUS: i32 = 16;
const REFRESH: i32 = 17;
const USE: i32 = 18;
const CANCEL: i32 = 19;

#[derive(Clone)]
enum Source {
    Window(capture::WindowInfo),
    Screen { index: usize, name: String, width: u32, height: u32 },
}
impl Source {
    fn title(&self) -> String {
        match self {
            Self::Window(w) => w.title.clone(),
            Self::Screen { index, .. } => format!("Screen {}", index + 1),
        }
    }
    fn detail(&self) -> String {
        match self {
            Self::Window(w) => format!("{} · PID {}", w.program, w.pid),
            Self::Screen { name, width, height, .. } => format!("{width} × {height} · {name}"),
        }
    }
}

fn visible_sources(sources: &[Source], screens: bool, query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    sources
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let right_tab = matches!(s, Source::Screen { .. }) == screens;
            (right_tab && (query.is_empty() || format!("{} {}", s.title(), s.detail()).to_lowercase().contains(&query)))
                .then_some(i)
        })
        .collect()
}

fn window_is_current(target: &capture::WindowInfo, current: &[capture::WindowInfo], follow: bool) -> bool {
    let identity_exists = current.iter().any(|w| {
        w.hwnd == target.hwnd
            && w.pid == target.pid
            && w.program.eq_ignore_ascii_case(&target.program)
            && (follow || w.title == target.title)
    });
    // Persisted exact targets use program + title, not an HWND/PID. Do not
    // imply that a card can distinguish two identical persisted identities.
    identity_exists
        && (follow
            || current
                .iter()
                .filter(|w| w.program.eq_ignore_ascii_case(&target.program) && w.title == target.title)
                .count()
                == 1)
}

struct Preview(isize);
impl Drop for Preview {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.0);
        }
    }
}
struct Picker {
    hwnd: HWND,
    owner: HWND,
    dpi: u32,
    font: HFONT,
    palette: Palette,
    sources: Vec<Source>,
    rows: Vec<usize>,
    screens: bool,
    page: usize,
    selected: Option<usize>,
    previews: Vec<Preview>,
    preview_ready: [bool; 6],
    audio: bool,
}
static STATE: UiCell<RefCell<Option<Picker>>> = UiCell::new(RefCell::new(None));

fn ctl(hwnd: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(Some(hwnd), id).unwrap_or_default() }
}
fn text(hwnd: HWND, id: i32, value: &str) {
    unsafe {
        let _ = SetWindowTextW(ctl(hwnd, id), PCWSTR(wide(value).as_ptr()));
    }
}
fn discover() -> Vec<Source> {
    let mut windows = capture::list_windows();
    // Shell/UWP windows on inactive desktops can have WS_VISIBLE while cloaked.
    windows.retain(|w| unsafe {
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            HWND(w.hwnd as _),
            DWMWA_CLOAKED,
            &mut cloaked as *mut _ as _,
            size_of::<u32>() as u32,
        );
        cloaked == 0 && GetWindowLongW(HWND(w.hwnd as _), GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
    });
    windows.sort_by_key(|w| (w.program.to_lowercase(), w.title.to_lowercase(), w.pid));
    let mut sources: Vec<_> = windows.into_iter().map(Source::Window).collect();
    sources.extend(capture::list_monitors().into_iter().enumerate().map(|(index, m)| Source::Screen {
        index,
        name: m.name,
        width: m.width,
        height: m.height,
    }));
    sources
}
impl Picker {
    fn px(&self, v: i32) -> i32 {
        v * self.dpi as i32 / 96
    }
    fn rebuild(&mut self) {
        self.previews.clear();
        self.preview_ready.fill(false);
        self.rows = visible_sources(&self.sources, self.screens, &window_text(ctl(self.hwnd, SEARCH)));
        let pages = self.rows.len().div_ceil(6).max(1);
        self.page = self.page.min(pages - 1);
        for slot in 0..6 {
            let card = ctl(self.hwnd, CARD + slot as i32);
            let source = self.rows.get(self.page * 6 + slot).map(|&i| &self.sources[i]);
            unsafe {
                let _ = ShowWindow(card, if source.is_some() { SW_SHOW } else { SW_HIDE });
                if let Some(source) = source {
                    text(self.hwnd, CARD + slot as i32, &format!("{} — {}", source.title(), source.detail()));
                    if let Source::Window(w) = source {
                        if let Ok(handle) = DwmRegisterThumbnail(self.hwnd, HWND(w.hwnd as _)) {
                            let preview = Preview(handle);
                            if let Ok(size) = DwmQueryThumbnailSourceSize(handle) {
                                if size.cx > 0 && size.cy > 0 && !IsIconic(HWND(w.hwnd as _)).as_bool() {
                                    let available_w = self.px(196);
                                    let available_h = self.px(108);
                                    let scale =
                                        (available_w as f64 / size.cx as f64).min(available_h as f64 / size.cy as f64);
                                    let width = (size.cx as f64 * scale) as i32;
                                    let height = (size.cy as f64 * scale) as i32;
                                    let x = self.px(24 + slot as i32 % 3 * 224 + 8) + (available_w - width) / 2;
                                    let y = self.px(154 + slot as i32 / 3 * 178 + 8) + (available_h - height) / 2;
                                    let props = DWM_THUMBNAIL_PROPERTIES {
                                        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                                        rcDestination: RECT { left: x, top: y, right: x + width, bottom: y + height },
                                        fVisible: true.into(),
                                        opacity: 255,
                                        ..Default::default()
                                    };
                                    if DwmUpdateThumbnailProperties(handle, &props).is_ok() {
                                        self.preview_ready[slot] = true;
                                        self.previews.push(preview);
                                    }
                                }
                            }
                        }
                    }
                }
                let _ = InvalidateRect(Some(card), None, false);
            }
        }
        let selected = self.selected.and_then(|i| self.sources.get(i));
        text(
            self.hwnd,
            STATUS,
            &if self.rows.is_empty() {
                "No matching sources. Open or restore an app, then Refresh.".into()
            } else if let Some(source) = selected {
                format!("Selected: {}", source.title())
            } else {
                format!("{} available · Page {} / {}", self.rows.len(), self.page + 1, pages)
            },
        );
        unsafe {
            let _ = EnableWindow(ctl(self.hwnd, PREV), self.page > 0);
            let _ = EnableWindow(ctl(self.hwnd, NEXT), self.page + 1 < pages);
            let _ = EnableWindow(ctl(self.hwnd, USE), selected.is_some());
            let _ = ShowWindow(ctl(self.hwnd, FOLLOW), if self.screens || self.audio { SW_HIDE } else { SW_SHOW });
            for id in [WINDOWS, SCREENS] {
                let _ = InvalidateRect(Some(ctl(self.hwnd, id)), None, false);
            }
            // Repaint the final layout, including regions vacated by hidden
            // cards and labels drawn while a setter reentered the window proc.
            let _ = RedrawWindow(Some(self.hwnd), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
        }
    }
    fn draw(&self, d: &DRAWITEMSTRUCT) {
        unsafe {
            let id = d.CtlID as i32;
            let mut dc = d.hDC;
            let rc = d.rcItem;
            let buffer = BeginBufferedPaint(d.hDC, &rc, BPBF_TOPDOWNDIB, None, &mut dc);
            if buffer == 0 {
                dc = d.hDC;
            }
            FillRect(dc, &rc, self.palette.background);
            let source_index = if (CARD..CARD + 6).contains(&id) {
                self.rows.get(self.page * 6 + (id - CARD) as usize).copied()
            } else {
                None
            };
            let selected = source_index.is_some() && source_index == self.selected
                || id == WINDOWS && !self.screens
                || id == SCREENS && self.screens
                || id == USE && IsWindowEnabled(d.hwndItem).as_bool();
            let brush = CreateSolidBrush(if selected { self.palette.accent } else { self.palette.field_color });
            let old_brush = SelectObject(dc, brush.into());
            let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
            let radius = self.px(if source_index.is_some() { 18 } else { 26 });
            let _ = RoundRect(dc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
            SelectObject(dc, old_pen);
            SelectObject(dc, old_brush);
            let _ = DeleteObject(brush.into());
            let old_font = SelectObject(dc, self.font.into());
            let color = if !IsWindowEnabled(d.hwndItem).as_bool() {
                self.palette.dim_text
            } else if selected {
                self.palette.on_accent
            } else {
                self.palette.text
            };
            if let Some(index) = source_index {
                let source = &self.sources[index];
                let preview = RECT {
                    left: rc.left + self.px(8),
                    top: rc.top + self.px(8),
                    right: rc.right - self.px(8),
                    bottom: rc.top + self.px(116),
                };
                if !self.audio {
                    FillRect(dc, &preview, self.palette.background);
                }
                if !self.audio && !self.preview_ready[(id - CARD) as usize] {
                    draw_text(
                        dc,
                        if self.audio {
                            "App audio"
                        } else if self.screens {
                            "Entire screen"
                        } else {
                            "Preview unavailable"
                        },
                        preview,
                        self.palette.dim_text,
                    );
                }
                draw_text(
                    dc,
                    &source.title(),
                    RECT {
                        left: rc.left + self.px(9),
                        top: rc.top + self.px(if self.audio { 12 } else { 119 }),
                        right: rc.right - self.px(9),
                        bottom: rc.top + self.px(if self.audio { 42 } else { 142 }),
                    },
                    color,
                );
                draw_text(
                    dc,
                    &source.detail(),
                    RECT {
                        left: rc.left + self.px(9),
                        top: rc.top + self.px(if self.audio { 46 } else { 142 }),
                        right: rc.right - self.px(9),
                        bottom: rc.bottom - self.px(5),
                    },
                    color,
                );
            } else {
                draw_text(dc, &window_text(d.hwndItem), rc, color);
            }
            if GetFocus() == d.hwndItem
                && SendMessageW(self.hwnd, WM_QUERYUISTATE, None, None).0 & UISF_HIDEFOCUS as isize == 0
            {
                let focus = RECT {
                    left: rc.left + self.px(3),
                    top: rc.top + self.px(3),
                    right: rc.right - self.px(3),
                    bottom: rc.bottom - self.px(3),
                };
                let _ = DrawFocusRect(dc, &focus);
            }
            SelectObject(dc, old_font);
            if buffer != 0 {
                let _ = BufferedPaintSetAlpha(buffer, None, 255);
                let _ = EndBufferedPaint(buffer, true);
            }
        }
    }
}
fn draw_text(dc: HDC, value: &str, mut rect: RECT, color: windows::Win32::Foundation::COLORREF) {
    if value.is_empty() {
        return;
    }
    let mut value: Vec<u16> = value.encode_utf16().collect();
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, color);
        DrawTextW(dc, &mut value, &mut rect, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
    }
}

pub fn open(owner: HWND, cfg: Config, dpi: u32, font: HFONT) {
    open_kind(owner, cfg, dpi, font, false);
}
pub fn open_audio(owner: HWND, cfg: Config, dpi: u32, font: HFONT) {
    open_kind(owner, cfg, dpi, font, true);
}
fn discover_audio() -> Vec<Source> {
    let processes = crate::util::processes();
    let mut apps = crate::audio::apps_with_audio();
    // An idle Discord/music window can be approved before it makes sound.
    apps.extend(capture::list_windows().into_iter().map(|w| w.program));
    apps.sort_by_key(|e| e.to_lowercase());
    apps.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    apps.into_iter()
        .map(|program| {
            let pid = processes.iter().find(|p| p.exe.eq_ignore_ascii_case(&program)).map_or(0, |p| p.pid);
            Source::Window(capture::WindowInfo {
                hwnd: 0,
                pid,
                title: crate::rt::path::file_stem(&program).to_string(),
                program,
            })
        })
        .collect()
}
fn open_kind(owner: HWND, cfg: Config, dpi: u32, font: HFONT, audio: bool) {
    if let Some(hwnd) = window() {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
        return;
    }
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: GetModuleHandleW(None).unwrap().into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let px = |v| v * dpi as i32 / 96;
        let offset = if audio { 160 } else { 0 };
        let mut rect = RECT { left: 0, top: 0, right: px(720), bottom: px(656 - offset) };
        let _ = AdjustWindowRectExForDpi(&mut rect, style, false, WS_EX_CONTROLPARENT, dpi);
        let mut owner_rect = RECT::default();
        let _ = GetWindowRect(owner, &mut owner_rect);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            CLASS,
            w!("Choose what to record"),
            style,
            owner_rect.left + (owner_rect.right - owner_rect.left - (rect.right - rect.left)) / 2,
            owner_rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            Some(owner),
            None,
            Some(class.hInstance),
            None,
        ) else {
            return;
        };
        let palette = Palette::from_config(&cfg);
        palette.apply_to_window(hwnd, dpi);
        for size in [ICON_SMALL, ICON_BIG] {
            let icon = SendMessageW(owner, WM_GETICON, Some(WPARAM(size as usize)), None);
            SendMessageW(hwnd, WM_SETICON, Some(WPARAM(size as usize)), Some(LPARAM(icon.0)));
        }
        SendMessageW(hwnd, WM_CHANGEUISTATE, Some(WPARAM(UIS_SET as usize | ((UISF_HIDEFOCUS as usize) << 16))), None);
        let create = |id: i32, class: PCWSTR, value: &str, style: u32, x, y, width, height| {
            let child = CreateWindowExW(
                Default::default(),
                class,
                PCWSTR(wide(value).as_ptr()),
                WINDOW_STYLE(style) | WS_VISIBLE | WS_CHILD,
                px(x),
                px(y),
                px(width),
                px(height),
                Some(hwnd),
                Some(HMENU(id as isize as _)),
                None,
                None,
            )
            .unwrap_or_default();
            SendMessageW(child, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            palette.apply_to_control(child, w!("DarkMode_Explorer"));
            if style & BS_TYPEMASK as u32 == BS_OWNERDRAW as u32 || id == SEARCH {
                let radius = px(if (CARD..CARD + 6).contains(&id) { 18 } else { 26 });
                let region = CreateRoundRectRgn(0, 0, px(width) + 1, px(height) + 1, radius, radius);
                if SetWindowRgn(child, Some(region), true) == 0 {
                    let _ = DeleteObject(region.into());
                }
            }
            child
        };
        let button = |id, value, x, y, width, height| {
            create(id, w!("BUTTON"), value, BS_OWNERDRAW as u32 | WS_TABSTOP.0, x, y, width, height)
        };
        create(-1, w!("STATIC"), if audio { "Add app audio" } else { "Choose what to record" }, 0, 24, 16, 660, 26);
        button(WINDOWS, "Windows / apps", 24, 60, 206, 32);
        button(SCREENS, "Screens", 240, 60, 160, 32);
        button(REFRESH, "Refresh", 580, 60, 116, 32);
        let search = create(SEARCH, w!("EDIT"), "", ES_AUTOHSCROLL as u32 | WS_TABSTOP.0, 24, 106, 672, 30);
        SendMessageW(
            search,
            EM_SETCUEBANNER,
            Some(WPARAM(1)),
            Some(LPARAM(w!("Find a window or app...").as_ptr() as isize)),
        );
        for slot in 0..6 {
            button(
                CARD + slot,
                "",
                24 + slot % 3 * 224,
                154 + slot / 3 * if audio { 104 } else { 178 },
                212,
                if audio { 92 } else { 166 },
            );
        }
        create(STATUS, w!("STATIC"), "", 0, 24, 514 - offset, 672, 24);
        create(
            FOLLOW,
            w!("BUTTON"),
            "Follow this app when its window title changes",
            BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0,
            24,
            544,
            672,
            28,
        );
        SendMessageW(
            ctl(hwnd, FOLLOW),
            BM_SETCHECK,
            Some(WPARAM((!cfg.capture_program.is_empty() && cfg.capture_title.is_empty()) as usize)),
            None,
        );
        create(
            -1,
            w!("STATIC"),
            if audio {
                "Add audio adds a draft. Apply in the main window to record it."
            } else {
                "Use source adds a draft. Apply in the main window to start using it."
            },
            0,
            24,
            576 - offset,
            672,
            24,
        );
        button(PREV, "Previous", 24, 612 - offset, 108, 30);
        button(NEXT, "Next", 142, 612 - offset, 108, 30);
        button(CANCEL, "Cancel", 442, 612 - offset, 110, 30);
        button(USE, "Use source", 566, 612 - offset, 130, 30);
        let sources = if audio { discover_audio() } else { discover() };
        let selected = sources.iter().position(|s| match s {
            Source::Window(w) => {
                w.program.eq_ignore_ascii_case(&cfg.capture_program)
                    && (cfg.capture_title.is_empty() || w.title == cfg.capture_title)
            }
            Source::Screen { index, .. } => cfg.capture_program.is_empty() && *index == cfg.monitor as usize,
        });
        STATE.with(|state| {
            *state.borrow_mut() = Some(Picker {
                hwnd,
                owner,
                dpi,
                font,
                palette,
                sources,
                rows: Vec::new(),
                screens: !audio && cfg.capture_program.is_empty(),
                page: 0,
                selected,
                previews: Vec::new(),
                preview_ready: [false; 6],
                audio,
            })
        });
        STATE.with(|s| {
            if let Some(s) = s.borrow_mut().as_mut() {
                s.rebuild();
            }
        });
        if audio {
            let _ = SetWindowTextW(hwnd, w!("Add app audio"));
            text(hwnd, WINDOWS, "Available app audio");
            text(hwnd, USE, "Add audio");
            let _ = ShowWindow(ctl(hwnd, SCREENS), SW_HIDE);
            STATE.with(|s| {
                if let Some(s) = s.borrow_mut().as_mut() {
                    s.selected = None;
                    s.rebuild();
                }
            });
        }
        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(search));
    }
}
pub fn window() -> Option<HWND> {
    STATE.with(|s| s.borrow().as_ref().map(|s| s.hwnd))
}
pub fn close() {
    let picker = STATE.with(|s| s.borrow_mut().take());
    if let Some(mut s) = picker {
        unsafe {
            s.previews.clear();
            if IsWindow(Some(s.owner)).as_bool() {
                let _ = EnableWindow(s.owner, true);
            }
            let _ = DestroyWindow(s.hwnd);
        }
    }
}
pub fn pre_translate(msg: &MSG) -> bool {
    if let Some(hwnd) = window() {
        unsafe {
            let mouse = matches!(msg.message, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_NCLBUTTONDOWN);
            if mouse || msg.message == WM_KEYDOWN && msg.wParam.0 == 9 {
                SendMessageW(
                    hwnd,
                    WM_CHANGEUISTATE,
                    Some(WPARAM(
                        (if mouse { UIS_SET } else { UIS_CLEAR }) as usize | ((UISF_HIDEFOCUS as usize) << 16),
                    )),
                    None,
                );
            }
            if msg.message == WM_KEYDOWN && msg.wParam.0 == 27 {
                close();
                return true;
            }
            return IsDialogMessageW(hwnd, msg).as_bool();
        }
    }
    false
}
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_CLOSE => {
            close();
            LRESULT(0)
        }
        WM_DESTROY => {
            let s = STATE.with(|s| s.borrow_mut().take());
            if let Some(mut s) = s {
                s.previews.clear();
                unsafe {
                    let _ = EnableWindow(s.owner, true);
                }
            }
            LRESULT(0)
        }
        WM_DRAWITEM if l.0 != 0 => {
            STATE.with(|s| {
                if let Ok(s) = s.try_borrow() {
                    if let Some(s) = s.as_ref() {
                        s.draw(unsafe { &*(l.0 as *const DRAWITEMSTRUCT) });
                    }
                }
            });
            LRESULT(1)
        }
        WM_ERASEBKGND => {
            STATE.with(|s| {
                if let Ok(s) = s.try_borrow() {
                    if let Some(s) = s.as_ref() {
                        let mut r = RECT::default();
                        unsafe {
                            let _ = GetClientRect(hwnd, &mut r);
                            FillRect(HDC(w.0 as _), &r, s.palette.background);
                        }
                    }
                }
            });
            LRESULT(1)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => STATE.with(|s| {
            s.try_borrow()
                .ok()
                .and_then(|s| {
                    s.as_ref().map(|s| unsafe {
                        SetTextColor(HDC(w.0 as _), s.palette.text);
                        SetBkColor(HDC(w.0 as _), s.palette.background_color);
                        LRESULT(s.palette.background.0 as isize)
                    })
                })
                .unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, w, l) })
        }),
        WM_COMMAND => {
            let id = match (w.0 & 0xffff) as i32 {
                1 => USE,
                2 => CANCEL,
                id => id,
            };
            if id == CANCEL {
                close();
                return LRESULT(0);
            }
            if id == USE {
                let audio_source = STATE.with(|state| {
                    let state = state.borrow();
                    let s = state.as_ref()?;
                    if !s.audio {
                        return None;
                    }
                    match s.sources.get(s.selected?)? {
                        Source::Window(w) => Some(w.program.clone()),
                        _ => None,
                    }
                });
                if let Some(exe) = audio_source {
                    if !crate::util::processes().iter().any(|p| p.exe.eq_ignore_ascii_case(&exe)) {
                        text(hwnd, STATUS, "This app has closed. Open it and Refresh.");
                        return LRESULT(0);
                    }
                    close();
                    crate::settings::choose_audio_source(&exe);
                    return LRESULT(0);
                }
                let choice = STATE.with(|s| {
                    let s = s.borrow();
                    let s = s.as_ref()?;
                    Some((s.sources.get(s.selected?)?.clone(), unsafe {
                        SendMessageW(ctl(hwnd, FOLLOW), BM_GETCHECK, None, None).0 == BST_CHECKED.0 as isize
                    }))
                });
                if let Some((source, follow)) = choice {
                    let valid = match &source {
                        Source::Window(w) => window_is_current(w, &capture::list_windows(), follow),
                        Source::Screen { index, name, width, height } => capture::list_monitors()
                            .get(*index)
                            .is_some_and(|m| m.name == *name && m.width == *width && m.height == *height),
                    };
                    if !valid {
                        text(
                            hwnd,
                            STATUS,
                            "Source changed or closed, or its title is shared. Refresh or choose app following.",
                        );
                        return LRESULT(0);
                    }
                    close();
                    match source {
                        Source::Window(w) => crate::settings::choose_source(Some(w), follow, None),
                        Source::Screen { index, .. } => crate::settings::choose_source(None, false, Some(index)),
                    }
                }
                return LRESULT(0);
            }
            STATE.with(|state| {
                let Ok(mut state) = state.try_borrow_mut() else { return };
                let Some(s) = state.as_mut() else { return };
                match id {
                    WINDOWS | SCREENS => {
                        s.screens = id == SCREENS;
                        s.page = 0;
                        s.selected = None;
                        text(hwnd, SEARCH, "");
                    }
                    SEARCH if w.0 >> 16 == EN_CHANGE as usize => {
                        s.page = 0;
                        s.selected = None;
                    }
                    PREV => {
                        s.page = s.page.saturating_sub(1);
                        s.selected = None;
                    }
                    NEXT => {
                        s.page += 1;
                        s.selected = None;
                    }
                    REFRESH => {
                        s.sources = if s.audio { discover_audio() } else { discover() };
                        s.selected = None;
                        s.page = 0;
                    }
                    CARD..=25 => s.selected = s.rows.get(s.page * 6 + (id - CARD) as usize).copied(),
                    _ => return,
                }
                s.rebuild();
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_cards_reject_duplicate_titles_and_reused_handles() {
        let a = capture::WindowInfo { hwnd: 10, pid: 1, title: "Game".into(), program: "game.exe".into() };
        let b = capture::WindowInfo { hwnd: 20, pid: 2, ..a.clone() };
        assert!(window_is_current(&a, &[a.clone()], false));
        assert!(!window_is_current(&a, &[a.clone(), b], false));
        assert!(window_is_current(&a, &[a.clone(), capture::WindowInfo { hwnd: 20, pid: 2, ..a.clone() }], true));
        assert!(!window_is_current(&a, &[capture::WindowInfo { pid: 9, ..a.clone() }], false));
        assert!(!window_is_current(&a, &[capture::WindowInfo { title: "Different".into(), ..a.clone() }], false));
        assert!(window_is_current(&a, &[capture::WindowInfo { title: "Different".into(), ..a.clone() }], true));
    }
    #[test]
    #[ignore = "opens the native chooser to check filtering, repaint, keyboard cancellation and owner shutdown"]
    fn native_filtering_clears_cards_and_selection() {
        crate::settings::open(Config::default());
        let owner = crate::settings::window().unwrap();
        let font = HFONT(unsafe { SendMessageW(owner, WM_GETFONT, None, None).0 } as _);
        open(owner, Config::default(), 96, font);
        let hwnd = window().unwrap();
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            let s = state.as_mut().unwrap();
            s.screens = false;
            s.sources = (0..6)
                .map(|i| {
                    Source::Window(capture::WindowInfo {
                        hwnd: 0,
                        pid: i,
                        title: format!("Window {i}"),
                        program: "fixture.exe".into(),
                    })
                })
                .collect();
            s.rebuild();
        });
        unsafe {
            let _ = UpdateWindow(hwnd);
            let _ = ValidateRect(Some(hwnd), None);
        }
        text(hwnd, SEARCH, "Window 2");
        STATE.with(|s| assert_eq!(s.borrow().as_ref().unwrap().rows, vec![2]));
        assert!(unsafe { IsWindowVisible(ctl(hwnd, CARD)) }.as_bool());
        assert!(!unsafe { IsWindowVisible(ctl(hwnd, CARD + 1)) }.as_bool());
        assert!(unsafe { GetUpdateRect(hwnd, None, false) }.as_bool(), "vacated cards must repaint");
        unsafe {
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(CARD as usize)), None);
        }
        assert!(unsafe { windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(ctl(hwnd, USE)) }.as_bool());
        unsafe {
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(USE as usize)), None);
        }
        assert_eq!(window(), Some(hwnd), "a stale source must not be accepted or fall back to the desktop");
        assert!(window_text(ctl(hwnd, STATUS)).starts_with("Source changed or closed"));
        text(hwnd, SEARCH, "missing");
        assert!(!unsafe { windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(ctl(hwnd, USE)) }.as_bool());
        assert!(!unsafe { IsWindowVisible(ctl(hwnd, CARD)) }.as_bool());
        let region = unsafe { CreateRectRgn(0, 0, 0, 0) };
        assert_ne!(
            unsafe { GetWindowRgn(ctl(hwnd, WINDOWS), region) }.0,
            0,
            "pills must have an actual rounded region"
        );
        unsafe {
            let _ = DeleteObject(region.into());
        }
        assert!(pre_translate(&MSG { hwnd, message: WM_KEYDOWN, wParam: WPARAM(27), ..Default::default() }));
        assert!(window().is_none());
        assert!(unsafe { windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(owner) }.as_bool());
        open(owner, Config::default(), 96, font);
        unsafe {
            DestroyWindow(owner).unwrap();
        }
        assert!(window().is_none(), "owner exit must release every preview and close the chooser");
    }

    #[test]
    fn filtering_preserves_identity_and_separates_screens() {
        let sources = vec![
            Source::Window(capture::WindowInfo { hwnd: 11, pid: 1, title: "Match".into(), program: "game.exe".into() }),
            Source::Window(capture::WindowInfo {
                hwnd: 22,
                pid: 2,
                title: "Match".into(),
                program: "other.exe".into(),
            }),
            Source::Screen { index: 0, name: "Display".into(), width: 1920, height: 1080 },
        ];
        assert_eq!(visible_sources(&sources, false, " GAME.EXE "), vec![0]);
        assert_eq!(visible_sources(&sources, false, "Match"), vec![0, 1]);
        assert_eq!(visible_sources(&sources, true, ""), vec![2]);
        assert!(visible_sources(&sources, false, "missing").is_empty());
    }
}
