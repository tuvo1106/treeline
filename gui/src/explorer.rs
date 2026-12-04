//! Handing a path to Windows Explorer.

use std::io;
use std::path::Path;

/// Opens a folder, or shows a file selected in the folder that holds it.
#[cfg(windows)]
pub fn show(path: &Path, is_dir: bool) -> io::Result<()> {
    use std::os::windows::process::CommandExt;

    // Explorer opens somewhere else, without complaint, if the path has gone.
    std::fs::symlink_metadata(path)?;

    let select = if is_dir { "" } else { "/select," };
    // Explorer does its own argument parsing, so the quoting has to be exact.
    // Windows names cannot contain quotes.
    std::process::Command::new("explorer")
        .raw_arg(format!("{select}\"{}\"", path.display()))
        .spawn()
        .map(drop)
}

#[cfg(not(windows))]
pub fn show(_path: &Path, _is_dir: bool) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "only supported on Windows",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_path_is_an_error() {
        let missing = std::env::temp_dir().join("treeline-no-such-item");

        assert!(show(&missing, true).is_err());
    }
}
