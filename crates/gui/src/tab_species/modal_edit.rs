use crate::application::Message as MainMessage;
use crate::confirm::Confirm;
use crate::gui::add_image;
use crate::gui::button;
use crate::gui::icon_en;
use crate::gui::icon_pl;
use crate::help;
use crate::image_cache::ImageCache;
use crate::keyboard::KeyboardMapping;
use crate::style::Style;
use crate::tab_species::Message as TabMessage;
use crate::tab_species::MessageQueue as TabMessageQueue;
use const_format::formatcp as fmt;
use db::Database;
use db::Latin;
use db::Species;
use db::SpeciesId;
use db::SpeciesIndex;
use db::TaxonomicRank;
use egui::Align;
use egui::CentralPanel;
use egui::ComboBox;
use egui::Grid;
use egui::Key;
use egui::Layout;
use egui::Panel;
use egui::ScrollArea;
use egui::TextEdit;
use egui::Ui;
use std::collections::BTreeSet;
use std::collections::VecDeque;
use url::Url;

use crate::icons::ICON_ADD;
use crate::icons::ICON_CONTENT_PASTE;
use crate::icons::ICON_DELETE;

const ID_PREFIX: &str = "modal-edit-species";

pub struct ModalEdit {
    original: Option<Species>,
    new: Species,
    can_save: Result<bool, String>,
    /// Latin name and rank of a species assigned to posts cannot be changed.
    id_locked: bool,
    categories: BTreeSet<String>,

    pub queue: MessageQueue,
    pub keyboard_mapping: KeyboardMapping,
}

type MessageQueue = VecDeque<Message>;

#[derive(Clone, Debug)]
pub enum Message {
    SoftClose,
    SaveAndExit,
    CancelAndExit,
    ChangeLatin(Latin),
    ChangeTaxonomicRank(TaxonomicRank),
    AddPolish,
    ChangePolish(usize, String),
    DelPolish(usize),

    AddEnglish,
    ChangeEnglish(usize, String),
    DelEnglish(usize),

    ChangeInsektariumPl(String),
    ChangeWikipediaPl(String),
    ChangeWikipediaEn(String),
    ChangeCategory(Option<String>),
}

impl Message {
    pub const fn name(&self) -> &str {
        match self {
            Self::SoftClose => help::SOFT_CLOSE,
            Self::SaveAndExit => help::SAVE_AND_EXIT,
            Self::CancelAndExit => unreachable!(),
            Self::ChangeLatin(_) => unreachable!(),
            Self::ChangeTaxonomicRank(_) => unreachable!(),
            Self::ChangePolish(..) => unreachable!(),
            Self::AddPolish => unreachable!(),
            Self::DelPolish(..) => unreachable!(),
            Self::ChangeEnglish(..) => unreachable!(),
            Self::AddEnglish => unreachable!(),
            Self::DelEnglish(..) => unreachable!(),
            Self::ChangeWikipediaPl(_) => unreachable!(),
            Self::ChangeInsektariumPl(_) => unreachable!(),
            Self::ChangeWikipediaEn(_) => unreachable!(),
            Self::ChangeCategory(_) => unreachable!(),
        }
    }
}

impl From<Message> for TabMessage {
    fn from(val: Message) -> Self {
        Self::ModalEdit(val)
    }
}

impl ModalEdit {
    pub fn new() -> Self {
        Self {
            can_save: Ok(false),
            id_locked: false,
            original: None,
            new: Species::default(),
            queue: MessageQueue::new(),
            categories: BTreeSet::new(),
            keyboard_mapping: Self::create_mapping(),
        }
    }

    pub fn new_with_hint(hint: String, db: &Database) -> Self {
        let mut modal = Self::new();
        modal.new.latin = hint.into();
        modal.validate(db);

        modal
    }

    pub fn edit(id: SpeciesId, db: &Database) -> Self {
        if let Some(original) = db.species_by_id(&id) {
            let original = original.clone();
            let new = original.clone();

            Self {
                can_save: Ok(false),
                id_locked: db.is_species_used(&id),
                original: Some(original),
                new,
                queue: MessageQueue::new(),
                categories: BTreeSet::new(),
                keyboard_mapping: Self::create_mapping(),
            }
        } else {
            Self::new()
        }
    }

