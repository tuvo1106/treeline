//! The window's side of moving an entry to the Recycle Bin: asking, waiting, and
//! bringing the tree up to date.

use std::io;
use std::sync::mpsc;
use std::thread;

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use treeline::format_size;

use crate::disk::{self, Space};
use crate::recycle::{self, Outcome};
use crate::tree::{Id, Tree};

const DIALOG_WIDTH: f32 = 420.0;
/// What to do after a move that may have got part of the way.
const PARTLY: &str = "If part of it has gone, scan again to update the sizes.";

#[derive(Default)]
pub struct Recycling {
    /// The entry the user is being asked about.
    asking: Option<Id>,
    removal: Option<Removal>,
}

/// A move that is under way. The window takes no other input until it ends, so
/// the tree and its ids stay as they are.
struct Removal {
    id: Id,
    name: String,
    /// The user asked to close the window, which waits until this is over.
    closing: bool,
    /// What happened, and how full the drive was afterwards.
    result: mpsc::Receiver<(io::Result<Outcome>, Option<Space>)>,
}

impl Recycling {
    /// Whether a question or a move is in progress.
    pub fn is_busy(&self) -> bool {
        self.asking.is_some() || self.removal.is_some()
    }

    /// Asks the user whether to recycle an entry.
    pub fn ask(&mut self, id: Id) {
        self.asking = Some(id);
    }

    /// Shows the question or the wait, if either is due. Returns whether a move
    /// has just started.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        window: &eframe::Frame,
        tree: Option<&Tree>,
    ) -> bool {
        if let Some(removal) = &self.removal {
            waiting(ctx, removal);
            return false;
        }
        let (Some(id), Some(tree)) = (&self.asking, tree) else {
            return false;
        };
        let Some(confirmed) = question(ctx, tree, id) else {
            return false;
        };
        let id = self.asking.take();
        ctx.request_repaint();
        match id {
            Some(id) if confirmed => {
                self.start(ctx, tree, id, handle(window));
                true
            }
            _ => false,
        }
    }

    /// Moves an entry to the Recycle Bin on another thread.
    fn start(&mut self, ctx: &egui::Context, tree: &Tree, id: Id, owner: isize) {
        let path = tree.path(&id);
        let entry = tree.entry(&id);
        let (is_dir, name) = (entry.is_dir, entry.name.to_string_lossy().into_owned());
        let root = tree.root.clone();
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let outcome = recycle::recycle(&root, &path, is_dir, owner);
            let _ = sender.send((outcome, disk::space(&root).ok()));
            ctx.request_repaint();
        });
        self.removal = Some(Removal {
            id,
            name,
            closing: false,
            result: receiver,
        });
    }

    /// Takes the result of a finished move, if there is one, and brings `tree` up
    /// to date. Returns what went wrong.
    pub fn receive(&mut self, ctx: &egui::Context, tree: Option<&mut Tree>) -> Option<String> {
        let received = match self.removal.as_ref()?.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return None,
            received => received.ok(),
        };
        let Removal {
            id, name, closing, ..
        } = self.removal.take()?;
        let tree = tree?;
        let Some((outcome, space)) = received else {
            return Some(format!("Recycling {name} stopped unexpectedly. {PARTLY}"));
        };
        tree.space = space;
        // After a problem the window stays open, even if asked to close, so that
        // it can be read.
        match outcome {
            Ok(Outcome::Gone) => {
                tree.remove(&id);
                if closing {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                None
            }
            Ok(Outcome::StillThere) => Some(format!("{name} was not removed. {PARTLY}")),
            Ok(Outcome::Failed(error)) => Some(format!("Cannot recycle {name}: {error}. {PARTLY}")),
            // Refused before anything was touched.
            Err(error) => Some(format!("Cannot recycle {name}: {error}.")),
        }
    }

    /// Holds the window open while a move is under way.
    pub fn delay_closing(&mut self, ctx: &egui::Context) {
        if let Some(removal) = &mut self.removal {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                removal.closing = true;
                ctx.request_repaint();
            }
        }
    }
}

fn waiting(ctx: &egui::Context, removal: &Removal) {
    egui::Modal::new(egui::Id::unique("recycling")).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(format!("Moving {} to the Recycle Bin…", removal.name));
        });
        if removal.closing {
            ui.label("The window will close once the move has succeeded.");
        }
    });
}

/// Asks about one entry. Returns the answer, once there is one.
fn question(ctx: &egui::Context, tree: &Tree, id: &Id) -> Option<bool> {
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
        ui.set_max_width(DIALOG_WIDTH);
        let entry = tree.entry(id);
        ui.heading("Move to the Recycle Bin?");
        ui.label(tree.path(id).display().to_string());
        let size = format_size(entry.totals.bytes);
        ui.label(if entry.is_dir {
            format!(
                "A folder that held {size} in {} files when scanned. Anything added since goes too.",
                entry.totals.files
            )
        } else {
            format!("A file that was {size} when scanned.")
        });
        if entry.incomplete {
            ui.label("Parts of it could not be read, so there is more than shown.");
        }
        ui.label("Disk space is not freed until the Recycle Bin is emptied.");
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Move to Recycle Bin").clicked() {
                answer = Some(true);
            }
            if ui.button("Cancel").clicked() {
                answer = Some(false);
            }
        });
    });
    answer.or_else(|| modal.should_close().then_some(false))
}

/// The native handle of the window, or 0 if there is none to be had.
fn handle(window: &eframe::Frame) -> isize {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    }
}
