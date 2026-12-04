//! How full the drive holding a folder is.

use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub struct Space {
    /// Bytes this user can still write.
    pub free: u64,
    pub total: u64,
}

impl Space {
    /// The part of the drive that is not free, from 0 to 1.
    pub fn used_share(&self) -> f32 {
        match self.total {
            0 => 0.0,
            total => (total.saturating_sub(self.free) as f64 / total as f64) as f32,
        }
    }
}

/// Asks Windows about the drive or share that holds `folder`.
#[cfg(windows)]
pub fn space(folder: &Path) -> io::Result<Space> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
    }

    // A network share has to end in a backslash, and other folders may.
    let wide: Vec<u16> = folder
        .join("")
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let (mut free, mut total) = (0, 0);
    // SAFETY: `wide` ends in a NUL and outlives the call, both counters are
    // valid for writes, and the last pointer is allowed to be null.
    let ok =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Space { free, total })
}

#[cfg(not(windows))]
pub fn space(_folder: &Path) -> io::Result<Space> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "only supported on Windows",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn reads_the_drive_holding_a_folder() {
        let space = space(&std::env::temp_dir()).unwrap();

        assert!(space.total > 0);
        assert!(space.free <= space.total);
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let missing = std::env::temp_dir().join("treeline-no-such-folder");

        assert!(space(&missing).is_err());
    }

    #[test]
    fn works_out_the_used_share() {
        let space = Space {
            free: 25,
            total: 100,
        };

        assert_eq!(space.used_share(), 0.75);
    }
}
