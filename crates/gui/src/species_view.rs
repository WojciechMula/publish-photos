use crate::clipboard::ClipboardValue;
use crate::gui::add_image;
use crate::gui::frame;
use crate::gui::icon_en;
use crate::gui::icon_pl;
use crate::gui::overlay_label;
use crate::image_cache::ImageCache;
use crate::style::Style;
use crate::ImageCounter;
use db::Database;
use db::Species;
use db::SpeciesIndex;
use db::TaxonomicRank;
use egui::Align;
use egui::Label;
use egui::Layout;
use egui::RichText;
use egui::Ui;
use egui::UiBuilder;
use egui::Vec2;

use crate::icons::ICON_ARROW_BACK_2;
use crate::icons::ICON_CONTENT_COPY;
use crate::icons::ICON_PLAY_ARROW;

#[derive(Default)]
pub struct SpeciesList {
    ids: Option<Vec<SpeciesIndex>>,
    view: Vec<SpeciesIndex>,
    phrase: String,
    fragments: Vec<String>,
    disable_sorting: bool,
    pub sort_order: SortOrder,
    pub image_width: f32,
    pub hovered: Option<SpeciesIndex>,
}

#[derive(PartialEq, Eq, Default, Clone, Copy, Debug)]
pub enum SortOrder {
    #[default]
    DateAddedAsc,
    DateAddedDesc,
    LatinAsc,
    LatinDesc,
    PolishAsc,
    PolishDesc,
    EnglishAsc,
    EnglishDesc,
}

impl SpeciesList {
    pub fn with_custom_list(mut self, ids: Vec<SpeciesIndex>) -> Self {
        self.ids = Some(ids);
        self
    }

    pub fn with_width(mut self, width: f32) -> Self {
        self.image_width = width;
        self
    }

    pub fn with_disabled_sorting(mut self) -> Self {
        self.disable_sorting = true;
        self
    }

    pub fn refresh_view(&mut self, db: &Database) {
        self.view.clear();
        if let Some(ids) = &self.ids {
            for id in ids {
                let species = db.species_by_index(id).unwrap();
                if self.match_phrase(species) {
                    self.view.push(*id);
                }
            }
        } else {
            for species in db.species.iter() {
                if self.match_phrase(species) {
                    self.view.push(species.index);
                }
            }
        }

        self.sort(db);
    }

    pub fn is_empty(&self) -> bool {
        self.view.is_empty()
    }

    fn match_phrase(&self, species: &Species) -> bool {
        self.fragments
            .iter()
            .all(|frag| species.search_parts.matches(frag))
    }

    pub fn set_filter(&mut self, phrase: String, db: &Database) {
        if phrase == self.phrase {
            return;
        }

        self.phrase = phrase.trim().to_lowercase();
        self.fragments = self
            .phrase
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
        self.refresh_view(db);
    }

    pub fn set_sort_order(&mut self, sort_order: SortOrder, db: &Database) {
        if self.sort_order == sort_order {
            return;
        }

        self.sort_order = sort_order;
        self.sort(db);
    }

    fn sort(&mut self, db: &Database) {
        if self.disable_sorting {
            return;
        }

        match self.sort_order {
            SortOrder::DateAddedAsc | SortOrder::DateAddedDesc => {
                self.view.sort();
            }
            SortOrder::LatinAsc | SortOrder::LatinDesc => {
                self.view
                    .sort_by_key(|id| db.species_by_index(id).as_ref().unwrap().latin.as_str());
            }
            SortOrder::PolishAsc | SortOrder::PolishDesc => {
                self.view.sort_by_key(|id| {
                    let tmp = db.species_by_index(id);
                    let species = tmp.as_ref().unwrap();
                    if species.pl.is_empty() {
                        species.latin.as_str()
                    } else {
                        &species.pl
                    }
                });
            }
            SortOrder::EnglishAsc | SortOrder::EnglishDesc => {
                self.view.sort_by_key(|id| {
                    let tmp = db.species_by_index(id);
                    let species = tmp.as_ref().unwrap();
                    if species.en.is_empty() {
                        species.latin.as_str()
                    } else {
                        &species.en
                    }
                });
            }
        }

        if matches!(
            self.sort_order,
            SortOrder::DateAddedDesc
                | SortOrder::LatinDesc
                | SortOrder::PolishDesc
                | SortOrder::EnglishDesc
        ) {
            self.view.reverse();
        }
    }

