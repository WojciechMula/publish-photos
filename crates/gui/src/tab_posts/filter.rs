use super::Message;
use super::MessageQueue;
use super::ID_PREFIX;
use crate::file_stem;
use crate::gui::text_size;
use crate::search_box::SearchBox;
use crate::tag_suggestions::TagSuggestions;
use crate::widgets::HistoryInputAction;
use crate::ImageCounter;
use const_format::formatcp as fmt;
use db::Database;
use db::Date;
use db::Post;
use db::PostId;
use db::PostSpecies;
use db::Selector;
use egui::Button;
use egui::ComboBox;
use egui::InnerResponse;
use egui::Response;
use egui::RichText;
use egui::Ui;
use query::Expr;
use serde::Deserialize;
use serde::Serialize;
use std::collections::HashMap;
use std::collections::VecDeque;

use crate::icons::ICON_CALENDAR_MONTH;
use crate::icons::ICON_FILTER_ALT;
use crate::icons::ICON_PUBLIC;

pub struct Filter {
    pub search_box: SearchBox,
    pub filter: FilterState,

    counters: Counters,
    stash: Option<Stash>,
    icon_width: f32,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            filter: FilterState::default(),
            search_box: SearchBox::new(fmt!("{ID_PREFIX}-phrase")),
            counters: Counters::default(),
            stash: None,
            icon_width: 0.0,
        }
    }
}

impl Filter {
    pub fn load(&mut self, storage: &dyn eframe::Storage) {
        if let Some(filter) = eframe::get_value(storage, fmt!("{ID_PREFIX}-filter")) {
            self.filter = filter;
            self.filter.refresh_query();
        }
        self.search_box.load(storage);
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, fmt!("{ID_PREFIX}-filter"), &self.filter);
        self.search_box.save(storage);
    }

    pub fn set_current(&mut self, selector: Selector) {
        self.filter.set_current(selector);
    }

    pub fn get_current(&self) -> Selector {
        self.filter.current
    }

    pub fn is_extra_filter_enabled(&self) -> bool {
        self.filter.extra
    }

    pub fn view(
        &mut self,
        ui: &mut Ui,
        db: &Database,
        suggestions: Option<&TagSuggestions>,
        queue: &mut MessageQueue,
    ) {
        if self.icon_width == 0.0 {
            self.icon_width = text_size(ICON_CALENDAR_MONTH, ui).x;
        }

        if db.picture_views.is_empty() {
            ui.label("no data");
            return;
        }

        if db.picture_views.get(self.filter.current).is_none() {
            self.filter.current = *db.picture_views.selectors.first().unwrap();
        }

        let options = [
            ImageState::Any,
            ImageState::Unpublished,
            ImageState::Published,
        ];

        for option in options {
            if ui
                .radio_value(&mut self.filter.image_state, option, option.name())
                .changed()
            {
                queue.push_back(Message::RefreshView);
            }
        }

        let selected_text = format_selector(&self.filter.current, 0);

        ComboBox::from_id_salt("tab-images-filter-combo-box")
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                if !self.filter.selector_history.is_empty() {
                    ui.label(RichText::new("History").italics());

                    let mut current = self.filter.current;
                    for selector in self.filter.selector_history.iter() {
                        render_selector(
                            ui,
                            db,
                            suggestions,
                            0.0,
                            &self.filter,
                            &mut self.counters,
                            selector,
                            &mut current,
                        );
                    }

                    if current != self.filter.current {
                        self.set_current(current);
                        queue.push_back(Message::RefreshView);
                    }
                }
            });

        if ui
            .toggle_value(&mut self.filter.extra, ICON_FILTER_ALT)
            .changed()
        {
            queue.push_back(Message::RefreshView);
        }

        ui.separator();

        if let Some(action) = self.search_box.show(ui) {
            queue.push_back(Message::SearchBoxAction(action));
        }

        if self.stash.is_some() && ui.button("restore view").clicked() {
            queue.push_back(Message::RestoreView);
        }

        if !self.filter.query_err.is_empty() {
            let color = ui.visuals().error_fg_color;
            ui.colored_label(color, &self.filter.query_err);
        }

        if self.filter.is_enabled() {
            ui.label(self.filter.count.to_string());
        }

        if self.filter.set_phrase(self.search_box.phrase()) {
            queue.push_back(Message::RefreshView);
        }
    }

    pub fn view_extra(&mut self, ui: &mut Ui, queue: &mut MessageQueue) {
        ui.label("tags:");
        for val in TagState::ALL {
            let resp = ui.radio_value(&mut self.filter.tag_state, val, val.name());
            if resp.changed() {
                queue.push_back(Message::RefreshView);
            }
        }

        ui.separator();

        ui.label("species:");
        for val in SpeciesState::ALL {
            let resp = ui.radio_value(&mut self.filter.species_state, val, val.name());
            if resp.changed() {
                queue.push_back(Message::RefreshView);
            }
        }
    }

    /// Shows all posts from the given day, remembering the current settings.
    pub fn reveal(&mut self, date: Date) {
        let current = self.filter.settings();
        let shown = ViewSettings {
            image_state: ImageState::Any,
            extra: false,
            current: Selector::ByDate(date),
            phrase: String::new(),
            ..current.clone()
        };

        if current == shown {
            return;
        }

        // Keep the original settings if the user has not left the previously
        // revealed view.
        let original = match self.stash.take() {
            Some(stash) if stash.shown == current => stash.original,
            _ => current,
        };
        self.apply(shown.clone());
        self.stash = Some(Stash { original, shown });
    }

    /// Brings back the settings from before `reveal`.
    pub fn restore(&mut self) {
        if let Some(stash) = self.stash.take() {
            self.apply(stash.original);
        }
    }

    fn apply(&mut self, settings: ViewSettings) {
        self.search_box
            .update(HistoryInputAction::Changed(settings.phrase.clone()));
        self.filter.apply(settings);
    }

    pub fn render_selector(
        &mut self,
        ui: &mut Ui,
        db: &Database,
        suggestions: Option<&TagSuggestions>,
        icon_width: f32,
        selector: &Selector,
        current: &mut Selector,
    ) -> InnerResponse<Response> {
        render_selector(
            ui,
            db,
            suggestions,
            icon_width,
            &self.filter,
            &mut self.counters,
            selector,
            current,
        )
    }

    pub fn make_view(
        &mut self,
        db: &Database,
        suggestions: Option<&TagSuggestions>,
    ) -> Vec<PostId> {
        // Any change of the filter or the database ends up here.
        self.counters.clear();

        let mut tmp = Vec::<(PostId, (Date, String))>::new();
        for post in db
            .posts
            .iter()
            .filter(|post| self.filter.current.matches(&post.date))
            .filter(|post| self.filter.matches(db, suggestions, post))
        {
            let stem = file_stem(&post.file.rel_path);
            let item = (post.id, (post.date, stem));
            tmp.push(item);
        }

        self.filter.count = ImageCounter(tmp.len());

        tmp.sort_by_key(|(_id, (date, stem))| (*date, stem.clone()));

        tmp.iter().map(|(id, _)| *id).collect()
    }
}