    pub fn species_index(&self) -> Option<SpeciesIndex> {
        self.original.as_ref().map(|species| species.index)
    }

    pub fn update(
        &mut self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &mut Database,
        tab_queue: &mut TabMessageQueue,
    ) {
        self.update_categories(db);
        self.update_id_locked(db);

        while let Some(msg) = self.queue.pop_front() {
            self.handle_message(style, db, msg, tab_queue);
        }

        let mut queue = MessageQueue::new();
        self.draw(ui, image_cache, style, &mut queue);

        while let Some(msg) = queue.pop_front() {
            self.queue.push_back(msg);
        }
    }

    fn create_mapping() -> KeyboardMapping {
        KeyboardMapping::default()
            .key(
                Key::Escape,
                MainMessage::TabSpecies(Message::SoftClose.into()),
            )
            .ctrl(Key::S, MainMessage::TabSpecies(Message::SaveAndExit.into()))
    }

    fn handle_message(
        &mut self,
        style: &Style,
        db: &mut Database,
        message: Message,
        tab_queue: &mut TabMessageQueue,
    ) {
        match message {
            Message::SoftClose => {
                if self.is_modified() {
                    self.validate(db);

                    let save: TabMessage = Message::SaveAndExit.into();
                    let abandon: TabMessage = Message::CancelAndExit.into();
                    let confirm = Confirm::unsaved_changes(
                        "The species data got changed.",
                        matches!(self.can_save, Ok(true)).then(|| save.into()),
                        abandon.into(),
                        style,
                    );
                    tab_queue.push_back(TabMessage::Confirm(confirm));
                } else {
                    tab_queue.push_back(TabMessage::CloseModal);
                }
            }
            Message::CancelAndExit => {
                tab_queue.push_back(TabMessage::CloseModal);
            }
            Message::SaveAndExit => {
                // Ctrl+S gets here even when the save button is disabled.
                // Validate again: the database could change in the meantime.
                self.validate(db);
                if !matches!(self.can_save, Ok(true)) {
                    return;
                }

                let species = self.sanitized();
                if self.original.is_some() {
                    db.update_species(&species);
                } else {
                    db.add_species(&species);
                }
                tab_queue.push_back(TabMessage::RefreshView);
                tab_queue.push_back(TabMessage::CloseModal);
            }
            Message::ChangeLatin(text) => {
                self.new.latin = text;
                self.validate(db);
            }
            Message::ChangeTaxonomicRank(rank) => {
                self.new.taxonomic_rank = rank;
                self.validate(db);
            }
            Message::AddPolish => {
                self.new.pl.push("".to_owned());
                self.validate(db);
            }
            Message::DelPolish(id) => {
                if self.new.pl.get(id).is_some() {
                    self.new.pl.remove(id);
                }
                self.validate(db);
            }
            Message::ChangePolish(id, text) => {
                if let Some(val) = self.new.pl.get_mut(id) {
                    *val = text;
                } else if self.new.pl.is_empty() {
                    self.new.pl.push(text);
                }
                self.validate(db);
            }
            Message::AddEnglish => {
                self.new.en.push("".to_owned());
                self.validate(db);
            }
            Message::DelEnglish(id) => {
                if self.new.en.get(id).is_some() {
                    self.new.en.remove(id);
                }
                self.validate(db);
            }
            Message::ChangeEnglish(id, text) => {
                if let Some(val) = self.new.en.get_mut(id) {
                    *val = text;
                } else if self.new.en.is_empty() {
                    self.new.en.push(text);
                }
                self.validate(db);
            }
            Message::ChangeWikipediaPl(text) => {
                self.new.wikipedia_pl = text;
                self.validate(db);
            }
            Message::ChangeInsektariumPl(text) => {
                self.new.insektarium_pl = text;
                self.validate(db);
            }
            Message::ChangeWikipediaEn(text) => {
                self.new.wikipedia_en = text;
                self.validate(db);
            }
            Message::ChangeCategory(maybe_text) => {
                self.new.category = maybe_text;
                self.validate(db);
            }
        }
    }

