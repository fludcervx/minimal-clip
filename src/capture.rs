//! Video pipeline: desktop duplication -> GPU colour conversion/scaling ->
//! hardware encoder -> ring buffer. Runs on its own thread at a fixed frame
//! rate; if the screen hasn't changed we just re-encode the last frame.

use crate::prelude::*;

use alloc::sync::Arc;
use core::mem::ManuallyDrop;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::rt::Mutex;

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_PREFERRED_MODE, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{E_ACCESSDENIED, HMODULE, LUID, RECT};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_REGISTRY_SETTINGS, EnumDisplaySettingsW};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer, TIMER_ALL_ACCESS,
    WaitForSingleObject,
};
use windows::core::{Interface, PCWSTR, Result};

use crate::clock::{self, SECOND};
use crate::cursor::CursorOverlay;
use crate::encoder::{EncoderSettings, H264Encoder};
use crate::log;
use crate::ring::{Ring, VideoFormat};

#[derive(Clone)]
pub struct VideoConfig {
    pub monitor: usize,
    pub program: String,
    pub title: String,
    pub fps: u32,
    pub bitrate: u32,
    /// Output height, or 0 for native resolution.
    pub height: u32,
    /// Draw the mouse cursor into the video.
    pub cursor: bool,
    /// Record at the desktop size and the panel's shape when a game switches
    /// the display to another mode (see `stretched_size`).
    pub keep_stretched: bool,
}

pub struct MonitorInfo {
    pub name: String,
    pub width: u32,
    pub height: u32,
}

struct Monitor {
    adapter: IDXGIAdapter1,
    output: IDXGIOutput1,
}

fn monitors() -> Result<Vec<Monitor>> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut out = Vec::new();
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                out.push(Monitor { adapter: adapter.clone(), output: output.cast()? });
                o += 1;
            }
            a += 1;
        }
        Ok(out)
    }
}

/// Monitor list for the settings UI, in the same order `VideoConfig::monitor` indexes.
pub fn list_monitors() -> Vec<MonitorInfo> {
    let Ok(list) = monitors() else { return Vec::new() };
    list.iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let desc = unsafe { m.output.GetDesc().ok()? };
            let r = desc.DesktopCoordinates;
            let primary = r.left == 0 && r.top == 0;
            Some(MonitorInfo {
                name: format!(
                    "Screen {}{}{} · position {}, {}",
                    i + 1,
                    if primary { " (primary)" } else { "" },
                    monitor_model(&desc.DeviceName).map(|name| format!(" — {name}")).unwrap_or_default(),
                    r.left,
                    r.top
                ),
                width: (r.right - r.left) as u32,
                height: (r.bottom - r.top) as u32,
            })
        })
        .collect()
}

/// Friendly monitor model from Windows display configuration. Optional UI metadata only.
fn monitor_model(gdi_name: &[u16; 32]) -> Option<String> {
    unsafe {
        let (mut pc, mut mc) = (0u32, 0u32);
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut pc, &mut mc).ok().ok()?;
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); pc as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mc as usize];
        QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut pc, paths.as_mut_ptr(), &mut mc, modes.as_mut_ptr(), None)
            .ok()
            .ok()?;
        for path in &paths[..pc as usize] {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 || &source.viewGdiDeviceName != gdi_name {
                continue;
            }
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut target.header) != 0 {
                continue;
            }
            let len = target
                .monitorFriendlyDeviceName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(target.monitorFriendlyDeviceName.len());
            let name = String::from_utf16_lossy(&target.monitorFriendlyDeviceName[..len]);
            if !name.is_empty() {
                return Some(name);
            }
        }
        None
    }
}

/// The size the screen's panel natively runs at, which is what a stretched
/// resolution fills. `gdi_name` is the output's device name (\\.\DISPLAY1).
fn panel_size(gdi_name: &[u16; 32]) -> Option<(u32, u32)> {
    unsafe {
        let (mut path_count, mut mode_count) = (0u32, 0u32);
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count).ok().ok()?;
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        )
        .ok()
        .ok()?;
        for path in &paths[..path_count as usize] {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 || source.viewGdiDeviceName != *gdi_name {
                continue;
            }
            let mut preferred = DISPLAYCONFIG_TARGET_PREFERRED_MODE {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE,
                    size: size_of::<DISPLAYCONFIG_TARGET_PREFERRED_MODE>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut preferred.header) != 0 || preferred.width == 0 || preferred.height == 0 {
                return None;
            }
            return Some((preferred.width, preferred.height));
        }
        None
    }
}

