//! Keep a rollback per installation. Only a running replacement may
//! retire older, marked copies from this updater's own directory.
use super::{target, CURRENT};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn root(dest: &Path) -> io::Result<PathBuf> {
    let name = dest.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let mut dir = std::ffi::OsString::from(".");
    dir.push(name);
    dir.push(".skyglide-backups");
    Ok(dest.with_file_name(dir))
}

fn real(path: &Path, directory: bool) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Exclude directory junctions and other reparse points.
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    if directory {
        meta.is_dir()
    } else {
        meta.is_file()
    }
}

fn valid(token: &str) -> bool {
    token.len() == 16 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn reserve(dest: &Path, token: &str, version: &str) -> io::Result<PathBuf> {
    let root = root(dest)?;
    if !valid(token) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut builder = fs::DirBuilder::new();
    builder.recursive(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    if let Err(e) = builder.create(&root) {
        if e.kind() != io::ErrorKind::AlreadyExists || !real(&root, true) {
            return Err(e);
        }
    }
    let slot = root.join(token);
    builder.create(&slot)?;
    super::save_new(&slot.join("pending"), version.as_bytes())?;
    Ok(slot.join("SkyGlide.previous"))
}

pub(super) fn discard_empty(backup: &Path) {
    if !matches!(backup.try_exists(), Ok(false)) {
        return;
    }
    if let Some(slot) = backup.parent() {
        let _ = fs::remove_file(slot.join("pending"));
        let _ = fs::remove_dir(slot);
    }
}

fn confirm(dest: &Path, token: &str, version: &str) -> io::Result<()> {
    if !valid(token) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let root = root(dest)?;
    let slot = root.join(token);
    let pending = slot.join("pending");
    if !real(&root, true)
        || !real(&slot, true)
        || !real(&pending, false)
        || !real(&slot.join("SkyGlide.previous"), cfg!(target_os = "macos"))
        || fs::read(&pending)? != version.as_bytes()
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // Snapshot the older slots before publishing this one as good.
    let older: Vec<_> = fs::read_dir(&root)?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = entry.file_name();
            let old = name.to_str()?;
            if old == token || !valid(old) || !real(&path, true) {
                return None;
            }
            let marker = path.join("confirmed");
            if !real(&marker, false) || fs::read(marker).ok()? != old.as_bytes() {
                return None;
            }
            Some(path)
        })
        .collect();
    super::save_new(&slot.join("confirmed"), token.as_bytes())?;
    fs::remove_file(pending)?;
    for old in older {
        let backup = old.join("SkyGlide.previous");
        if !real(&backup, cfg!(target_os = "macos")) {
            continue;
        }
        #[cfg(windows)]
        let removed = fs::remove_file(backup);
        #[cfg(target_os = "macos")]
        let removed = if real(&backup.join("Contents/MacOS/SkyGlide"), false) {
            fs::remove_dir_all(backup)
        } else {
            continue;
        };
        if removed.is_ok() {
            let _ = fs::remove_file(old.join("confirmed"));
            let _ = fs::remove_dir(old);
        }
    }
    Ok(())
}

pub(crate) fn started() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let mut args = std::env::args_os().skip(1);
        if args.next().as_deref() != Some(std::ffi::OsStr::new("--after-update")) {
            return;
        }
        let Some(token) = args.next().and_then(|arg| arg.into_string().ok()) else {
            return;
        };
        if let Ok(dest) = std::env::current_exe().and_then(|exe| target(&exe)) {
            // Cleanup failure leaves the previous copies intact and must
            // never prevent the app from starting.
            let _ = std::thread::Builder::new()
                .name("rollback".into())
                .spawn(move || {
                    let _ = confirm(&dest, &token, CURRENT);
                });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_confirmed_start_retires_an_older_managed_copy() {
        let dir = std::env::temp_dir().join(format!("skyglide-rollback-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let dest = dir.join("Test");
        let fake = |token, version| {
            let path = reserve(&dest, token, version).unwrap();
            #[cfg(windows)]
            fs::write(&path, b"fixture").unwrap();
            #[cfg(target_os = "macos")]
            {
                fs::create_dir_all(path.join("Contents/MacOS")).unwrap();
                fs::write(path.join("Contents/MacOS/SkyGlide"), b"fixture").unwrap();
            }
            path
        };
        let first = "0123456789abcdef";
        let second = "aaaaaaaaaaaaaaaa";
        assert!(reserve(&dest, "../other", "1.0.1").is_err());
        let cancelled = reserve(&dest, "cccccccccccccccc", "1.0.1").unwrap();
        discard_empty(&cancelled);
        assert!(!cancelled.parent().unwrap().exists());
        let old = fake(first, "1.0.1");
        confirm(&dest, first, "1.0.1").unwrap();
        let legacy = dir.join("SkyGlide-0.1.19-fixture.previous");
        fs::write(&legacy, b"legacy").unwrap();
        let pending = fake("bbbbbbbbbbbbbbbb", "1.0.2");
        let new = fake(second, "1.0.3");
        assert!(confirm(&dest, "../bad", "1.0.3").is_err());
        assert!(confirm(&dest, second, "1.0.4").is_err());
        assert!(old.exists());
        confirm(&dest, second, "1.0.3").unwrap();
        assert!(!old.exists() && new.exists() && legacy.exists() && pending.exists());
        assert!(confirm(&dest, second, "1.0.3").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
