//! Listing folders on a pool of worker threads.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex};
use std::thread;

use crate::Skipped;

/// A file or folder found in a listing.
pub(crate) struct Child {
    pub name: OsString,
    pub is_dir: bool,
    pub len: u64,
}

/// What one folder contains. The outer error means it could not be opened.
pub(crate) type Listing = io::Result<Vec<Result<Child, Skipped>>>;

/// A folder to list, with whatever the caller needs to place its contents.
pub(crate) struct Job<T> {
    pub path: PathBuf,
    pub context: T,
}

/// Lists one folder, leaving out symlinks and junctions.
pub(crate) fn list(dir: &Path) -> Listing {
    let mut children = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = match item {
            Ok(item) => item,
            Err(error) => {
                children.push(Err(Skipped {
                    path: dir.to_path_buf(),
                    error,
                }));
                continue;
            }
        };
        // `DirEntry::metadata` does not follow links.
        match item.metadata() {
            Ok(meta) if meta.file_type().is_symlink() => {}
            Ok(meta) => children.push(Ok(Child {
                name: item.file_name(),
                is_dir: meta.is_dir(),
                len: meta.len(),
            })),
            Err(error) => children.push(Err(Skipped {
                path: item.path(),
                error,
            })),
        }
    }
    Ok(children)
}

/// Lists the `first` folders and every folder `visit` asks for in turn, on
/// `threads` workers. `visit` runs on the calling thread, one listing at a
/// time, and always sees a folder before anything found inside it.
pub(crate) fn walk<T: Send>(
    first: Vec<Job<T>>,
    threads: usize,
    mut visit: impl FnMut(Job<T>, Listing) -> Vec<Job<T>>,
) {
    let (job_tx, job_rx) = mpsc::channel::<Job<T>>();
    let (done_tx, done_rx) = mpsc::channel();
    let job_rx = Mutex::new(job_rx);

    thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            let done_tx = done_tx.clone();
            let job_rx = &job_rx;
            scope.spawn(move || loop {
                // The lock is released as soon as a job has been taken.
                let next = job_rx.lock().expect("job queue poisoned").recv();
                let Ok(job) = next else { break };
                let listing = list(&job.path);
                if done_tx.send((job, listing)).is_err() {
                    break;
                }
            });
        }

        let mut outstanding = 0usize;
        let mut queue = first;
        loop {
            for job in queue.drain(..) {
                job_tx.send(job).expect("job queue closed");
                outstanding += 1;
            }
            if outstanding == 0 {
                break;
            }
            let (job, listing) = done_rx.recv().expect("workers stopped early");
            outstanding -= 1;
            queue = visit(job, listing);
        }
        // Closing the queue lets the workers finish.
        drop(job_tx);
    });
}
