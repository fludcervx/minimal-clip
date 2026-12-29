//! Light and dark appearance for the settings window and the tray menu.
//!
//! Win32 controls have no official dark mode. Windows' own apps get one from
//! the "DarkMode_Explorer" and "DarkMode_CFD" visual style classes and two
//! undocumented uxtheme exports, which is what this uses too. Where those are
//! missing (older Windows 10) things just stay light.

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    COLOR_GRAYTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, CreateSolidBrush, GetSysColor, GetSysColorBrush, HBRUSH,
    SYS_COLOR_INDEX,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::core::{BOOL, PCSTR, PCWSTR, w};

use crate::config::Theme;

pub fn is_dark(theme: Theme) -> bool {
    match theme {
        Theme::System => !crate::util::apps_use_light_theme(),
        Theme::Light => false,
        Theme::Dark => true,
        Theme::Paper => false,
        Theme::Ink | Theme::Copper | Theme::DeepInk | Theme::PaperDark | Theme::Oxblood => true,
    }
}

/// Make popup menus (the tray menu) light or dark. Uses uxtheme's
/// SetPreferredAppMode (ordinal 135, Windows 10 1903+), as Explorer does.
pub fn set_menu_theme(dark: bool) {
    if crate::util::windows_build() < 18362 {
        return;
    }
    type SetPreferredAppMode = unsafe extern "system" fn(mode: i32) -> i32;
    type FlushMenuThemes = unsafe extern "system" fn();
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    unsafe {
        let Ok(uxtheme) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        if let Some(f) = GetProcAddress(uxtheme, PCSTR(135 as *const u8)) {
            let set: SetPreferredAppMode = core::mem::transmute(f);
            set(if dark { FORCE_DARK } else { FORCE_LIGHT });
        }
        if let Some(f) = GetProcAddress(uxtheme, PCSTR(136 as *const u8)) {
            let flush: FlushMenuThemes = core::mem::transmute(f);
            flush();
        }
    }
}

