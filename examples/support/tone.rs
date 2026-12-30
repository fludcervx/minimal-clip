//! Quiet diagnostic sine, used only by opt-in disposable audio fixtures.
use windows::Win32::Media::Audio::*;
pub struct Tone {
    handle: HWAVEOUT,
    header: Box<WAVEHDR>,
    _samples: Vec<i16>,
}
impl Tone {
    pub fn start(hz: f64) -> Self {
        let mut samples: Vec<i16> = (0..48000)
            .flat_map(|n| {
                let v = ((n as f64 * hz * core::f64::consts::TAU / 48000.0).sin() * 500.0) as i16;
                [v, v]
            })
            .collect();
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 2,
            nSamplesPerSec: 48000,
            nAvgBytesPerSec: 192000,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut handle = HWAVEOUT::default();
        unsafe {
            assert_eq!(waveOutOpen(Some(&mut handle), WAVE_MAPPER, &format, None, None, CALLBACK_NULL), 0);
        }
        let mut header = Box::new(WAVEHDR {
            lpData: windows::core::PSTR(samples.as_mut_ptr() as _),
            dwBufferLength: (samples.len() * 2) as u32,
            dwFlags: WHDR_BEGINLOOP | WHDR_ENDLOOP,
            dwLoops: u32::MAX,
            ..Default::default()
        });
        unsafe {
            assert_eq!(waveOutPrepareHeader(handle, &mut *header, size_of::<WAVEHDR>() as u32), 0);
            assert_eq!(waveOutWrite(handle, &mut *header, size_of::<WAVEHDR>() as u32), 0);
        }
        Self { handle, header, _samples: samples }
    }
}
impl Drop for Tone {
    fn drop(&mut self) {
        unsafe {
            waveOutReset(self.handle);
            waveOutUnprepareHeader(self.handle, &mut *self.header, size_of::<WAVEHDR>() as u32);
            waveOutClose(self.handle);
        }
    }
}