/// The resolution set in Windows' display settings. Fullscreen games change
/// the mode only temporarily, so this stays at the desktop resolution.
fn desktop_size(gdi_name: &[u16; 32]) -> Option<(u32, u32)> {
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    let ok = unsafe { EnumDisplaySettingsW(PCWSTR(gdi_name.as_ptr()), ENUM_REGISTRY_SETTINGS, &mut mode) };
    (ok.as_bool() && mode.dmPelsWidth > 0 && mode.dmPelsHeight > 0).then_some((mode.dmPelsWidth, mode.dmPelsHeight))
}

/// What the screen looks like to the player while a game runs at another
/// resolution, like 1280x960 "stretched" on a 1920x1080 monitor: the desktop's
/// height with the panel's shape. Recording at this size also keeps the
/// format, and so the replay buffer, unchanged when games switch modes.
/// None when it's no different from the captured size, or for rotated screens.
fn stretched_size(output: &IDXGIOutput1, src: (u32, u32)) -> Option<(u32, u32)> {
    let name = unsafe { output.GetDesc().ok()? }.DeviceName;
    let desktop = desktop_size(&name).unwrap_or(src);
    stretch(src, desktop, panel_size(&name).unwrap_or(desktop))
}

fn stretch(src: (u32, u32), (desk_w, desk_h): (u32, u32), (panel_w, panel_h): (u32, u32)) -> Option<(u32, u32)> {
    let landscape = |w: u32, h: u32| w >= h;
    if landscape(panel_w, panel_h) != landscape(desk_w, desk_h) || landscape(src.0, src.1) != landscape(desk_w, desk_h)
    {
        return None;
    }
    let size = ((desk_h as u64 * panel_w as u64 / panel_h as u64) as u32, desk_h);
    (size != src).then_some(size)
}

/// NV12 needs even dimensions, and encoders like multiples of 2 at minimum.
fn even(v: u32) -> u32 {
    v & !1
}

pub fn output_size(src_w: u32, src_h: u32, target_h: u32) -> (u32, u32) {
    if target_h == 0 || target_h >= src_h {
        return (even(src_w), even(src_h));
    }
    let w = (src_w as u64 * target_h as u64 / src_h as u64) as u32;
    (even(w), even(target_h))
}

struct Converter {
    video_context: ID3D11VideoContext,
    processor: ID3D11VideoProcessor,
    input_views: Vec<ID3D11VideoProcessorInputView>,
    output_views: Vec<ID3D11VideoProcessorOutputView>,
}

