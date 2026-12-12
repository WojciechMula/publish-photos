use crate::application::Message as MainMessage;
use crate::confirm::Confirm;
use crate::gui::button;
use crate::help;
use crate::keyboard::KeyboardMapping;
use crate::select_tags::SelectTags;
use crate::select_tags::SelectTagsAction;
use crate::select_tags::TranslatedTagGroup;
use crate::style::Style;
use crate::tab_tag_groups::Message as TabMessage;
use crate::tab_tag_groups::MessageQueue as TabMessageQueue;
use const_format::formatcp as fmt;
use db::edit_tags::Action;
use db::Database;
use db::Selector;
use db::TagGroup;
use egui::Align;
use egui::CentralPanel;
use egui::Context;
use egui::Id;
use egui::Key;
use egui::Layout;
use egui::Panel;
use egui::Ui;
use std::collections::VecDeque;

const ID_PREFIX: &str = "model-edit-tag-group";

pub struct ModalEdit {
    title: String,

    name: String,
    enabled: bool,
    select_tags: SelectTags,
    original: Option<TagGroup>,

    state: ModalState,
    label_width: f32,

    pub queue: MessageQueue,
    pub keyboard_mapping: KeyboardMapping,
}

enum ModalState {
    NoChanges,
    Modified,
    NameError(String),
    TagError(String),
}

#[derive(Clone, Debug)]
pub enum Message {
    TagAction(SelectTagsAction),
    SetName(String),
    SetEnabled(bool),
    SaveAndExit,
    SoftClose,
    Undo,
}

impl Message {
    pub const fn name(&self) -> &str {
        match self {
            Self::SaveAndExit => help::SAVE_AND_EXIT,
            Self::SoftClose => help::SOFT_CLOSE,
            Self::Undo => help::UNDO,
            _ => unreachable!(),
        }
    }
}

impl From<Message> for TabMessage {
    fn from(val: Message) -> Self {
        Self::ModalEdit(val)
    }
}

impl From<SelectTagsAction> for Message {
    fn from(val: SelectTagsAction) -> Self {
        Self::TagAction(val)
    }
}

impl From<Action> for Message {
    fn from(val: Action) -> Self {
        Self::TagAction(val.into())
    }
}

type MessageQueue = VecDeque<Message>;

impl Default for ModalEdit {
    fn default() -> Self {
        Self {
            title: String::new(),
            select_tags: SelectTags::new(Id::unique(ID_PREFIX)),
            name: String::new(),
            enabled: true,
            original: None,
            queue: MessageQueue::new(),
            state: ModalState::NoChanges,
            label_width: 0.0,
            keyboard_mapping: Self::create_mapping(),
        }
    }
}

impl ModalEdit {
    pub fn new() -> Self {
        Self {
            title: "Create a new group".to_owned(),
            ..Default::default()
        }
    }

    pub fn edit(group: &TagGroup) -> Self {
        Self {
            title: "Editing group".to_owned(),
            select_tags: SelectTags::edit(Id::unique(ID_PREFIX), &group.tags),
            name: group.name.clone(),
            enabled: group.enabled,
            original: Some(group.clone()),
            ..Default::default()
        }
    }

    fn create_mapping() -> KeyboardMapping {
        fn msg(msg: Message) -> MainMessage {
            MainMessage::TabTagGroups(TabMessage::ModalEdit(msg))
        }

        KeyboardMapping::default()
            .key(Key::Escape, msg(Message::SoftClose))
            .ctrl(Key::S, msg(Message::SaveAndExit))
            .ctrl(Key::Z, msg(Message::Undo))
    }

    pub fn update(
        &mut self,
        ui: &mut Ui,
        style: &Style,
        db: &mut Database,
        tab_queue: &mut TabMessageQueue,
    ) {
        let ctx = ui.ctx();
        self.select_tags.init(ctx);

        while let Some(msg) = self.queue.pop_front() {
            self.handle_message(ctx, style, db, msg, tab_queue);
        }

        db.refresh_caches();

        if self.select_tags.available.is_empty() {
            for selector in db.picture_views.selectors.iter() {
                if matches!(selector, Selector::ByYear(_)) {
                    let view = db.get_tags_view(selector);
                    let group = TranslatedTagGroup::from_tags_view("", view.clone());
                    self.select_tags.available.push(group);
                }
            }
        }

        let mut queue = MessageQueue::new();
        self.draw(ui, style, &mut queue);

        while let Some(msg) = queue.pop_front() {
            self.queue.push_back(msg);
        }
    }

    fn handle_message(
        &mut self,
        ctx: &Context,
        style: &Style,
        db: &mut Database,
        msg: Message,
        tab_queue: &mut TabMessageQueue,
    ) {
        match msg {
            Message::TagAction(action) => {
                self.select_tags.update(ctx, action, db);
                self.validate(db);
            }
            Message::SetName(string) => {
                if self.name != string {
                    self.name = string;
                    self.validate(db);
                }
            }
            Message::SetEnabled(flag) => {
                self.enabled = flag;
                self.validate(db);
            }
            Message::SaveAndExit => {
                // Ctrl+S gets here even when the save button is disabled.
                if !matches!(self.state, ModalState::Modified) {
                    return;
                }

                if self.original.is_some() {
                    match db.update_group(self.mk_tag_group()) {
                        Ok(_) => tab_queue.push_back(TabMessage::CloseModal),
                        Err(_err) => (),
                    }
                } else {
                    match db.add_group(self.mk_tag_group()) {
                        Ok(_) => tab_queue.push_back(TabMessage::CloseModal),
                        Err(_err) => (),
                    }
                }
            }
            Message::SoftClose => {
                if self.is_modified() {
                    let save: TabMessage = Message::SaveAndExit.into();
                    let abandon: TabMessage = TabMessage::CloseModal;
                    let confirm = Confirm::unsaved_changes(
                        "Tags got changed.",
                        matches!(self.state, ModalState::Modified).then(|| save.into()),
                        abandon.into(),
                        style,
                    );
                    tab_queue.push_back(TabMessage::Confirm(confirm));
                } else {
                    tab_queue.push_back(TabMessage::CloseModal);
                }
            }
            Message::Undo => {
                self.queue.push_back(SelectTagsAction::Undo.into());
            }
        }
    }

