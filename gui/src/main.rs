// Release builds are windowed programs, so no console appears behind them.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod disk;
mod explorer;
mod input;
mod tree;

use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use eframe::egui;
use treeline::{default_threads, format_size, scan_with, Entry, Monitor, MAX_DEPTH};

use input::PathField;
use tree::{Id, Tree};

const SIZE_WIDTH: f32 = 80.0;
const BAR_WIDTH: f32 = 140.0;
const INDENT: f32 = 18.0;
const ARROW_SIZE: f32 = 8.0;
/// How often the counts are redrawn during a scan.
const REFRESH: Duration = Duration::from_millis(100);

fn main() -> eframe::Result {
    let first = std::env::args_os().nth(1).map(PathBuf::from);
    eframe::run_native(
        "treeline",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([900.0, 600.0]),
            ..Default::default()
        },
        Box::new(move |creation| {
            let mut app = App::default();
            if let Some(path) = first {
                app.path.pick(path);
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

#[derive(Default)]
struct App {
    path: PathField,
    state: State,
    /// The last thing that went wrong outside of scanning.
    notice: Option<String>,
}

/// What the user asked of a row, applied once the rows have been drawn.
enum Action {
    Stop,
    Toggle(Id),
    Show(PathBuf, bool),
}

impl App {
    /// Scans the typed path on another thread, replacing any earlier result.
    fn start(&mut self, ctx: &egui::Context) {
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

    fn status(&self, ui: &mut egui::Ui) {
        if let State::Done(tree) = &self.state {
            let report = &tree.report;
            let mut text = format!(
                "{} in {} files",
                format_size(report.totals.bytes),
                report.totals.files
            );
            if !report.skipped.is_empty() {
                text += &format!(
                    "  ·  {} paths could not be read, so totals are low",
                    report.skipped.len()
                );
            }
            ui.horizontal(|ui| {
                ui.label(text);
                if let Some(space) = tree.space {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::ProgressBar::new(space.used_share())
                                .desired_width(BAR_WIDTH)
                                .text(format!("{:.0}% used", space.used_share() * 100.0)),
                        );
                        ui.label(format!(
                            "Drive: {} free of {}",
                            format_size(space.free),
                            format_size(space.total)
                        ));
                    });
                }
            });
        }
        if let Some(notice) = &self.notice {
            ui.colored_label(ui.visuals().error_fg_color, notice);
        }
    }

    fn contents(&mut self, ui: &mut egui::Ui) {
        let action = match &self.state {
            State::Idle => {
                ui.label("Choose a folder to see what is using its space.");
                None
            }
            State::Scanning { monitor, .. } => {
                let mut action = None;
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!(
                        "Scanning… {} in {} files so far",
                        format_size(monitor.bytes()),
                        monitor.files()
                    ));
                    if ui.button("Stop").clicked() {
                        action = Some(Action::Stop);
                    }
                });
                // Keeps the counts moving.
                ui.ctx().request_repaint_after(REFRESH);
                action
            }
            State::Stopped => {
                ui.label("Scan stopped. Press Scan to start again, or choose another folder.");
                None
            }
            State::Failed(message) => {
                ui.colored_label(ui.visuals().error_fg_color, message);
                None
            }
            State::Done(tree) => rows(ui, tree),
        };
        match action {
            Some(Action::Stop) => {
                self.stop();
                ui.ctx().request_repaint();
            }
            Some(Action::Toggle(id)) => {
                if let State::Done(tree) = &mut self.state {
                    tree.toggle(&id);
                    ui.ctx().request_repaint();
                }
            }
            Some(Action::Show(path, is_dir)) => {
                self.notice = explorer::show(&path, is_dir)
                    .err()
                    .map(|error| format!("Cannot open Explorer: {error}"));
            }
            None => {}
        }
    }
}

/// Draws the visible rows. Only those on screen are laid out.
fn rows(ui: &mut egui::Ui, tree: &Tree) -> Option<Action> {
    let mut action = None;
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::both().auto_shrink(false).show_rows(
        ui,
        height,
        tree.rows().len(),
        |ui, visible| {
            for id in &tree.rows()[visible] {
                // Rows keep their identity when others above them open or close.
                ui.push_id(id, |ui| {
                    if let Some(chosen) = row(ui, tree, id, height) {
                        action = Some(chosen);
                    }
                });
            }
        },
    );
    action
}

fn row(ui: &mut egui::Ui, tree: &Tree, id: &Id, height: f32) -> Option<Action> {
    let entry = tree.entry(id);
    let mut action = None;
    ui.horizontal(|ui| {
        ui.set_height(height);
        ui.allocate_ui_with_layout(
            egui::vec2(SIZE_WIDTH, height),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.set_min_width(SIZE_WIDTH);
                ui.monospace(format_size(entry.totals.bytes));
            },
        );
        let share = tree.share(id);
        ui.add(
            egui::ProgressBar::new(share)
                .desired_width(BAR_WIDTH)
                .desired_height(height - 4.0)
                .text(format!("{:.1}%", share * 100.0)),
        );
        ui.add_space(INDENT * (id.len() - 1) as f32);

        let toggled = arrow(ui, height, entry, tree.is_expanded(id));

        let mut name = entry.name.to_string_lossy().into_owned();
        if entry.is_dir {
            name.push('\\');
        }
        if entry.incomplete {
            name.push_str("  (incomplete)");
        }
        let label = ui.add(
            egui::Label::new(name)
                // Long or deeply indented names scroll sideways into view.
                .extend()
                .selectable(false)
                .sense(egui::Sense::click()),
        );

        if toggled || label.double_clicked() {
            action = Some(Action::Toggle(id.clone()));
        }
        label.context_menu(|ui| {
            let text = if entry.is_dir {
                "Open in Explorer"
            } else {
                "Show in Explorer"
            };
            if ui.button(text).clicked() {
                action = Some(Action::Show(tree.path(id), entry.is_dir));
                ui.close();
            }
            if ui.button("Copy path").clicked() {
                ui.ctx().copy_text(tree.path(id).display().to_string());
                ui.close();
            }
        });
    });
    action
}

/// The open or closed triangle beside anything that has children, and blank space
/// beside everything else. Returns whether it was clicked.
fn arrow(ui: &mut egui::Ui, height: f32, entry: &Entry, expanded: bool) -> bool {
    let size = egui::vec2(INDENT, height);
    if entry.children.is_empty() {
        ui.allocate_exact_size(size, egui::Sense::hover());
        return false;
    }
    let (area, response) = ui.allocate_exact_size(size, egui::Sense::click());
    // Painted rather than typed, so it does not depend on the font having it.
    let icon = response.clone().with_new_rect(egui::Rect::from_center_size(
        area.center(),
        egui::Vec2::splat(ARROW_SIZE),
    ));
    let openness = if expanded { 1.0 } else { 0.0 };
    egui::collapsing_header::paint_default_icon(ui, openness, &icon);
    response.clicked()
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.receive();
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui, frame));
        egui::Panel::bottom("status").show(ui, |ui| self.status(ui));
        egui::CentralPanel::default().show(ui, |ui| self.contents(ui));
    }
}
