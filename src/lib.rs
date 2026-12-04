//! Directory size scanning.

use std::ffi::OsString;
use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

mod walk;

use walk::{Job, Listing};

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

/// Watches a running scan from another thread, and can stop it.
///
/// Use a new one for each scan. The counts are never reset, and a cancelled
/// monitor stays cancelled.
#[derive(Debug, Default)]
pub struct Monitor {
    files: AtomicU64,
    bytes: AtomicU64,
    cancelled: AtomicBool,
}

impl Monitor {
    /// Files counted so far.
    pub fn files(&self) -> u64 {
        self.files.load(Ordering::Relaxed)
    }

    /// Bytes counted so far.
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    /// Asks the scan to stop. Folders being listed are abandoned at their next
    /// entry, though a call that Windows has yet to answer cannot be interrupted.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    fn count(&self, files: u64, bytes: u64) {
        self.files.fetch_add(files, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }
}

/// An entry being built, and where it hangs in the tree.
struct Node {
    entry: Entry,
    /// Index of the containing folder's node; `None` directly under the root.
    parent: Option<usize>,
}

/// Where the contents of a folder belong.
#[derive(Clone, Copy)]
struct Place {
    /// The node that collects files too deep to have a node of their own.
    owner: Option<usize>,
    /// Distance below the root, which is 0.
    level: usize,
}

/// The report as it is being built.
#[derive(Default)]
struct Tree {
    depth: usize,
    nodes: Vec<Node>,
    report: Report,
}

/// The most levels of entries [`scan`] will keep. Printing and dropping the tree
/// recurse once per level, so it has to stay well within the stack.
pub const MAX_DEPTH: usize = 256;

/// The most worker threads [`scan`] will start.
pub const MAX_THREADS: usize = 256;

/// A thread count that suits this machine. In warm-cache timings on a 32-core
/// machine, going past 16 did not make scans any faster.
pub fn default_threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().min(16))
}

/// Scans `root`, keeping entries down to `depth` levels below it, between 1 and
/// [`MAX_DEPTH`]. Folders are listed on `threads` worker threads, between 1 and
/// [`MAX_THREADS`].
///
/// Totals always cover everything, however deep. Symlinks and junctions below
/// `root` are never followed.
///
/// Fails only if `root` itself cannot be listed. Anything unreadable further
/// down is recorded in [`Report::skipped`], ordered by path.
pub fn scan(root: &Path, depth: usize, threads: usize) -> io::Result<Report> {
    let report = scan_with(root, depth, threads, &Monitor::default())?;
    Ok(report.expect("nothing else can cancel this scan"))
}

