//! Drawing the scan: its progress, the tree and the status bar.

use std::path::PathBuf;

use eframe::egui;
use treeline::{format_size, Entry, Monitor};

use crate::tree::{Id, Tree};

const SIZE_WIDTH: f32 = 80.0;
const BAR_WIDTH: f32 = 140.0;
const INDENT: f32 = 18.0;
const ARROW_SIZE: f32 = 8.0;

/// What the user asked of a row, to be done once the rows have been drawn.
pub enum Action {
    Toggle(Id),
    Show(PathBuf, bool),
    AskToRecycle(Id),
}

/// Shows how far a scan has got. Returns whether **Stop** was clicked.
pub fn progress(ui: &mut egui::Ui, monitor: &Monitor) -> bool {
    ui.horizontal(|ui| {
        // The spinner redraws every frame, which also keeps the counts moving.
        ui.spinner();
        // Ahead of the counts, whose changing width would move it.
        let stop = ui.button("Stop").clicked();
        ui.label(format!(
            "Scanning… {} in {} files so far",
            format_size(monitor.bytes()),
            monitor.files()
        ));
        stop
    })
    .inner
}

/// The totals of a finished scan, how full its drive is, and anything that has
/// gone wrong since.
pub fn status(ui: &mut egui::Ui, tree: Option<&Tree>, notice: Option<&str>) {
    if let Some(tree) = tree {
        totals(ui, tree);
    }
    if let Some(notice) = notice {
        ui.colored_label(ui.visuals().error_fg_color, notice);
    }
}

fn totals(ui: &mut egui::Ui, tree: &Tree) {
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

/// Draws the visible rows. Only those on screen are laid out.
pub fn rows(ui: &mut egui::Ui, tree: &Tree) -> Option<Action> {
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
            ui.separator();
            if ui.button("Move to Recycle Bin…").clicked() {
                action = Some(Action::AskToRecycle(id.clone()));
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
