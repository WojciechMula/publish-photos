use crate::application::Message as MainMessage;
use crate::application::MessageQueue as MainMessageQueue;
use crate::colors::select_color;
use crate::gui::button;
use crate::keyboard::KeyboardMapping;
use crate::labels::LabelEntry;
use crate::widgets::label_button;
use crate::widgets::Shortcut;
use const_format::formatcp as fmt;
use db::Database;
use egui::Button;
use egui::CentralPanel;
use egui::Context;
use egui::Event;
use egui::Grid;
use egui::Key;
use egui::KeyboardShortcut;
use egui::ScrollArea;
use egui::Ui;
use std::collections::BTreeMap;
use std::collections::HashSet;

use crate::icons::ICON_DELETE;

const ID_PREFIX: &str = "tab-labels";

#[derive(Default)]
pub struct TabLabels {
    pub keyboard_mapping: KeyboardMapping,
    show_only_enabled: bool,
    cache: BTreeMap<String, LabelEntry>,
    needs_sync: bool,
    new: String,
    wait_for_key: Option<String>,
    taken_shortcuts: HashSet<KeyboardShortcut>,
    shortcut_error: Option<String>,

    posts_version: u64,
    used_labels: HashSet<String>,
}

impl TabLabels {
    pub fn new() -> Self {
        Self {
            posts_version: u64::MAX,
            ..Default::default()
        }
    }

    pub fn register_taken_shortcuts(&mut self, km: &KeyboardMapping) {
        for (key, list) in km.iter() {
            for (modifiers, _) in list.iter() {
                let shortcut = KeyboardShortcut::new(*modifiers, *key);
                self.taken_shortcuts.insert(shortcut);
            }
        }
    }

    pub fn logic(&mut self, ctx: &Context, db: &mut Database) {
        self.refresh_cache(db);
        self.refresh_used_labels(db);
        self.read_key(ctx);
    }

    pub fn update(&mut self, ui: &mut Ui, db: &mut Database, main_queue: &mut MainMessageQueue) {
        CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut self.new);
                let new = self.new.trim();
                let enabled = !new.is_empty();
                let button = Button::new("➕Add new");
                if ui.add_enabled(enabled, button).clicked() {
                    self.cache.insert(new.to_owned(), LabelEntry::new(new));
                    self.needs_sync = true;
                    self.new.clear();
                }

                ui.separator();