    fn update_id_locked(&mut self, db: &Database) {
        self.id_locked = self
            .original
            .as_ref()
            .is_some_and(|species| db.is_species_used(&species.id()));
    }

    fn validate(&mut self, db: &Database) {
        // Posts can get the species assigned while the window is open.
        self.update_id_locked(db);
        if self.id_locked
            && self
                .original
                .as_ref()
                .is_some_and(|species| species.id() != self.new.id())
        {
            self.can_save = Err("species is assigned to posts".to_string());
            return;
        }

        let new = self.sanitized();

        if new.latin.is_empty() {
            self.can_save = Err("name cannot be empty".to_string());
            return;
        }

        // A locked name cannot be fixed, so do not complain about it.
        if !self.id_locked && starts_lowercase(new.latin.as_str()) {
            self.can_save = Err("latin name must be capitalized".to_string());
            return;
        }

        if new.pl.iter().any(|name| starts_lowercase(name)) {
            self.can_save = Err("Polish name must be capitalized".to_string());
            return;
        }

        if new.en.iter().any(|name| starts_with_the(name)) {
            self.can_save = Err("English name cannot start with \"the\"".to_string());
            return;
        }

        if new.en.iter().any(|name| starts_lowercase(name)) {
            self.can_save = Err("English name must be capitalized".to_string());
            return;
        }

        let duplicated_name = db
            .species
            .iter()
            .filter(|species| {
                species.taxonomic_rank == new.taxonomic_rank
                    && species.latin.as_str().trim() == new.latin.as_str().trim()
            })
            .any(|other| {
                self.original
                    .as_ref()
                    .is_none_or(|species| species.index != other.index)
            });

        if duplicated_name {
            self.can_save = Err("species already defined".to_string());
            return;
        }

        self.can_save = Ok(self.is_modified());
    }

    /// The species as it is going to be saved.
    fn sanitized(&self) -> Species {
        let mut species = self.new.clone();

        // Trimming a locked name would rename the species.
        if !self.id_locked {
            species.latin = species.latin.as_str().trim().into();
        }

        for names in [&mut species.pl, &mut species.en] {
            for name in names.iter_mut() {
                *name = name.trim().to_owned();
            }
            names.retain(|name| !name.is_empty());
        }

        species.category = species
            .category
            .map(|category| category.trim().to_owned())
            .filter(|category| !category.is_empty());

        species
    }

    fn update_categories(&mut self, db: &Database) {
        if !self.categories.is_empty() {
            return;
        }

        let mut tmp = BTreeSet::<String>::new();
        for species in &db.species {
            if let Some(category) = &species.category {
                if !tmp.contains(category) {
                    tmp.insert(category.clone());
                }
            }
        }

        self.categories = tmp;
    }

