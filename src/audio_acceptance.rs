//! Opt-in, real WASAPI -> AAC -> MP4 -> decoded spectral verification.
use crate::prelude::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::core::PCWSTR;

fn amplitudes(path: &str) -> (f64, f64) {
    unsafe {
        let reader = MFCreateSourceReaderFromURL(PCWSTR(crate::util::wide(path).as_ptr()), None).unwrap();
        let stream = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).unwrap();
        reader.SetStreamSelection(stream, true).unwrap();
        let output = MFCreateMediaType().unwrap();
        output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).unwrap();
        output.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float).unwrap();
        reader.SetCurrentMediaType(stream, None, &output).unwrap();
        let format = reader.GetCurrentMediaType(stream).unwrap();
        let channels = format.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap() as usize;
        let rate = format.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap() as f64;
        let mut mono = Vec::new();
        loop {
            let mut flags = 0;
            let mut sample = None;
            reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample)).unwrap();
            if let Some(sample) = sample {
                let buffer = sample.ConvertToContiguousBuffer().unwrap();
                let mut ptr = core::ptr::null_mut();
                let mut len = 0;
                buffer.Lock(&mut ptr, None, Some(&mut len)).unwrap();
                let data = core::slice::from_raw_parts(ptr, len as usize);
                for frame in data.chunks_exact(4 * channels) {
                    mono.push(f32::from_le_bytes(frame[..4].try_into().unwrap()) as f64);
                }
                buffer.Unlock().unwrap();
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
            assert!(mono.len() < 48_000 * 60, "decoder did not finish");
        }
        assert!(mono.len() > rate as usize, "audio was absent or too short");
        let data = &mono[mono.len() - rate as usize..];
        let amplitude = |hz: f64| {
            let (mut re, mut im) = (0.0, 0.0);
            for (n, &v) in data.iter().enumerate() {
                let a = core::f64::consts::TAU * hz * n as f64 / rate;
                re += v * a.cos();
                im += v * a.sin();
            }
            2.0 * (re * re + im * im).sqrt() / data.len() as f64
        };
        (amplitude(440.0), amplitude(660.0))
    }
}

#[test]
#[ignore = "briefly opens the default mic and checks WASAPI/AAC packets in memory; saves no mic recording"]
fn default_microphone_produces_encoded_packets() {
    use crate::{config::Config, pipeline::Pipeline, ring::Ring, rt::Mutex};
    use alloc::sync::Arc;
    let cfg = Config {
        capture_program: "absent-test-source.exe".into(),
        system_audio: false,
        microphone: true,
        ..Config::default()
    };
    let ring = Arc::new(Mutex::new(Ring::new(10)));
    let pipeline = Pipeline::start(&cfg, ring.clone());
    std::thread::sleep(std::time::Duration::from_secs(4));
    let connected = ring.lock().audio_meters().iter().any(|m| m.name == "Microphone" && m.connected);
    let packets = ring.lock().audio_packet_count();
    drop(pipeline);
    assert!(connected, "default microphone did not activate");
    assert!(packets > 20, "no encoded microphone audio packets");
    println!("Default microphone connected; {packets} AAC packets produced; no mic file saved.");
}

#[test]
#[ignore = "requires running motion_source --tone and tone_extra 660 fixtures; writes only to MINIMAL_CLIP_TEST_OUTPUT"]
fn records_only_selected_processes_and_applies_mute_and_gain() {
    use crate::{config::Config, pipeline::Pipeline, ring::Ring, rt::Mutex};
    use alloc::sync::Arc;
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
    }
    let folder = std::env::var("MINIMAL_CLIP_TEST_OUTPUT").expect("isolated output required");
    std::fs::create_dir_all(&folder).unwrap();
    let mut cfg = Config {
        capture_program: "motion_source.exe".into(),
        capture_title: "Minimal Clip live-save fixture".into(),
        fps: 30,
        bitrate_mbps: 4,
        replay_seconds: 30,
        clip_seconds: 5,
        system_audio: true,
        microphone: false,
        app_tracks: vec!["Test extra: tone_extra.exe | volume=0".into()],
        ..Config::default()
    };
    let ring = Arc::new(Mutex::new(Ring::new(30)));
    let pipeline = Pipeline::start(&cfg, ring.clone());
    let mut measurements = Vec::new();
    for (stage, primary, extra) in
        [("primary-only", 100, 0), ("both", 100, 100), ("extra-half", 0, 50), ("muted", 0, 0)]
    {
        cfg.source_volume = primary;
        cfg.app_tracks = vec![format!("Test extra: tone_extra.exe | volume={extra}")];
        pipeline.set_audio_levels(&cfg);
        std::thread::sleep(std::time::Duration::from_secs(7));
        let clip = ring.lock().snapshot(3).expect("fixture must have live video");
        let path = crate::rt::path::join(&folder, &format!("{stage}.mp4"));
        crate::mux::write_mp4(&path, &clip).unwrap();
        let levels = amplitudes(&path);
        println!("{stage}: 440Hz={:.6}, 660Hz={:.6}", levels.0, levels.1);
        measurements.push(levels);
    }
    drop(pipeline);
    let a = measurements[0];
    assert!(a.0 > 0.002 && a.1 < 0.0005, "unselected extra leaked, or primary absent: {a:?}");
    let both = measurements[1];
    assert!(both.0 > 0.002 && both.1 > 0.002, "selected extra absent: {both:?}");
    let half = measurements[2];
    assert!(half.0 < 0.0005 && half.1 > 0.001, "primary mute failed: {half:?}");
    assert!((0.35..0.7).contains(&(half.1 / both.1)), "50% gain was not reflected in decoded audio");
    assert!(measurements[3].0 < 0.0005 && measurements[3].1 < 0.0005, "muting left recorded tone");
    unsafe {
        MFShutdown().unwrap();
        CoUninitialize();
    }
}
