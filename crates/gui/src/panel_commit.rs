use crate::git;
use crate::git::LogEntry;
use db::Database;
use egui::Color32;
use egui::Id;
use egui::Panel;
use egui::RichText;
use egui::ScrollArea;
use egui::TextEdit;
use egui::Ui;
use std::path::PathBuf;

const PAGE_SIZE: usize = 5;

pub enum Action {
    Commit(String),
    Close,
}

/// Panel shown instead of tabs, used for committing the database to git.
pub struct PanelCommit {
    path: PathBuf,
    message: String,
    log: Vec<LogEntry>,
    log_exhausted: bool,
    diff: String,
    error: Option<String>,
    focus_message: bool,
}

impl PanelCommit {
    pub fn new(path: PathBuf) -> Self {
        let mut res = Self {
            path,
            message: String::new(),
            log: Vec::new(),
            log_exhausted: false,
            diff: String::new(),
            error: None,
            focus_message: true,
        };
        res.reload();
        res
    }

    /// Reloads history and diff, e.g. after the file has been saved or committed.
    pub fn reload(&mut self) {
        self.log.clear();
        self.log_exhausted = false;
        self.error = None;
        self.fetch_more();

        self.diff = match git::diff(&self.path) {
            Ok(diff) => diff,
            Err(err) => {
                self.error = Some(err.to_string());
                String::new()
            }
        };
    }

    fn fetch_more(&mut self) {
        match git::log(&self.path, self.log.len(), PAGE_SIZE) {
            Ok(entries) => {
                if entries.len() < PAGE_SIZE {
                    self.log_exhausted = true;
                }
                self.log.extend(entries);
            }
            Err(err) => {
                self.log_exhausted = true;
                self.error = Some(err.to_string());
            }
        }
    }

    pub fn update(&mut self, ui: &mut Ui, db: &Database) -> Option<Action> {
        let mut action = None;

        Panel::top("commit-message").show(ui, |ui| {
            ui.add_space(4.0);
            ui.label("Commit message");
            let edit = TextEdit::multiline(&mut self.message)
                .desired_rows(3)
                .desired_width(f32::INFINITY);
            let response = ui.add(edit);
            if self.focus_message {
                response.request_focus();
                self.focus_message = false;
            }

            ui.horizontal(|ui| {
                let can_commit = !self.message.trim().is_empty();
                if ui
                    .add_enabled(can_commit, egui::Button::new("Commit"))
                    .clicked()
                {
                    action = Some(Action::Commit(self.message.trim().to_owned()));
                }
                if ui.button("Cancel").clicked() {
                    action = Some(Action::Close);
                }
                if db.is_dirty() {
                    ui.label("Database will be saved before committing; the diff shows the last saved state.");
                }
            });
            if let Some(err) = &self.error {
                ui.colored_label(Color32::LIGHT_RED, err);
            }
            ui.add_space(4.0);
        });

        Panel::top("commit-log").show(ui, |ui| {
            ui.add_space(4.0);
            ui.label("History");
            let mut picked = None;
            ScrollArea::vertical()
                .max_height(ui.available_height() * 0.3)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for entry in &self.log {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&entry.hash).monospace().weak());
                            let label =
                                egui::Label::new(&entry.subject).sense(egui::Sense::click());
                            if ui
                                .add(label)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                picked = Some(entry.subject.clone());
                            }
                        });
                    }
                    if self.log.is_empty() {
                        ui.label("No commits");
                    }
                    if !self.log_exhausted && ui.button("Load more").clicked() {
                        self.fetch_more();
                    }
                });
            if let Some(text) = picked {
                if self.message.trim().is_empty() {
                    self.message = text;
                }
            }
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if self.diff.is_empty() && db.is_dirty() {
                ui.label("The saved file has no changes yet; the database has unsaved changes.");
                return;
            }

            let compact_id = Id::unique("commit-diff-compact");
            let mut compact: bool = ui
                .data_mut(|data| data.get_persisted(compact_id))
                .unwrap_or_default();
            ui.horizontal(|ui| {
                ui.heading("Diff");
                if ui.checkbox(&mut compact, "compact").changed() {
                    ui.data_mut(|data| data.insert_persisted(compact_id, compact));
                }
            });
            ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                if self.diff.is_empty() {
                    ui.label("No changes");
                }
                // Compact view drops everything before the first hunk (file headers),
                // then keeps only the added and removed lines.
                let lines = self
                    .diff
                    .lines()
                    .skip_while(|line| compact && !line.starts_with("@@"))
                    .filter(|line| !compact || line.starts_with(['+', '-']));
                for line in lines {
                    let is_header =
                        !compact && (line.starts_with("+++") || line.starts_with("---"));
                    let color = if is_header {
                        ui.visuals().text_color()
                    } else if line.starts_with('+') {
                        Color32::from_rgb(80, 180, 80)
                    } else if line.starts_with('-') {
                        Color32::from_rgb(210, 90, 90)
                    } else if line.starts_with("@@") {
                        Color32::from_rgb(90, 150, 220)
                    } else {
                        ui.visuals().text_color()
                    };
                    ui.add(egui::Label::new(RichText::new(line).monospace().color(color)).extend());
                }
            });
        });

        action
    }
}
