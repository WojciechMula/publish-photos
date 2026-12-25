use crate::clipboard::Clipboard;
use crate::clipboard::ClipboardKind;
use crate::clipboard::ClipboardValue;
use crate::confirm::Confirm;
use crate::confirm::ConfirmOption;
use crate::image_cache::ImageCache;
use crate::keyboard::KeyboardMapping;
use crate::modal::ModalWindowTrait;
use crate::modal_keyboard::ModalKeyboard;
use crate::modal_settings::ModalSettings;
use crate::panel_commit::Action as CommitAction;
use crate::panel_commit::PanelCommit;
use crate::style::Style;
use crate::tab_labels::TabLabels;
use crate::tab_posts::Message as TabPostsMessage;
use crate::tab_posts::TabPosts;
use crate::tab_species::Message as TabSpeciesMessage;
use crate::tab_species::TabSpecies;
use crate::tab_tag_groups::Message as TabTagGroupsMessage;
use crate::tab_tag_groups::TabTagGroups;
use crate::tab_tag_translations::Message as TabTagTranslationsMessage;
use crate::tab_tag_translations::TabTagTranslations;
use const_format::formatcp as fmt;
use db::edit_details::EditDetails;
use db::Database;
use db::PostId;
use eframe::egui::Context;
use egui::containers::menu::MenuButton;
use egui::style::ScrollAnimation;
use egui::vec2;
use egui::Align;
use egui::Button;
use egui::CornerRadius;
use egui::Id;
use egui::Key;
use egui::Layout;
use egui::Modal;
use egui::Panel;
use egui::Sense;
use egui::ViewportCommand;
use serde::Deserialize;
use serde::Serialize;
use std::collections::VecDeque;

use crate::icons::ICON_ARROW_DOWNWARD;
use crate::icons::ICON_CHECK_BOX;
use crate::icons::ICON_CHECK_BOX_OUTLINE_BLANK;
use crate::icons::ICON_COMMIT;
use crate::icons::ICON_HELP;
use crate::icons::ICON_REFRESH;
use crate::icons::ICON_SETTINGS;
use crate::icons::ICON_WARNING;

pub struct Application {
    db: Database,
    active_tab: Tab,

    species: TabSpecies,
    posts: TabPosts,
    tag_translations: TabTagTranslations,
    tag_groups: TabTagGroups,
    labels: TabLabels,

    under_git: bool,
    commit_panel: Option<PanelCommit>,

    modal_window: Vec<Box<dyn ModalWindowTrait>>,
    can_close: bool,
    style: Style,

    queue: MessageQueue,
    initialized: bool,
    image_cache: ImageCache,
    clipboard: Clipboard,

    keyboard_mapping: KeyboardMapping,
    save_mode: SaveMode,
}

pub type MessageQueue = VecDeque<Message>;

#[derive(Debug)]
pub enum Message {
    TabPosts(TabPostsMessage),
    TabSpecies(TabSpeciesMessage),
    TabTagGroups(TabTagGroupsMessage),
    TabTagTranslations(TabTagTranslationsMessage),
    OpenModal(Box<dyn ModalWindowTrait>),
    EditDetails(Vec<EditDetails>),
    Undo,
    UndoPost(PostId),
    Copy(ClipboardValue),
    CloseModal,
    SaveDatabase,
    RefreshDatabase,
    OpenCommit,
    CloseCommit,
    SaveCommitDatabase,
    Commit(String),
    SetStyle(Style),
    Confirm(Confirm),
    ConfirmResult(Option<Box<Message>>),
    SoftClose,
    AllowClose,
    MaximizeWindow,
    SelectTabPosts,
    SelectTabSpecies,
    SelectTabTagTranslations,
    SelectTabTagGroup,
    SelectTabLabels,
    OpenHelp,
    SelectSaveCommit,
    SelectSave,
}