impl Converter {
    fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        inputs: &[&ID3D11Texture2D],
        (in_w, in_h): (u32, u32),
        outputs: &[ID3D11Texture2D],
        (out_w, out_h): (u32, u32),
        fps: u32,
    ) -> Result<Self> {
        unsafe {
            let video_device: ID3D11VideoDevice = device.cast()?;
            let video_context: ID3D11VideoContext = context.cast()?;
            let rate = DXGI_RATIONAL { Numerator: fps, Denominator: 1 };
            let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: rate,
                InputWidth: in_w,
                InputHeight: in_h,
                OutputFrameRate: rate,
                OutputWidth: out_w,
                OutputHeight: out_h,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
            };
            let enumerator = video_device.CreateVideoProcessorEnumerator(&desc)?;
            let processor = video_device.CreateVideoProcessor(&enumerator, 0)?;

            let in_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                FourCC: 0,
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: 0 },
                },
            };
            let mut input_views = Vec::new();
            for &t in inputs {
                let mut v = None;
                video_device.CreateVideoProcessorInputView(t, &enumerator, &in_desc, Some(&mut v))?;
                input_views.push(v.unwrap());
            }

            let out_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 } },
            };
            let mut output_views = Vec::new();
            for t in outputs {
                let mut v = None;
                video_device.CreateVideoProcessorOutputView(t, &enumerator, &out_desc, Some(&mut v))?;
                output_views.push(v.unwrap());
            }

            let src = RECT { left: 0, top: 0, right: in_w as i32, bottom: in_h as i32 };
            let dst = RECT { left: 0, top: 0, right: out_w as i32, bottom: out_h as i32 };
            video_context.VideoProcessorSetStreamFrameFormat(&processor, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            video_context.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&src));
            video_context.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&dst));
            video_context.VideoProcessorSetOutputTargetRect(&processor, true, Some(&dst));
            video_context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            if let Ok(ctx1) = video_context.cast::<ID3D11VideoContext1>() {
                ctx1.VideoProcessorSetStreamColorSpace1(&processor, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
                ctx1.VideoProcessorSetOutputColorSpace1(&processor, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
            }

            Ok(Self { video_context, processor, input_views, output_views })
        }
    }

    fn convert(&self, input: usize, output: usize) -> Result<()> {
        unsafe {
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(Some(self.input_views[input].clone())),
                ..Default::default()
            };
            let r = self.video_context.VideoProcessorBlt(
                &self.processor,
                &self.output_views[output],
                0,
                core::slice::from_ref(&stream),
            );
            ManuallyDrop::drop(&mut stream.pInputSurface);
            r
        }
    }
}

fn texture(
    device: &ID3D11Device,
    w: u32,
    h: u32,
    format: DXGI_FORMAT,
    bind: D3D11_BIND_FLAG,
) -> Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let mut t = None;
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut t))? };
    Ok(t.unwrap())
}

fn duplicate(output: &IDXGIOutput1, device: &ID3D11Device) -> Result<IDXGIOutputDuplication> {
    unsafe {
        // DuplicateOutput1 is the modern path (needs per-monitor DPI awareness);
        // fall back to the old one if it isn't available.
        if let Ok(o5) = output.cast::<IDXGIOutput5>() {
            if let Ok(d) = o5.DuplicateOutput1(device, 0, &[DXGI_FORMAT_B8G8R8A8_UNORM]) {
                return Ok(d);
            }
        }
        output.DuplicateOutput(device)
    }
}

/// Small pool of encoder input surfaces so the encoder can hold on to a few
/// frames while we keep converting new ones.
const POOL: usize = 8;

/// Thread entry point. Restarts the session on errors until `stop` is set.
pub fn run(
    cfg: VideoConfig,
    ring: Arc<Mutex<Ring>>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<String>>,
    target_pid: Arc<AtomicU32>,
    health: Arc<Mutex<crate::capture_health::Health>>,
) {
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        let _ = windows::Win32::System::Threading::SetThreadPriority(
            windows::Win32::System::Threading::GetCurrentThread(),
            windows::Win32::System::Threading::THREAD_PRIORITY_HIGHEST,
        );
    }
    while !stop.load(Ordering::Relaxed) {
        target_pid.store(0, Ordering::Release);
        if !cfg.program.is_empty()
            && !list_windows().iter().any(|w| {
                w.program.eq_ignore_ascii_case(&cfg.program)
                    && (cfg.title.is_empty() || w.title == cfg.title)
                    && !unsafe {
                        windows::Win32::UI::WindowsAndMessaging::IsIconic(windows::Win32::Foundation::HWND(w.hwnd as _))
                    }
                    .as_bool()
            })
        {
            health.lock().phase = crate::capture_health::Phase::Waiting;
            *status.lock() = "Waiting for the selected app · open/restore it or choose another source".into();
            for _ in 0..10 {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                crate::rt::thread::sleep_ms(100);
            }
            continue;
        }
        health.lock().begin_attempt();
        *status.lock() = "Starting capture...".into();
        match session(&cfg, &ring, &stop, &status, &target_pid, &health) {
            Ok(Session::Stopped) => break,
            // A game switched resolution: start over right away, so the
            // buffer barely misses a beat.
            Ok(Session::ModeChanged) => log!("video: display mode changed, restarting"),
            Err(e) => {
                target_pid.store(0, Ordering::Release);
                log!("video: session ended: {e}");
                let delay = health.lock().recover(clock::now(), e.code() == E_ACCESSDENIED);
                *status.lock() = format!("Reconnecting in {delay}s · {}", e.message());
                // Short stop-aware waits; manual Stop/Exit always win.
                for _ in 0..delay * 10 {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    crate::rt::thread::sleep_ms(100);
                }
            }
        }
    }
    target_pid.store(0, Ordering::Release);
    health.lock().stop();
}

