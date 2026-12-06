//! Small test helpers, one copy for every crate.

/// Each `&str` as an owned `String`.
pub fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// A fresh, empty temp directory, removed when dropped. The name carries
/// the tag, the process and the thread, so parallel tests get their own.
pub struct ScratchDir(std::path::PathBuf);

impl ScratchDir {
    pub fn new(tag: &str) -> ScratchDir {
        let dir = std::env::temp_dir().join(format!(
            "humanify-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        ScratchDir(dir)
    }

    pub fn path(&self) -> &std::path::Path {
        &self.0
    }

    /// Write `text` at `rel` under the directory (its folders made first)
    /// and give back the file's path as text.
    pub fn write(&self, rel: &str, text: &str) -> String {
        let path = self.0.join(rel);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).expect("the file's folder");
        }
        std::fs::write(&path, text).expect("a scratch file");
        path.display().to_string()
    }
}

/// A scratch directory reads as its path (`dir.join("a")`, `&dir` where a
/// `&Path` is wanted).
impl std::ops::Deref for ScratchDir {
    type Target = std::path::Path;

    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl AsRef<std::path::Path> for ScratchDir {
    fn as_ref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