    pub fn render(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
    ) -> SpeciesListResponse {
        let mut result = SpeciesListResponse::default();

        let mut hovered: Option<SpeciesIndex> = None;
        for id in self.view.iter() {
            let species = &db.species[id.0];

            let fill = if Some(id) == self.hovered.as_ref() {
                Some(style.hovered_frame)
            } else {
                None
            };

            let resp = frame(ui, fill, |ui| {
                let action = block(ui, image_cache, style, db, species, self.image_width);
                if let Some(action) = action {
                    result.species_view_action = Some((action, *id));
                }
            });

            if resp.contains_pointer() {
                hovered = Some(*id);
            }
            if resp.clicked() {
                result.clicked = Some(*id);
            }
            if resp.double_clicked() {
                result.double_clicked = Some(*id);
            }
            ui.separator();
        }

        if hovered != self.hovered {
            result.hovered = Some(hovered);
        }

        result
    }
}

#[derive(Default)]
pub struct SpeciesListResponse {
    pub hovered: Option<Option<SpeciesIndex>>,
    pub clicked: Option<SpeciesIndex>,
    pub double_clicked: Option<SpeciesIndex>,
    pub species_view_action: Option<(SpeciesViewAction, SpeciesIndex)>,
}

#[derive(Clone, Debug)]
pub enum SpeciesViewAction {
    SelectNext,
    SelectPrev,
    Copy(ClipboardValue),
    Edit,
}

impl From<ClipboardValue> for SpeciesViewAction {
    fn from(v: ClipboardValue) -> Self {
        Self::Copy(v)
    }
}

pub fn image(
    ui: &mut Ui,
    image_cache: &mut ImageCache,
    style: &Style,
    _db: &Database,
    species: &Species,
    width: f32,
) -> Option<SpeciesViewAction> {
    let n = species.examples.len();
    if n == 0 {
        let placeholder = Vec2::new(width, 0.75 * width);
        ui.add_sized(placeholder, Label::new("no images"));
        return None;
    }

    let mut result: Option<SpeciesViewAction> = None;

    let meta = &species.examples[species.current_example];
    let resp = add_image(ui, meta, image_cache, width, style.image.radius);
    if n > 1 {
        let mut ui = ui.new_child(
            UiBuilder::new()
                .max_rect(resp.rect.shrink(5.0))
                .layout(Layout::right_to_left(Align::Max)),
        );

        ui.horizontal(|ui| {
            if ui.button(ICON_PLAY_ARROW).clicked() {
                result = Some(SpeciesViewAction::SelectNext);
            }
            if ui.button(ICON_ARROW_BACK_2).clicked() {
                result = Some(SpeciesViewAction::SelectPrev);
            }
            ui.add(overlay_label(&ImageCounter(n).to_string(), style));
        });
    }

    result
}

fn block(
    ui: &mut Ui,
    image_cache: &mut ImageCache,
    style: &Style,
    db: &Database,
    species: &Species,
    width: f32,
) -> Option<SpeciesViewAction> {
    let mut result: Option<SpeciesViewAction> = None;

    ui.horizontal(|ui| {
        result = image(ui, image_cache, style, db, species, width);

        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                let latin = RichText::new(&species.latin).italics().heading();
                if species.taxonomic_rank != TaxonomicRank::Species {
                    let text = RichText::new(species.taxonomic_rank.en_name()).heading();
                    let widget = Label::new(text);
                    ui.add(widget)
                        .on_hover_text(species.taxonomic_rank.pl_name());
                }
                ui.label(latin);
                if ui.button(ICON_CONTENT_COPY).clicked() {
                    result = Some(ClipboardValue::species(species.latin.to_string()).into());
                }

                if ui.button("Edit").clicked() {
                    result = Some(SpeciesViewAction::Edit);
                }
            });

            if has_polish(species) {
                ui.horizontal(|ui| {
                    if let Some(copyval) = format_pl(ui, species) {
                        result = Some(copyval.into());
                    }

                    if !species.pl.is_empty() && ui.button(ICON_CONTENT_COPY).clicked() {
                        result = Some(ClipboardValue::generic(species.pl.clone()).into());
                    }
                });

                if let Some(vec) = species.pl_alternatives.as_ref() {
                    for text in vec {
                        ui.horizontal(|ui| {
                            icon_pl(ui);
                            ui.label(text);
                            if !text.is_empty() && ui.button(ICON_CONTENT_COPY).clicked() {
                                result = Some(ClipboardValue::generic(text.clone()).into());
                            }
                        });
                    }
                }
            }

            if has_english(species) {
                ui.horizontal(|ui| {
                    if let Some(copyval) = format_en(ui, species) {
                        result = Some(copyval.into());
                    }

                    if !species.en.is_empty() && ui.button(ICON_CONTENT_COPY).clicked() {
                        result = Some(ClipboardValue::generic(species.en.clone()).into());
                    }
                });

                if let Some(vec) = species.en_alternatives.as_ref() {
                    for text in vec {
                        ui.horizontal(|ui| {
                            icon_en(ui);
                            ui.label(text);
                            if !text.is_empty() && ui.button(ICON_CONTENT_COPY).clicked() {
                                result = Some(ClipboardValue::generic(text.clone()).into());
                            }
                        });
                    }
                }
            }

            if let Some(category) = &species.category {
                ui.horizontal(|ui| {
                    ui.label("category:");

                    let color = ui.visuals().strong_text_color();
                    ui.colored_label(color, category);
                });
            }
        });
    });

    result
}