/// A visible top-level application window. HWND is never persisted.
#[derive(Clone)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub program: String,
}
pub fn list_windows() -> Vec<WindowInfo> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> windows::core::BOOL {
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || GetWindow(hwnd, GW_OWNER).is_ok_and(|w| !w.is_invalid()) {
                return true.into();
            }
            let title = crate::util::window_text(hwnd);
            if title.is_empty() {
                return true.into();
            }
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            #[cfg(not(test))]
            if pid == windows::Win32::System::Threading::GetCurrentProcessId() {
                return true.into();
            }
            let list = &mut *(data.0 as *mut Vec<(isize, u32, String)>);
            list.push((hwnd.0 as isize, pid, title));
            true.into()
        }
    }
    let mut raw: Vec<(isize, u32, String)> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut raw as *mut _ as isize));
    }
    let processes = crate::util::processes();
    raw.into_iter()
        .filter_map(|(hwnd, pid, title)| {
            let process = processes.iter().find(|p| p.pid == pid)?;
            Some(WindowInfo { hwnd, pid, title, program: process.exe.clone() })
        })
        .collect()
}

struct WindowCapture {
    pool: windows::Graphics::Capture::Direct3D11CaptureFramePool,
    session: windows::Graphics::Capture::GraphicsCaptureSession,
    target: WindowInfo,
    size: windows::Graphics::SizeInt32,
}
impl WindowCapture {
    fn new(device: &ID3D11Device, cfg: &VideoConfig) -> Result<Self> {
        use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
        use windows::Win32::System::WinRT::{
            Direct3D11::CreateDirect3D11DeviceFromDXGIDevice, Graphics::Capture::IGraphicsCaptureItemInterop,
        };
        let target = list_windows()
            .into_iter()
            .find(|w| w.program.eq_ignore_ascii_case(&cfg.program) && (cfg.title.is_empty() || w.title == cfg.title))
            .ok_or_else(|| {
                windows::core::Error::new(
                    E_ACCESSDENIED,
                    "Selected window unavailable; no desktop fallback. Audio remains independently selected.",
                )
            })?;
        let factory: IGraphicsCaptureItemInterop =
            windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem =
            unsafe { factory.CreateForWindow(windows::Win32::Foundation::HWND(target.hwnd as _))? };
        let size = item.Size()?;
        if size.Width < 2 || size.Height < 2 {
            return Err(windows::core::Error::new(E_ACCESSDENIED, "Selected window has no capturable area"));
        }
        let dxgi: IDXGIDevice = device.cast()?;
        let winrt_device: windows::Graphics::DirectX::Direct3D11::IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_device,
            windows::Graphics::DirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        // Windows keeps its capture border; do not request borderless permissions.
        let _ = session.SetIsCursorCaptureEnabled(cfg.cursor);
        session.StartCapture()?;
        Ok(Self { pool, session, target, size })
    }
    fn copy_frame(&self, context: &ID3D11DeviceContext, destination: &ID3D11Texture2D) -> Result<bool> {
        use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
        use windows::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let hwnd = windows::Win32::Foundation::HWND(self.target.hwnd as _);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if !IsWindow(Some(hwnd)).as_bool()
                || pid != self.target.pid
                || IsIconic(hwnd).as_bool()
                || !IsWindowVisible(hwnd).as_bool()
            {
                return Err(windows::core::Error::new(
                    E_ACCESSDENIED,
                    "Selected window closed, hidden or minimized; video paused. Audio selection is independent.",
                ));
            }
        }
        let Ok(frame) = self.pool.TryGetNextFrame() else { return Ok(false) };
        let size = frame.ContentSize()?;
        if size != self.size {
            let _ = frame.Close();
            return Err(windows::core::Error::new(E_ACCESSDENIED, "Window resized; restarting capture"));
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
        unsafe {
            context.CopyResource(destination, &texture);
        }
        frame.Close()?;
        Ok(true)
    }
}
impl Drop for WindowCapture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

