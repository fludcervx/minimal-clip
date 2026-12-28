//! Disposable test directories; no test writes to a user's config or clips.
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
pub struct TestDir(pub PathBuf);
impl TestDir {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "minimal-clip-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    pub fn file(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let root = std::env::temp_dir();
        if self.0.parent() == Some(root.as_path())
            && self.0.file_name().unwrap().to_string_lossy().starts_with("minimal-clip-test-")
        {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