/// Colours for one window.
pub struct Palette {
    pub dark: bool,
    pub glass: core::cell::Cell<bool>,
    pub background: HBRUSH,
    /// Edit boxes and drop-down lists.
    pub field: HBRUSH,
    pub text: COLORREF,
    pub dim_text: COLORREF,
    pub background_color: COLORREF,
    pub field_color: COLORREF,
    pub accent: COLORREF,
    pub on_accent: COLORREF,
    pub tint: u8,
    pub paper: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

pub fn parse_color(value: &str) -> Option<COLORREF> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some(rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

pub fn contrasting_text(color: COLORREF) -> COLORREF {
    // Interpolated sRGB linearization avoids a math-runtime dependency in the
    // optional no-std build. Values correspond to 0,16,...,240,255.
    const LINEAR: [f64; 17] = [
        0.0, 0.00518, 0.01444, 0.02956, 0.05127, 0.08022, 0.11697, 0.16203, 0.21586, 0.27889, 0.35153, 0.43415,
        0.52712, 0.63076, 0.74540, 0.87137, 1.0,
    ];
    let channel = |shift: u32| {
        let v = ((color.0 >> shift) & 255u32) as usize;
        let index = v / 16;
        let fraction = (v % 16) as f64 / if index == 15 { 15.0 } else { 16.0 };
        LINEAR[index] + (LINEAR[index + 1] - LINEAR[index]) * fraction
    };
    let luminance = 0.2126 * channel(0) + 0.7152 * channel(8) + 0.0722 * channel(16);
    if luminance > 0.179 { rgb(0, 0, 0) } else { rgb(255, 255, 255) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ink_and_copper_preserve_custom_accents_and_tints() {
        for (theme, base, accent) in [
            (Theme::Ink, rgb(0x20, 0x21, 0x1d), rgb(0xe1, 0x76, 0x42)),
            (Theme::Copper, rgb(0x25, 0x1a, 0x15), rgb(0xc9, 0x8a, 0x60)),
            (Theme::DeepInk, rgb(0x10, 0x12, 0x0f), rgb(0xe1, 0x76, 0x42)),
            (Theme::PaperDark, rgb(0x2d, 0x2d, 0x25), rgb(0xe1, 0x76, 0x42)),
            (Theme::Oxblood, rgb(0x26, 0x0e, 0x14), rgb(0xce, 0x61, 0x5b)),
        ] {
            let mut cfg = crate::config::Config::default();
            cfg.theme = theme;
            cfg.glass_tint = 29;
            let preset = Palette::from_config(&cfg);
            assert!(preset.dark);
            assert_eq!(preset.background_color, base);
            assert_eq!(preset.accent, accent);
            assert_eq!(preset.tint, (29u32 * 255 / 100) as u8);
            cfg.accent = "#123456".into();
            let custom = Palette::from_config(&cfg);
            assert_eq!(custom.accent, parse_color("#123456").unwrap());
            assert_eq!(custom.background_color, base);
        }
    }
    #[test]
    fn colors_are_strict_and_accent_labels_choose_readable_polarity() {
        assert_eq!(parse_color("#E17642"), Some(rgb(0xe1, 0x76, 0x42)));
        for invalid in ["red", "#fff", "#FFFFFFFF", "#12🟠", "#GG0000", " #20211D"] {
            assert!(parse_color(invalid).is_none());
        }
        assert_eq!(contrasting_text(rgb(0, 0, 0)), rgb(255, 255, 255));
        assert_eq!(contrasting_text(rgb(255, 255, 255)), rgb(0, 0, 0));
    }
}

impl Palette {
    pub fn from_config(cfg: &crate::config::Config) -> Self {
        let mut p = Self::new(is_dark(cfg.theme));
        p.paper = cfg.theme == Theme::Paper;
        if p.paper {
            unsafe {
                p.background_color = rgb(0xf0, 0xed, 0xe4);
                p.field_color = rgb(0xe4, 0xe0, 0xd5);
                p.background = CreateSolidBrush(p.background_color);
                p.field = CreateSolidBrush(p.field_color);
            }
            p.text = rgb(0x20, 0x21, 0x1d);
            p.dim_text = rgb(0x59, 0x5b, 0x50);
            p.accent = rgb(0xe1, 0x76, 0x42);
        }
        if matches!(cfg.theme, Theme::Ink | Theme::Copper | Theme::DeepInk | Theme::PaperDark | Theme::Oxblood) {
            let copper = cfg.theme == Theme::Copper;
            p.background_color = if copper { rgb(0x25, 0x1a, 0x15) } else { rgb(0x20, 0x21, 0x1d) };
            p.field_color = if copper { rgb(0x2a, 0x1c, 0x16) } else { rgb(0x2d, 0x2e, 0x28) };
            p.text = if copper { rgb(0xf0, 0xe7, 0xdb) } else { rgb(0xf0, 0xed, 0xe4) };
            p.dim_text = rgb(0xc4, 0xbf, 0xae);
            p.accent = if copper { rgb(0xc9, 0x8a, 0x60) } else { rgb(0xe1, 0x76, 0x42) };
            match cfg.theme {
                Theme::DeepInk => {
                    p.background_color = rgb(0x10, 0x12, 0x0f);
                    p.field_color = rgb(0x1a, 0x1c, 0x17);
                }
                Theme::PaperDark => {
                    p.background_color = rgb(0x2d, 0x2d, 0x25);
                    p.field_color = rgb(0x37, 0x37, 0x2e);
                }
                Theme::Oxblood => {
                    p.background_color = rgb(0x26, 0x0e, 0x14);
                    p.field_color = rgb(0x29, 0x0f, 0x16);
                    p.text = rgb(0xf3, 0xe9, 0xe3);
                    p.accent = rgb(0xce, 0x61, 0x5b);
                }
                _ => {}
            }
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(p.background.into());
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(p.field.into());
                p.background = CreateSolidBrush(p.background_color);
                p.field = CreateSolidBrush(p.field_color);
            }
        }
        if let Some(accent) = parse_color(&cfg.accent) {
            p.accent = accent;
        }
        p.on_accent = contrasting_text(p.accent);
        p.tint = (cfg.glass_tint.min(100) * 255 / 100) as u8;
        p
    }
    pub fn new(dark: bool) -> Self {
        unsafe {
            if dark {
                // Windows 11's dark window and control colours.
                let (background, field) = (rgb(0x08, 0x0b, 0x10), rgb(0x11, 0x19, 0x22));
                Self {
                    dark,
                    glass: core::cell::Cell::new(false),
                    background: CreateSolidBrush(background),
                    field: CreateSolidBrush(field),
                    text: rgb(0xf5, 0xf5, 0xf2),
                    dim_text: rgb(0xb8, 0xc2, 0xcc),
                    background_color: background,
                    field_color: field,
                    accent: rgb(0x8b, 0x7c, 0xff),
                    on_accent: rgb(0x08, 0x0b, 0x10),
                    tint: 94,
                    paper: false,
                }
            } else {
                let sys = |i: SYS_COLOR_INDEX| COLORREF(GetSysColor(i));
                Self {
                    dark,
                    glass: core::cell::Cell::new(false),
                    background: GetSysColorBrush(COLOR_WINDOW),
                    field: GetSysColorBrush(COLOR_WINDOW),
                    text: sys(COLOR_WINDOWTEXT),
                    dim_text: sys(COLOR_GRAYTEXT),
                    background_color: sys(COLOR_WINDOW),
                    field_color: sys(COLOR_WINDOW),
                    accent: rgb(0x8b, 0x7c, 0xff),
                    on_accent: rgb(0x08, 0x0b, 0x10),
                    tint: 94,
                    paper: false,
                }
            }
        }
    }

    /// Light or dark title bar for a top-level window (set either way: some
    /// Windows builds darken it on their own when the system is dark).
    pub fn apply_to_window(&self, hwnd: HWND, _dpi: u32) {
        // Retain the OS's drag, snap, caption buttons and keyboard behavior,
        // while making the frame match the app instead of a gray title strip.
        unsafe {
            let corner = 2u32; // DWMWCP_ROUND
            let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(33), &corner as *const _ as _, 4);
            for (attr, color) in [(35, self.background_color), (36, self.text), (34, COLORREF(0xfffffffe))] {
                let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(attr), &color as *const _ as _, 4);
            }
        }
        let on = BOOL(self.dark as i32);
        let set = |attr: DWMWINDOWATTRIBUTE| unsafe {
            DwmSetWindowAttribute(hwnd, attr, &on as *const BOOL as _, size_of::<BOOL>() as u32)
        };
        // Builds before 20H1 used attribute 19 for the same thing.
        if set(DWMWA_USE_IMMERSIVE_DARK_MODE).is_err() {
            let _ = set(DWMWINDOWATTRIBUTE(19));
        }
        // Documented Windows 11 acrylic, not an embedded browser or a
        // composition hook. Older systems and disabled effects stay solid.
        if crate::util::windows_build() >= 22621 {
            let backdrop = if self.dark || self.paper { DWMSBT_TRANSIENTWINDOW } else { DWMSBT_NONE };
            unsafe {
                let supported = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    &backdrop as *const _ as _,
                    size_of_val(&backdrop) as u32,
                )
                .is_ok();
                self.glass.set((self.dark || self.paper) && supported);

                let _ = DwmExtendFrameIntoClientArea(
                    hwnd,
                    &windows::Win32::UI::Controls::MARGINS {
                        cxLeftWidth: if self.glass.get() { -1 } else { 0 },
                        cxRightWidth: if self.glass.get() { -1 } else { 0 },
                        cyTopHeight: if self.glass.get() { -1 } else { 0 },
                        cyBottomHeight: if self.glass.get() { -1 } else { 0 },
                    },
                );
            }
        }
    }

    /// Dark visual styles for a control: `class` is "DarkMode_Explorer" for
    /// buttons and scroll bars or "DarkMode_CFD" for edits and combo boxes.
    pub fn apply_to_control(&self, hwnd: HWND, class: PCWSTR) {
        if self.dark {
            unsafe {
                let _ = SetWindowTheme(hwnd, class, PCWSTR::null());
            }
        }
    }
}

impl Drop for Palette {
    fn drop(&mut self) {
        if self.dark || self.paper {
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(self.background.into());
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(self.field.into());
            }
        }
    }
}