    fn mk_tag_group(&self) -> TagGroup {
        TagGroup {
            id: self
                .original
                .as_ref()
                .map(|group| group.id)
                .unwrap_or_default(),
            name: self.name.clone(),
            tags: self.select_tags.tags.clone(),
            enabled: self.enabled,
        }
    }

    fn validate(&mut self, db: &Database) {
        if self.name.is_empty() {
            self.state = ModalState::NameError("name cannot be empty".to_string());
            return;
        }

        let duplicated_name = db
            .tag_groups
            .iter()
            .filter(|group| group.name == self.name)
            .any(|other| {
                self.original
                    .as_ref()
                    .is_none_or(|group| group.id != other.id)
            });

        if duplicated_name {
            self.state = ModalState::NameError("name alrady used".to_string());
            return;
        }

        if self.select_tags.tags.is_empty() {
            self.state = ModalState::TagError("no tags".to_string());
            return;
        }

        if self.is_modified() {
            self.state = ModalState::Modified;
        } else {
            self.state = ModalState::NoChanges;
        }
    }

    fn draw(&mut self, ui: &mut Ui, style: &Style, queue: &mut MessageQueue) {
        Panel::bottom(fmt!("{ID_PREFIX}-buttons")).show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if self.label_width == 0.0 {
                    self.label_width = crate::gui::max_size(&["Tags:", "Name:"], ui);
                }

                let can_save = matches!(self.state, ModalState::Modified);
                if button::save(ui, can_save, Some(style.button.save)) {
                    queue.push_back(Message::SaveAndExit);
                }
                if button::cancel(ui) {
                    queue.push_back(Message::SoftClose);
                }
            });
        });

        CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.heading(&self.title);
                    ui.separator();
                    self.draw_current(ui, style, queue);
                    ui.separator();
                    self.draw_all_tags(ui, style, queue);
                });
            });
        });
    }

    fn draw_current(&mut self, ui: &mut Ui, style: &Style, queue: &mut MessageQueue) {
        let err_color = ui.visuals().error_fg_color;

        ui.horizontal(|ui| {
            ui.horizontal(|ui| {
                ui.set_min_width(self.label_width);
                ui.label("Name:");
            });
            let mut name = self.name.clone();
            if ui.text_edit_singleline(&mut name).changed() {
                queue.push_back(Message::SetName(name));
            }

            if let ModalState::NameError(msg) = &self.state {
                ui.colored_label(err_color, msg);
            }
        });

        ui.horizontal(|ui| {
            ui.horizontal(|ui| {
                ui.set_min_width(self.label_width);
                ui.label("");
            });

            let mut flag = self.enabled;
            if ui.checkbox(&mut flag, "enabled").changed() {
                queue.push_back(Message::SetEnabled(flag));
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.horizontal(|ui| {
                ui.set_min_width(self.label_width);
                ui.label("Tags:");
            });
            if let ModalState::TagError(msg) = &self.state {
                ui.colored_label(err_color, msg);
            }
            if let Some(action) = self.select_tags.draw_selected_tags(ui, style) {
                queue.push_back(action.into());
            }
        });
    }

    fn draw_all_tags(&self, ui: &mut Ui, style: &Style, queue: &mut MessageQueue) {
        if let Some(action) = self.select_tags.draw_controls(ui, style) {
            queue.push_back(action.into());
        }

        ui.separator();

        if let Some(action) = self.select_tags.draw_tags(ui, style) {
            queue.push_back(action.into());
        }
    }

    fn is_modified(&self) -> bool {
        if let Some(original) = &self.original {
            self.name != original.name
                || self.select_tags.tags != original.tags
                || self.enabled != original.enabled
        } else {
            !self.name.is_empty() || !self.select_tags.tags.is_empty()
        }
    }

    pub fn try_close(&mut self) {
        self.queue.push_back(Message::SoftClose);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use db::TranslatedTag;

    #[test]
    fn saves_only_valid_changed_group() {
        let ctx = Context::default();
        let style = Style::default();
        let mut db = Database::default();
        let mut queue = TabMessageQueue::new();
        let mut modal = ModalEdit::new();
        let mut send = |msg, db: &mut Database, queue: &mut TabMessageQueue| {
            modal.handle_message(&ctx, &style, db, msg, queue);
        };

        // nothing changed
        send(Message::SaveAndExit, &mut db, &mut queue);
        // no tags
        send(Message::SetName("name".to_owned()), &mut db, &mut queue);
        send(Message::SaveAndExit, &mut db, &mut queue);
        assert!(db.tag_groups.is_empty());
        assert!(queue.is_empty());

        let tag = TranslatedTag::Untranslated("tag".to_owned());
        send(Action::AddTag(tag).into(), &mut db, &mut queue);
        send(Message::SaveAndExit, &mut db, &mut queue);
        assert_eq!(db.tag_groups.len(), 1);
        assert!(matches!(queue.pop_front(), Some(TabMessage::CloseModal)));
    }
}