enum Session {
    Stopped,
    ModeChanged,
}

fn session(
    cfg: &VideoConfig,
    ring: &Mutex<Ring>,
    stop: &AtomicBool,
    status: &Mutex<String>,
    target_pid: &AtomicU32,
    health: &Mutex<crate::capture_health::Health>,
) -> Result<Session> {
    let mut list = monitors()?;
    if list.is_empty() {
        return Err(windows::core::Error::new(E_ACCESSDENIED, "no monitors found"));
    }
    if cfg.program.is_empty() && cfg.monitor >= list.len() {
        return Err(windows::core::Error::new(
            E_ACCESSDENIED,
            "Selected display unavailable; choose a display in Capture.",
        ));
    }
    let Monitor { adapter, output } = list.swap_remove(if cfg.program.is_empty() { cfg.monitor } else { 0 });
    let adapter_luid: LUID = unsafe { adapter.GetDesc1()?.AdapterLuid };

    let mut device = None;
    let mut context = None;
    unsafe {
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    let device = device.unwrap();
    let context = context.unwrap();
    unsafe {
        // The encoder MFT uses this device from its own threads.
        let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        // Ask for GPU priority so heavy games don't starve capture. Best effort.
        let _ = device.cast::<IDXGIDevice>()?.SetGPUThreadPriority(7);
    }

    let window = if cfg.program.is_empty() { None } else { Some(WindowCapture::new(&device, cfg)?) };
    let mut dupl = if window.is_some() { None } else { Some(duplicate(&output, &device)?) };
    let (src_w, src_h) = if let Some(w) = &window {
        (w.size.Width as u32, w.size.Height as u32)
    } else {
        let ddesc = unsafe { dupl.as_ref().unwrap().GetDesc() };
        (ddesc.ModeDesc.Width, ddesc.ModeDesc.Height)
    };
    let stretched = if cfg.keep_stretched && window.is_none() { stretched_size(&output, (src_w, src_h)) } else { None };
    let (base_w, base_h) = stretched.unwrap_or((src_w, src_h));
    let (out_w, out_h) = output_size(base_w, base_h, cfg.height);
    if stretched.is_some() {
        log!("video: the screen runs at {src_w}x{src_h}, recording it stretched to {base_w}x{base_h}");
    }

    let frame = texture(
        &device,
        src_w,
        src_h,
        DXGI_FORMAT_B8G8R8A8_UNORM,
        D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE,
    )?;
    // The cursor is drawn onto a copy of the frame, never the frame itself:
    // otherwise a cursor moving over an unchanged screen would leave a trail.
    let composed = texture(
        &device,
        src_w,
        src_h,
        DXGI_FORMAT_B8G8R8A8_UNORM,
        D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE,
    )?;
    let mut cursor = if cfg.cursor && window.is_none() {
        CursorOverlay::new(&device, &composed).map_err(|e| log!("video: can't draw the cursor: {e}")).ok()
    } else {
        None
    };
    let pool: Vec<ID3D11Texture2D> = (0..POOL)
        .map(|_| {
            texture(&device, out_w, out_h, DXGI_FORMAT_NV12, D3D11_BIND_RENDER_TARGET | D3D11_BIND_VIDEO_ENCODER)
                .or_else(|_| texture(&device, out_w, out_h, DXGI_FORMAT_NV12, D3D11_BIND_RENDER_TARGET))
        })
        .collect::<Result<_>>()?;
    let converter =
        Converter::new(&device, &context, &[&frame, &composed], (src_w, src_h), &pool, (out_w, out_h), cfg.fps)?;

    let settings = EncoderSettings { width: out_w, height: out_h, fps: cfg.fps, bitrate: cfg.bitrate };
    let mut encoder = H264Encoder::new(&device, adapter_luid, &settings)?;

    ring.lock().set_format(VideoFormat {
        width: out_w,
        height: out_h,
        fps: cfg.fps,
        seq_header: encoder.sequence_header().unwrap_or_default(),
    });
    log!("video: capturing {src_w}x{src_h} -> {out_w}x{out_h} @ {} fps, {} kbps", cfg.fps, cfg.bitrate / 1000);
    *status.lock() = format!("Recording {out_h}p{} with {}", cfg.fps, encoder.name);

    let timer =
        unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)? };
    struct TimerGuard(windows::Win32::Foundation::HANDLE);
    impl Drop for TimerGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
    let _timer_guard = TimerGuard(timer);
    let interval = SECOND as f64 / cfg.fps as f64;
    let start = clock::now();
    let mut tick: i64 = 0;
    let mut next_surface = 0;
    let mut have_frame = false;
    let mut dropped = 0u64;
    // A frame that was due while the encoder was busy, waiting to go in.
    let mut pending: Option<i64> = None;
    let mut last_dupl_attempt = 0i64;

    let mut on_packet = |p| {
        ring.lock().push_video(p);
        health.lock().encoded(clock::now());
    };
    let mut on_seq = |s| ring.lock().update_seq_header(s);

    while !stop.load(Ordering::Relaxed) {
        // 1. Grab the newest desktop image if there is one.
        if let Some(w) = &window {
            if w.copy_frame(&context, &frame)? {
                target_pid.store(w.target.pid, Ordering::Release);
                have_frame = true;
                health.lock().source(clock::now());
            }
        } else if let Some(d) = dupl.as_ref() {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource = None;
            match unsafe { d.AcquireNextFrame(0, &mut info, &mut resource) } {
                Ok(()) => {
                    if info.LastPresentTime != 0 {
                        if let Some(tex) = resource.and_then(|r| r.cast::<ID3D11Texture2D>().ok()) {
                            unsafe { context.CopyResource(&frame, &tex) };
                            have_frame = true;
                            health.lock().source(clock::now());
                        }
                    }
                    if let Some(c) = cursor.as_mut() {
                        if let Err(e) = c.update(&device, d, &info) {
                            log!("video: cursor update failed: {e}");
                        }
                    }
                    unsafe { d.ReleaseFrame()? };
                }
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
                Err(e) if e.code() == DXGI_ERROR_ACCESS_LOST || e.code() == DXGI_ERROR_INVALID_CALL => {
                    // Fullscreen switch, UAC prompt, resolution change... keep
                    // encoding the last frame and try to reattach.
                    log!("video: duplication lost ({e}), reattaching");
                    dupl = None;
                    if let Some(c) = cursor.as_mut() {
                        c.reset();
                    }
                }
                Err(e) => return Err(e),
            }
        } else if clock::now() - last_dupl_attempt > SECOND / 4 {
            last_dupl_attempt = clock::now();
            if let Ok(d) = duplicate(&output, &device) {
                let desc = unsafe { d.GetDesc() };
                if (desc.ModeDesc.Width, desc.ModeDesc.Height) != (src_w, src_h) {
                    // Resolution changed: start over with a fresh pipeline.
                    return Ok(Session::ModeChanged);
                }
                dupl = Some(d);
            }
        }

        // 2. Feed the encoder.
        let mut encode = |encoder: &mut H264Encoder, pts: i64| -> Result<()> {
            let input = match cursor.as_ref().filter(|c| c.visible()) {
                Some(c) => {
                    unsafe { context.CopyResource(&composed, &frame) };
                    c.draw(&context);
                    1
                }
                None => 0,
            };
            converter.convert(input, next_surface)?;
            encoder.submit(&pool[next_surface], pts, interval as i64)?;
            next_surface = (next_surface + 1) % POOL;
            Ok(())
        };
        encoder.poll(&mut on_packet, &mut on_seq)?;
        let pts = start + (tick as f64 * interval) as i64;
        if have_frame {
            if pending.take().is_some() {
                // The encoder never got to the last one.
                dropped += 1;
                health.lock().dropped_frames = dropped;
                if dropped.is_power_of_two() {
                    log!("video: encoder busy, dropped {dropped} frames so far");
                }
            }
            if encoder.wants_input() {
                encode(&mut encoder, pts)?;
            } else {
                pending = Some(pts);
            }
        }
        encoder.poll(&mut on_packet, &mut on_seq)?;

        if health.lock().encoder_stalled(clock::now()) {
            return Err(windows::core::Error::new(
                windows::Win32::Foundation::E_FAIL,
                "Encoder stopped producing video; restarting capture",
            ));
        }

        // 3. Sleep until the next frame is due. If we fell behind (system hitch),
        // skip ahead instead of trying to catch up with a burst of frames.
        tick += 1;
        let now = clock::now();
        let behind = ((now - start) as f64 / interval) as i64;
        if behind > tick + 2 {
            tick = behind + 1;
        }
        let due = start + (tick as f64 * interval) as i64;
        loop {
            // At high frame rates the encoder often asks for the next frame
            // just after it was due, so keep checking until the next one.
            if pending.is_some() {
                encoder.poll(&mut on_packet, &mut on_seq)?;
                if encoder.wants_input() {
                    encode(&mut encoder, pending.take().unwrap())?;
                    encoder.poll(&mut on_packet, &mut on_seq)?;
                }
            }
            let wait = due - clock::now();
            if wait <= 0 {
                break;
            }
            let step = if pending.is_some() { wait.min(SECOND / 2000) } else { wait };
            unsafe {
                // Negative = relative time in 100ns units.
                SetWaitableTimer(timer, &-step, 0, None, None, false)?;
                WaitForSingleObject(timer, INFINITE);
            }
        }
    }
    target_pid.store(0, Ordering::Release);
    log!("video: loop exited, releasing encoder");
    drop(encoder);
    log!("video: encoder released");
    Ok(Session::Stopped)
}