    fn draw(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        queue: &mut MessageQueue,
    ) {
        Panel::left(fmt!("{ID_PREFIX}-left"))
            .resizable(false)
            .show(ui, |ui| {
                if let Some(species) = &self.original {
                    ScrollArea::vertical()
                        .id_salt(fmt!("{ID_PREFIX}-pictures-scroll"))
                        .show(ui, |ui| {
                            for meta in &species.examples {
                                add_image(
                                    ui,
                                    meta,
                                    image_cache,
                                    style.image.preview_width,
                                    style.image.radius,
                                );
                            }
                        });
                } else {
                    ui.label("no images");
                }
            });

        Panel::bottom(fmt!("{ID_PREFIX}-bottom")).show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if button::save(
                    ui,
                    matches!(self.can_save, Ok(true)),
                    Some(style.button.save),
                ) {
                    queue.push_back(Message::SaveAndExit);
                }
                if button::cancel(ui) {
                    queue.push_back(Message::SoftClose);
                }
            });
        });

        CentralPanel::default().show(ui, |ui| {
            self.draw_details(ui, queue);
        });
    }

    fn draw_details(&self, ui: &mut Ui, queue: &mut MessageQueue) {
        Grid::new(fmt!("{ID_PREFIX}-species-details"))
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("Latin");
                ui.horizontal(|ui| {
                    let locked_hint = "Cannot be changed: the species is assigned to posts";
                    if self.id_locked {
                        // A `&str` buffer is read-only, but still can be selected and copied.
                        let mut latin = self.new.latin.as_str();
                        let color = ui.visuals().weak_text_color();
                        ui.add(TextEdit::singleline(&mut latin).text_color(color))
                            .on_hover_text(locked_hint);
                    } else if let Some(val) = edit(ui, (&self.new.latin).into()) {
                        queue.push_back(Message::ChangeLatin(val.into()));
                    }

                    ui.add_enabled_ui(!self.id_locked, |ui| {
                        let mut tr = self.new.taxonomic_rank;
                        ComboBox::from_id_salt(fmt!("{ID_PREFIX}-tr"))
                            .selected_text(taxonomic_rank_label(tr))
                            .show_ui(ui, |ui| {
                                for val in TaxonomicRank::ALL.iter().rev() {
                                    ui.horizontal(|ui| {
                                        ui.selectable_value(
                                            &mut tr,
                                            *val,
                                            taxonomic_rank_label(*val),
                                        );
                                    });
                                }
                            });

                        if tr != self.new.taxonomic_rank {
                            queue.push_back(Message::ChangeTaxonomicRank(tr));
                        }
                    })
                    .response
                    .on_disabled_hover_text(locked_hint);

                    if let Err(msg) = &self.can_save {
                        let color = ui.visuals().error_fg_color;
                        ui.colored_label(color, msg);
                    }
                });

                ui.end_row();

                ui.separator();
                ui.end_row();

                if !self.new.pl.is_empty() {
                    for (id, text) in self.new.pl.iter().enumerate() {
                        icon_pl(ui);
                        ui.horizontal(|ui| {
                            if let Some(val) = edit(ui, text) {
                                queue.push_back(Message::ChangePolish(id, val));
                            }
                            if id == 0 {
                                if ui.button(ICON_ADD).clicked() {
                                    queue.push_back(Message::AddPolish);
                                }
                            } else {
                                if ui.button(ICON_DELETE).clicked() {
                                    queue.push_back(Message::DelPolish(id));
                                }
                            }
                        });
                        ui.end_row();
                    }
                } else {
                    icon_pl(ui);
                    ui.horizontal(|ui| {
                        let empty = String::new();
                        if let Some(val) = edit(ui, &empty) {
                            queue.push_back(Message::ChangePolish(0, val));
                        }
                    });
                    ui.end_row();
                }

                ui.label("wiki");
                ui.horizontal(|ui| {
                    if let Some(val) = edit(ui, &self.new.wikipedia_pl) {
                        queue.push_back(Message::ChangeWikipediaPl(val));
                    }

                    if is_hyperlink(&self.new.wikipedia_pl) {
                        ui.hyperlink_to("visit", &self.new.wikipedia_pl);
                    } else {
                        if let Some(url) = search_url(
                            "https://pl.wikipedia.org/w/index.php",
                            "search",
                            &self.new.latin,
                        ) {
                            ui.hyperlink_to("search", url);
                        }
                    }
                });
                ui.end_row();

                ui.label("insektarium");
                ui.horizontal(|ui| {
                    if let Some(val) = edit(ui, &self.new.insektarium_pl) {
                        queue.push_back(Message::ChangeInsektariumPl(val));
                    }

                    if is_hyperlink(&self.new.insektarium_pl) {
                        ui.hyperlink_to("visit", &self.new.insektarium_pl);
                    } else {
                        if let Some(url) =
                            search_url("https://insektarium.net/", "s", &self.new.latin)
                        {
                            ui.hyperlink_to("search", url);
                        }
                    }
                });
                ui.end_row();

                ui.separator();
                ui.end_row();

                if !self.new.en.is_empty() {
                    for (id, text) in self.new.en.iter().enumerate() {
                        icon_en(ui);
                        ui.horizontal(|ui| {
                            if let Some(val) = edit(ui, text) {
                                queue.push_back(Message::ChangeEnglish(id, val));
                            }
                            if id == 0 {
                                if ui.button(ICON_ADD).clicked() {
                                    queue.push_back(Message::AddEnglish);
                                }
                            } else {
                                if ui.button(ICON_DELETE).clicked() {
                                    queue.push_back(Message::DelEnglish(id));
                                }
                            }
                        });
                        ui.end_row();
                    }
                } else {
                    icon_en(ui);
                    ui.horizontal(|ui| {
                        let empty = String::new();
                        if let Some(val) = edit(ui, &empty) {
                            queue.push_back(Message::ChangeEnglish(0, val));
                        }
                    });
                    ui.end_row();
                }

                ui.label("wiki");
                ui.horizontal(|ui| {
                    if let Some(val) = edit(ui, &self.new.wikipedia_en) {
                        queue.push_back(Message::ChangeWikipediaEn(val));
                    }

                    if is_hyperlink(&self.new.wikipedia_en) {
                        ui.hyperlink_to("visit", &self.new.wikipedia_en);
                    } else {
                        if let Some(url) = search_url(
                            "https://en.wikipedia.org/w/index.php",
                            "search",
                            &self.new.latin,
                        ) {
                            ui.hyperlink_to("search", url);
                        }
                    }
                });
                ui.end_row();

                ui.separator();
                ui.end_row();

                ui.label("category");
                ui.vertical(|ui| {
                    let mut val = match &self.new.category {
                        Some(category) => category.clone(),
                        None => "".to_owned(),
                    };
                    ui.horizontal(|ui| {
                        let resp = ui.text_edit_singleline(&mut val);
                        resp.context_menu(|ui| {
                            if ui.button(fmt!("{ICON_CONTENT_PASTE} Paste")).clicked() {
                                let cmd = egui::ViewportCommand::RequestPaste;
                                ui.ctx().send_viewport_cmd(cmd);
                                resp.request_focus();
                            }
                        });
                    });
                    if !self.categories.is_empty() {
                        ui.separator();
                        ui.horizontal(|ui| {
                            for category in &self.categories {
                                if ui.button(category).clicked() {
                                    val = category.clone();
                                }
                            }
                        });
                    }

                    let val = if val.is_empty() { None } else { Some(val) };
                    if self.new.category != val {
                        queue.push_back(Message::ChangeCategory(val));
                    }
                });
                ui.end_row();
            });
    }

    /// Whether the user changed anything which is going to be saved.
    fn is_modified(&self) -> bool {
        let new = self.sanitized();
        if let Some(original) = &self.original {
            self.new != *original && new != *original
        } else {
            !is_empty(&new)
        }
    }

    pub fn try_close(&mut self) {
        self.queue.push_back(Message::SoftClose);
    }
}

