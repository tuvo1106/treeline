//! Directory size scanning.

use std::ffi::OsString;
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

/// A file or folder at or above the requested depth.
#[derive(Debug)]
pub struct Entry {
    /// The file or folder name. Full paths are not kept, to save memory.
    pub name: OsString,
    pub is_dir: bool,
    pub totals: Totals,
    /// Something at or below this entry could not be read, so `totals` is low.
    pub incomplete: bool,
    /// Largest first. Empty for files and for folders at the depth limit.
    pub children: Vec<Entry>,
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

/// An entry being built, and where it hangs in the tree.
struct Node {
    entry: Entry,
    /// Index of the containing folder's node; `None` directly under the root.
    parent: Option<usize>,
}

/// A folder waiting to be listed.
struct Pending {
    path: PathBuf,
    /// The node that collects files too deep to have a node of their own.
    owner: Option<usize>,
    /// Distance below the root, which is 0.
    level: usize,
}

/// The most levels of entries [`scan`] will keep. Printing and dropping the tree
/// recurse once per level, so it has to stay well within the stack.
pub const MAX_DEPTH: usize = 256;

/// Scans `root`, keeping entries down to `depth` levels below it, between 1 and
/// [`MAX_DEPTH`].
/// Totals always cover everything, however deep. Symlinks and junctions below
/// `root` are never followed.
///
/// Fails only if `root` itself cannot be listed. Anything unreadable further
/// down is recorded in [`Report::skipped`].
pub fn scan(root: &Path, depth: usize) -> io::Result<Report> {
    let depth = depth.clamp(1, MAX_DEPTH);
    let mut report = Report::default();
    let mut nodes: Vec<Node> = Vec::new();
    // An explicit stack, so that deep trees cannot overflow the call stack.
    let mut pending = vec![Pending {
        path: root.to_path_buf(),
        owner: None,
        level: 0,
    }];

    while let Some(current) = pending.pop() {
        let items = match fs::read_dir(&current.path) {
            Ok(items) => items,
            Err(error) if current.level == 0 => return Err(error),
            Err(error) => {
                mark_incomplete(&mut nodes, current.owner);
                report.skipped.push(Skipped {
                    path: current.path,
                    error,
                });
                continue;
            }
        };
        for item in items {
            let item = match item {
                Ok(item) => item,
                Err(error) => {
                    mark_incomplete(&mut nodes, current.owner);
                    report.skipped.push(Skipped {
                        path: current.path.clone(),
                        error,
                    });
                    continue;
                }
            };
            // `DirEntry::metadata` does not follow links.
            let meta = match item.metadata() {
                Ok(meta) => meta,
                Err(error) => {
                    mark_incomplete(&mut nodes, current.owner);
                    report.skipped.push(Skipped {
                        path: item.path(),
                        error,
                    });
                    continue;
                }
            };
            if meta.file_type().is_symlink() {
                continue;
            }

            let owner = if current.level < depth {
                nodes.push(Node {
                    entry: Entry {
                        name: item.file_name(),
                        is_dir: meta.is_dir(),
                        totals: Totals::default(),
                        incomplete: false,
                        children: Vec::new(),
                    },
                    parent: current.owner,
                });
                Some(nodes.len() - 1)
            } else {
                current.owner
            };

            if meta.is_dir() {
                pending.push(Pending {
                    path: item.path(),
                    owner,
                    level: current.level + 1,
                });
            } else {
                let totals = match owner {
                    Some(index) => &mut nodes[index].entry.totals,
                    None => &mut report.totals,
                };
                totals.bytes += meta.len();
                totals.files += 1;
            }
        }
    }

    // A node is always created after its parent, so working backwards completes
    // every folder before it is added to the one above.
    while let Some(Node { mut entry, parent }) = nodes.pop() {
        sort_largest_first(&mut entry.children);
        let (totals, siblings) = match parent {
            Some(index) => {
                let above = &mut nodes[index].entry;
                above.incomplete |= entry.incomplete;
                (&mut above.totals, &mut above.children)
            }
            None => (&mut report.totals, &mut report.entries),
        };
        totals.bytes += entry.totals.bytes;
        totals.files += entry.totals.files;
        siblings.push(entry);
    }
    sort_largest_first(&mut report.entries);
    Ok(report)
}

fn mark_incomplete(nodes: &mut [Node], owner: Option<usize>) {
    if let Some(index) = owner {
        nodes[index].entry.incomplete = true;
    }
}

fn sort_largest_first(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        b.totals
            .bytes
            .cmp(&a.totals.bytes)
            .then_with(|| a.name.cmp(&b.name))
    });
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

        let report = scan(&dir.0, 1).unwrap();

        assert_eq!(report.totals.bytes, 310);
        assert_eq!(report.totals.files, 3);
        assert_eq!(report.entries[0].name, "big");
        assert_eq!(report.entries[0].totals.bytes, 300);
        assert!(report.entries[0].is_dir);
        assert!(report.skipped.is_empty());
    }

    #[test]
    fn keeps_entries_down_to_the_requested_depth() {
        let dir = TempDir::new("depth");
        dir.file("big/a.bin", 100);
        dir.file("big/deeper/b.bin", 200);
        dir.file("big/deeper/deepest/c.bin", 400);

        let report = scan(&dir.0, 2).unwrap();

        assert_eq!(report.totals.bytes, 700);
        let big = &report.entries[0];
        assert_eq!(big.totals.bytes, 700);
        let deeper = &big.children[0];
        assert_eq!(deeper.name, "deeper");
        assert_eq!(deeper.totals.bytes, 600);
        assert_eq!(deeper.totals.files, 2);
        assert!(deeper.children.is_empty());
        assert_eq!(big.children[1].totals.bytes, 100);
    }

    #[cfg(windows)]
    #[test]
    fn marks_folders_above_an_unreadable_one_as_incomplete() {
        let dir = TempDir::new("denied");
        dir.file("outer/locked/a.bin", 10);
        dir.file("fine/b.bin", 5);
        let locked = dir.0.join("outer").join("locked");
        let user = std::env::var("USERNAME").unwrap();
        let icacls = |args: &[&str]| {
            let status = std::process::Command::new("icacls")
                .arg(&locked)
                .args(args)
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(status.success());
        };

        icacls(&["/deny", &format!("{user}:(RD)")]);
        let report = scan(&dir.0, 1);
        icacls(&["/remove:d", &user]);

        let report = report.unwrap();
        assert_eq!(report.skipped.len(), 1);
        let find = |name: &str| report.entries.iter().find(|e| e.name == name).unwrap();
        assert!(find("outer").incomplete);
        assert!(!find("fine").incomplete);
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

        let report = scan(&dir.0, 1).unwrap();

        assert_eq!(report.totals.bytes, 50);
        assert_eq!(report.entries.len(), 1);
    }

    #[test]
    fn missing_root_is_an_error() {
        assert!(scan(Path::new("treeline-no-such-folder"), 1).is_err());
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