/// [`scan`], reporting progress to `monitor` as it goes. Returns `None` if the
/// scan was cancelled through it. `monitor` should not have been used before.
pub fn scan_with(
    root: &Path,
    depth: usize,
    threads: usize,
    monitor: &Monitor,
) -> io::Result<Option<Report>> {
    let mut tree = Tree {
        depth: depth.clamp(1, MAX_DEPTH),
        ..Tree::default()
    };
    let top = Place {
        owner: None,
        level: 0,
    };
    // The root is listed here so that its error can be returned.
    let stop = || monitor.is_cancelled();
    let listing = walk::list(root, &stop)?;
    let first = tree.add(root, top, Ok(listing), monitor);
    walk::walk(
        first,
        threads.clamp(1, MAX_THREADS),
        stop,
        |job, listing| {
            // Checked first, because a cancelled listing may be cut short.
            if monitor.is_cancelled() {
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(tree.add(&job.path, job.context, listing, monitor))
        },
    );
    Ok((!monitor.is_cancelled()).then(|| tree.finish()))
}

impl Tree {
    /// Records one folder's listing and returns the folders found in it.
    fn add(
        &mut self,
        dir: &Path,
        place: Place,
        listing: Listing,
        monitor: &Monitor,
    ) -> Vec<Job<Place>> {
        let mut found = Vec::new();
        let (mut files, mut bytes) = (0, 0);
        let children = match listing {
            Ok(children) => children,
            Err(error) => {
                self.skip(
                    place.owner,
                    Skipped {
                        path: dir.to_path_buf(),
                        error,
                    },
                );
                return found;
            }
        };
        for child in children {
            let child = match child {
                Ok(child) => child,
                Err(skipped) => {
                    self.skip(place.owner, skipped);
                    continue;
                }
            };
            let path = child.is_dir.then(|| dir.join(&child.name));

            let owner = if place.level < self.depth {
                self.nodes.push(Node {
                    entry: Entry {
                        name: child.name,
                        is_dir: child.is_dir,
                        totals: Totals::default(),
                        incomplete: false,
                        children: Vec::new(),
                    },
                    parent: place.owner,
                });
                Some(self.nodes.len() - 1)
            } else {
                place.owner
            };

            if let Some(path) = path {
                found.push(Job {
                    path,
                    context: Place {
                        owner,
                        level: place.level + 1,
                    },
                });
            } else {
                let totals = match owner {
                    Some(index) => &mut self.nodes[index].entry.totals,
                    None => &mut self.report.totals,
                };
                totals.bytes += child.len;
                totals.files += 1;
                files += 1;
                bytes += child.len;
            }
        }
        monitor.count(files, bytes);
        found
    }

    fn skip(&mut self, owner: Option<usize>, skipped: Skipped) {
        if let Some(index) = owner {
            self.nodes[index].entry.incomplete = true;
        }
        self.report.skipped.push(skipped);
    }

    fn finish(mut self) -> Report {
        // A node is always created after its parent, so working backwards
        // completes every folder before it is added to the one above.
        while let Some(Node { mut entry, parent }) = self.nodes.pop() {
            sort_largest_first(&mut entry.children);
            let (totals, siblings) = match parent {
                Some(index) => {
                    let above = &mut self.nodes[index].entry;
                    above.incomplete |= entry.incomplete;
                    (&mut above.totals, &mut above.children)
                }
                None => (&mut self.report.totals, &mut self.report.entries),
            };
            totals.bytes += entry.totals.bytes;
            totals.files += entry.totals.files;
            siblings.push(entry);
        }
        sort_largest_first(&mut self.report.entries);
        // Listings arrive in no fixed order.
        self.report.skipped.sort_by(|a, b| a.path.cmp(&b.path));
        self.report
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
    use std::fs;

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

        let report = scan(&dir.0, 1, 4).unwrap();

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

        let report = scan(&dir.0, 2, 4).unwrap();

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

    #[test]
    fn the_monitor_ends_with_the_totals() {
        let dir = TempDir::new("progress");
        dir.file("a.bin", 10);
        dir.file("deep/er/still/b.bin", 20);
        let monitor = Monitor::default();

        let report = scan_with(&dir.0, 1, 4, &monitor).unwrap().unwrap();

        assert_eq!(monitor.files(), report.totals.files);
        assert_eq!(monitor.bytes(), 30);
    }

    #[test]
    fn a_cancelled_scan_returns_no_report() {
        let dir = TempDir::new("cancel");
        dir.file("sub/a.bin", 10);
        let monitor = Monitor::default();
        monitor.cancel();

        assert!(scan_with(&dir.0, 1, 4, &monitor).unwrap().is_none());
    }

    #[test]
    fn a_listing_stops_part_way_when_asked() {
        let dir = TempDir::new("part-way");
        for file in ["a", "b", "c", "d"] {
            dir.file(file, 1);
        }
        let asked = AtomicU64::new(0);

        // Says to stop from the third entry on.
        let listing = walk::list(&dir.0, &|| asked.fetch_add(1, Ordering::Relaxed) >= 2);

        assert_eq!(listing.unwrap().len(), 2);
    }

    #[test]
    fn thread_count_does_not_change_the_result() {
        let dir = TempDir::new("threads");
        for folder in 0..20 {
            for file in 0..5 {
                dir.file(&format!("d{folder}/sub{file}/f.bin"), folder + file);
            }
        }

        let one = scan(&dir.0, 3, 1).unwrap();
        let many = scan(&dir.0, 3, 16).unwrap();

        assert_eq!(one.totals.files, 100);
        assert_eq!(format!("{:?}", one.entries), format!("{:?}", many.entries));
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
        let report = scan(&dir.0, 1, 4);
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

        let report = scan(&dir.0, 1, 4).unwrap();

        assert_eq!(report.totals.bytes, 50);
        assert_eq!(report.entries.len(), 1);
    }

    #[test]
    fn missing_root_is_an_error() {
        assert!(scan(Path::new("treeline-no-such-folder"), 1, 4).is_err());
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