impl Message {
    pub const fn name(&self) -> &str {
        match &self {
            Self::TabPosts(msg) => msg.name(),
            Self::TabSpecies(msg) => msg.name(),
            Self::TabTagGroups(msg) => msg.name(),
            Self::TabTagTranslations(msg) => msg.name(),
            Self::OpenModal(_) => unreachable!(),
            Self::EditDetails(_) => unreachable!(),
            Self::Undo => unreachable!(),
            Self::UndoPost(_) => unreachable!(),
            Self::Copy(..) => unreachable!(),
            Self::CloseModal => unreachable!(),
            Self::SaveDatabase => "save database",
            Self::RefreshDatabase => "refresh database",
            Self::OpenCommit => "commit database",
            Self::CloseCommit => unreachable!(),
            Self::SaveCommitDatabase => unreachable!(),
            Self::Commit(_) => unreachable!(),
            Self::SetStyle(_) => unreachable!(),
            Self::Confirm(_) => unreachable!(),
            Self::SoftClose => unreachable!(),
            Self::AllowClose => unreachable!(),
            Self::MaximizeWindow => unreachable!(),
            Self::SelectTabPosts => "select tab posts",
            Self::SelectTabSpecies => "select tab species",
            Self::SelectTabTagTranslations => "select tab tag translations",
            Self::SelectTabTagGroup => "select tab tag groups",
            Self::SelectTabLabels => "select tab labels",
            Self::OpenHelp => "keyboard shortcuts help",
            Self::ConfirmResult(_) => unreachable!(),
            Self::SelectSaveCommit => unreachable!(),
            Self::SelectSave => unreachable!(),
        }
    }
}

impl Clone for Message {
    fn clone(&self) -> Self {
        match self {
            Self::TabPosts(val) => Self::TabPosts(val.clone()),
            Self::TabSpecies(val) => Self::TabSpecies(val.clone()),
            Self::TabTagGroups(val) => Self::TabTagGroups(val.clone()),
            Self::TabTagTranslations(val) => Self::TabTagTranslations(val.clone()),
            Self::OpenModal(_) => unreachable!(),
            Self::EditDetails(val) => Self::EditDetails(val.clone()),
            Self::Undo => Self::Undo,
            Self::UndoPost(val) => Self::UndoPost(*val),
            Self::Copy(val) => Self::Copy(val.clone()),
            Self::CloseModal => Self::CloseModal,
            Self::SaveDatabase => Self::SaveDatabase,
            Self::RefreshDatabase => Self::RefreshDatabase,
            Self::OpenCommit => Self::OpenCommit,
            Self::CloseCommit => Self::CloseCommit,
            Self::SaveCommitDatabase => Self::SaveCommitDatabase,
            Self::Commit(val) => Self::Commit(val.clone()),
            Self::SetStyle(val) => Self::SetStyle(val.clone()),
            Self::Confirm(val) => Self::Confirm(val.clone()),
            Self::SoftClose => Self::SoftClose,
            Self::AllowClose => Self::AllowClose,
            Self::MaximizeWindow => Self::MaximizeWindow,
            Self::SelectTabPosts => Self::SelectTabPosts,
            Self::SelectTabSpecies => Self::SelectTabSpecies,
            Self::SelectTabTagTranslations => Self::SelectTabTagTranslations,
            Self::SelectTabTagGroup => Self::SelectTabTagGroup,
            Self::SelectTabLabels => Self::SelectTabLabels,
            Self::OpenHelp => Self::OpenHelp,
            Self::ConfirmResult(val) => {
                Self::ConfirmResult(val.as_ref().map(|boxed| Box::new(*boxed.clone())))
            }
            Self::SelectSaveCommit => Self::SelectSaveCommit,
            Self::SelectSave => Self::SelectSave,
        }
    }
}

