mod species;

use crate::application::Message as MainMessage;
use crate::confirm::Confirm;
use crate::gui::add_image;
use crate::gui::button;
use crate::gui::icon_en;
use crate::gui::icon_pl;
use crate::help;
use crate::image_cache::ImageCache;
use crate::keyboard::KeyboardMapping;
use crate::search_box::SearchBox;
use crate::species_view::SpeciesViewAction;
use crate::style::Style;
use crate::tab_posts::ClipboardValue;
use crate::tab_posts::Message as TabMessage;
use crate::tab_posts::MessageQueue as TabMessageQueue;
use crate::widgets::HistoryInputAction;
use const_format::formatcp as fmt;
use db::edit_details::EditDetails;
use db::Database;
use db::PostId;
use db::PostSpecies;
use db::Species;
use db::SpeciesId;
use db::SpeciesIndex;
use egui::CentralPanel;
use egui::Checkbox;
use egui::Context;
use egui::Frame;
use egui::Id;
use egui::Key;
use egui::Label;
use egui::Layout;
use egui::Panel;
use egui::ScrollArea;
use egui::Ui;
use species::RecentSpecies;
use std::collections::VecDeque;

use crate::icons::ICON_MAGNIFICATION_LARGE;
use crate::icons::ICON_MAGNIFICATION_SMALL;

const ID_PREFIX: &str = "modal-post-species";

pub struct ModalSpecies {
    id: PostId,
    new: State,
    original: State,
    recent_species: RecentSpecies,
    recent_species_version: u64,
    search_box: SearchBox,
    species_hovered: Option<SpeciesIndex>,
    species_thumbnail_size: ThumbnailSize,
    first_run: bool,

    show_history: bool,
    history: Vec<SpeciesId>,

    pub queue: MessageQueue,
    pub keyboard_mapping: KeyboardMapping,
}

#[derive(Clone, PartialEq, Eq)]
struct State {
    species: PostSpecies,
    example: bool,
}

#[derive(Default, PartialEq, Eq, Clone, Copy, Debug)]
pub enum ThumbnailSize {
    #[default]
    Small,
    Large,
}

impl ThumbnailSize {
    const fn name(&self) -> &str {
        match self {
            Self::Small => fmt!("{ICON_MAGNIFICATION_SMALL} small"),
            Self::Large => fmt!("{ICON_MAGNIFICATION_LARGE} large"),
        }
    }

    const fn width(&self, style: &Style) -> f32 {
        match self {
            Self::Small => style.image.thumbnail_width,
            Self::Large => style.image.preview_width,
        }
    }
}

type MessageQueue = VecDeque<Message>;

#[derive(Clone, Debug)]
pub enum Message {
    RefreshView,
    SpeciesHovered(Option<SpeciesIndex>),
    SpeciesViewAction(SpeciesViewAction, SpeciesIndex),
    SetSpecies(SpeciesIndex),
    RevertSpecies,
    SetExample(bool),
    FilterByName(String),
    UnsetSpecies,
    SetNotApplicable,
    SoftClose,
    SaveAndExit,
    CancelAndExit,
    FocusSearch,
    ThumbnailSize(ThumbnailSize),
    SearchBoxAction(HistoryInputAction),
}

impl Message {
    pub const fn name(&self) -> &str {
        match self {
            Self::RefreshView => unreachable!(),
            Self::SpeciesHovered(_) => unreachable!(),
            Self::SpeciesViewAction { .. } => unreachable!(),
            Self::SetSpecies(_) => unreachable!(),
            Self::RevertSpecies => unreachable!(),
            Self::SetExample(_) => unreachable!(),
            Self::FilterByName(_) => unreachable!(),
            Self::UnsetSpecies => unreachable!(),
            Self::SetNotApplicable => unreachable!(),
            Self::SoftClose => help::SOFT_CLOSE,
            Self::SaveAndExit => help::SAVE_AND_EXIT,
            Self::CancelAndExit => unreachable!(),
            Self::FocusSearch => help::FOCUS_SEARCH,
            Self::ThumbnailSize(_) => unreachable!(),
            Self::SearchBoxAction(_) => unreachable!(),
        }
    }
}

impl From<Message> for TabMessage {
    fn from(val: Message) -> Self {
        Self::ModalSpecies(val)
    }
}

impl From<HistoryInputAction> for Message {
    fn from(val: HistoryInputAction) -> Self {
        Self::SearchBoxAction(val)
    }
}