fn render_selector(
    ui: &mut Ui,
    db: &Database,
    suggestions: Option<&TagSuggestions>,
    icon_width: f32,
    filter: &FilterState,
    counters: &mut Counters,
    selector: &Selector,
    current: &mut Selector,
) -> InnerResponse<Response> {
    // Counting is costly, do it only for rows which are on screen.
    //
    // Keep in mind: the row position is guessed before drawing, assuming a vertical
    // layout and rows of the `interact_size.y` height. Checking the rectangle of the
    // drawn button would not depend on that, but the numbers would flicker.
    let top = ui.cursor().top();
    let row = egui::Rangef::new(top, top + ui.spacing().interact_size.y);
    let count = if ui.clip_rect().y_range().intersects(row) {
        counters.get(*selector, db, suggestions, filter)
    } else {
        0
    };
    let mut label = RichText::new(format_selector(selector, count));
    if count == 0 {
        label = label.weak();
    }

    ui.horizontal(|ui| {
        match selector {
            Selector::ByYear(_) => {}
            Selector::ByMonth(_, _) => {
                ui.add_space(icon_width);
            }
            Selector::ByDate(_) => {
                ui.add_space(2.0 * icon_width);
            }
        }
        let selected = current == selector;
        let mut button = Button::selectable(selected, label);
        if selector.level() > current.level()
            && current.trim_to(selector.level()) == Some(*selector)
        {
            button = button.frame_when_inactive(true);
        }

        let mut resp = ui.add(button);
        if resp.clicked() && !selected {
            *current = *selector;
            resp.mark_changed();
        }

        resp
    })
}

fn format_selector(selector: &Selector, count: usize) -> String {
    let label = match selector {
        Selector::ByYear(year) => format!("{ICON_PUBLIC} {year}"),
        Selector::ByMonth(year, month) => format!("{ICON_CALENDAR_MONTH} {month} {year}"),
        Selector::ByDate(date) => format!("{:02}-{:02}", date.month.as_u8(), date.day.as_u8()),
    };

    if count > 0 {
        format!("{label} ({count})")
    } else {
        label
    }
}

/// The part of the filter chosen by the user.
#[derive(Clone, PartialEq)]
struct ViewSettings {
    image_state: ImageState,
    extra: bool,
    tag_state: TagState,
    species_state: SpeciesState,
    current: Selector,
    phrase: String,
}

struct Stash {
    original: ViewSettings,
    shown: ViewSettings,
}

/// Lazily computed numbers of posts matching the filter.
#[derive(Default)]
struct Counters(HashMap<Selector, usize>);

impl Counters {
    fn get(
        &mut self,
        selector: Selector,
        db: &Database,
        suggestions: Option<&TagSuggestions>,
        filter: &FilterState,
    ) -> usize {
        *self.0.entry(selector).or_insert_with(|| {
            db.picture_views.get(selector).map_or(0, |view| {
                view.iter()
                    .filter(|post_id| filter.matches(db, suggestions, db.post(post_id)))
                    .count()
            })
        })
    }

    fn clear(&mut self) {
        self.0.clear();
    }
}

