//! Read-only, bounded MP4 discovery. Enumeration runs off the recorder's UI thread.
use crate::prelude::*;
use crate::rt::{self, Mutex};
use alloc::sync::Arc;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, GetLastError};
use windows::Win32::Storage::FileSystem::*;
use windows::core::PCWSTR;

#[derive(Clone, Debug)]
pub struct Clip {
    pub path: String,
    pub name: String,
    pub bytes: u64,
    modified: u64,
}
pub struct Listing {
    pub clips: Vec<Clip>,
    pub limited: bool,
}
pub type Pending = Arc<Mutex<Option<core::result::Result<Listing, String>>>>;

pub fn start(folder: String) -> rt::Result<Pending> {
    let result: Pending = Arc::new(Mutex::new(None));
    let target = result.clone();
    // Dropping the thread handle detaches it; no UI handles or borrowed state
    // cross into the worker. Closing settings never waits on a network folder.
    let worker = rt::thread::try_spawn("clip-library", move || {
        *target.lock() = Some(scan(&folder).map_err(|e| format!("Cannot read clip folder: {e}")));
    })?;
    drop(worker);
    Ok(result)
}

pub fn scan(folder: &str) -> rt::Result<Listing> {
    let pattern = crate::util::wide(&rt::path::join(folder, "*.mp4"));
    let mut data = WIN32_FIND_DATAW::default();
    let handle = match unsafe { FindFirstFileW(PCWSTR(pattern.as_ptr()), &mut data) } {
        Ok(handle) => handle,
        Err(e) if e.code() == windows::core::HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) => {
            return Ok(Listing { clips: Vec::new(), limited: false });
        }
        Err(e) => return Err(e),
    };
    struct Search(windows::Win32::Foundation::HANDLE);
    impl Drop for Search {
        fn drop(&mut self) {
            unsafe {
                let _ = FindClose(self.0);
            }
        }
    }
    let _search = Search(handle);
    let mut clips = Vec::new();
    let mut visited = 0;
    let mut limited = false;
    loop {
        visited += 1;
        let name = String::from_utf16_lossy(
            &data.cFileName[..data.cFileName.iter().position(|&c| c == 0).unwrap_or(data.cFileName.len())],
        );
        if data.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY.0 | FILE_ATTRIBUTE_REPARSE_POINT.0) == 0
            && name.to_ascii_lowercase().ends_with(".mp4")
        {
            clips.push(Clip {
                path: rt::path::join(folder, &name),
                name,
                bytes: ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64,
                modified: ((data.ftLastWriteTime.dwHighDateTime as u64) << 32)
                    | data.ftLastWriteTime.dwLowDateTime as u64,
            });
            clips.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
            if clips.len() > 100 {
                clips.pop();
                limited = true;
            }
        }
        if visited >= 4096 {
            limited = true;
            break;
        }
        if unsafe { FindNextFileW(handle, &mut data) }.is_err() {
            let error = unsafe { GetLastError() };
            if error != ERROR_NO_MORE_FILES {
                return Err(windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(error.0)));
            }
            break;
        }
    }
    Ok(Listing { clips, limited })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovery_is_read_only_filters_and_bounds_results() {
        let dir = crate::test_support::TestDir::new();
        std::fs::write(dir.file("ignore.txt"), b"keep").unwrap();
        std::fs::create_dir(dir.file("folder.mp4")).unwrap();
        for i in 0..105 {
            std::fs::write(dir.file(&format!("clip-{i:03}.MP4")), b"sample").unwrap();
        }
        let listing = scan(&dir.0.to_string_lossy()).unwrap();
        assert_eq!(listing.clips.len(), 100);
        assert!(listing.limited);
        assert!(listing.clips.iter().all(|c| c.bytes == 6 && c.name.ends_with(".MP4")));
        assert_eq!(std::fs::read(dir.file("ignore.txt")).unwrap(), b"keep");
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 107);
        assert!(scan(&dir.file("missing")).is_err());
    }
    #[test]
    fn empty_folder_is_a_valid_empty_library() {
        let dir = crate::test_support::TestDir::new();
        let listing = scan(&dir.0.to_string_lossy()).unwrap();
        assert!(listing.clips.is_empty());
        assert!(!listing.limited);
    }
}