fn is_empty(species: &Species) -> bool {
    species.latin.is_empty()
        && species.pl.is_empty()
        && species.wikipedia_pl.is_empty()
        && species.en.is_empty()
        && species.wikipedia_en.is_empty()
}

fn starts_lowercase(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_lowercase)
}

fn starts_with_the(name: &str) -> bool {
    name.split_once(' ')
        .is_some_and(|(first, _)| first.eq_ignore_ascii_case("the"))
}

fn edit(ui: &mut Ui, curr: &String) -> Option<String> {
    let mut val = curr.clone();
    let resp = ui.text_edit_singleline(&mut val);

    resp.context_menu(|ui| {
        if ui.button(fmt!("{ICON_CONTENT_PASTE} Paste")).clicked() {
            let cmd = egui::ViewportCommand::RequestPaste;
            ui.ctx().send_viewport_cmd(cmd);
            resp.request_focus();
        }
    });

    if resp.changed() && *curr != val {
        Some(val)
    } else {
        None
    }
}

fn is_hyperlink(url: &str) -> bool {
    if let Some(rest) = url.strip_prefix("http://") {
        return !rest.is_empty();
    }

    if let Some(rest) = url.strip_prefix("https://") {
        return !rest.is_empty();
    }

    false
}

fn taxonomic_rank_label(tr: TaxonomicRank) -> String {
    let en = tr.en_name();
    let pl = tr.pl_name();

    format!("{en} ({pl})")
}

fn search_url(url: &str, param: &str, latin: &Latin) -> Option<Url> {
    let latin = latin.as_str();
    if latin.is_empty() {
        return None;
    }

    let mut url = Url::parse(url).ok()?;

    url.query_pairs_mut().append_pair(param, latin);

    Some(url)
}

