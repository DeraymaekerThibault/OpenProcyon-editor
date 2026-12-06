//! A fingerprint of a file on disk, so the editor can tell its own writes from an author's or a script's (docs/roadmap.md
//! "Code-first authoring": the editor never assumes it owns a file).

use std::hash::{Hash, Hasher};
use std::path::Path;

/// Length and a hash of the content of a file: equal stamps are equal content, whatever the modification time (a touched file with
/// the same bytes is not a change). A file that cannot be read (missing) is `None`, and two missing files are the same.
/// The modification time is kept only to skip reading a file that did not change ([`FileStamp::refresh`]); it is not compared.
#[derive(Clone, Debug)]
pub struct FileStamp {
    len: u64,
    hash: u64,
    modified: Option<std::time::SystemTime>,
}

impl PartialEq for FileStamp {
    fn eq(&self, other: &Self) -> bool {
        (self.len, self.hash) == (other.len, other.hash)
    }
}

impl Eq for FileStamp {}

impl FileStamp {
    /// The stamp of the file at `path`, or `None` when it cannot be read (missing).
    pub fn of(path: &Path) -> Option<FileStamp> {
        let modified = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
        let bytes = std::fs::read(path).ok()?;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut h);
        Some(FileStamp { len: bytes.len() as u64, hash: h.finish(), modified })
    }

    /// The stamp of `path` now, given the last one: when the file's length and modification time are those of `last`, `last` is
    /// returned without reading the file (the once-a-second poll must not read every open file); otherwise [`FileStamp::of`].
    pub fn refresh(path: &Path, last: Option<&FileStamp>) -> Option<FileStamp> {
        if let (Some(last), Ok(meta)) = (last, std::fs::metadata(path))
            && last.modified.is_some()
            && meta.is_file()
            && meta.len() == last.len
            && meta.modified().ok() == last.modified
        {
            return Some(last.clone());
        }
        FileStamp::of(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_follow_content_not_time_and_a_missing_file_is_none() {
        let d = std::env::temp_dir().join(format!("procyon-editor-stamp-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("a.json");
        assert_eq!(FileStamp::of(&f), None);
        std::fs::write(&f, "{}").unwrap();
        let first = FileStamp::of(&f);
        std::fs::write(&f, "{}").unwrap(); // rewritten with the same bytes: a new modification time
        assert_eq!(FileStamp::of(&f), first);
        std::fs::write(&f, "{ }").unwrap();
        assert_ne!(FileStamp::of(&f), first);
        // refresh: an unchanged file keeps its stamp, a changed one (other length) gets a new one, a removed one is None
        let now = FileStamp::of(&f);
        assert_eq!(FileStamp::refresh(&f, now.as_ref()), now);
        std::fs::write(&f, "{  }").unwrap();
        assert_ne!(FileStamp::refresh(&f, now.as_ref()), now);
        std::fs::remove_file(&f).unwrap();
        assert_eq!(FileStamp::refresh(&f, now.as_ref()), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