// --------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum ImageState {
    Any,
    Unpublished,
    Published,
}

impl ImageState {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Any => "show all",
            Self::Unpublished => "unpublished",
            Self::Published => "published",
        }
    }

    fn matches(&self, post: &Post) -> bool {
        match self {
            Self::Any => true,
            Self::Published => post.published.as_bool(),
            Self::Unpublished => !post.published.as_bool(),
        }
    }
}

// --------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum TagState {
    Any,
    Empty,
    Present,
    Suggested,
}

impl TagState {
    pub const ALL: [Self; 4] = [Self::Any, Self::Empty, Self::Present, Self::Suggested];

    pub fn name(&self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Empty => "no tags",
            Self::Present => "has tags",
            Self::Suggested => "has suggestions",
        }
    }

    fn matches(&self, suggestions: Option<&TagSuggestions>, post: &Post) -> bool {
        match self {
            Self::Any => true,
            Self::Empty => post.tags.is_empty(),
            Self::Present => !post.tags.is_empty(),
            Self::Suggested => suggestions
                .is_some_and(|s| s.missing(&post.file.rel_path, &post.tags).next().is_some()),
        }
    }
}

// --------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum SpeciesState {
    Any,
    Empty,
    Present,
    NotApplicable,
}

impl SpeciesState {
    pub const ALL: [Self; 4] = [Self::Any, Self::Empty, Self::Present, Self::NotApplicable];

    pub fn name(&self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Empty => "not set",
            Self::Present => "set",
            Self::NotApplicable => "not applicable",
        }
    }

    fn matches(&self, post: &Post) -> bool {
        match self {
            Self::Any => true,
            Self::Empty => post.species.is_unset(),
            Self::Present => post.species.id().is_some(),
            Self::NotApplicable => post.species == PostSpecies::NotApplicable,
        }
    }
}

// --------------------------------------------------

#[derive(Serialize, Deserialize, Clone)]
pub struct FilterState {
    image_state: ImageState,
    pub extra: bool,
    tag_state: TagState,
    species_state: SpeciesState,
    pub current: Selector,
    phrase: String,
    selector_history: VecDeque<Selector>,

    #[serde(skip)]
    count: ImageCounter,

    #[serde(skip)]
    query: Option<Expr>,

    #[serde(skip)]
    query_err: String,
}

impl Default for FilterState {
    fn default() -> Self {
        Self {
            image_state: ImageState::Unpublished,
            extra: false,
            tag_state: TagState::Any,
            species_state: SpeciesState::Any,
            current: Selector::ByYear(0),
            count: ImageCounter(0),
            phrase: String::new(),
            selector_history: VecDeque::new(),
            query: None,
            query_err: String::new(),
        }
    }
}

impl FilterState {
    const SELECTOR_HISTORY_SIZE: usize = 50;

    fn refresh_query(&mut self) -> bool {
        if self.phrase.is_empty() {
            self.query = None;
            self.query_err.clear();

            return true;
        }

        // On error keep the last valid query, so that the view and the counters agree.
        match Expr::new(&self.phrase) {
            Ok(expr) => {
                self.query = Some(expr);
                self.query_err.clear();

                true
            }
            Err(err) => {
                self.query_err = err.to_string();

                false
            }
        }
    }

    fn set_phrase(&mut self, phrase: &str) -> bool {
        let phrase = phrase.trim();
        if phrase == self.phrase {
            return false;
        }

        self.phrase = phrase.to_owned();
        self.refresh_query()
    }

    fn settings(&self) -> ViewSettings {
        ViewSettings {
            image_state: self.image_state,
            extra: self.extra,
            tag_state: self.tag_state,
            species_state: self.species_state,
            current: self.current,
            phrase: self.phrase.clone(),
        }
    }

    fn apply(&mut self, settings: ViewSettings) {
        self.image_state = settings.image_state;
        self.extra = settings.extra;
        self.tag_state = settings.tag_state;
        self.species_state = settings.species_state;
        self.current = settings.current;
        self.phrase = settings.phrase;
        self.refresh_query();
    }

    fn is_enabled(&self) -> bool {
        self.extra || !self.phrase.is_empty()
    }

    /// Checks all criteria but the date selector.
    fn matches(&self, db: &Database, suggestions: Option<&TagSuggestions>, post: &Post) -> bool {
        if !self.image_state.matches(post) {
            return false;
        }

        if self.extra {
            if !self.tag_state.matches(suggestions, post) {
                return false;
            }

            if !self.species_state.matches(post) {
                return false;
            }
        }

        self.query.as_ref().is_none_or(|query| {
            let species = db.species_of(&post.species);
            let species_parts = species.map_or(&[][..], |species| species.search_parts.get());

            query.matches_chain(post.search_parts.get(), species_parts)
        })
    }

    fn set_current(&mut self, sel: Selector) {
        if let Some(pos) = self.selector_history.iter().position(|s| *s == sel) {
            self.selector_history.remove(pos);
        }

        self.selector_history.push_front(sel);
        while self.selector_history.len() > Self::SELECTOR_HISTORY_SIZE {
            self.selector_history.pop_back();
        }

        self.current = sel;
    }
}
