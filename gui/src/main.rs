// Release builds are windowed programs, so no console appears behind them.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod disk;
mod explorer;
mod input;
mod recycle;
mod recycling;
mod tree;
mod view;

use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::thread;

use eframe::egui;
use treeline::{default_threads, scan_with, Monitor, MAX_DEPTH};

use input::PathField;
use recycling::Recycling;
use tree::Tree;
use view::Action;

/// The icon of the running window. The program file's own icon is added by
/// `build.rs`.
fn window_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/treeline.png"))
        .expect("the built-in icon is a valid PNG")
}

fn main() -> eframe::Result {
    let first = std::env::args_os().nth(1).map(PathBuf::from);
    eframe::run_native(
        "treeline",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([900.0, 600.0])
                .with_icon(window_icon()),
            ..Default::default()
        },
        Box::new(move |creation| {
            let mut app = App::default();
            if let Some(path) = first {
                app.path.argument(path);
                app.start(&creation.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    )
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Scanning {
        result: mpsc::Receiver<Result<Tree, String>>,
        monitor: Arc<Monitor>,
    },
    Stopped,
    Failed(String),
    Done(Tree),
}

impl State {
    fn tree(&self) -> Option<&Tree> {
        match self {
            State::Done(tree) => Some(tree),
            _ => None,
        }
    }

    fn tree_mut(&mut self) -> Option<&mut Tree> {
        match self {
            State::Done(tree) => Some(tree),
            _ => None,
        }
    }
}

#[derive(Default)]
struct App {
    path: PathField,
    state: State,
    /// The last thing that went wrong outside of scanning.
    notice: Option<String>,
    recycling: Recycling,
}

impl App {
    /// Scans the typed path on another thread, replacing any earlier result.
    fn start(&mut self, ctx: &egui::Context) {
        if self.recycling.is_busy() {
            return;
        }
        let Some(target) = self.path.target() else {
            return;
        };
        self.notice = None;
        let (sender, receiver) = mpsc::channel();
        let monitor = Arc::new(Monitor::default());
        let watched = Arc::clone(&monitor);
        let ctx = ctx.clone();
        let previous = std::mem::take(&mut self.state);
        thread::spawn(move || {
            // Freeing a large tree takes a while, so it happens here.
            drop(previous);
            // Explorer needs absolute paths later on.
            let result = std::path::absolute(&target).and_then(|root| {
                let threads = default_threads();
                let Some(report) = scan_with(&root, MAX_DEPTH, threads, &watched)? else {
                    return Ok(None);
                };
                // Asked here because a network drive can be slow to answer.
                let space = disk::space(&root).ok();
                let mut tree = Tree::new(root, report);
                tree.space = space;
                Ok(Some(tree))
            });
            let result = match result {
                Ok(Some(tree)) => Ok(tree),
                // Stopped, so nothing is waiting for an answer.
                Ok(None) => return,
                Err(error) => Err(format!("Cannot read {}: {error}", target.display())),
            };
            // The window may have closed in the meantime.
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        self.state = State::Scanning {
            result: receiver,
            monitor,
        };
    }

    /// Abandons the running scan. Its thread winds down on its own.
    fn stop(&mut self) {
        if let State::Scanning { monitor, .. } = &self.state {
            monitor.cancel();
            self.state = State::Stopped;
        }
    }

    fn receive(&mut self) {
        let State::Scanning { result, .. } = &self.state else {
            return;
        };
        self.state = match result.try_recv() {
            Ok(Ok(tree)) => State::Done(tree),
            Ok(Err(message)) => State::Failed(message),
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                State::Failed("The scan stopped unexpectedly.".into())
            }
        };
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, window: &eframe::Frame) {
        let idle = !matches!(self.state, State::Scanning { .. });
        let mut start = false;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(idle, |ui| {
                if ui.button("Browse…").clicked() {
                    // Tied to the window, so that it cannot get lost behind it.
                    let picker = rfd::FileDialog::new().set_parent(window);
                    if let Some(folder) = picker.pick_folder() {
                        self.path.pick(folder);
                        start = true;
                    }
                }
                start |= ui.button("Scan").clicked();
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.path.text)
                        .hint_text("Folder to scan")
                        .desired_width(f32::INFINITY),
                );
                if field.changed() {
                    self.path.edited();
                }
                start |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
        });
        if start {
            self.start(ui.ctx());
        }
    }

    fn contents(&mut self, ui: &mut egui::Ui) {
        let action = match &self.state {
            State::Idle => {
                ui.label("Choose a folder to see what is using its space.");
                None
            }
            State::Scanning { monitor, .. } => {
                if view::progress(ui, monitor) {
                    self.stop();
                    ui.ctx().request_repaint();
                }
                None
            }
            State::Stopped => {
                ui.label("Scan stopped. Press Scan to start again, or choose another folder.");
                None
            }
            State::Failed(message) => {
                ui.colored_label(ui.visuals().error_fg_color, message);
                None
            }
            State::Done(tree) => view::rows(ui, tree),
        };
        if let Some(action) = action {
            self.apply(action, ui.ctx());
        }
    }

    fn apply(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::Toggle(id) => {
                if let Some(tree) = self.state.tree_mut() {
                    tree.toggle(&id);
                    ctx.request_repaint();
                }
            }
            Action::AskToRecycle(id) => {
                self.recycling.ask(id);
                ctx.request_repaint();
            }
            Action::Show(path, is_dir) => {
                self.notice = explorer::show(&path, is_dir)
                    .err()
                    .map(|error| format!("Cannot open Explorer: {error}"));
            }
        }
    }
}

impl eframe::App for App {
    // Unlike `ui`, this also runs while the window is minimized.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(problem) = self.recycling.receive(ctx, self.state.tree_mut()) {
            self.notice = Some(problem);
        }
        self.recycling.delay_closing(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.receive();
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui, frame));
        egui::Panel::bottom("status").show(ui, |ui| {
            view::status(ui, self.state.tree(), self.notice.as_deref())
        });
        egui::CentralPanel::default().show(ui, |ui| self.contents(ui));
        if self.recycling.show(ui.ctx(), frame, self.state.tree()) {
            self.notice = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_icon_loads() {
        let icon = window_icon();

        assert_eq!((icon.width, icon.height), (256, 256));
    }
}