impl ModalSpecies {
    pub fn new(id: PostId, db: &Database) -> Self {
        let post = db.post(&id);
        let original = State {
            species: post.species.clone(),
            example: post.is_example,
        };

        let new = original.clone();

        let mut res = Self {
            id,
            new,
            original,
            recent_species: RecentSpecies::default(),
            recent_species_version: 0,
            search_box: SearchBox::new(fmt!("{ID_PREFIX}-phrase")),
            species_hovered: None,
            species_thumbnail_size: ThumbnailSize::Small,
            queue: MessageQueue::new(),
            keyboard_mapping: Self::create_mapping(),
            first_run: true,
            show_history: true,
            history: Vec::new(),
        };

        res.queue.push_back(Message::RefreshView);
        res.queue.push_back(Message::FocusSearch);
        res
    }

    fn logic(
        &mut self,
        ctx: &Context,
        style: &Style,
        db: &mut Database,
        tab_queue: &mut TabMessageQueue,
    ) {
        if self.first_run {
            self.search_box.restore(ctx);
            self.history = ctx.data_mut(|data| {
                data.get_persisted(Id::unique((ID_PREFIX, "history")))
                    .unwrap_or_default()
            });
        }

        if self.first_run || self.recent_species_version != db.current_version.species {
            self.recent_species = RecentSpecies::new(self.id, &self.history, db);
            self.recent_species_version = db.current_version.species;
            self.queue.push_back(Message::RefreshView);
        }

        if self.first_run {
            self.first_run = false;
        }

        while let Some(message) = self.queue.pop_front() {
            self.handle_message(ctx, message, style, db, tab_queue);
        }
    }

    pub fn update(
        &mut self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &mut Database,
        tab_queue: &mut TabMessageQueue,
    ) {
        self.logic(ui.ctx(), style, db, tab_queue);
        let mut queue = MessageQueue::new();

        self.draw(ui, image_cache, style, db, tab_queue, &mut queue);

        while let Some(msg) = queue.pop_front() {
            self.queue.push_back(msg);
        }
    }

    fn create_mapping() -> KeyboardMapping {
        fn msg(msg: Message) -> MainMessage {
            MainMessage::TabPosts(msg.into())
        }

        KeyboardMapping::default()
            .key(Key::Escape, msg(Message::SoftClose))
            .key(Key::Slash, msg(Message::FocusSearch))
            .ctrl(Key::Slash, msg(Message::FocusSearch))
            .ctrl(Key::S, msg(Message::SaveAndExit))
    }

    fn handle_message(
        &mut self,
        ctx: &Context,
        message: Message,
        style: &Style,
        db: &mut Database,
        tab_queue: &mut TabMessageQueue,
    ) {
        match message {
            Message::SpeciesHovered(hovered) => {
                self.recent_species.for_each(|view| {
                    view.hovered = hovered;
                });
            }
            Message::RefreshView => {
                self.recent_species.for_each(|view| {
                    view.image_width = self.species_thumbnail_size.width(style);
                    view.set_filter(self.search_box.phrase().to_string(), db);
                    view.refresh_view(db);
                });
            }
            Message::FilterByName(value) => {
                self.recent_species.for_each(|view| {
                    view.set_filter(value.clone(), db);
                    view.refresh_view(db);
                });
            }
            Message::ThumbnailSize(ts) => {
                self.species_thumbnail_size = ts;
                self.recent_species.for_each(|view| {
                    view.image_width = self.species_thumbnail_size.width(style);
                });
            }
            Message::SetSpecies(index) => {
                if let Some(species) = db.species_by_index(&index) {
                    self.new.species = PostSpecies::Known(species.id());
                    self.new.example = false;
                }
            }
            Message::SetExample(flag) => {
                self.new.example = flag;
            }
            Message::RevertSpecies => {
                self.new = self.original.clone();
            }
            Message::UnsetSpecies => {
                self.new.reset();
            }
            Message::SetNotApplicable => {
                self.new.reset();
                self.new.species = PostSpecies::NotApplicable;
            }
            Message::SoftClose => {
                if self.is_modified() {
                    let save: TabMessage = Message::SaveAndExit.into();
                    let abandon: TabMessage = Message::CancelAndExit.into();
                    let confirm = Confirm::unsaved_changes(
                        "The species got changed.",
                        Some(save.into()),
                        abandon.into(),
                        style,
                    );
                    tab_queue.push_back(TabMessage::Confirm(confirm));
                } else {
                    self.search_box.persist(ctx);
                    tab_queue.push_back(TabMessage::CloseModal);
                }
            }
            Message::CancelAndExit => {
                self.search_box.persist(ctx);
                tab_queue.push_back(TabMessage::CloseModal);
            }
            Message::SaveAndExit => {
                self.search_box.persist(ctx);
                tab_queue.push_back(TabMessage::CloseModal);
                if self.is_modified() {
                    self.persist_history(ctx);

                    tab_queue.push_back(TabMessage::EditDetails(vec![
                        EditDetails::SetSpecies(self.id, self.new.species.clone()),
                        EditDetails::Example(self.id, self.new.example),
                    ]));
                }
            }
            Message::FocusSearch => {
                self.search_box.take_focus(ctx);
            }
            Message::SpeciesViewAction(action, index) => {
                if let Some(species) = db.species_mut_by_index(&index) {
                    match action {
                        SpeciesViewAction::SelectNext => species.next_example(),
                        SpeciesViewAction::SelectPrev => species.prev_example(),
                        SpeciesViewAction::Copy(val) => {
                            tab_queue.push_back(TabMessage::Copy(val));
                        }
                        SpeciesViewAction::Edit => {
                            tab_queue.push_back(TabMessage::EditSpeciesDetails(index));
                        }
                    }
                }
            }
            Message::SearchBoxAction(action) => {
                let changed = self.search_box.update(action);
                if changed {
                    let phrase = self.search_box.phrase().to_string();
                    self.queue.push_back(Message::FilterByName(phrase));
                }
            }
        }
    }

