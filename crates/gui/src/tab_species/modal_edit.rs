use crate::application::Message as MainMessage;
use crate::confirm::Confirm;
use crate::confirm::ConfirmOption;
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
use egui::Ui;
use std::collections::BTreeSet;
use std::collections::VecDeque;
use url::Url;

use crate::icons::ICON_ADD;
use crate::icons::ICON_CONTENT_PASTE;
use crate::icons::ICON_DELETE;
use crate::icons::ICON_WARNING;

const ID_PREFIX: &str = "modal-edit-species";

pub struct ModalEdit {
    original: Option<Species>,
    new: Species,
    can_save: Result<bool, String>,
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
    ChangePolish(String),
    ChangePolishAlt(usize, String),
    AddPolishAlt(String),
    DelPolishAlt(usize),

    ChangeEnglish(String),
    ChangeEnglishAlt(usize, String),
    AddEnglishAlt(String),
    DelEnglishAlt(usize),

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
            Self::ChangePolish(_) => unreachable!(),
            Self::ChangePolishAlt(..) => unreachable!(),
            Self::AddPolishAlt(..) => unreachable!(),
            Self::DelPolishAlt(..) => unreachable!(),
            Self::ChangeEnglish(_) => unreachable!(),
            Self::ChangeEnglishAlt(..) => unreachable!(),
            Self::AddEnglishAlt(..) => unreachable!(),
            Self::DelEnglishAlt(..) => unreachable!(),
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
            original: None,
            new: Species::default(),
            queue: MessageQueue::new(),
            categories: BTreeSet::new(),
            keyboard_mapping: Self::create_mapping(),
        }
    }

    pub fn new_with_hint(hint: String) -> Self {
        let mut modal = Self::new();
        modal.new.latin = hint.into();

        modal
    }

    pub fn edit(id: SpeciesId, db: &Database) -> Self {
        if let Some(original) = db.species_by_id(&id) {
            let original = original.clone();
            let new = original.clone();

            Self {
                can_save: Ok(false),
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
                    let msg: TabMessage = Message::SaveAndExit.into();
                    let save = ConfirmOption::new("Save and exit")
                        .with_message(msg.into())
                        .with_color(style.button.save);

                    let msg: TabMessage = Message::CancelAndExit.into();
                    let abort = ConfirmOption::new(fmt!("{ICON_WARNING} Abandon changes"))
                        .with_message(msg.into())
                        .with_color(style.button.discard);

                    let cont = ConfirmOption::new("Continue").with_key(Key::Escape);

                    let actions = if self.can_save.is_ok() {
                        vec![abort, save, cont]
                    } else {
                        vec![abort, cont]
                    };

                    let confirm = Confirm::new("The species data got changed.", actions);

                    tab_queue.push_back(TabMessage::Confirm(confirm));
                } else {
                    tab_queue.push_back(TabMessage::CloseModal);
                }
            }
            Message::CancelAndExit => {
                tab_queue.push_back(TabMessage::CloseModal);
            }
            Message::SaveAndExit => {
                if self.original.is_some() {
                    db.update_species(&self.new);
                } else {
                    db.add_species(&self.new);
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
            Message::ChangePolish(text) => {
                self.new.pl = text;
                self.validate(db);
            }
            Message::AddPolishAlt(text) => {
                if let Some(vec) = self.new.pl_alternatives.as_mut() {
                    vec.push(text);
                } else {
                    self.new.pl_alternatives = Some(vec![text]);
                }
                self.validate(db);
            }
            Message::DelPolishAlt(id) => {
                if let Some(vec) = self.new.pl_alternatives.as_mut() {
                    if vec.get(id).is_some() {
                        vec.remove(id);
                    }
                    if vec.is_empty() {
                        self.new.pl_alternatives = None;
                    }
                }
                self.validate(db);
            }
            Message::ChangePolishAlt(id, text) => {
                if let Some(vec) = self.new.pl_alternatives.as_mut() {
                    if let Some(val) = vec.get_mut(id) {
                        *val = text;
                    }
                }
                self.validate(db);
            }
            Message::ChangeEnglish(text) => {
                self.new.en = text;
                self.validate(db);
            }
            Message::AddEnglishAlt(text) => {
                if let Some(vec) = self.new.en_alternatives.as_mut() {
                    vec.push(text);
                } else {
                    self.new.en_alternatives = Some(vec![text]);
                }
                self.validate(db);
            }
            Message::DelEnglishAlt(id) => {
                if let Some(vec) = self.new.en_alternatives.as_mut() {
                    if vec.get(id).is_some() {
                        vec.remove(id);
                    }
                    if vec.is_empty() {
                        self.new.en_alternatives = None;
                    }
                }
                self.validate(db);
            }
            Message::ChangeEnglishAlt(id, text) => {
                if let Some(vec) = self.new.en_alternatives.as_mut() {
                    if let Some(val) = vec.get_mut(id) {
                        *val = text;
                    }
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

    fn validate(&mut self, db: &Database) {
        if self.new.latin.is_empty() {
            self.can_save = Err("name cannot be empty".to_string());
            return;
        }

        let duplicated_name = db
            .species
            .iter()
            .filter(|species| {
                species.taxonomic_rank == self.new.taxonomic_rank && species.latin == self.new.latin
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
                if button::save(ui, self.is_modified(), Some(style.button.save)) {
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
                    if let Some(val) = edit(ui, (&self.new.latin).into()) {
                        queue.push_back(Message::ChangeLatin(val.into()));
                    }

                    let mut tr = self.new.taxonomic_rank;
                    ComboBox::from_id_salt(fmt!("{ID_PREFIX}-tr"))
                        .selected_text(taxonomic_rank_label(tr))
                        .show_ui(ui, |ui| {
                            for val in TaxonomicRank::ALL.iter().rev() {
                                ui.horizontal(|ui| {
                                    ui.selectable_value(&mut tr, *val, taxonomic_rank_label(*val));
                                });
                            }
                        });

                    if tr != self.new.taxonomic_rank {
                        queue.push_back(Message::ChangeTaxonomicRank(tr));
                    }

                    if let Err(msg) = &self.can_save {
                        let color = ui.visuals().error_fg_color;
                        ui.colored_label(color, msg);
                    }
                });

                ui.end_row();

                ui.separator();
                ui.end_row();

                icon_pl(ui);
                ui.horizontal(|ui| {
                    if let Some(val) = edit(ui, &self.new.pl) {
                        queue.push_back(Message::ChangePolish(val));
                    }
                    if ui.button(ICON_ADD).clicked() {
                        queue.push_back(Message::AddPolishAlt("".to_owned()));
                    }
                });

                ui.end_row();

                if let Some(vec) = self.new.pl_alternatives.as_ref() {
                    for (id, text) in vec.iter().enumerate() {
                        icon_pl(ui);
                        ui.horizontal(|ui| {
                            if let Some(val) = edit(ui, text) {
                                queue.push_back(Message::ChangePolishAlt(id, val));
                            }
                            if ui.button(ICON_DELETE).clicked() {
                                queue.push_back(Message::DelPolishAlt(id));
                            }
                        });
                        ui.end_row();
                    }
                }

                ui.label("wiki");
                ui.horizontal(|ui| {
                    if let Some(val) = edit(ui, &self.new.wikipedia_pl) {
                        queue.push_back(Message::ChangeWikipediaPl(val));
                    }

                    if is_hyperlink(&self.new.wikipedia_pl) {
                        ui.hyperlink_to("visit", &self.new.wikipedia_pl);
                    } else {
                        if let Some(url) =
                            search_wiki("https://pl.wikipedia.org/w/index.php", &self.new.latin)
                        {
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
                            search_insektarium("https://insektarium.net/", &self.new.latin)
                        {
                            ui.hyperlink_to("search", url);
                        }
                    }
                });
                ui.end_row();

                ui.separator();
                ui.end_row();

                icon_en(ui);
                ui.horizontal(|ui| {
                    if let Some(val) = edit(ui, &self.new.en) {
                        queue.push_back(Message::ChangeEnglish(val));
                    }
                    if ui.button(ICON_ADD).clicked() {
                        queue.push_back(Message::AddEnglishAlt("".to_owned()));
                    }
                });
                ui.end_row();

                if let Some(vec) = self.new.en_alternatives.as_ref() {
                    for (id, text) in vec.iter().enumerate() {
                        icon_en(ui);
                        ui.horizontal(|ui| {
                            if let Some(val) = edit(ui, text) {
                                queue.push_back(Message::ChangeEnglishAlt(id, val));
                            }
                            if ui.button(ICON_DELETE).clicked() {
                                queue.push_back(Message::DelEnglishAlt(id));
                            }
                        });
                        ui.end_row();
                    }
                }

                ui.label("wiki");
                ui.horizontal(|ui| {
                    if let Some(val) = edit(ui, &self.new.wikipedia_en) {
                        queue.push_back(Message::ChangeWikipediaEn(val));
                    }

                    if is_hyperlink(&self.new.wikipedia_en) {
                        ui.hyperlink_to("visit", &self.new.wikipedia_en);
                    } else {
                        if let Some(url) =
                            search_wiki("https://en.wikipedia.org/w/index.php", &self.new.latin)
                        {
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

    fn is_modified(&self) -> bool {
        if let Some(original) = &self.original {
            self.new != *original
        } else {
            !self.is_empty()
        }
    }

    fn is_empty(&self) -> bool {
        self.new.latin.is_empty()
            && self.new.pl.is_empty()
            && self.new.wikipedia_pl.is_empty()
            && self.new.en.is_empty()
            && self.new.wikipedia_en.is_empty()
    }

    pub fn try_close(&mut self) {
        self.queue.push_back(Message::SoftClose);
    }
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

fn search_wiki(url: &str, latin: &Latin) -> Option<Url> {
    let latin = latin.as_str();
    if latin.is_empty() {
        return None;
    }

    let mut url = Url::parse(url).ok()?;

    url.query_pairs_mut().append_pair("search", latin);

    Some(url)
}

fn search_insektarium(url: &str, latin: &Latin) -> Option<Url> {
    let latin = latin.as_str();
    if latin.is_empty() {
        return None;
    }

    let mut url = Url::parse(url).ok()?;

    url.query_pairs_mut().append_pair("s", latin);

    Some(url)
}
