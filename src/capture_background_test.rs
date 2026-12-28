//! Opt-in motion validation, not just a check that duplicated frames encode.
use super::*;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

unsafe extern "system" fn paint(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_PAINT {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let frame = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            let color = if frame % 2 == 0 { 0x002020e0 } else { 0x00e02020 };
            let brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(color));
            FillRect(dc, &rc, brush);
            let _ = DeleteObject(brush.into());
            let _ = EndPaint(hwnd, &ps);
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn animate(hwnd: HWND, seconds: u64) {
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < seconds {
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (start.elapsed().as_millis() / 200) as isize);
            let _ = InvalidateRect(Some(hwnd), None, false);
            let _ = UpdateWindow(hwnd);
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        crate::rt::thread::sleep_ms(15);
    }
}

#[test]
#[ignore = "opens animated source and covering window; checks decoded motion while unfocused and saving"]
fn covered_window_keeps_motion_while_saving_and_recording() {
    let folder = std::env::var("MINIMAL_CLIP_TEST_OUTPUT").expect("set isolated test output folder");
    crate::rt::fs::create_dir_all(&folder).unwrap();
    unsafe {
        windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED)
            .ok()
            .unwrap();
        MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
        let class =
            WNDCLASSW { lpfnWndProc: Some(paint), lpszClassName: w!("MinimalClipMotionFixture"), ..Default::default() };
        assert_ne!(RegisterClassW(&class), 0);
    }
    let title = format!("Minimal Clip motion test {}", std::process::id());
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("MinimalClipMotionFixture"),
            PCWSTR(crate::util::wide(&title).as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            100,
            100,
            480,
            320,
            None,
            None,
            None,
            None,
        )
        .unwrap()
    };
    struct Windows(Vec<HWND>);
    impl Drop for Windows {
        fn drop(&mut self) {
            for h in &self.0 {
                unsafe {
                    let _ = DestroyWindow(*h);
                }
            }
        }
    }
    let mut fixture = Windows(vec![hwnd]);
    let target = list_windows().into_iter().find(|w| w.title == title).unwrap();
    let mut cfg = crate::config::Config::default();
    cfg.capture_program = target.program;
    cfg.capture_title = title;
    cfg.system_audio = false;
    cfg.microphone = false;
    cfg.capture_cursor = false;
    cfg.fps = 30;
    let ring = Arc::new(Mutex::new(Ring::new(30)));
    let pipeline = crate::pipeline::Pipeline::start(&cfg, ring.clone());
    animate(hwnd, 4);
    assert!(ring.lock().seconds() >= 2, "{}", pipeline.status());
    let record_path = crate::rt::path::join(&folder, "background-session.mp4");
    let mut recording = crate::record::Recording::try_start(ring.clone(), record_path.clone(), |_| {}).unwrap();
    let cover = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("Disposable cover — source must keep animating"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            70,
            70,
            600,
            440,
            None,
            None,
            None,
            None,
        )
        .unwrap()
    };
    fixture.0.push(cover);
    unsafe {
        let _ = SetWindowPos(cover, Some(HWND_TOP), 70, 70, 600, 440, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(cover);
    }
    // Windows may reject a background process's foreground request. The
    // approved desktop test can activate the returned fixture normally.
    let activation_deadline = std::time::Instant::now() + std::time::Duration::from_secs(45);
    while unsafe { GetForegroundWindow() } != cover {
        assert!(std::time::Instant::now() < activation_deadline, "Activate disposable cover to run focus test");
        animate(hwnd, 1);
    }
    let covered_start = clock::now();
    animate(hwnd, 3);
    let save_clip = ring.lock().snapshot(2).unwrap();
    let save_path = crate::rt::path::join(&folder, "background-replay.mp4");
    let save = std::thread::spawn(move || crate::mux::write_mp4(&save_path, &save_clip).unwrap());
    animate(hwnd, 3);
    save.join().unwrap();
    assert_eq!(unsafe { GetForegroundWindow() }, cover, "Capture/save must not steal focus");
    let covered_end = clock::now();
    let clip = ring.lock().snapshot(30).unwrap();
    let covered: Vec<_> = clip.video.iter().filter(|p| p.pts >= covered_start && p.pts <= covered_end).collect();
    assert!(covered.len() >= 150, "Too few encoded frames while covered: {}", covered.len());
    let max_gap = covered.windows(2).map(|p| p[1].pts - p[0].pts).max().unwrap();
    assert!(max_gap < SECOND / 5, "Encoder gap while covered: {} ms", max_gap / 10_000);
    recording.stop();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let saved = loop {
        if let Some(result) = recording.poll() {
            break result.unwrap();
        }
        assert!(std::time::Instant::now() < deadline, "Recording did not finish");
        animate(hwnd, 1);
    };
    assert!(!saved.cut_short, "Covering source must not end session recording");
    drop(recording);
    drop(pipeline);
    let full_path = crate::rt::path::join(&folder, "background-full.mp4");
    crate::mux::write_mp4(&full_path, &clip).unwrap();
    // Decode actual colors: a stream of repeated stale frames must fail even
    // if encoded timestamps and packet counts look perfect.
    let transitions = decoded_transitions(
        &full_path,
        covered_start - clip.video[0].pts + SECOND / 2,
        covered_end - clip.video[0].pts - SECOND / 2,
    );
    assert!(transitions >= 15, "Covered source froze: only {transitions} decoded color transitions");
    println!(
        "Covered/unfocused for ~6 s: {} packets; max gap {} ms; {transitions} decoded motion transitions; replay + session saved; foreground preserved",
        covered.len(),
        max_gap / 10_000
    );
}

fn decoded_transitions(path: &str, start: i64, end: i64) -> usize {
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1).unwrap();
        let attributes = attributes.unwrap();
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).unwrap();
        let reader = MFCreateSourceReaderFromURL(PCWSTR(crate::util::wide(path).as_ptr()), Some(&attributes)).unwrap();
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).unwrap();
        reader.SetStreamSelection(stream, true).unwrap();
        let output = MFCreateMediaType().unwrap();
        output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
        output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).unwrap();
        reader.SetCurrentMediaType(stream, None, &output).unwrap();
        let actual = reader.GetCurrentMediaType(stream).unwrap();
        let size = actual.GetUINT64(&MF_MT_FRAME_SIZE).unwrap();
        let (width, height) = ((size >> 32) as usize, (size & 0xffffffff) as usize);
        let stride = actual.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or((width * 4) as u32) as i32;
        let mut previous = None;
        let mut transitions = 0;
        loop {
            let mut flags = 0;
            let mut timestamp = 0;
            let mut sample = None;
            reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut timestamp), Some(&mut sample)).unwrap();
            if let Some(sample) = sample.filter(|_| timestamp >= start && timestamp <= end) {
                let buffer = sample.ConvertToContiguousBuffer().unwrap();
                let mut data = core::ptr::null_mut();
                let mut length = 0;
                buffer.Lock(&mut data, None, Some(&mut length)).unwrap();
                let offset = height / 2 * stride.unsigned_abs() as usize + width / 2 * 4;
                assert!(offset + 3 < length as usize);
                let blue = *data.add(offset);
                let red = *data.add(offset + 2);
                buffer.Unlock().unwrap();
                let red_frame = red > blue;
                if previous.is_some_and(|p| p != red_frame) {
                    transitions += 1;
                }
                previous = Some(red_frame);
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        transitions
    }
}