#[cfg(test)]
#[path = "capture_background_test.rs"]
mod background_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "waits for an unavailable source without creating a capture device; checks stop responsiveness"]
    fn stop_cancels_recovery_without_resuming() {
        let ring = Arc::new(Mutex::new(Ring::new(30)));
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(String::new()));
        let pid = Arc::new(AtomicU32::new(0));
        let health = Arc::new(Mutex::new(crate::capture_health::Health::default()));
        let cfg = VideoConfig {
            monitor: 0,
            program: "minimal-clip-nonexistent-recovery-test.exe".into(),
            title: "unavailable fixture".into(),
            fps: 30,
            bitrate: 1_000_000,
            height: 720,
            cursor: false,
            keep_stretched: false,
        };
        let worker = {
            let (r, s, text, p, h) = (ring.clone(), stop.clone(), status.clone(), pid.clone(), health.clone());
            std::thread::spawn(move || run(cfg, r, s, text, p, h))
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while health.lock().phase != crate::capture_health::Phase::Waiting {
            if std::time::Instant::now() >= deadline {
                stop.store(true, Ordering::Relaxed);
                worker.join().unwrap();
                panic!("Waiting not reached: {}", *status.lock());
            }
            crate::rt::thread::sleep_ms(20);
        }
        let waiting = status.lock().clone();
        crate::rt::thread::sleep_ms(1200);
        assert_eq!(*status.lock(), waiting, "waiting must not flicker through reconnect attempts");
        assert_eq!(health.lock().phase, crate::capture_health::Phase::Waiting);
        stop.store(true, Ordering::Relaxed);
        let stopped = std::time::Instant::now();
        worker.join().unwrap();
        assert!(stopped.elapsed() < std::time::Duration::from_secs(1));
        assert_eq!(health.lock().phase, crate::capture_health::Phase::Stopped);
        assert_eq!(pid.load(Ordering::Acquire), 0);
        assert_eq!(ring.lock().bytes(), 0, "Unavailable window must never become desktop capture");
    }

    #[test]
    #[ignore = "opens a disposable native fixture and records its window, then minimizes and closes it"]
    fn window_capture_has_no_desktop_fallback() {
        use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFStartup};
        use windows::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
        }
        let title = format!("Minimal Clip disposable capture test {}", unsafe {
            windows::Win32::System::Threading::GetCurrentProcessId()
        });
        let wide = crate::util::wide(&title);
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                windows::core::w!("STATIC"),
                PCWSTR(wide.as_ptr()),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                80,
                80,
                480,
                320,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        };
        struct Fixture(windows::Win32::Foundation::HWND);
        impl Drop for Fixture {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        let _fixture = Fixture(hwnd);
        let target = list_windows().into_iter().find(|w| w.title == title).expect("fixture enumerated");
        let mut cfg = crate::config::Config::default();
        cfg.capture_program = target.program;
        cfg.capture_title = title;
        cfg.system_audio = false;
        cfg.microphone = false;
        cfg.capture_cursor = false;
        cfg.fps = 30;
        let ring = Arc::new(Mutex::new(Ring::new(30)));
        let pipeline = crate::pipeline::Pipeline::start(&cfg, ring.clone());
        let mut message = MSG::default();
        for _ in 0..120 {
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            if ring.lock().seconds() >= 2 {
                break;
            }
            crate::rt::thread::sleep_ms(100);
        }
        assert!(ring.lock().seconds() >= 2, "window video must arrive: {}", pipeline.status());
        let clip = ring.lock().snapshot(2).unwrap();
        assert!(clip.format.width <= 480 && clip.format.height <= 320, "must capture fixture, not desktop");
        if let Ok(folder) = std::env::var("MINIMAL_CLIP_TEST_OUTPUT") {
            crate::rt::fs::create_dir_all(&folder).unwrap();
            crate::mux::write_mp4(&crate::rt::path::join(&folder, "window-capture.mp4"), &clip).unwrap();
        }
        unsafe {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        }
        crate::rt::thread::sleep_ms(500);
        let bytes = ring.lock().bytes();
        crate::rt::thread::sleep_ms(2300);
        assert_eq!(ring.lock().bytes(), bytes, "minimizing must not switch to desktop");
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        for _ in 0..80 {
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
            if ring.lock().bytes() > bytes {
                break;
            }
            crate::rt::thread::sleep_ms(100);
        }
        assert!(ring.lock().bytes() > bytes, "restoring the same target must resume window capture");
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        crate::rt::thread::sleep_ms(500);
        let bytes = ring.lock().bytes();
        crate::rt::thread::sleep_ms(2300);
        assert_eq!(ring.lock().bytes(), bytes, "closed target must not switch to desktop");
        drop(pipeline);
        let changed_title = crate::util::wide("Minimal Clip replacement program window");
        let replacement = unsafe {
            CreateWindowExW(
                Default::default(),
                windows::core::w!("STATIC"),
                PCWSTR(changed_title.as_ptr()),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                80,
                80,
                400,
                260,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        };
        let _replacement = Fixture(replacement);
        cfg.capture_title.clear();
        let program_ring = Arc::new(Mutex::new(Ring::new(30)));
        let program_pipeline = crate::pipeline::Pipeline::start(&cfg, program_ring.clone());
        for _ in 0..120 {
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
            if program_ring.lock().seconds() >= 2 {
                break;
            }
            crate::rt::thread::sleep_ms(100);
        }
        let program_clip = program_ring
            .lock()
            .snapshot(2)
            .expect("program mode must find the replacement window despite its different title");
        assert!(program_clip.format.width <= 400 && program_clip.format.height <= 260);
        if let Ok(folder) = std::env::var("MINIMAL_CLIP_TEST_OUTPUT") {
            crate::mux::write_mp4(&crate::rt::path::join(&folder, "program-capture.mp4"), &program_clip).unwrap();
        }
        drop(program_pipeline);
    }

    #[test]
    fn stretches_game_resolutions_to_the_screen() {
        let hd = (1920, 1080);
        // Nothing to do at the desktop resolution.
        assert_eq!(stretch(hd, hd, hd), None);
        // A game switched a 1080p screen to 4:3: record what the player sees.
        assert_eq!(stretch((1280, 960), hd, hd), Some(hd));
        // Same shape but smaller: still recorded at the desktop size, so the
        // replay buffer survives the switch.
        assert_eq!(stretch((1280, 720), hd, hd), Some(hd));
        // The desktop itself set to stretched 4:3 on a 16:9 panel.
        assert_eq!(stretch((1280, 960), (1280, 960), hd), Some((1706, 960)));
        // Rotated screens are left alone.
        assert_eq!(stretch((1080, 1920), (1080, 1920), hd), None);
    }
}