                ui.checkbox(&mut self.show_only_enabled, "show only enabled")
            });

            ui.separator();

            ScrollArea::vertical()
                .id_salt(fmt!("{ID_PREFIX}-scroll-area"))
                .auto_shrink(false)
                .show(ui, |ui| {
                    self.show_entries(ui, main_queue);
                });
        });

        if self.needs_sync {
            crate::labels::update_db(db, &self.cache);
            self.needs_sync = false;
        }
    }

    fn show_entries(&mut self, ui: &mut Ui, main_queue: &mut MainMessageQueue) {
        let shortcut_color = ui.visuals().strong_text_color();

        enum Action {
            None,
            Remove(String),
            Enabled(String, bool),
            ShowOnImage(String, bool),
        }

        let mut action = Action::None;
        let mut any_visible = false;

        Grid::new((ID_PREFIX, "grid"))
            .num_columns(9)
            .striped(true)
            .show(ui, |ui| {
                for (id, entry) in self.cache.iter_mut() {
                    if self.show_only_enabled && !entry.enabled {
                        continue;
                    }

                    any_visible = true;

                    // column #0
                    if button::copy(ui, true) {
                        main_queue.push_back(MainMessage::Copy(entry.label.clone().into()));
                    }

                    // column #1
                    ui.add(label_button(&entry.label, entry.color, entry.text_color));

                    // column #2
                    ui.horizontal(|ui| {
                        if let Some(shortcut) = entry.shortcut.as_ref() {
                            ui.add(Shortcut::from_shortcut(shortcut).with_color(shortcut_color));
                        }
                    });

                    // column #3
                    ui.horizontal(|ui| match &mut self.wait_for_key {
                        None => {
                            if ui.button("change shortcut").clicked() {
                                self.shortcut_error = None;
                                self.wait_for_key = Some(id.clone());
                            }
                        }
                        Some(index) => {
                            if index == id {
                                if let Some(error) = &self.shortcut_error {
                                    ui.label(error);
                                } else {
                                    ui.label("press a key");
                                }
                            }
                        }
                    });

                    // column #4
                    if select_color(ui, &format!("{ID_PREFIX}-{id}-bg"), &mut entry.color) {
                        self.needs_sync = true;
                    }

                    // column #5
                    if select_color(ui, &format!("{ID_PREFIX}-{id}-fg"), &mut entry.text_color) {
                        self.needs_sync = true;
                    }

                    // column #6
                    let enabled = !self.used_labels.contains(&entry.label);
                    let btn = Button::new(ICON_DELETE);
                    if ui.add_enabled(enabled, btn).clicked() {
                        action = Action::Remove(id.clone());
                    }

                    // column #7
                    let mut flag = entry.enabled;
                    if ui.checkbox(&mut flag, "enabled").changed() {
                        action = Action::Enabled(id.clone(), flag);
                    }

                    // column #8
                    let mut flag = entry.show_on_image;
                    if ui.checkbox(&mut flag, "show on image").changed() {
                        action = Action::ShowOnImage(id.clone(), flag);
                    }

                    ui.end_row();
                }
            });

        if !any_visible {
            ui.label("no labels to show");
        }

        match action {
            Action::None => {}
            Action::Remove(id) => {
                self.cache.remove(&id);
                self.needs_sync = true;
            }
            Action::ShowOnImage(id, flag) => {
                if let Some(entry) = self.cache.get_mut(&id) {
                    entry.show_on_image = flag;
                    self.needs_sync = true;
                }
            }
            Action::Enabled(id, flag) => {
                if let Some(entry) = self.cache.get_mut(&id) {
                    entry.enabled = flag;
                    self.needs_sync = true;
                }
            }
        }
    }

    fn refresh_cache(&mut self, db: &Database) {
        if !self.cache.is_empty() {
            return;
        }

        self.cache = crate::labels::from_db(db);
    }

    fn refresh_used_labels(&mut self, db: &Database) {
        if self.posts_version == db.current_version.posts {
            return;
        }

        self.posts_version = db.current_version.posts;
        self.used_labels.clear();
        for post in db.posts.iter() {
            for label in post.labels.iter() {
                if !self.used_labels.contains(label) {
                    self.used_labels.insert(label.to_owned());
                }
            }
        }
    }

    fn read_key(&mut self, ctx: &Context) {
        if self.wait_for_key.is_none() {
            return;
        }

        let Some(shortcut) = ctx.input(|i| {
            for event in &i.events {
                if let Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    ..
                } = event
                {
                    return Some(KeyboardShortcut::new(*modifiers, *key));
                }
            }

            None
        }) else {
            return;
        };

        if shortcut.logical_key == Key::Escape {
            self.wait_for_key = None;
            return;
        }

        if shortcut.logical_key == Key::Delete {
            let id = self.wait_for_key.take().unwrap();
            if let Some(entry) = self.cache.get_mut(&id) {
                entry.shortcut = None;
                self.needs_sync = true;
            }
            return;
        }

        if self.taken_shortcuts.contains(&shortcut) {
            self.shortcut_error = Some("already taken".to_string());
            return;
        }

        let id = self.wait_for_key.take().unwrap();
        for (k, entry) in self.cache.iter_mut() {
            if *k == id {
                entry.shortcut = Some(shortcut);
            } else if entry.shortcut == Some(shortcut) {
                entry.shortcut = None;
            }
        }

        self.needs_sync = true;
    }

    pub fn load(&mut self, storage: &dyn eframe::Storage) {
        if let Some(value) =
            eframe::get_value::<bool>(storage, fmt!("{ID_PREFIX}-show-only-enabled"))
        {
            self.show_only_enabled = value;
        }
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(
            storage,
            fmt!("{ID_PREFIX}-show-only-enabled"),
            &self.show_only_enabled,
        );
    }
}
