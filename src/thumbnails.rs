//! Page-sized, cancellable thumbnail requests using Windows' installed providers.
//! Never decodes on the UI/capture thread; no app-owned disk thumbnail cache.
use crate::prelude::*;
use crate::rt::{self, Mutex};
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::core::PCWSTR;

pub struct Thumbnail {
    pub bitmap: HBITMAP,
    pub width: i32,
    pub height: i32,
}
// A bitmap is not selected into any DC when ownership crosses the queue.
// The UI is its sole consumer and restores every DC selection before Drop.
unsafe impl Send for Thumbnail {}
impl Drop for Thumbnail {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}
pub struct Batch {
    pub results: Arc<Mutex<Vec<(usize, Option<Thumbnail>)>>>,
    cancel: Arc<AtomicBool>,
}
static ACTIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);
struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        ACTIVE_WORKERS.fetch_sub(1, Ordering::AcqRel);
    }
}
impl Drop for Batch {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
impl Batch {
    pub fn start(paths: Vec<String>) -> rt::Result<Self> {
        ACTIVE_WORKERS
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| if n < 2 { Some(n + 1) } else { None })
            .map_err(|_| rt::error("Thumbnail providers are busy"))?;
        let permit = Permit;
        let results = Arc::new(Mutex::new(Vec::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let queue = results.clone();
        let stop = cancel.clone();
        let worker = rt::thread::try_spawn("clip-thumbnails", move || unsafe {
            let _permit = permit;
            let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            for (index, path) in paths.into_iter().take(6).enumerate() {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let image = if initialized { load(&path).ok() } else { None };
                if stop.load(Ordering::Acquire) {
                    break;
                }
                queue.lock().push((index, image));
            }
            if initialized {
                CoUninitialize();
            }
        })?;
        drop(worker);
        Ok(Self { results, cancel })
    }
}
pub fn load(path: &str) -> rt::Result<Thumbnail> {
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(crate::util::wide(path).as_ptr()), None)?;
        let bitmap = factory.GetImage(SIZE { cx: 320, cy: 180 }, SIIGBF_THUMBNAILONLY)?;
        let mut image = Thumbnail { bitmap, width: 0, height: 0 };
        let mut object = BITMAP::default();
        if GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut object as *mut _ as _)) == 0
            || object.bmWidth <= 0
            || object.bmHeight <= 0
            || object.bmWidth > 512
            || object.bmHeight > 512
        {
            return Err(rt::error("No supported thumbnail"));
        }
        image.width = object.bmWidth;
        image.height = object.bmHeight;
        Ok(image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires MINIMAL_CLIP_TEST_FILE pointing to a disposable recorded MP4"]
    fn real_video_thumbnail_is_bounded_and_bad_media_falls_back() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let path = std::env::var("MINIMAL_CLIP_TEST_FILE").unwrap();
            let image = load(&path).expect("Windows should generate a video thumbnail");
            assert!((1..=512).contains(&image.width));
            assert!((1..=512).contains(&image.height));
            let dir = crate::test_support::TestDir::new();
            let bad = dir.file("broken.mp4");
            std::fs::write(&bad, b"not a video").unwrap();
            assert!(load(&bad).is_err());
            drop(image);
            CoUninitialize();
        }
    }
}
