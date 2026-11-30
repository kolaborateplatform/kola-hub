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

/// Most set-aside copies kept for one file. The oldest go first.
const MAX_SET_ASIDE: usize = 5;

/// Keeps a recovery file that does not fit the file it was made for under a `.old` name beside it.
/// A later copy gets its own name (the time it was set aside, numbered if taken), so it never
/// replaces an earlier one the person was told is kept. Only the newest few are kept.
pub fn set_aside(path: &Path) -> io::Result<()> {
    let mut first = path.as_os_str().to_owned();
    first.push(".old");
    let mut target = std::path::PathBuf::from(first);
    if fs::symlink_metadata(&target).is_ok() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut number = 0u32;
        while fs::symlink_metadata(&target).is_ok() {
            let mut n = path.as_os_str().to_owned();
            n.push(if number == 0 {
                format!(".{stamp}.old")
            } else {
                format!(".{stamp}-{number}.old")
            });
            target = n.into();
            number = number.saturating_add(1);
        }
    }
    fs::rename(path, &target)?;
    trim_set_aside(path);
    Ok(())
}

fn trim_set_aside(path: &Path) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    let prefix = format!("{}.", name.to_string_lossy());
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut kept: Vec<_> = entries
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with(&prefix) && n.ends_with(".old")
        })
        .map(|e| {
            let when = e.metadata().and_then(|m| m.modified()).ok();
            (when, e.path())
        })
        .collect();
    kept.sort();
    let extra = kept.len().saturating_sub(MAX_SET_ASIDE);
    for (_, old) in kept.into_iter().take(extra) {
        // A copy that cannot be removed now is trimmed on the next set-aside.
        let _ = fs::remove_file(old);
    }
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
    fn a_second_set_aside_keeps_the_first_and_the_oldest_go_at_the_cap() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("j.json");
        let old_files = || {
            let mut found: Vec<_> = fs::read_dir(dir.path())
                .expect("dir")
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".old"))
                .map(|e| fs::read(e.path()).expect("read"))
                .collect();
            found.sort();
            found
        };
        fs::write(&path, b"first").expect("write");
        set_aside(&path).expect("aside");
        assert!(!path.exists());
        fs::write(&path, b"second").expect("write");
        set_aside(&path).expect("aside");
        assert_eq!(old_files(), vec![b"first".to_vec(), b"second".to_vec()]);
        for n in 0..MAX_SET_ASIDE {
            fs::write(&path, format!("more{n}")).expect("write");
            set_aside(&path).expect("aside");
        }
        assert_eq!(old_files().len(), MAX_SET_ASIDE);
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