impl From<EditDetails> for Message {
    fn from(act: EditDetails) -> Self {
        Message::EditDetails(vec![act])
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tab {
    Posts,
    Species,
    TagTranslations,
    TagGroups,
    Labels,
}

impl Tab {
    const fn name(&self) -> &str {
        match self {
            Self::Posts => "Posts",
            Self::Species => "Species",
            Self::TagTranslations => "Tag translations",
            Self::TagGroups => "Tag groups",
            Self::Labels => "Labels",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
enum SaveMode {
    SaveCommit,
    Save,
}

impl SaveMode {
    const fn name(&self) -> &'static str {
        match self {
            Self::SaveCommit => "Save and commit",
            Self::Save => "Save database",
        }
    }
}

impl Application {
    pub fn new(db: Database) -> Self {
        let mut queue = MessageQueue::new();
        queue.push_back(Message::MaximizeWindow);

        let under_git = crate::git::is_under_git(&db.rootpath);
        let keyboard_mapping = Self::create_mapping(under_git);

        let posts = TabPosts::new();
        let mut labels = TabLabels::new();
        labels.register_taken_shortcuts(&keyboard_mapping);
        posts.for_each_keymap(|keymap| {
            labels.register_taken_shortcuts(keymap);
        });

        Self {
            db,
            under_git,
            commit_panel: None,
            active_tab: Tab::Posts,
            modal_window: Vec::new(),
            species: TabSpecies::default(),
            posts,
            tag_translations: TabTagTranslations::default(),
            tag_groups: TabTagGroups::default(),
            labels,
            initialized: false,
            image_cache: ImageCache::new(),
            style: Style::default(),
            queue,
            can_close: false,
            keyboard_mapping,
            clipboard: Clipboard::default(),
            save_mode: SaveMode::Save,
        }
    }

    fn create_mapping(under_git: bool) -> KeyboardMapping {
        let mapping = KeyboardMapping::default()
            .key(Key::F1, Message::OpenHelp)
            .key(Key::F2, Message::SelectTabPosts)
            .key(Key::F3, Message::SelectTabSpecies)
            .key(Key::F4, Message::SelectTabTagTranslations)
            .key(Key::F5, Message::SelectTabTagGroup)
            .key(Key::F6, Message::SelectTabLabels)
            .ctrl(Key::S, Message::SaveDatabase);

        if under_git {
            mapping.ctrl(Key::M, Message::OpenCommit)
        } else {
            mapping
        }
    }

    fn keyboard(&mut self, ctx: &Context) {
        // 1. top-level modal window
        if let Some(window) = self.modal_window.last_mut() {
            if let Some(msg) = keyboard_action(ctx, window.keyboard_mapping()) {
                self.queue.push_back(msg);
            }
            return;
        }

        // 2. active tab/modal inside the tab (hidden while the commit panel is shown)
        if self.commit_panel.is_some() {
            // Global shortcuts are disabled here; only Escape closes the panel.
            if !ctx.egui_wants_keyboard_input()
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
            {
                self.queue.push_back(Message::CloseCommit);
            }
            return;
        }

        let keyboard_mapping = match self.active_tab {
            Tab::Posts => self.posts.get_keyboard_mapping(),
            Tab::Species => self.species.get_keyboard_mapping(),
            Tab::TagTranslations => &self.tag_translations.keyboard_mapping,
            Tab::TagGroups => self.tag_groups.get_keyboard_mapping(),
            Tab::Labels => &self.labels.keyboard_mapping,
        };

        if let Some(msg) = keyboard_action(ctx, keyboard_mapping) {
            self.queue.push_back(msg);
        }

        // 3. main winow
        if let Some(msg) = keyboard_action(ctx, &self.keyboard_mapping) {
            self.queue.push_back(msg);
        }
    }

    fn handle_message(&mut self, ctx: &Context, message: Message) {
        match message {
            Message::TabPosts(msg) => {
                self.posts.queue.push_back(msg);
            }
            Message::TabSpecies(msg) => {
                self.species.queue.push_back(msg);
            }
            Message::TabTagGroups(msg) => {
                self.tag_groups.queue.push_back(msg);
            }
            Message::TabTagTranslations(msg) => {
                self.tag_translations.queue.push_back(msg);
            }
            Message::EditDetails(actions) => {
                db::edit_details::apply(actions, &mut self.db);
            }
            Message::Undo => {
                if let Some(id) = db::edit_details::undo_last(&mut self.db) {
                    self.posts.queue.push_back(TabPostsMessage::Reveal(id));
                }
            }
            Message::UndoPost(id) => {
                db::edit_details::undo_post(id, &mut self.db);
            }
            Message::CloseModal => {
                let _ = self.modal_window.pop();
            }
            Message::Confirm(confirm) => {
                let window: Box<dyn ModalWindowTrait> = Box::new(confirm);
                self.queue.push_back(Message::OpenModal(window));
            }
            Message::SaveDatabase => {
                let _ = self.save_database();
            }
            Message::OpenCommit => {
                if self.under_git {
                    self.commit_panel = Some(PanelCommit::new(self.db.rootpath.clone()));
                }
            }
            Message::SaveCommitDatabase => {
                if self.save_database() {
                    if self.under_git {
                        self.commit_panel = Some(PanelCommit::new(self.db.rootpath.clone()));
                    }
                }
            }
            Message::CloseCommit => {
                self.commit_panel = None;
            }
            Message::Commit(text) => {
                if !self.save_database() {
                    return;
                }
                let path = self.db.rootpath.clone();
                match crate::git::commit(&path, &text) {
                    Ok(()) => {
                        self.commit_panel = None;
                    }
                    Err(err) => {
                        let confirm = Confirm::new(
                            format!("Cannot commit: {err}"),
                            vec![ConfirmOption::new("Close").with_key(Key::Escape)],
                        );
                        self.queue.push_back(Message::Confirm(confirm));
                    }
                }
            }
            Message::RefreshDatabase => {
                let text = match crate::sync_db::refresh(&mut self.db) {
                    Ok(0) => "No new photos found".to_owned(),
                    Ok(count) => format!("Imported {count} new photo(s)"),
                    Err(err) => format!("Cannot refresh database: {err}"),
                };
                let confirm = Confirm::new(
                    text,
                    vec![ConfirmOption::new("Close").with_key(Key::Escape)],
                );
                self.queue.push_back(Message::Confirm(confirm));
            }
            Message::SoftClose => {
                if !self.modal_window.is_empty() {
                    return;
                }

                if self.commit_panel.is_some() {
                    self.commit_panel = None;
                    return;
                }

                if self.posts.modal_opened() {
                    if self.active_tab == Tab::Posts {
                        self.posts.try_close_modal()
                    }
                    return;
                }

                if self.species.modal_opened() {
                    if self.active_tab == Tab::Species {
                        self.species.try_close_modal()
                    }
                    return;
                }

                if self.tag_groups.modal_opened() {
                    if self.active_tab == Tab::TagGroups {
                        self.tag_groups.try_close_modal()
                    }
                    return;
                }

                if self.db.is_dirty() {
                    let opt1 = ConfirmOption::new(fmt!("{ICON_WARNING} Discard all changes!"))
                        .with_message(Message::AllowClose)
                        .with_color(self.style.button.discard);

                    let opt2 = ConfirmOption::new("Continue editing").with_key(Key::Escape);

                    let confirm = Confirm::new(
                        "Database got changed, do you really want to quit?",
                        vec![opt1, opt2],
                    );
                    self.queue.push_back(Message::Confirm(confirm));

                    return;
                }

                self.queue.push_back(Message::AllowClose);
            }
            Message::AllowClose => {
                self.can_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Message::MaximizeWindow => {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
            Message::Copy(val) => {
                let (kind, text) = match val {
                    ClipboardValue::Generic(text) => (None, text),
                    ClipboardValue::Tags(text) => (Some(ClipboardKind::Tags), text),
                    ClipboardValue::Species(text) => (Some(ClipboardKind::Species), text),
                };

                if let Some(kind) = kind {
                    self.clipboard.copy(kind, text.clone());
                }
                ctx.copy_text(text);
            }
            Message::OpenModal(window) => {
                self.modal_window.push(window);
            }
            Message::SetStyle(style) => {
                self.style = style;
            }
            Message::SelectTabPosts => {
                self.active_tab = Tab::Posts;
            }
            Message::SelectTabSpecies => {
                self.active_tab = Tab::Species;
            }
            Message::SelectTabTagTranslations => {
                self.active_tab = Tab::TagTranslations;
            }
            Message::SelectTabTagGroup => {
                self.active_tab = Tab::TagGroups;
            }
            Message::SelectTabLabels => {
                self.active_tab = Tab::Labels;
            }
            Message::OpenHelp => {
                let window = ModalKeyboard::default()
                    .with_mapping(&self.keyboard_mapping)
                    .with_mapping(match self.active_tab {
                        Tab::Posts => self.posts.get_keyboard_mapping(),
                        Tab::Species => self.species.get_keyboard_mapping(),
                        Tab::TagTranslations => &self.tag_translations.keyboard_mapping,
                        Tab::TagGroups => self.tag_groups.get_keyboard_mapping(),
                        Tab::Labels => &self.labels.keyboard_mapping,
                    });

                let window: Box<dyn ModalWindowTrait> = Box::new(window);
                self.queue.push_back(Message::OpenModal(window));
            }
            Message::ConfirmResult(mut val) => {
                if let Some(msg) = val.take() {
                    self.queue.push_back(*msg);
                }

                self.queue.push_back(Message::CloseModal);
            }
            Message::SelectSaveCommit => {
                self.save_mode = SaveMode::SaveCommit;
            }
            Message::SelectSave => {
                self.save_mode = SaveMode::Save;
            }
        }
    }

    /// Saves the database; reports an error to the user and returns false on failure.
    fn save_database(&mut self) -> bool {
        let path = self.db.rootpath.to_path_buf();
        if let Err(err) = self.db.save(&path) {
            let confirm = Confirm::new(
                format!("Cannot save {}: {}", path.display(), err),
                vec![ConfirmOption::new("Close").with_key(Key::Escape)],
            );
            self.queue.push_back(Message::Confirm(confirm));
            return false;
        }
        true
    }

    fn load(&mut self, storage: &dyn eframe::Storage) {
        self.active_tab =
            eframe::get_value(storage, "main-active-tab").unwrap_or(self.active_tab.clone());
        self.style = eframe::get_value(storage, "main-style").unwrap_or(self.style.clone());
        self.save_mode =
            eframe::get_value(storage, "main-save-mode").unwrap_or(self.save_mode.clone());

        self.posts.load(storage);
        self.species.load(storage);
        self.labels.load(storage);
    }
}

impl eframe::App for Application {
    fn logic(&mut self, ctx: &eframe::egui::Context, frame: &mut eframe::Frame) {
        if !self.initialized {
            egui_extras::install_image_loaders(ctx);
            egui_material_icons::initialize(ctx);
            if let Some(storage) = frame.storage() {
                self.load(storage);
            }
            self.initialized = true;

            ctx.global_style_mut(|style| {
                style.scroll_animation = ScrollAnimation::none();
                style.animation_time = 0.0;

                style.visuals.popup_shadow = egui::Shadow::NONE;
                style.spacing.scroll.fade.size = 0.0;
                style.spacing.scroll.fade.strength = 0.0;

                let corner_radius = egui::CornerRadius::same(3);
                style.visuals.widgets.noninteractive.corner_radius = corner_radius;
                style.visuals.widgets.inactive.corner_radius = corner_radius;
                style.visuals.widgets.hovered.corner_radius = corner_radius;
                style.visuals.widgets.active.corner_radius = corner_radius;
                style.visuals.widgets.open.corner_radius = corner_radius;
            });
        }

        self.image_cache.load_requested(ctx);
        self.db.refresh_caches();

        self.keyboard(ctx);

        while let Some(msg) = self.queue.pop_front() {
            self.handle_message(ctx, msg);
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            if !self.can_close {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.queue.push_back(Message::SoftClose);
            }
        }

        match self.active_tab {
            Tab::Posts => self.posts.logic(ctx, &mut self.db, &mut self.queue),
            Tab::Species => self
                .species
                .logic(ctx, &self.style, &mut self.db, &mut self.queue),
            Tab::TagTranslations => self.tag_translations.logic(ctx, &mut self.db),
            Tab::TagGroups => self.tag_groups.logic(&mut self.db, &mut self.queue),
            Tab::Labels => self.labels.logic(ctx, &mut self.db),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.commit_panel.is_none() {
            Panel::top("main-window-controls").show(ui, |ui| {
                ui.columns_const::<2, ()>(|[col1, col2]| {
                    col1.horizontal(|ui| {
                        for tab in [
                            Tab::Posts,
                            Tab::Species,
                            Tab::TagTranslations,
                            Tab::TagGroups,
                            Tab::Labels,
                        ] {
                            ui.selectable_value(&mut self.active_tab, tab.clone(), tab.name());
                        }
                    });

                    col2.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        self.save_button(ui);

                        if ui.button(ICON_HELP).clicked() {
                            self.queue.push_back(Message::OpenHelp);
                        }
                    });
                });
            });
        }

        if let Some(panel) = &mut self.commit_panel {
            match panel.update(ui, &self.db) {
                Some(CommitAction::Commit(text)) => self.queue.push_back(Message::Commit(text)),
                Some(CommitAction::Close) => self.queue.push_back(Message::CloseCommit),
                None => {}
            }
        } else {
            self.update_tab(ui);
        }

        self.update_modals(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "main-active-tab", &self.active_tab);
        eframe::set_value(storage, "main-style", &self.style);
        eframe::set_value(storage, "main-save-mode", &self.save_mode);

        self.posts.save(storage);
        self.species.save(storage);
        self.labels.save(storage);
    }
}

impl Application {
    /// A split button: "Save database" and a dropdown with other database actions,
    /// drawn as a single rectangle divided into two parts.
    fn save_button(&mut self, ui: &mut egui::Ui) {
        ui.scope(|ui| {
            let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
            let radius = ui.visuals().widgets.inactive.corner_radius;

            // the parts overlap by the border width, so they share a single divider
            ui.spacing_mut().item_spacing.x = -stroke.width;
            // All states use the same border width, otherwise the parts change their size
            // (and move) when hovered. No expansion, so none of them sticks out.
            let widgets = &mut ui.visuals_mut().widgets;
            for visuals in [
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
                &mut widgets.open,
            ] {
                visuals.bg_stroke = stroke;
                visuals.expansion = 0.0;
            }

            let min_size = vec2(0.0, ui.spacing().interact_size.y);

            // right-to-left layout: the dropdown part goes first
            let arrow = Button::new(ICON_ARROW_DOWNWARD)
                .min_size(min_size)
                .corner_radius(CornerRadius {
                    nw: 0,
                    sw: 0,
                    ..radius
                });
            MenuButton::from_button(arrow).ui(ui, |ui| {
                if self.under_git {
                    let items = [
                        (SaveMode::Save, Message::SelectSave),
                        (SaveMode::SaveCommit, Message::SelectSaveCommit),
                    ];

                    for (mode, msg) in items {
                        let label = if self.save_mode == mode {
                            format!("{ICON_CHECK_BOX} {}", mode.name())
                        } else {
                            format!("{ICON_CHECK_BOX_OUTLINE_BLANK} {}", mode.name())
                        };

                        if ui.button(label).clicked() {
                            self.queue.push_back(msg);
                        }
                    }

                    ui.separator();

                    if ui.button(fmt!("{ICON_COMMIT} Commit")).clicked() {
                        self.queue.push_back(Message::OpenCommit);
                        ui.close();
                    }

                    ui.separator();
                }

                if ui.button(fmt!("{ICON_REFRESH} Refresh database")).clicked() {
                    self.queue.push_back(Message::RefreshDatabase);
                    ui.close();
                }

                ui.separator();

                if ui.button(fmt!("{ICON_SETTINGS} Settings")).clicked() {
                    let window: Box<dyn ModalWindowTrait> =
                        Box::new(ModalSettings::new(&self.style));
                    self.queue.push_back(Message::OpenModal(window));
                    ui.close();
                }
            });

            let mut save = Button::new(self.save_mode.name())
                .min_size(min_size)
                .corner_radius(CornerRadius {
                    ne: 0,
                    se: 0,
                    ..radius
                });
            if self.db.is_dirty() {
                save = save.fill(self.style.button.save_database);
            } else {
                save = save.sense(Sense::empty());
            }

            if ui.add(save).clicked() {
                match &self.save_mode {
                    SaveMode::Save => self.queue.push_back(Message::SaveDatabase),
                    SaveMode::SaveCommit => {
                        self.queue.push_back(Message::SaveDatabase);
                        self.queue.push_back(Message::OpenCommit);
                    }
                }
            }
        });
    }

    fn update_tab(&mut self, ui: &mut egui::Ui) {
        match self.active_tab {
            Tab::Posts => self.posts.update(
                ui,
                &mut self.image_cache,
                &self.style,
                &mut self.db,
                &self.clipboard,
            ),
            Tab::Species => {
                self.species
                    .update(ui, &mut self.image_cache, &self.style, &mut self.db)
            }
            Tab::TagTranslations => self.tag_translations.update(ui, &mut self.db),
            Tab::TagGroups => self.tag_groups.update(ui, &self.style, &mut self.db),
            Tab::Labels => self.labels.update(ui, &mut self.db, &mut self.queue),
        }
    }

    fn update_modals(&mut self, ui: &mut egui::Ui) {
        for (id, window) in self.modal_window.iter_mut().rev().enumerate() {
            let id = Id::unique(("modal-window", id));
            let mut modal = Modal::new(id);
            modal.area = modal
                .area
                .default_height(ui.ctx().content_rect().height() * 0.75);

            modal.show(ui, |ui| {
                window.update(
                    ui,
                    &mut self.image_cache,
                    &self.style,
                    &self.db,
                    &mut self.queue,
                );
            });
        }
    }
}

fn keyboard_action(ctx: &Context, keyboard_mapping: &KeyboardMapping) -> Option<Message> {
    if ctx.egui_wants_keyboard_input() {
        ctx.input_mut(|input_mut| keyboard_mapping.lookup_only_combined(input_mut))
    } else {
        ctx.input_mut(|input_mut| keyboard_mapping.lookup(input_mut))
    }
}