#[cfg(test)]
mod test {
    use super::*;

    fn save(modal: &mut ModalEdit, db: &mut Database) -> bool {
        let mut queue = TabMessageQueue::new();
        modal.handle_message(&Style::default(), db, Message::SaveAndExit, &mut queue);

        !queue.is_empty()
    }

    #[test]
    fn saves_only_valid_species() {
        let mut db = Database::default();

        // empty name
        assert!(!save(&mut ModalEdit::new(), &mut db));
        assert!(db.species.is_empty());

        let mut first = ModalEdit::new_with_hint("Apis".to_owned(), &db);
        let mut duplicate = ModalEdit::new_with_hint("Apis".to_owned(), &db);
        assert!(save(&mut first, &mut db));
        db.refresh_caches();

        // became a duplicate after it was opened
        assert!(!save(&mut duplicate, &mut db));
        assert_eq!(db.species.len(), 1);
    }

    #[test]
    fn does_not_rename_species_assigned_to_post() {
        let mut db = Database::default();
        assert!(save(
            &mut ModalEdit::new_with_hint("Apis".to_owned(), &db),
            &mut db
        ));
        db.refresh_caches();
        let id = db.species[0].id();

        // opened before the species got assigned
        let mut modal = ModalEdit::edit(id.clone(), &db);
        assert!(!modal.id_locked);
        modal.new.latin = "Bombus".to_owned().into();

        db.posts.push(db::Post {
            species: db::PostSpecies::Known(id.clone()),
            ..db::Post::default()
        });

        assert!(!save(&mut modal, &mut db));
        assert!(modal.id_locked);
        assert_eq!(db.species[0].id(), id);

        // other fields can still be changed
        let mut modal = ModalEdit::edit(id, &db);
        modal.new.category = Some("bees".to_owned());
        assert!(save(&mut modal, &mut db));
    }

    #[test]
    fn sanitizes_inputs_on_save() {
        let mut db = Database::default();
        let mut modal = ModalEdit::new();
        modal.new.latin = " Apis ".to_owned().into();
        modal.new.pl = vec![" Pszczoła ".to_owned(), "  ".to_owned()];
        modal.new.en = vec!["".to_owned(), "Bee ".to_owned()];
        modal.new.category = Some(" insects ".to_owned());

        assert!(save(&mut modal, &mut db));

        let species = &db.species[0];
        assert_eq!(species.latin.as_str(), "Apis");
        assert_eq!(species.pl, ["Pszczoła"]);
        assert_eq!(species.en, ["Bee"]);
        assert_eq!(species.category.as_deref(), Some("insects"));
    }

    #[test]
    fn rejects_invalid_names() {
        let mut db = Database::default();
        let cases = [
            ("apis", "Pszczoła", "Bee"),
            ("Apis", " łątka", "Bee"),
            ("Apis", "Pszczoła", "bee"),
            ("Apis", "Pszczoła", "The bee"),
            ("Apis", "Pszczoła", " the bee"),
        ];

        for (latin, pl, en) in cases {
            let mut modal = ModalEdit::new();
            modal.new.latin = latin.to_owned().into();
            modal.new.pl = vec![pl.to_owned()];
            modal.new.en = vec![en.to_owned()];

            assert!(!save(&mut modal, &mut db), "{latin:?} {pl:?} {en:?}");
        }

        // "the" only as a whole word
        let mut modal = ModalEdit::new_with_hint("Apis".to_owned(), &db);
        modal.new.en = vec!["Theresa's bee".to_owned()];
        assert!(save(&mut modal, &mut db));
    }

    #[test]
    fn keeps_locked_name_untrimmed() {
        let mut db = Database::default();
        db.add_species(&Species {
            latin: "apis ".to_owned().into(),
            ..Species::default()
        });
        db.refresh_caches();
        let id = db.species[0].id();
        db.posts.push(db::Post {
            species: db::PostSpecies::Known(id.clone()),
            ..db::Post::default()
        });

        let mut modal = ModalEdit::edit(id.clone(), &db);
        modal.new.pl = vec!["Pszczoła".to_owned()];

        assert!(save(&mut modal, &mut db));
        assert_eq!(db.species[0].id(), id);
    }
}
