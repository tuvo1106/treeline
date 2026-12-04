//! Listing folders on a pool of worker threads.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::ops::ControlFlow;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Condvar, Mutex};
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

/// Lists one folder, leaving out symlinks and junctions. `stop` is asked before
/// each entry, and the listing is cut short once it says yes.
pub(crate) fn list(dir: &Path, stop: &dyn Fn() -> bool) -> Listing {
    let mut children = Vec::new();
    for item in fs::read_dir(dir)? {
        if stop() {
            break;
        }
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

/// Folders waiting for a worker. The newest is taken first, so the scan goes
/// deep before it goes wide and fewer paths wait at once.
struct Queue<T> {
    /// The waiting jobs, and whether the queue has been closed.
    state: Mutex<(Vec<Job<T>>, bool)>,
    changed: Condvar,
}

impl<T> Queue<T> {
    fn new() -> Self {
        Queue {
            state: Mutex::new((Vec::new(), false)),
            changed: Condvar::new(),
        }
    }

    fn push(&self, job: Job<T>) {
        self.state.lock().expect("job queue poisoned").0.push(job);
        self.changed.notify_one();
    }

    /// Waits for a job. Returns `None` once the queue is closed.
    fn pop(&self) -> Option<Job<T>> {
        let state = self.state.lock().expect("job queue poisoned");
        let mut state = self
            .changed
            .wait_while(state, |(jobs, closed)| jobs.is_empty() && !*closed)
            .expect("job queue poisoned");
        if state.1 {
            None
        } else {
            state.0.pop()
        }
    }
}

/// Closes the queue when dropped, so that workers stop even if `visit` panics.
struct CloseOnDrop<'a, T>(&'a Queue<T>);

impl<T> Drop for CloseOnDrop<'_, T> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.0.state.lock() {
            state.1 = true;
        }
        self.0.changed.notify_all();
    }
}

/// Lists the `first` folders and every folder `visit` asks for in turn, on
/// `threads` workers. `visit` runs on the calling thread, one listing at a
/// time, and always sees a folder before anything found inside it. Returning
/// [`ControlFlow::Break`] from it leaves the remaining folders unlisted. `stop`
/// is passed on to [`list`].
pub(crate) fn walk<T: Send>(
    first: Vec<Job<T>>,
    threads: usize,
    stop: impl Fn() -> bool + Sync,
    visit: impl FnMut(Job<T>, Listing) -> ControlFlow<(), Vec<Job<T>>>,
) {
    walk_with(|dir| list(dir, &stop), first, threads, visit);
}

/// [`walk`], with the function that lists a folder passed in. A panic in it is
/// raised again on the calling thread.
fn walk_with<T: Send>(
    lister: impl Fn(&Path) -> Listing + Sync,
    first: Vec<Job<T>>,
    threads: usize,
    mut visit: impl FnMut(Job<T>, Listing) -> ControlFlow<(), Vec<Job<T>>>,
) {
    let queue = Queue::new();
    let (done_tx, done_rx) = mpsc::channel();

    thread::scope(|scope| {
        let _close = CloseOnDrop(&queue);
        for _ in 0..threads.max(1) {
            let done_tx = done_tx.clone();
            let (queue, lister) = (&queue, &lister);
            scope.spawn(move || {
                while let Some(job) = queue.pop() {
                    // A lost result would leave the caller waiting for ever.
                    let listing = panic::catch_unwind(AssertUnwindSafe(|| lister(&job.path)));
                    if done_tx.send((job, listing)).is_err() {
                        break;
                    }
                }
            });
        }

        let mut outstanding = 0usize;
        let mut found = first;
        loop {
            for job in found.drain(..) {
                queue.push(job);
                outstanding += 1;
            }
            if outstanding == 0 {
                break;
            }
            let (job, listing) = done_rx.recv().expect("result channel closed");
            outstanding -= 1;
            match listing {
                Ok(listing) => match visit(job, listing) {
                    ControlFlow::Continue(next) => found = next,
                    ControlFlow::Break(()) => break,
                },
                Err(payload) => panic::resume_unwind(payload),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(path: &str) -> Job<()> {
        Job {
            path: PathBuf::from(path),
            context: (),
        }
    }

    #[test]
    #[should_panic(expected = "listing failed")]
    fn a_panic_while_listing_reaches_the_caller() {
        let lister = |_: &Path| -> Listing { panic!("listing failed") };

        walk_with(lister, vec![job("a"), job("b")], 4, |_, _| {
            ControlFlow::Continue(Vec::new())
        });
    }

    #[test]
    #[should_panic(expected = "visit failed")]
    fn a_panic_while_visiting_stops_the_workers() {
        let lister = |_: &Path| -> Listing { Ok(Vec::new()) };

        walk_with(lister, vec![job("a"), job("b")], 4, |_, _| {
            panic!("visit failed")
        });
    }

    #[test]
    fn breaking_leaves_the_rest_unlisted() {
        let lister = |_: &Path| -> Listing { Ok(Vec::new()) };
        let mut visits = 0;

        // Every visit asks for more, so only breaking can end this.
        walk_with(lister, vec![job("a")], 4, |_, _| {
            visits += 1;
            if visits == 10 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(vec![job("b"), job("c")])
            }
        });

        assert_eq!(visits, 10);
    }
}
