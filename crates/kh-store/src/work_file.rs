//! Writes to a name inside a project's work folder, which can arrive from a shared folder or a zip.
//! A link planted at such a name must never make a save land outside the project.

use std::fs;
use std::io;
use std::path::Path;

use crate::atomic::atomic_write;

/// Replaces `path` with `bytes` in one atomic step. A link at `path` is removed first, so the file it
/// pointed to is left alone. Anything that is not a plain file or a link (a folder) is refused.
pub fn write_here(path: &Path, bytes: &[u8]) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => fs::remove_file(path)?,
        Ok(meta) if !meta.is_file() => {
            return Err(io::Error::other(
                "the name is taken by something that is not a file",
            ));
        }
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    atomic_write(path, bytes)
}

/// Reads a plain file up to `limit` bytes. A link, a folder or a bigger file counts as unreadable.
pub fn read_here(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    use io::Read;
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > limit {
        return Err(io::Error::other("not a plain file within the size limit"));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Size and a content digest of a file. Unlike the modified time, it survives a restore from a backup
/// and a copy to a stick that keeps coarser times, so a journal is matched to what the file holds.
pub fn fingerprint(path: &Path) -> io::Result<(u64, u64)> {
    use io::Read;
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut len = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        len += n as u64;
    }
    let sum = hasher.finalize();
    let mut head = [0u8; 8];
    head.copy_from_slice(&sum[..8]);
    Ok((len, u64::from_be_bytes(head)))
}

/// Keeps a recovery file that does not fit the file it was made for under a `.old` name beside it,
/// replacing an earlier `.old`, so the edits it holds are never deleted without the person's say.
pub fn set_aside(path: &Path) -> io::Result<()> {
    let mut name = path.as_os_str().to_owned();
    name.push(".old");
    fs::rename(path, name)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_planted_link_is_replaced_and_its_target_kept() {
        let dir = tempfile::tempdir().expect("dir");
        let outside = dir.path().join("thesis.docx");
        fs::write(&outside, b"precious").expect("write");
        let inside = dir.path().join("work");
        fs::create_dir(&inside).expect("dir");
        let target = inside.join("entry.json");
        std::os::unix::fs::symlink(&outside, &target).expect("link");
        write_here(&target, b"{}").expect("write");
        assert_eq!(fs::read(&outside).expect("read"), b"precious");
        assert_eq!(fs::read(&target).expect("read"), b"{}");
        assert!(
            !fs::symlink_metadata(&target)
                .expect("meta")
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn the_fingerprint_follows_content_and_not_time() {
        let dir = tempfile::tempdir().expect("dir");
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&a, b"same").expect("a");
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&b, b"same").expect("b");
        assert_eq!(fingerprint(&a).expect("a"), fingerprint(&b).expect("b"));
        fs::write(&b, b"sane").expect("b");
        assert_ne!(fingerprint(&a).expect("a"), fingerprint(&b).expect("b"));
    }

    #[test]
    fn a_set_aside_file_keeps_its_content() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("j.json");
        fs::write(&path, b"edits").expect("write");
        set_aside(&path).expect("aside");
        assert!(!path.exists());
        assert_eq!(
            fs::read(dir.path().join("j.json.old")).expect("old"),
            b"edits"
        );
    }

    #[test]
    fn a_link_is_not_read() {
        let dir = tempfile::tempdir().expect("dir");
        let outside = dir.path().join("a.txt");
        fs::write(&outside, b"x").expect("write");
        let link = dir.path().join("l");
        std::os::unix::fs::symlink(&outside, &link).expect("link");
        assert!(read_here(&link, 10).is_err());
        assert_eq!(read_here(&outside, 10).expect("read"), b"x");
    }
}