    fn persist_history(&mut self, ctx: &Context) {
        let Some(id) = self.new.species.id() else {
            return;
        };

        if let Some(pos) = self.history.iter().position(|species_id| species_id == id) {
            let hit = self.history.remove(pos);
            self.history.push(hit);
        } else {
            self.history.push(id.clone());
        }

        ctx.data_mut(|data| {
            let id = Id::unique((ID_PREFIX, "history"));
            data.insert_persisted(id, self.history.clone())
        });
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        tab_queue: &mut TabMessageQueue,
        queue: &mut MessageQueue,
    ) {
        Panel::left(fmt!("{ID_PREFIX}-left"))
            .resizable(true)
            .show(ui, |ui| {
                self.draw_header(ui, image_cache, style, db, tab_queue, queue);
            });

        Panel::bottom(fmt!("{ID_PREFIX}-bottom")).show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(egui::Align::Min), |ui| {
                if button::save(ui, self.is_modified(), Some(style.button.save)) {
                    queue.push_back(Message::SaveAndExit);
                }
                if button::cancel(ui) {
                    queue.push_back(Message::SoftClose);
                }
            });
        });

        CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered_justified(|ui| {
                ui.horizontal(|ui| {
                    if let Some(action) = self.search_box.show(ui) {
                        queue.push_back(action.into());
                    }

                    ui.separator();

                    let mut val = self.species_thumbnail_size;
                    for option in [ThumbnailSize::Small, ThumbnailSize::Large] {
                        ui.selectable_value(&mut val, option, option.name());
                    }

                    if val != self.species_thumbnail_size {
                        queue.push_back(Message::ThumbnailSize(val));
                    }

                    ui.separator();

                    if ui.button("➕Add new").clicked() {
                        let hint = self.search_box.phrase();
                        tab_queue.push_back(TabMessage::AddNewSpecies(hint.to_string()));
                    }
                });

                ui.separator();

                self.draw_species(ui, image_cache, style, db, queue);
            });
        });
    }

    fn draw_header(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        tab_queue: &mut TabMessageQueue,
        queue: &mut MessageQueue,
    ) {
        let post = db.post(&self.id);

        self.view_species(ui, db, tab_queue, queue);

        ui.separator();

        if !post.pl.is_empty() || !post.en.is_empty() {
            if !post.pl.is_empty() {
                ui.horizontal(|ui| {
                    let label = Label::new(&post.pl).truncate();
                    icon_pl(ui);
                    ui.add(label);
                });
            }

            if !post.en.is_empty() {
                ui.horizontal(|ui| {
                    let label = Label::new(&post.en).truncate();
                    icon_en(ui);
                    ui.add(label);
                });
            }

            ui.separator();
        }

        ScrollArea::vertical()
            .id_salt(fmt!("{ID_PREFIX}-pictures-scroll"))
            .show(ui, |ui| {
                add_image(
                    ui,
                    &post.file,
                    image_cache,
                    style.image.preview_width,
                    style.image.radius,
                );
            });
    }

    fn view_species(
        &self,
        ui: &mut Ui,
        db: &Database,
        tab_queue: &mut TabMessageQueue,
        queue: &mut MessageQueue,
    ) {
        if let Some(species) = db.species_of(&self.new.species) {
            ui.horizontal(|ui| {
                ui.heading("Selected species");
                if ui.button("Edit").clicked() {
                    tab_queue.push_back(TabMessage::EditSpeciesDetails(species.index));
                }
                let enabled = true;
                if button::copy(ui, enabled) {
                    let cv = ClipboardValue::species(species.id().into());
                    tab_queue.push_back(cv.into());
                }
            });

            ui.horizontal(|ui| {
                if ui.button("🗙 Clear").clicked() {
                    queue.push_back(Message::UnsetSpecies);
                }
                if ui.button("No species").clicked() {
                    queue.push_back(Message::SetNotApplicable);
                }
            });

            self.draw_species_details(ui, species);

            let mut flag = self.new.example;

            let unchanged_species = self.original.species == self.new.species;
            let changed_is_example = self.original.example != self.new.example;
            let label = if unchanged_species && changed_is_example {
                "is example (modified)"
            } else {
                "is example"
            };

            if ui.checkbox(&mut flag, label).changed() {
                queue.push_back(Message::SetExample(flag));
            }
        } else {
            ui.heading("Selected species");

            if self.new.species == PostSpecies::NotApplicable {
                ui.label("this post has no species");
                if ui.button("🗙 Clear").clicked() {
                    queue.push_back(Message::UnsetSpecies);
                }
            } else {
                ui.label("no species selected");
                if ui.button("No species").clicked() {
                    queue.push_back(Message::SetNotApplicable);
                }
            }
        }

        if self.original.species.id().is_some() && self.original.species != self.new.species {
            ui.separator();

            ui.heading("Previous species");
            if let Some(species) = db.species_of(&self.original.species) {
                if ui.button("🗙 Revert").clicked() {
                    queue.push_back(Message::RevertSpecies);
                }

                self.draw_species_details(ui, species);
            } else {
                ui.label("no species found");
            }

            let mut flag = self.original.example;
            let cb = Checkbox::new(&mut flag, "is example");
            ui.add_enabled(false, cb);
        }
    }

    fn draw_species_details(&self, ui: &mut Ui, species: &Species) {
        Frame::new()
            .inner_margin(5.0)
            .outer_margin(5.0)
            .fill(ui.visuals().faint_bg_color)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    crate::species_view::format_latin(ui, species);
                });

                if !species.pl.is_empty() {
                    ui.horizontal(|ui| {
                        crate::species_view::format_pl(ui, species);
                    });
                }

                if !species.en.is_empty() {
                    ui.horizontal(|ui| {
                        crate::species_view::format_en(ui, species);
                    });
                }
            });
    }

    fn draw_species(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        queue: &mut MessageQueue,
    ) {
        ScrollArea::vertical()
            .id_salt(fmt!("{ID_PREFIX}-species-scroll"))
            .show(ui, |ui| {
                self.draw_species_aux(ui, image_cache, style, db, queue);
            });
    }

    fn draw_species_aux(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        queue: &mut MessageQueue,
    ) {
        let items = [
            ("History", &self.recent_species.history, self.show_history),
            ("This day", &self.recent_species.day, true),
            ("This month", &self.recent_species.month, true),
            ("All else", &self.recent_species.remaining, true),
        ];

        ui.style_mut().interaction.selectable_labels = false;

        let mut hovered_set = false;
        let mut hovered_species: Option<SpeciesIndex> = None;
        for (label, collection, visible) in items {
            if collection.is_empty() || !visible {
                continue;
            }

            ui.label(label);

            let resp = collection.render(ui, image_cache, style, db);
            if let Some(hovered) = resp.hovered {
                hovered_set = true;
                if hovered.is_some() {
                    hovered_species = hovered;
                }
            }
            if let Some(clicked) = resp.clicked {
                queue.push_back(Message::SetSpecies(clicked));
            }
            if let Some((action, id)) = resp.species_view_action {
                queue.push_back(Message::SpeciesViewAction(action, id));
            }
        }

        if hovered_set && hovered_species != self.species_hovered {
            queue.push_back(Message::SpeciesHovered(hovered_species));
        }
    }

    fn is_modified(&self) -> bool {
        self.new != self.original
    }

    pub fn try_close(&mut self) {
        self.queue.push_back(Message::SoftClose);
    }
}

impl State {
    fn reset(&mut self) {
        self.species = PostSpecies::Unset;
        self.example = false;
    }
}
