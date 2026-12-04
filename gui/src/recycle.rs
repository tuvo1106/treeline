//! Moving a file or folder to the Recycle Bin.

use std::io;
use std::path::{Component, Path, Prefix};

/// What became of the item once Windows had been asked to move it.
#[derive(Debug)]
pub enum Outcome {
    /// It is no longer where it was.
    Gone,
    /// It, or part of it, is still there, because the user backed out.
    StillThere,
    /// Something went wrong, and part of it may have moved.
    Failed(io::Error),
}

/// The longest path, in UTF-16 units, that the shell's file operations accept.
const LONGEST: usize = 259;

/// Refuses any path that Windows might read as naming something else. Deleting
/// the wrong thing is far worse than not deleting.
fn check_path(path: &Path) -> io::Result<()> {
    let refuse = |why: &str| Err(io::Error::new(io::ErrorKind::InvalidInput, why.to_string()));

    let mut components = path.components();
    let ordinary_start = matches!(
        components.next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::UNC(..))
    );
    if !ordinary_start || components.next() != Some(Component::RootDir) {
        return refuse("only full paths on a drive or share can be recycled");
    }
    let mut names = 0;
    for component in components {
        let Component::Normal(name) = component else {
            return refuse("the path is not in its simplest form");
        };
        let bytes = name.as_encoded_bytes();
        // Windows drops these from the end of a name, which would then match a
        // different file.
        if matches!(bytes.last(), Some(b'.' | b' ')) {
            return refuse("a name ending in a dot or space cannot be recycled safely");
        }
        // Wildcards to the shell.
        if bytes.iter().any(|byte| matches!(byte, b'*' | b'?' | 0)) {
            return refuse("the name holds a character that cannot be recycled safely");
        }
        names += 1;
    }
    if names == 0 {
        return refuse("a whole drive or share cannot be recycled");
    }
    if path.as_os_str().to_string_lossy().encode_utf16().count() > LONGEST {
        return refuse("the path is too long for Windows to recycle");
    }
    Ok(())
}

/// Checks that what is on the disk is still the kind of thing that was scanned,
/// and is still reached from `root` without going through a link.
fn check_item(root: &Path, path: &Path, is_dir: bool) -> io::Result<()> {
    let Ok(below) = path.strip_prefix(root) else {
        return Err(io::Error::other("it is not inside the scanned folder"));
    };
    // The scan never follows links below the root, so any there now are new and
    // could lead anywhere. The root itself may be one.
    let mut folder = root.to_path_buf();
    for name in below.parent().into_iter().flatten() {
        folder.push(name);
        if std::fs::symlink_metadata(&folder)?.file_type().is_symlink() {
            return Err(io::Error::other(
                "a folder above it has become a link, so scan again first",
            ));
        }
    }
    // Does not follow links.
    let found = std::fs::symlink_metadata(path)?;
    if found.file_type().is_symlink() || found.is_dir() != is_dir {
        return Err(io::Error::other(
            "it has changed since the scan, so scan again first",
        ));
    }
    Ok(())
}

/// Works out what became of an item from what is on the disk, which settles it
/// whatever the shell reports.
fn settle(path: &Path, aborted: bool, code: i32) -> Outcome {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // A drive or share that has dropped out also reports "not found".
            match path.parent().map(std::fs::symlink_metadata) {
                Some(Ok(_)) => Outcome::Gone,
                _ => Outcome::Failed(io::Error::other(
                    "its folder can no longer be reached, so it may not have moved",
                )),
            }
        }
        Err(error) => Outcome::Failed(error),
        Ok(_) if aborted => Outcome::StillThere,
        // These codes are the shell's own, not ordinary Windows errors.
        Ok(_) => Outcome::Failed(io::Error::other(format!(
            "Windows refused, with shell code {code:#x}"
        ))),
    }
}

/// Moves a file or folder found by scanning `root` to the Recycle Bin. Where
/// Windows would have to delete it for good instead, it asks the user first.
///
/// An error means it was refused here and nothing was touched.
///
/// `owner` is the window that any such question belongs to, or 0 for none. This
/// can take a long time, so call it away from the window's own thread.
#[cfg(windows)]
pub fn recycle(root: &Path, path: &Path, is_dir: bool, owner: isize) -> io::Result<Outcome> {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW,
    };

    check_path(path)?;
    check_item(root, path, is_dir)?;

    // A list of paths, so it ends in two NULs.
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut operation = SHFILEOPSTRUCTW {
        hwnd: owner as _,
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        // `FOF_NOCONFIRMATION` is left out on purpose, so that nothing is ever
        // destroyed without Windows asking.
        fFlags: (FOF_ALLOWUNDO | FOF_WANTNUKEWARNING) as u16,
        ..Default::default()
    };
    // SAFETY: `operation` is valid for writes and `from` is a doubly
    // NUL-terminated list that outlives the call.
    let code = unsafe { SHFileOperationW(&mut operation) };
    let aborted = operation.fAnyOperationsAborted != 0;

    Ok(settle(path, aborted, code))
}