pub fn format_latin(ui: &mut Ui, species: &Species) {
    if species.taxonomic_rank != TaxonomicRank::Species {
        let widget = Label::new(species.taxonomic_rank.en_name());
        ui.add(widget)
            .on_hover_text(species.taxonomic_rank.pl_name());
    }

    ui.label(RichText::new(&species.latin).italics());
}

pub fn format_pl(ui: &mut Ui, species: &Species) -> Option<ClipboardValue> {
    let mut result: Option<ClipboardValue> = None;
    icon_pl(ui);
    if !species.wikipedia_pl.is_empty() {
        let label = if species.pl.is_empty() {
            "Wikipedia"
        } else {
            &species.pl
        };

        let resp = ui.hyperlink_to(label, &species.wikipedia_pl);
        if !species.pl.is_empty() {
            resp.context_menu(|ui| {
                if ui.button("Copy to clipboard").clicked() {
                    result = Some(ClipboardValue::generic(species.pl.to_string()));
                }
            });
        }
        return result;
    }

    if !species.insektarium_pl.is_empty() {
        let label = if species.pl.is_empty() {
            "Insektarium"
        } else {
            &species.pl
        };

        let resp = ui.hyperlink_to(label, &species.insektarium_pl);
        if !species.pl.is_empty() {
            resp.context_menu(|ui| {
                if ui.button("Copy to clipboard").clicked() {
                    result = Some(ClipboardValue::generic(species.pl.to_string()));
                }
            });
        }
        return result;
    }

    ui.label(&species.pl);

    result
}

pub fn format_en(ui: &mut Ui, species: &Species) -> Option<ClipboardValue> {
    let mut result: Option<ClipboardValue> = None;

    icon_en(ui);
    if species.wikipedia_en.is_empty() {
        ui.label(&species.en);
    } else {
        let label = if species.en.is_empty() {
            "Wikipedia"
        } else {
            &species.en
        };

        let resp = ui.hyperlink_to(label, &species.wikipedia_en);
        if !species.en.is_empty() {
            resp.context_menu(|ui| {
                if ui.button("Copy to clipboard").clicked() {
                    result = Some(ClipboardValue::generic(species.pl.to_string()));
                }
            });
        }
    }

    result
}

pub fn singleline(ui: &mut Ui, species: &Species) -> Option<ClipboardValue> {
    let mut result: Option<ClipboardValue> = None;

    format_latin(ui, species);
    if has_polish(species) {
        if let Some(val) = format_pl(ui, species) {
            result = Some(val);
        }
    }

    if has_english(species) {
        if let Some(val) = format_en(ui, species) {
            result = Some(val);
        }
    }

    result
}

fn has_polish(species: &Species) -> bool {
    !species.pl.is_empty() || !species.wikipedia_pl.is_empty() || !species.insektarium_pl.is_empty()
}

fn has_english(species: &Species) -> bool {
    !species.en.is_empty() || !species.wikipedia_en.is_empty()
}
