//! Silent disposable live window for recorder UI acceptance checks.
//! Run: cargo run --example motion_source --locked
//! It never reads the desktop and closes itself after five minutes.
#![windows_subsystem = "windows"]

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};
#[path = "support/tone.rs"]
mod tone;

unsafe extern "system" fn source_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TIMER => {
                let frame = GetWindowLongPtrW(hwnd, GWLP_USERDATA) + 1;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, frame);
                let _ = InvalidateRect(Some(hwnd), None, false);
                if frame >= 3000 {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut bounds = RECT::default();
                let _ = GetClientRect(hwnd, &mut bounds);
                let frame = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
                let base = CreateSolidBrush(COLORREF(if frame / 3 % 2 == 0 { 0x002b2890 } else { 0x00905a20 }));
                FillRect(dc, &bounds, base);
                let _ = DeleteObject(base.into());
                let x = (frame * 7 % (bounds.right - 60).max(1) as isize) as i32;
                let bar = CreateSolidBrush(COLORREF(0x00e4edf0));
                FillRect(dc, &RECT { left: x, top: 60, right: x + 50, bottom: 150 }, bar);
                let _ = DeleteObject(bar.into());
                let label = format!("Disposable live source · frame {frame}");
                let mut text: Vec<u16> = label.encode_utf16().collect();
                SetTextColor(dc, COLORREF(0x00ffffff));
                SetBkMode(dc, TRANSPARENT);
                DrawTextW(
                    dc,
                    &mut text,
                    &mut RECT { left: 16, top: 180, right: bounds.right - 16, bottom: 240 },
                    DT_SINGLELINE | DT_NOPREFIX,
                );
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
fn main() -> Result<()> {
    let _tone = std::env::args().any(|a| a == "--tone").then(|| tone::Tone::start(440.0));
    unsafe {
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(source_proc),
            hInstance: instance.into(),
            lpszClassName: w!("MinimalClipLiveSaveFixture"),
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE,
            w!("MinimalClipLiveSaveFixture"),
            w!("Minimal Clip live-save fixture"),
            WS_OVERLAPPEDWINDOW,
            60,
            60,
            480,
            320,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        SetTimer(Some(hwnd), 1, 100, None);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}