#[cfg(not(windows))]
pub fn recycle(_root: &Path, _path: &Path, _is_dir: bool, _owner: isize) -> io::Result<Outcome> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "only supported on Windows",
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn allowed(path: &str) -> bool {
        check_path(Path::new(path)).is_ok()
    }

    #[test]
    fn accepts_ordinary_full_paths() {
        assert!(allowed(r"C:\Users\someone\a file.txt"));
        assert!(allowed(r"\\server\share\folder"));
    }

    #[test]
    fn refuses_whole_drives_and_shares() {
        assert!(!allowed(r"C:\"));
        assert!(!allowed(r"\\server\share"));
        assert!(!allowed(r"\\server\share\"));
    }

    #[test]
    fn refuses_paths_that_are_not_full() {
        assert!(!allowed(""));
        assert!(!allowed("file.txt"));
        assert!(!allowed(r"\folder\file.txt"));
        assert!(!allowed(r"C:file.txt"));
        assert!(!allowed(r"C:\folder\..\file.txt"));
        assert!(!allowed(r"\\?\C:\folder\file.txt"));
    }

    #[test]
    fn refuses_names_windows_would_read_differently() {
        assert!(!allowed(r"C:\folder\name."));
        assert!(!allowed(r"C:\folder\name "));
        assert!(!allowed(r"C:\folder.\name"));
        assert!(!allowed(r"C:\folder\*"));
        assert!(!allowed(r"C:\folder\a?c"));
    }

    #[test]
    fn refuses_paths_too_long_for_the_shell() {
        let name = "a".repeat(LONGEST - r"C:\".len());

        assert!(allowed(&format!(r"C:\{name}")));
        assert!(!allowed(&format!(r"C:\{name}a")));
    }

    #[test]
    fn refuses_something_that_changed_kind() {
        let here = std::env::temp_dir();
        let root = here.parent().unwrap();

        assert!(check_item(root, &here, true).is_ok());
        assert!(check_item(root, &here, false).is_err());
        assert!(check_item(&here, &here.join("treeline-no-such-item"), false).is_err());
    }

    #[test]
    fn refuses_to_reach_through_a_folder_that_became_a_link() {
        let root = std::env::temp_dir().join(format!("treeline-link-{}", std::process::id()));
        std::fs::create_dir_all(root.join("real")).unwrap();
        std::fs::write(root.join("real/file"), "x").unwrap();
        // A junction needs no special rights, unlike a symlink.
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(root.join("link"))
            .arg(root.join("real"))
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();

        let direct = check_item(&root, &root.join("real").join("file"), false);
        let through = check_item(&root, &root.join("link").join("file"), false);
        // The root may itself be a link.
        let from_link = check_item(&root.join("link"), &root.join("link").join("file"), false);
        std::fs::remove_dir(root.join("link")).unwrap();
        std::fs::remove_dir_all(&root).unwrap();

        assert!(made.success());
        assert!(direct.is_ok());
        assert!(through.is_err());
        assert!(from_link.is_ok());
    }

    #[test]
    fn only_calls_it_gone_while_its_folder_is_still_there() {
        let missing = std::env::temp_dir().join("treeline-no-such-item");

        assert!(matches!(settle(&missing, false, 0), Outcome::Gone));
        assert!(matches!(
            settle(&missing.join("inside"), false, 0),
            Outcome::Failed(_)
        ));
    }

    /// Leaves a small file in the real Recycle Bin, so it only runs on request.
    /// Windows may ask for confirmation, depending on the user's settings.
    #[test]
    #[ignore = "uses the real Recycle Bin"]
    fn moves_a_file_to_the_recycle_bin() {
        let name = format!("treeline-recycle-test-{}.txt", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, "safe to delete").unwrap();

        let outcome = recycle(&std::env::temp_dir(), &path, false, 0).unwrap();

        assert!(matches!(outcome, Outcome::Gone), "{outcome:?}");
        assert!(!path.exists());
    }
}
