//! Directory size scanning.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Totals for a file, or for everything below a folder.
#[derive(Debug, Default)]
pub struct Totals {
    /// Sum of logical file sizes, not size on disk.
    pub bytes: u64,
    pub files: u64,
}

/// One immediate child of the scanned folder.
#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub is_dir: bool,
    pub totals: Totals,
}

/// A path that could not be read, and why.
#[derive(Debug)]
pub struct Skipped {
    pub path: PathBuf,
    pub error: io::Error,
}

#[derive(Debug, Default)]
pub struct Report {
    /// Immediate children, largest first.
    pub entries: Vec<Entry>,
    pub totals: Totals,
    pub skipped: Vec<Skipped>,
}

/// Scans `root`. Symlinks and junctions below it are never followed.
///
/// Fails only if `root` itself cannot be listed. Anything unreadable further
/// down is recorded in [`Report::skipped`].
pub fn scan(root: &Path) -> io::Result<Report> {
    let mut report = Report::default();

    for item in fs::read_dir(root)? {
        let item = match item {
            Ok(item) => item,
            Err(error) => {
                report.skipped.push(Skipped {
                    path: root.to_path_buf(),
                    error,
                });
                continue;
            }
        };
        let path = item.path();
        // `DirEntry::metadata` does not follow links.
        let meta = match item.metadata() {
            Ok(meta) => meta,
            Err(error) => {
                report.skipped.push(Skipped { path, error });
                continue;
            }
        };
        if meta.file_type().is_symlink() {
            continue;
        }

        let totals = if meta.is_dir() {
            walk(&path, &mut report.skipped)
        } else {
            Totals {
                bytes: meta.len(),
                files: 1,
            }
        };
        report.totals.bytes += totals.bytes;
        report.totals.files += totals.files;
        report.entries.push(Entry {
            path,
            is_dir: meta.is_dir(),
            totals,
        });
    }

    report.entries.sort_by(|a, b| {
        b.totals
            .bytes
            .cmp(&a.totals.bytes)
            .then(a.path.cmp(&b.path))
    });
    Ok(report)
}

/// Adds up every file below `dir`, using an explicit stack so that deep trees
/// cannot overflow the call stack.
fn walk(dir: &Path, skipped: &mut Vec<Skipped>) -> Totals {
    let mut totals = Totals::default();
    let mut pending = vec![dir.to_path_buf()];

    while let Some(current) = pending.pop() {
        let items = match fs::read_dir(&current) {
            Ok(items) => items,
            Err(error) => {
                skipped.push(Skipped {
                    path: current,
                    error,
                });
                continue;
            }
        };
        for item in items {
            let item = match item {
                Ok(item) => item,
                Err(error) => {
                    skipped.push(Skipped {
                        path: current.clone(),
                        error,
                    });
                    continue;
                }
            };
            match item.metadata() {
                Ok(meta) if meta.file_type().is_symlink() => {}
                Ok(meta) if meta.is_dir() => pending.push(item.path()),
                Ok(meta) => {
                    totals.bytes += meta.len();
                    totals.files += 1;
                }
                Err(error) => skipped.push(Skipped {
                    path: item.path(),
                    error,
                }),
            }
        }
    }
    totals
}

/// Formats a byte count using binary units, matching what Explorer shows.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    // 1023.95 and up would print as "1024.0", so it belongs to the next unit.
    while value >= 1023.95 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder that is removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("treeline-{name}-{}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }

        fn file(&self, relative: &str, len: usize) {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![0u8; len]).unwrap();
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn totals_nested_folders_and_sorts_largest_first() {
        let dir = TempDir::new("nested");
        dir.file("small.bin", 10);
        dir.file("big/a.bin", 100);
        dir.file("big/deeper/b.bin", 200);

        let report = scan(&dir.0).unwrap();

        assert_eq!(report.totals.bytes, 310);
        assert_eq!(report.totals.files, 3);
        assert_eq!(report.entries[0].path, dir.0.join("big"));
        assert_eq!(report.entries[0].totals.bytes, 300);
        assert!(report.entries[0].is_dir);
        assert!(report.skipped.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn does_not_follow_junctions() {
        let dir = TempDir::new("junction");
        dir.file("real/a.bin", 50);
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(dir.0.join("link"))
            .arg(dir.0.join("real"))
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());

        let report = scan(&dir.0).unwrap();

        assert_eq!(report.totals.bytes, 50);
        assert_eq!(report.entries.len(), 1);
    }

    #[test]
    fn missing_root_is_an_error() {
        assert!(scan(Path::new("treeline-no-such-folder")).is_err());
    }

    #[test]
    fn formats_sizes() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(1024 * 1024 - 1), "1.0 MB");
        assert_eq!(format_size(1024 * 1024 * 1024 - 1), "1.0 GB");
        assert_eq!(format_size(5 * 1024 * 1024 * 1024), "5.0 GB");
    }
}
