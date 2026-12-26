mod filter;
mod height_cache;
mod modal_desc;
pub mod modal_publish;
mod modal_species;
mod modal_suggestions;
mod modal_tags;

mod selector_nav;
use selector_nav::SelectorNavigation;

use filter::Filter;
use height_cache::HeightCache;
use modal_desc::Message as ModalDescriptionMessage;
use modal_desc::ModalDescription;
use modal_publish::Message as ModalPublishMessage;
use modal_publish::ModalPublish;
use modal_species::Message as ModalSpeciesMessage;
use modal_species::ModalSpecies;
use modal_suggestions::Message as ModalSuggestionsMessage;
use modal_suggestions::ModalSuggestions;
use modal_tags::Message as ModalTagsMessage;
use modal_tags::ModalTags;

use crate::application::Message as MainMessage;
use crate::application::MessageQueue as MainMessageQueue;
use crate::clipboard::Clipboard;
use crate::clipboard::ClipboardKind;
use crate::clipboard::ClipboardValue;
use crate::confirm::Confirm;
use crate::gui::add_image;
use crate::gui::add_overlay;
use crate::gui::button;
use crate::gui::frame;
use crate::gui::icon_en;
use crate::gui::icon_pl;
use crate::gui::tag;
use crate::gui::tight_frame;
use crate::gui::OverlayLocation;
use crate::image_cache::ImageCache;
use crate::keyboard::KeyboardMapping;
use crate::labels::LabelEntry;
use crate::style::Style;
use crate::tab_species::Message as TabSpeciesMessage;
use crate::tag_job::TagJob;
use crate::tag_suggestions;
use crate::tag_suggestions::Answer;
use crate::tag_suggestions::TagSuggestions;
use crate::widgets::checkmark;
use crate::widgets::clickable_label_button;
use crate::widgets::filled_label;
use crate::widgets::label_button;
use crate::widgets::suggestion_button;
use crate::widgets::HistoryInputAction;
use crate::widgets::SuggestionAction;
use const_format::formatcp as fmt;
use db::edit_details::EditDetails;
use db::Database;
use db::Date;
use db::Month;
use db::Post;
use db::PostId;
use db::PostSpecies;
use db::Selector;
use db::SelectorLevel;
use db::SpeciesId;
use db::SpeciesIndex;
use db::TagList;
use db::Year;
use egui::Align;
use egui::Button;
use egui::CentralPanel;
use egui::Color32;
use egui::Context;
use egui::Id;
use egui::Image;
use egui::Key;
use egui::KeyboardShortcut;
use egui::Label;
use egui::Layout;
use egui::Modifiers;
use egui::Panel;
use egui::Rect;
use egui::Response;
use egui::RichText;
use egui::ScrollArea;
use egui::Sense;
use egui::TextEdit;
use egui::Ui;
use egui::UiBuilder;
use egui::Vec2;
use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use std::collections::VecDeque;

use crate::icons::ICON_BACKSPACE;
use crate::icons::ICON_CHECK;
use crate::icons::ICON_CLOSE;
use crate::icons::ICON_CONTENT_COPY;
use crate::icons::ICON_DIALOGS;
use crate::icons::ICON_EDIT;
use crate::icons::ICON_FULLSCREEN;
use crate::icons::ICON_GRID_ON;
use crate::icons::ICON_LIST;
use crate::icons::ICON_UNDO;
use crate::icons::ICON_VIEW_DAY;

const ID_PREFIX: &str = "tab-posts";

type GroupedView = Vec<(Selector, Vec<PostId>)>;
type LabelsMap = BTreeMap<String, LabelEntry>;

pub struct TabPosts {
    post_version: u64,
    /// Loaded on the first frame, once the database directory is known.
    tag_suggestions: Option<TagSuggestions>,
    tag_job: TagJob,
    /// Number of posts when we looked for new pictures for the last time.
    tag_job_posts: usize,
    species_version: u64,
    view: Vec<PostId>,
    view_grouped: GroupedView,
    hovered: Option<PostId>,
    selected: Option<PostId>,
    scroll_to_selected: bool,
    grid_columns: isize,
    filter: Filter,
    inline_editors: BTreeMap<(PostId, Field), InlineEditor>,
    label_width: f32,
    modal_window: ModalWindow,
    view_kind: ViewKind,
    selectors_has_focus: bool,
    fullscreen: FullScreenView,
    show_selectors: bool,
    selector_filter: String,
    selector_level: SelectorLevel,
    selector_scroll_to: bool,
    fullscreen_keyboard_mapping: KeyboardMapping,
    main_keyboard_mapping: KeyboardMapping,
    selectors_keyboard_mapping: KeyboardMapping,
    labels_version: u64,
    enabled_labels_count: usize,
    labels: LabelsMap,
    height_cache: HeightCache,

    pub queue: MessageQueue,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, Deserialize, Serialize)]
pub enum ViewKind {
    List,
    Grid,
    GridGrouped,
}

impl ViewKind {
    const ALL: [Self; 3] = [Self::List, Self::Grid, Self::GridGrouped];

    const fn name(&self) -> &str {
        match self {
            Self::List => fmt!("{ICON_LIST} list"),
            Self::Grid => fmt!("{ICON_GRID_ON} grid"),
            Self::GridGrouped => fmt!("{ICON_VIEW_DAY} grouped"),
        }
    }

    fn next(&self) -> Self {
        match self {
            Self::List => Self::Grid,
            Self::Grid => Self::GridGrouped,
            Self::GridGrouped => Self::List,
        }
    }
}

pub enum ModalWindow {
    None,
    ModalTags(Box<ModalTags>),
    ModalSpecies(Box<ModalSpecies>),
    ModalPublish(Box<ModalPublish>),
    ModalDescription(Box<ModalDescription>),
    ModalSuggestions(Box<ModalSuggestions>),
}

impl ModalWindow {
    fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

struct InlineEditor {
    pub text: String,
    pub id: Id,
}

pub type MessageQueue = VecDeque<Message>;

#[derive(Clone, Debug)]
pub enum Message {
    FocusItem(Id),
    EditDescription(PostId),
    EditTags(PostId),
    EditSpecies(PostId),
    Select(PostId),
    Publish(PostId),
    InlineEditStart {
        id: PostId,
        field: Field,
    },
    InlineEditChange {
        id: PostId,
        field: Field,
        value: String,
    },
    InlineSaveChange {
        id: PostId,
        field: Field,
        by_keyboard: bool,
    },
    InlineDiscardChanges {
        id: PostId,
        field: Field,
    },
    EditDetails(Vec<EditDetails>),
    PasteTags(PostId, String),
    AnswerTag(PostId, String, Answer),
    RestoreTags(PostId),
    ReviewSuggestions(PostId),
    PasteSpecies(PostId, String),

    ModalTags(ModalTagsMessage),
    ModalSpecies(ModalSpeciesMessage),
    ModalDescription(ModalDescriptionMessage),
    ModalSuggestions(ModalSuggestionsMessage),
    ModalPublish(ModalPublishMessage),
    CloseModal,
    Confirm(Confirm),

    Copy(ClipboardValue),

    RefreshView,
    Hovered(Option<PostId>),
    PublishCurrent,
    EditDescriptionCurrent,
    EditTagsCurrent,
    ReviewSuggestionsCurrent,
    EditSpeciesCurrent,
    ToggleLabelCurrent(String),
    PublishSelected,
    EditDescriptionSelected,
    EditTagsSelected,
    ReviewSuggestionsSelected,
    EditSpeciesSelected,
    SelectNext,
    SelectPrev,
    SelectNextRow,
    SelectPrevRow,
    SelectNextRowsMany,
    SelectPrevRowsMany,
    SelectFirst,
    SelectLast,
    Undo,
    UndoPost(PostId),
    Reveal(PostId),
    RestoreView,
    FocusSearch,
    FilterByDate(Date),
    FilterByMonth(Year, Month),
    SetViewKind(ViewKind),
    ToggleViewKind,
    SetGridColumns(isize),

    EditSpeciesDetails(SpeciesIndex),
    AddNewSpecies(String),
    SearchBoxAction(HistoryInputAction),
    ChangeSelector(Selector),
    ChangeSelectorFilter(String),
    ChangeSelectorLevel(SelectorLevel),

    ToggleSelectorList,
    SelectorListHasFocus(bool),
    FirstSelector,
    LastSelector,
    FirstSameLevelSelector,
    LastSameLevelSelector,
    NextSelector,
    PrevSelector,
    NextSameLevelSelector,
    PrevSameLevelSelector,
    ParentSelector,
    FirstChildSelector,

    EnterFullScreen,
    ExitFullScreen,
    FullScreenToogleShowFilename,
    FullScreenToogleShowLabels,
}

impl From<Message> for MainMessage {
    fn from(val: Message) -> Self {
        Self::TabPosts(val)
    }
}

impl From<EditDetails> for Message {
    fn from(val: EditDetails) -> Self {
        Self::EditDetails(vec![val])
    }
}

impl From<ClipboardValue> for Message {
    fn from(val: ClipboardValue) -> Self {
        Self::Copy(val)
    }
}

#[derive(Clone, Copy, Ord, PartialOrd, Eq, PartialEq, Debug, Hash)]
pub enum Field {
    Polish,
    English,
}

mod shortcut {
    use super::*;

    const fn key(key: Key) -> KeyboardShortcut {
        KeyboardShortcut {
            logical_key: key,
            modifiers: Modifiers::NONE,
        }
    }

    pub const EDIT_DESCRIPTION: KeyboardShortcut = key(Key::E);
    pub const EDIT_TAGS: KeyboardShortcut = key(Key::T);
    pub const REVIEW_SUGGESTIONS: KeyboardShortcut = key(Key::V);
    pub const EDIT_SPECIES: KeyboardShortcut = key(Key::S);
    pub const PUBLISH: KeyboardShortcut = key(Key::P);
    pub const FULLSCREEN: KeyboardShortcut = key(Key::F);
}

impl TabPosts {
    pub fn new() -> Self {
        let mut queue = MessageQueue::new();
        queue.push_back(Message::RefreshView);

        Self {
            view: Vec::new(),
            view_grouped: Vec::new(),
            hovered: None,
            selected: None,
            scroll_to_selected: false,
            grid_columns: 1,
            post_version: u64::MAX,
            tag_suggestions: None,
            tag_job: TagJob::default(),
            tag_job_posts: 0,
            species_version: u64::MAX,
            filter: Filter::default(),
            queue,
            inline_editors: BTreeMap::new(),
            modal_window: ModalWindow::None,
            view_kind: ViewKind::List,
            fullscreen: FullScreenView::new(),
            show_selectors: true,
            selectors_has_focus: false,
            selector_filter: String::new(),
            selector_level: SelectorLevel::Day,
            selector_scroll_to: true,
            label_width: 0.0,
            main_keyboard_mapping: Self::create_main_mapping(),
            selectors_keyboard_mapping: Self::create_selectors_mapping(),
            fullscreen_keyboard_mapping: Self::create_fullscreen_mapping(),
            labels_version: u64::MAX,
            labels: LabelsMap::new(),
            enabled_labels_count: 0,
            height_cache: HeightCache::default(),
        }
    }

    #[allow(clippy::option_map_unit_fn)]
    pub fn load(&mut self, storage: &dyn eframe::Storage) {
        self.filter.load(storage);
        eframe::get_value(storage, fmt!("{ID_PREFIX}-selected-post")).map(|v| self.selected = v);
        eframe::get_value(storage, fmt!("{ID_PREFIX}-view-kind")).map(|v| self.view_kind = v);
        eframe::get_value(storage, fmt!("{ID_PREFIX}-show-selectors"))
            .map(|v| self.show_selectors = v);
        eframe::get_value(storage, fmt!("{ID_PREFIX}-selector-level"))
            .map(|v| self.selector_level = v);
        eframe::get_value(storage, fmt!("{ID_PREFIX}-fullscreen")).map(|v| self.fullscreen = v);
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        self.filter.save(storage);
        eframe::set_value(storage, fmt!("{ID_PREFIX}-selected-post"), &self.selected);
        eframe::set_value(storage, fmt!("{ID_PREFIX}-view-kind"), &self.view_kind);
        eframe::set_value(
            storage,
            fmt!("{ID_PREFIX}-show-selectors"),
            &self.show_selectors,
        );
        eframe::set_value(
            storage,
            fmt!("{ID_PREFIX}-selector-level"),
            &self.selector_level,
        );
        eframe::set_value(storage, fmt!("{ID_PREFIX}-fullscreen"), &self.fullscreen);
    }

    pub fn logic(&mut self, ctx: &Context, db: &mut Database, main_queue: &mut MainMessageQueue) {
        db.refresh_caches();
        self.update_suggestions(ctx, db);
        if (self.post_version, self.species_version)
            != (db.current_version.posts, db.current_version.species)
        {
            self.queue.push_back(Message::RefreshView);
            self.post_version = db.current_version.posts;
            self.species_version = db.current_version.species;
        }

        self.update_labels(db);

        let mut queue = MessageQueue::new();

        while let Some(msg) = self.queue.pop_front() {
            self.handle_message(ctx, db, msg, &mut queue, main_queue);
        }

        self.queue = queue;
    }

    /// Loads the suggestions and has new pictures classified.
    fn update_suggestions(&mut self, ctx: &Context, db: &Database) {
        if self.tag_job.finished() {
            self.tag_suggestions = None;
            self.queue.push_back(Message::RefreshView);
        }
        let suggestions = self
            .tag_suggestions
            .get_or_insert_with(|| TagSuggestions::load(&db.rootdir));

        // posts appear on startup and when the database is refreshed
        if !self.tag_job.is_running() && self.tag_job_posts != db.posts.iter().count() {
            self.tag_job_posts = db.posts.iter().count();
            let new = db
                .posts
                .iter()
                .map(|post| post.file.rel_path.as_path())
                .filter(|path| !suggestions.is_classified(path));
            self.tag_job.start(ctx, &db.rootdir, new);
        }
    }

    pub fn update(
        &mut self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &mut Database,
        clipboard: &Clipboard,
    ) {
        let mut queue = MessageQueue::new();

        match &mut self.modal_window {
            ModalWindow::None => {
                self.draw(ui, image_cache, style, db, &mut queue, clipboard);
            }
            ModalWindow::ModalTags(window) => {
                window.update(ui, image_cache, style, db, &mut queue);
            }
            ModalWindow::ModalSpecies(window) => {
                window.update(ui, image_cache, style, db, &mut queue);
            }
            ModalWindow::ModalPublish(window) => {
                window.update(ui, image_cache, style, db, &mut queue);
            }
            ModalWindow::ModalDescription(window) => {
                window.update(ui, image_cache, style, db, &mut queue);
            }
            ModalWindow::ModalSuggestions(window) => {
                window.update(ui, image_cache, style, db, &mut queue);
            }
        }

        while let Some(msg) = queue.pop_front() {
            self.queue.push_back(msg);
        }

        self.scroll_to_selected = false;
        self.selector_scroll_to = false;
    }

    fn handle_message(
        &mut self,
        ctx: &Context,
        db: &mut Database,
        message: Message,
        queue: &mut MessageQueue,
        main_queue: &mut MainMessageQueue,
    ) {
        match message {
            Message::EditDetails(changes) => {
                main_queue.push_back(MainMessage::EditDetails(changes));
            }
            Message::PasteTags(post_id, tags_string) => {
                let mut tags = TagList::default();
                for tag in tags_string.split_whitespace() {
                    tags.add(tag.to_owned());
                }
                let edit_details = EditDetails::SetTags(post_id, tags);

                main_queue.push_back(edit_details.into());
            }
            Message::AnswerTag(id, tag, answer) => {
                if let Some(suggestions) = &mut self.tag_suggestions {
                    suggestions.answer(&db.post(&id).file.rel_path, tag, answer);
                    queue.push_back(Message::RefreshView);
                }
            }
            Message::RestoreTags(id) => {
                if let Some(suggestions) = &mut self.tag_suggestions {
                    suggestions.restore(&db.post(&id).file.rel_path);
                    queue.push_back(Message::RefreshView);
                }
            }
            Message::PasteSpecies(post_id, species_text) => {
                if let Ok(species_id) = SpeciesId::try_from(species_text) {
                    let edit_details =
                        EditDetails::SetSpecies(post_id, PostSpecies::Known(species_id));

                    main_queue.push_back(edit_details.into());
                }
            }
            Message::RefreshView => {
                self.refresh_view(db);
            }
            Message::EditTags(id) => {
                assert!(self.modal_window.is_none());
                let window = ModalTags::new(id, db);
                self.modal_window = ModalWindow::ModalTags(Box::new(window));
            }
            Message::EditSpecies(id) => {
                assert!(self.modal_window.is_none());
                let window = ModalSpecies::new(id, db);
                self.modal_window = ModalWindow::ModalSpecies(Box::new(window));
            }
            Message::InlineEditStart { id, field } => {
                let post = db.post(&id);
                let key = (post.id, field);
                let id = Id::unique(("inline-editor", id, field));

                let editor = InlineEditor {
                    id,
                    text: match field {
                        Field::Polish => post.pl.clone(),
                        Field::English => post.en.clone(),
                    },
                };

                self.inline_editors.insert(key, editor);
                queue.push_back(Message::FocusItem(id));
            }
            Message::InlineEditChange { id, field, value } => {
                let editor = self.inline_editors.get_mut(&(id, field)).unwrap();

                editor.text = value;
            }
            Message::InlineSaveChange {
                id,
                field,
                by_keyboard,
            } => {
                let editor = self.inline_editors.remove(&(id, field)).unwrap();

                match field {
                    Field::Polish => {
                        let val = editor.text;

                        let msg = EditDetails::SetPolish(id, val);
                        main_queue.push_back(msg.into());
                    }
                    Field::English => {
                        let val = editor.text;

                        let msg = EditDetails::SetEnglish(id, val);
                        main_queue.push_back(msg.into());
                    }
                }

                if by_keyboard {
                    let post = db.post(&id);
                    match field {
                        Field::Polish => {
                            if post.en.is_empty() {
                                queue.push_back(Message::InlineEditStart {
                                    id,
                                    field: Field::English,
                                });
                            }
                        }
                        Field::English => {
                            if post.pl.is_empty() {
                                queue.push_back(Message::InlineEditStart {
                                    id,
                                    field: Field::Polish,
                                });
                            }
                        }
                    }
                }
            }
            Message::InlineDiscardChanges { id, field } => {
                self.inline_editors.remove(&(id, field));
            }
            Message::Select(id) => {
                self.set_selected(Some(id));
            }
            Message::Publish(id) => {
                assert!(self.modal_window.is_none());
                let window = ModalPublish::new(id, db);
                self.modal_window = ModalWindow::ModalPublish(Box::new(window));
            }
            Message::Hovered(post_id) => {
                self.hovered = post_id;
            }
            Message::Copy(val) => {
                main_queue.push_back(MainMessage::Copy(val));
            }
            Message::EditDescription(id) => {
                assert!(self.modal_window.is_none());
                let window = ModalDescription::new(id, db);
                self.modal_window = ModalWindow::ModalDescription(Box::new(window));
            }
            Message::CloseModal => {
                assert!(!self.modal_window.is_none());
                self.modal_window = ModalWindow::None;
            }
            Message::ModalTags(msg) => {
                if let ModalWindow::ModalTags(window) = &mut self.modal_window {
                    window.queue.push_back(msg);
                }
            }
            Message::ModalSpecies(msg) => {
                if let ModalWindow::ModalSpecies(window) = &mut self.modal_window {
                    window.queue.push_back(msg);
                }
            }
            Message::ReviewSuggestions(id) => {
                assert!(self.modal_window.is_none());
                if let Some(suggestions) = &self.tag_suggestions {
                    let post = db.post(&id);
                    let tags = suggestions
                        .missing(&post.file.rel_path, &post.tags)
                        .cloned()
                        .collect::<Vec<_>>();
                    if !tags.is_empty() {
                        let window = ModalSuggestions::new(id, tags, |answer| {
                            suggestions.can_answer(answer)
                        });
                        self.modal_window = ModalWindow::ModalSuggestions(Box::new(window));
                    }
                }
            }
            Message::ModalSuggestions(msg) => {
                if let ModalWindow::ModalSuggestions(window) = &mut self.modal_window {
                    window.queue.push_back(msg);
                }
            }
            Message::ModalDescription(msg) => {
                if let ModalWindow::ModalDescription(window) = &mut self.modal_window {
                    window.queue.push_back(msg);
                }
            }
            Message::ModalPublish(msg) => {
                if let ModalWindow::ModalPublish(window) = &mut self.modal_window {
                    window.queue.push_back(msg);
                }
            }
            Message::Confirm(confirm) => {
                main_queue.push_back(MainMessage::Confirm(confirm));
            }
            Message::FocusSearch => {
                self.filter.search_box.take_focus(ctx);
            }
            Message::PublishCurrent => {
                if let Some(id) = self.hovered {
                    queue.push_back(Message::Publish(id));
                }
            }
            Message::PublishSelected => {
                if let Some(id) = self.selected {
                    queue.push_back(Message::Publish(id));
                }
            }
            Message::Undo => {
                main_queue.push_back(MainMessage::Undo);
            }
            Message::UndoPost(id) => {
                main_queue.push_back(MainMessage::UndoPost(id));
            }
            Message::Reveal(id) => {
                self.filter.reveal(db.post(&id).date);
                self.refresh_view(db);
                // Set after the refresh, which may move the selection.
                self.selected = Some(id);
                self.scroll_to_selected = true;
                self.selector_scroll_to = true;
            }
            Message::RestoreView => {
                self.filter.restore();
                queue.push_back(Message::RefreshView);
            }
            Message::EditDescriptionCurrent => {
                if let Some(id) = self.hovered {
                    queue.push_back(Message::EditDescription(id));
                }
            }
            Message::EditDescriptionSelected => {
                if let Some(id) = self.selected {
                    queue.push_back(Message::EditDescription(id));
                }
            }
            Message::EditTagsCurrent => {
                if let Some(id) = self.hovered {
                    queue.push_back(Message::EditTags(id));
                }
            }
            Message::ReviewSuggestionsCurrent => {
                if let Some(id) = self.hovered {
                    queue.push_back(Message::ReviewSuggestions(id));
                }
            }
            Message::ReviewSuggestionsSelected => {
                if let Some(id) = self.selected {
                    queue.push_back(Message::ReviewSuggestions(id));
                }
            }
            Message::EditTagsSelected => {
                if let Some(id) = self.selected {
                    queue.push_back(Message::EditTags(id));
                }
            }
            Message::EditSpeciesCurrent => {
                if let Some(id) = self.hovered {
                    queue.push_back(Message::EditSpecies(id));
                }
            }
            Message::EditSpeciesSelected => {
                if let Some(id) = self.selected {
                    queue.push_back(Message::EditSpecies(id));
                }
            }
            Message::ToggleLabelCurrent(label) => {
                if let Some(id) = self.hovered {
                    let msg = EditDetails::ToggleLabel(id, label);
                    main_queue.push_back(msg.into());
                }
            }
            Message::SelectNext => {
                let id = move_selection(&self.view, self.selected, 1);
                self.set_selected(id);
            }
            Message::SelectPrev => {
                let id = move_selection(&self.view, self.selected, -1);
                self.set_selected(id);
            }
            Message::SelectNextRow => {
                let id = move_selection(&self.view, self.selected, self.grid_columns);
                self.set_selected(id);
            }
            Message::SelectPrevRow => {
                let id = move_selection(&self.view, self.selected, -self.grid_columns);
                self.set_selected(id);
            }
            Message::SelectNextRowsMany => {
                let id = move_selection(&self.view, self.selected, 5 * self.grid_columns);
                self.set_selected(id);
            }
            Message::SelectPrevRowsMany => {
                let id = move_selection(&self.view, self.selected, -5 * self.grid_columns);
                self.set_selected(id);
            }
            Message::SelectFirst => {
                let id = self.view.first().copied();
                self.set_selected(id);
            }
            Message::SelectLast => {
                let id = self.view.last().copied();
                self.set_selected(id);
            }
            Message::FocusItem(id) => {
                ctx.memory_mut(|mem| mem.request_focus(id));
            }
            Message::FilterByDate(date) => {
                self.filter.set_current(Selector::ByDate(date));
                self.scroll_to_selected = true;
                queue.push_back(Message::RefreshView);
            }
            Message::FilterByMonth(year, month) => {
                self.filter.set_current(Selector::ByMonth(year, month));
                self.scroll_to_selected = true;
                queue.push_back(Message::RefreshView);
            }
            Message::SetViewKind(view_kind) => {
                self.view_kind = view_kind;
                self.scroll_to_selected = true;
                self.grid_columns = 1;
            }
            Message::ToggleViewKind => {
                queue.push_back(Message::SetViewKind(self.view_kind.next()));
            }
            Message::SetGridColumns(grid_columns) => {
                self.grid_columns = grid_columns;
            }
            Message::EditSpeciesDetails(id) => {
                main_queue.push_back(MainMessage::SelectTabSpecies);
                main_queue.push_back(TabSpeciesMessage::OpenModalEdit(id).into());
            }
            Message::AddNewSpecies(hint) => {
                main_queue.push_back(MainMessage::SelectTabSpecies);
                main_queue.push_back(TabSpeciesMessage::AddNewFrom(hint).into());
            }
            Message::SearchBoxAction(action) => {
                self.filter.search_box.update(action);
            }
            Message::ChangeSelector(selector) => {
                self.filter.set_current(selector);
                queue.push_back(Message::RefreshView);
            }
            Message::ChangeSelectorFilter(val) => {
                self.selector_filter = val;
            }
            Message::ChangeSelectorLevel(val) => {
                if self.selector_level > val {
                    self.selector_scroll_to = true;
                }
                self.selector_level = val;
            }
            Message::ToggleSelectorList => {
                self.show_selectors = !self.show_selectors;
            }
            Message::SelectorListHasFocus(focused) => {
                self.selectors_has_focus = focused;
            }
            Message::FirstSelector => {
                let nav =
                    SelectorNavigation::new(self.filter.get_current(), &db.picture_views.selectors);
                if let Some(new) = nav.first() {
                    self.selector_scroll_to = true;
                    queue.push_back(Message::ChangeSelector(new));
                }
            }
            Message::LastSelector => {
                let nav =
                    SelectorNavigation::new(self.filter.get_current(), &db.picture_views.selectors);
                if let Some(new) = nav.last() {
                    self.selector_scroll_to = true;
                    queue.push_back(Message::ChangeSelector(new));
                }
            }
            Message::NextSelector => {
                let nav =
                    SelectorNavigation::new(self.filter.get_current(), &db.picture_views.selectors);
                if let Some(new) = nav.next() {
                    self.selector_scroll_to = true;
                    queue.push_back(Message::ChangeSelector(new));
                }
            }
            Message::PrevSelector => {
                let nav =
                    SelectorNavigation::new(self.filter.get_current(), &db.picture_views.selectors);
                if let Some(new) = nav.prev() {
                    self.selector_scroll_to = true;
                    queue.push_back(Message::ChangeSelector(new));
                }
            }
            Message::FirstSameLevelSelector => {
                let nav =
                    SelectorNavigation::new(self.filter.get_current(), &db.picture_views.selectors);
                if let Some(new) = nav.first_same_level() {
                    self.selector_scroll_to = true;
                    queue.push_back(Message::ChangeSelector(new));
                }
            }
            Message::LastSameLevelSelector => {
                let nav =
                    SelectorNavigation::new(self.filter.get_current(), &db.picture_views.selectors);
                if let Some(new) = nav.last_same_level() {
                    self.selector_scroll_to = true;
                    queue.push_back(Message::ChangeSelector(new));
                }
            }
            Message::NextSameLevelSelector => {
                let nav =
                    SelectorNavigation::new(self.filter.get_current(), &db.picture_views.selectors);
                if let Some(new) = nav.next_same_level() {
                    self.selector_scroll_to = true;
                    queue.push_back(Message::ChangeSelector(new));
                }
            }
            Message::PrevSameLevelSelector => {
                let nav =
                    SelectorNavigation::new(self.filter.get_current(), &db.picture_views.selectors);
                if let Some(new) = nav.prev_same_level() {
                    self.selector_scroll_to = true;
                    queue.push_back(Message::ChangeSelector(new));
                }
            }
            Message::ParentSelector => {
                let nav =
                    SelectorNavigation::new(self.filter.get_current(), &db.picture_views.selectors);

                if let Some(new) = nav.parent() {
                    self.selector_scroll_to = true;
                    queue.push_back(Message::ChangeSelector(new));
                }
            }
            Message::FirstChildSelector => {
                let nav =
                    SelectorNavigation::new(self.filter.get_current(), &db.picture_views.selectors);
                if let Some(new) = nav.first_child_selector() {
                    self.selector_scroll_to = true;
                    queue.push_back(Message::ChangeSelector(new));
                }
            }
            Message::ExitFullScreen => {
                if self.fullscreen.enabled {
                    self.fullscreen.enabled = false;

                    match self.fullscreen.selected {
                        FullScreenSelectedState::None => {
                            self.scroll_to_selected = true;
                        }
                        FullScreenSelectedState::SelectedNone => {
                            self.selected = None;
                        }
                        FullScreenSelectedState::SelectedSome(id) => {
                            self.selected = Some(id);
                        }
                    }
                }
            }
            Message::EnterFullScreen => {
                if !self.fullscreen.enabled && !self.view.is_empty() {
                    self.fullscreen.enabled = true;
                    self.fullscreen.selected = match self.selected {
                        Some(id) => FullScreenSelectedState::SelectedSome(id),
                        None => FullScreenSelectedState::SelectedNone,
                    };

                    if self.hovered.is_some() {
                        self.selected = self.hovered.clone();
                    } else if self.selected.is_none() {
                        self.selected = self.view.first().cloned();
                    }
                }
            }
            Message::FullScreenToogleShowLabels => {
                if self.fullscreen.enabled {
                    self.fullscreen.show_labels = !self.fullscreen.show_labels;
                }
            }
            Message::FullScreenToogleShowFilename => {
                if self.fullscreen.enabled {
                    self.fullscreen.show_filename = !self.fullscreen.show_filename;
                }
            }
        }
    }

    fn refresh_view(&mut self, db: &Database) {
        let state = self.save_selected();
        self.view = self.filter.make_view(db, self.tag_suggestions.as_ref());
        self.view_grouped = mk_grouped_view(&self.view, db, self.filter.get_current());
        self.restore_selected(state);
    }

    fn set_selected(&mut self, id: Option<PostId>) {
        let changed = self.selected != id;
        self.fullscreen.selected = FullScreenSelectedState::None;

        if changed {
            self.scroll_to_selected = !self.fullscreen.enabled;
            self.selected = id;
        }
    }

    pub fn for_each_keymap<F>(&self, mut callback: F)
    where
        F: FnMut(&KeyboardMapping),
    {
        callback(&self.fullscreen_keyboard_mapping);
        callback(&self.main_keyboard_mapping);
        callback(&self.selectors_keyboard_mapping);
    }

    fn save_selected(&self) -> Option<SelectedState> {
        let id = self.selected?;
        let position = self.view.iter().position(|post_id| *post_id == id)?;

        Some(SelectedState { id, position })
    }

    fn restore_selected(&mut self, state: Option<SelectedState>) {
        if let Some(state) = state {
            let selected_still_in_view = self.view.contains(&state.id);

            if selected_still_in_view {
                self.selected = Some(state.id);
            } else {
                match self.view.get(state.position) {
                    Some(post_id) => {
                        self.selected = Some(*post_id);
                    }
                    None => {
                        self.selected = self.view.last().copied();
                    }
                }
            }
        } else {
            self.selected = self.view.first().cloned();
        }
    }

    fn update_labels(&mut self, db: &Database) {
        if self.labels_version == db.current_version.labels {
            return;
        }

        self.main_keyboard_mapping = Self::create_main_mapping();
        self.fullscreen_keyboard_mapping = Self::create_fullscreen_mapping();
        self.labels.clear();
        self.enabled_labels_count = 0;

        for (_, entry) in crate::labels::from_db(db) {
            if let Some(shortcut) = entry.shortcut.as_ref() {
                if entry.enabled {
                    self.main_keyboard_mapping.add(
                        shortcut.logical_key,
                        shortcut.modifiers,
                        Message::ToggleLabelCurrent(entry.label.clone()).into(),
                        "toggle label",
                    );
                    self.fullscreen_keyboard_mapping.add(
                        shortcut.logical_key,
                        shortcut.modifiers,
                        Message::ToggleLabelCurrent(entry.label.clone()).into(),
                        "toggle label",
                    );
                    self.enabled_labels_count += 1;
                }
            }

            self.labels.insert(entry.label.clone(), entry);
        }

        self.labels_version = db.current_version.labels;
    }

    fn create_main_mapping() -> KeyboardMapping {
        const fn msg(msg: Message) -> MainMessage {
            MainMessage::TabPosts(msg)
        }

        KeyboardMapping::default()
            .key(Key::Slash, msg(Message::FocusSearch), "focus search bar")
            .shortcut(
                shortcut::PUBLISH,
                msg(Message::PublishCurrent),
                "publish the highlighted post",
            )
            .ctrl_unless_typing(Key::Z, msg(Message::Undo), "undo the last change")
            .shortcut(
                shortcut::EDIT_DESCRIPTION,
                msg(Message::EditDescriptionCurrent),
                "edit description of the highlighted post",
            )
            .shortcut(
                shortcut::EDIT_TAGS,
                msg(Message::EditTagsCurrent),
                "edit tags of the highlighted post",
            )
            .shortcut(
                shortcut::REVIEW_SUGGESTIONS,
                msg(Message::ReviewSuggestionsCurrent),
                "review tag suggestions of the highlighted post",
            )
            .shortcut(
                shortcut::EDIT_SPECIES,
                msg(Message::EditSpeciesCurrent),
                "edit species of the highlighted post",
            )
            .shortcut(
                shortcut::FULLSCREEN,
                msg(Message::EnterFullScreen),
                "enter fullscreen mode",
            )
            .key(
                Key::ArrowDown,
                msg(Message::SelectNextRow),
                "select the next post",
            )
            .key(
                Key::ArrowUp,
                msg(Message::SelectPrevRow),
                "select the previous post",
            )
            .key(
                Key::ArrowLeft,
                msg(Message::SelectPrev),
                "select the previous post",
            )
            .key(
                Key::ArrowRight,
                msg(Message::SelectNext),
                "select the next post",
            )
            .ctrl(
                Key::ArrowDown,
                msg(Message::SelectNextRowsMany),
                "move selection some position forward",
            )
            .ctrl(
                Key::ArrowUp,
                msg(Message::SelectPrevRowsMany),
                "move selection some position backward",
            )
            .key(
                Key::PageDown,
                msg(Message::SelectNextRowsMany),
                "move selection some position forward",
            )
            .key(
                Key::PageUp,
                msg(Message::SelectPrevRowsMany),
                "move selection some position backward",
            )
            .key(
                Key::Home,
                msg(Message::SelectFirst),
                "scroll to the beginning",
            )
            .key(Key::End, msg(Message::SelectLast), "scroll to the end")
            .ctrl(
                Key::L,
                msg(Message::ToggleViewKind),
                "switch between grid/list view",
            )
            .key(
                Key::L,
                msg(Message::ToggleSelectorList),
                "toggle selector list",
            )
    }

    fn create_selectors_mapping() -> KeyboardMapping {
        const fn msg(msg: Message) -> MainMessage {
            MainMessage::TabPosts(msg)
        }

        KeyboardMapping::default()
            .key(
                Key::L,
                msg(Message::ToggleSelectorList),
                "toggle selector list",
            )
            .ctrl_unless_typing(Key::Z, msg(Message::Undo), "undo the last change")
            .key(Key::Home, msg(Message::FirstSelector), "first selector")
            .key(Key::End, msg(Message::LastSelector), "last selector")
            .ctrl(
                Key::Home,
                msg(Message::FirstSameLevelSelector),
                "first selector at that level",
            )
            .ctrl(
                Key::End,
                msg(Message::LastSameLevelSelector),
                "last selector at that level",
            )
            .key(Key::ArrowDown, msg(Message::NextSelector), "next selector")
            .key(
                Key::ArrowUp,
                msg(Message::PrevSelector),
                "previous selector",
            )
            .ctrl(
                Key::ArrowDown,
                msg(Message::NextSameLevelSelector),
                "next selector at that level",
            )
            .ctrl(
                Key::ArrowUp,
                msg(Message::PrevSameLevelSelector),
                "previous selector at that level",
            )
            .key(
                Key::ArrowLeft,
                msg(Message::ParentSelector),
                "parent selector",
            )
            .key(
                Key::ArrowRight,
                msg(Message::FirstChildSelector),
                "first child selector",
            )
    }

    fn create_fullscreen_mapping() -> KeyboardMapping {
        const fn msg(msg: Message) -> MainMessage {
            MainMessage::TabPosts(msg)
        }

        KeyboardMapping::default()
            .shortcut(
                shortcut::PUBLISH,
                msg(Message::PublishSelected),
                "publish the selected post",
            )
            .shortcut(
                shortcut::EDIT_DESCRIPTION,
                msg(Message::EditDescriptionSelected),
                "edit description of the selected post",
            )
            .shortcut(
                shortcut::EDIT_TAGS,
                msg(Message::EditTagsSelected),
                "edit tags of the selected post",
            )
            .shortcut(
                shortcut::REVIEW_SUGGESTIONS,
                msg(Message::ReviewSuggestionsSelected),
                "review tag suggestions of the selected post",
            )
            .shortcut(
                shortcut::EDIT_SPECIES,
                msg(Message::EditSpeciesSelected),
                "edit species of the selected post",
            )
            .key(
                Key::Escape,
                msg(Message::ExitFullScreen),
                "exit fullscreen mode",
            )
            .shortcut(
                shortcut::FULLSCREEN,
                msg(Message::ExitFullScreen),
                "exit fullscreen mode",
            )
            .key(
                Key::ArrowDown,
                msg(Message::SelectNextRow),
                "select the next post",
            )
            .key(
                Key::ArrowUp,
                msg(Message::SelectPrevRow),
                "select the previous post",
            )
            .key(
                Key::ArrowLeft,
                msg(Message::SelectPrev),
                "select the previous post",
            )
            .key(
                Key::Backspace,
                msg(Message::SelectPrev),
                "select the previous post",
            )
            .key(
                Key::ArrowRight,
                msg(Message::SelectNext),
                "select the next post",
            )
            .key(Key::Space, msg(Message::SelectNext), "select the next post")
            .ctrl(
                Key::ArrowDown,
                msg(Message::SelectNextRowsMany),
                "move selection some position forward",
            )
            .ctrl(
                Key::ArrowUp,
                msg(Message::SelectPrevRowsMany),
                "move selection some position backward",
            )
            .key(
                Key::PageDown,
                msg(Message::SelectNextRowsMany),
                "move selection some position forward",
            )
            .key(
                Key::PageUp,
                msg(Message::SelectPrevRowsMany),
                "move selection some position backward",
            )
            .key(
                Key::Home,
                msg(Message::SelectFirst),
                "scroll to the beginning",
            )
            .key(Key::End, msg(Message::SelectLast), "scroll to the end")
            .key(
                Key::O,
                msg(Message::FullScreenToogleShowFilename),
                "show/hide path",
            )
            .key(
                Key::L,
                msg(Message::FullScreenToogleShowLabels),
                "show/hide labels",
            )
    }

    pub fn modal_opened(&self) -> bool {
        !matches!(self.modal_window, ModalWindow::None)
    }

    pub fn try_close_modal(&mut self) {
        match &mut self.modal_window {
            ModalWindow::ModalSpecies(window) => window.try_close(),
            ModalWindow::ModalTags(window) => window.try_close(),
            ModalWindow::ModalPublish(window) => window.try_close(),
            ModalWindow::ModalDescription(window) => window.try_close(),
            ModalWindow::ModalSuggestions(window) => window.try_close(),
            ModalWindow::None => (),
        }
    }

    pub fn get_keyboard_mapping(&self) -> &KeyboardMapping {
        match &self.modal_window {
            ModalWindow::ModalSpecies(window) => &window.keyboard_mapping,
            ModalWindow::ModalTags(window) => &window.keyboard_mapping,
            ModalWindow::ModalPublish(window) => &window.keyboard_mapping,
            ModalWindow::ModalDescription(window) => &window.keyboard_mapping,
            ModalWindow::ModalSuggestions(window) => &window.keyboard_mapping,
            ModalWindow::None => {
                if self.fullscreen.enabled {
                    &self.fullscreen_keyboard_mapping
                } else if self.selectors_has_focus {
                    &self.selectors_keyboard_mapping
                } else {
                    &self.main_keyboard_mapping
                }
            }
        }
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        queue: &mut MessageQueue,
        clipboard: &Clipboard,
    ) {
        if self.fullscreen.enabled {
            self.draw_fullscreen(ui, image_cache, style, db, queue);
        } else {
            self.draw_multiple(ui, image_cache, style, db, queue, clipboard);
        }
    }

    fn handle_scroll_in_fullscreen(ui: &Ui, queue: &mut MessageQueue) {
        let scroll_delta = ui.input_mut(|i| {
            let val = i.smooth_scroll_delta;
            i.smooth_scroll_delta = Vec2::ZERO;

            val
        });

        let threshold = 10.0;

        if scroll_delta.y > threshold {
            queue.push_back(Message::SelectPrev);
        } else if scroll_delta.y < -threshold {
            queue.push_back(Message::SelectNext);
        }

        if scroll_delta.x > threshold {
            queue.push_back(Message::SelectPrevRow);
        } else if scroll_delta.x < -threshold {
            queue.push_back(Message::SelectNextRow);
        }
    }

    fn draw_fullscreen(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        queue: &mut MessageQueue,
    ) {
        let Some(id) = self.selected else {
            return;
        };

        let post = db.post(&id);

        image_cache.request(post.file.uri.clone(), ui.ctx());

        CentralPanel::default().show(ui, |ui| {
            Self::handle_scroll_in_fullscreen(ui, queue);

            ui.centered_and_justified(|ui| {
                let resp = ui.add(
                    Image::from_uri(post.file.uri.clone())
                        .maintain_aspect_ratio(true)
                        .fit_to_exact_size(ui.available_size())
                        .show_loading_spinner(false)
                        .sense(Sense::CLICK),
                );

                if resp.clicked() {
                    queue.push_back(Message::SelectNext);
                }

                resp.context_menu(|ui| self.post_context_menu(ui, post, db, queue));

                if self.fullscreen.show_filename {
                    let bg = Color32::from_white_alpha(200);
                    let fg = Color32::BLACK;
                    let padding = 3.0;
                    let rounding = 2.0;

                    let k = self
                        .view
                        .iter()
                        .position(|post_id| *post_id == id)
                        .unwrap_or_default()
                        + 1;
                    let n = self.view.len();
                    let label = format!("[{k}/{n}] {}", post.file.rel_path.display(),);

                    add_overlay(
                        ui,
                        &resp,
                        OverlayLocation::TopLeft,
                        style.image.overlay.margin,
                        |ui| ui.add(filled_label(&label, fg, bg, padding, rounding)),
                    );
                }

                if self.fullscreen.show_labels && self.enabled_labels_count > 0 {
                    add_overlay(
                        ui,
                        &resp,
                        OverlayLocation::BottomLeft,
                        style.image.overlay.margin,
                        |ui| {
                            egui::Frame::new()
                                .fill(Color32::from_black_alpha(160))
                                .corner_radius(3.0)
                                .inner_margin(4.0)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| self.label_toggles(ui, post, queue, true))
                                })
                                .response
                        },
                    );
                }
            });
        });
    }

    fn draw_multiple(
        &mut self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        queue: &mut MessageQueue,
        clipboard: &Clipboard,
    ) {
        Panel::top(fmt!("{ID_PREFIX}-filter")).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    self.filter
                        .view(ui, db, self.tag_suggestions.as_ref(), queue);

                    ui.separator();

                    let mut val = self.view_kind;
                    for option in ViewKind::ALL {
                        ui.selectable_value(&mut val, option, option.name());
                    }

                    if val != self.view_kind {
                        queue.push_back(Message::SetViewKind(val));
                    }
                });

                if self.filter.is_extra_filter_enabled() {
                    ui.horizontal(|ui| {
                        self.filter.view_extra(ui, queue);
                    });
                }
            });

            if self.label_width == 0.0 {
                self.label_width = crate::gui::max_size(&["tags", "species", "labels"], ui);
            }
        });

        let mut selectors_has_focus = false;
        if self.show_selectors {
            let resp = Panel::left(fmt!("{ID_PREFIX}-list")).show(ui, |ui| {
                self.draw_selectors(ui, db, queue);
            });
            selectors_has_focus = resp.response.hovered();
        }

        if selectors_has_focus != self.selectors_has_focus {
            queue.push_back(Message::SelectorListHasFocus(selectors_has_focus));
        }

        CentralPanel::default().show(ui, |ui| {
            match self.view_kind {
                ViewKind::List => self.draw_main_list(ui, image_cache, style, db, queue, clipboard),
                ViewKind::Grid => self.draw_grid(ui, image_cache, style, db, queue),
                ViewKind::GridGrouped => self.draw_grid_grouped(ui, image_cache, style, db, queue),
            };
        });
    }

    fn draw_main_list(
        &mut self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        queue: &mut MessageQueue,
        clipboard: &Clipboard,
    ) {
        ScrollArea::both()
            .id_salt((ID_PREFIX, "scroll-main-list", self.filter.get_current()))
            .show(ui, |ui| {
                let mut hovered: Option<PostId> = None;
                let width = ui.available_width();
                self.height_cache
                    .set_preview_width(style.image.preview_width);

                for id in self.view.iter() {
                    // A post which is not visible only takes its space. It is
                    // drawn anyway if we have to scroll to it, or if an editor
                    // is open, as otherwise the editor would lose focus.
                    if let Some(size) = self.height_cache.get(*id, width) {
                        let rect = Rect::from_min_size(ui.cursor().min, size);
                        let needed = ui.is_rect_visible(rect)
                            || (self.scroll_to_selected && self.selected == Some(*id))
                            || self.is_edited(*id);

                        if !needed {
                            // consumes one auto id, the same as a drawn post
                            ui.allocate_space(size);
                            continue;
                        }
                    }

                    let post = db.post(id);
                    let resp = self.draw_post(ui, image_cache, style, post, db, queue, clipboard);

                    self.height_cache.insert(*id, width, resp.rect.size());

                    if resp.contains_pointer() {
                        hovered = Some(*id);
                    }
                }

                if hovered != self.hovered {
                    queue.push_back(Message::Hovered(hovered));
                }
            });
    }

    fn is_edited(&self, id: PostId) -> bool {
        [Field::Polish, Field::English]
            .into_iter()
            .any(|field| self.inline_editors.contains_key(&(id, field)))
    }

    fn draw_post(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        post: &Post,
        db: &Database,
        queue: &mut MessageQueue,
        clipboard: &Clipboard,
    ) -> Response {
        let fill = self.fill(post, style);

        let resp = frame(ui, fill, |ui| {
            self.draw_post_inner(ui, image_cache, style, post, db, queue, clipboard);
        });

        if self.scroll_to_selected && self.selected == Some(post.id) {
            resp.scroll_to_me(Some(Align::Center));
        }

        if resp.double_clicked() {
            queue.push_back(Message::EnterFullScreen);
        }

        if resp.clicked() {
            queue.push_back(Message::Select(post.id));
        }

        resp.context_menu(|ui| self.post_context_menu(ui, post, db, queue));

        resp
    }

    fn draw_selectors(&mut self, ui: &mut Ui, db: &Database, queue: &mut MessageQueue) {
        let mut filter = self.selector_filter.clone();

        ui.horizontal(|ui| {
            ui.set_max_width(200.0);
            ui.text_edit_singleline(&mut filter);

            let enabled = !filter.is_empty();
            let button = Button::new(ICON_BACKSPACE);
            if ui.add_enabled(enabled, button).clicked() {
                filter.clear();
            }
        });

        if filter != self.selector_filter {
            queue.push_back(Message::ChangeSelectorFilter(filter.clone()));
        }

        ui.separator();

        let mut selector_level = self.selector_level;

        ui.horizontal(|ui| {
            for dsg in SelectorLevel::ALL {
                ui.selectable_value(&mut selector_level, dsg, dsg.name());
            }
        });

        if selector_level != self.selector_level {
            queue.push_back(Message::ChangeSelectorLevel(selector_level));
        }

        ui.separator();

        ScrollArea::vertical()
            .id_salt((ID_PREFIX, "selectors", selector_level))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let mut current = self.filter.get_current();
                for selector in &db.picture_views.selectors {
                    if filter.is_empty() {
                        if selector.level() < selector_level {
                            continue;
                        }
                    } else if !selector.as_iso_date().contains(&filter) {
                        continue;
                    }

                    let resp = self.filter.render_selector(
                        ui,
                        db,
                        self.tag_suggestions.as_ref(),
                        10.0,
                        selector,
                        &mut current,
                    );

                    if self.selector_scroll_to && *selector == self.filter.get_current() {
                        resp.inner.scroll_to_me(None);
                    }
                }

                if current != self.filter.get_current() {
                    queue.push_back(Message::ChangeSelector(current));
                }
            });
    }

    fn post_context_menu(&self, ui: &mut Ui, post: &Post, db: &Database, queue: &mut MessageQueue) {
        let enabled = match self.filter.get_current() {
            Selector::ByDate(date) => date != post.date,
            _ => true,
        };
        let button = Button::new(format!("Show posts from {}", post.date));
        if ui.add_enabled(enabled, button).clicked() {
            queue.push_back(Message::FilterByDate(post.date));
        }

        let enabled = match self.filter.get_current() {
            Selector::ByMonth(year, month) => year != post.date.year || month != post.date.month,
            _ => true,
        };
        let button = Button::new(format!("Show posts from {}", post.date.month));
        if ui.add_enabled(enabled, button).clicked() {
            queue.push_back(Message::FilterByMonth(post.date.year, post.date.month));
        }

        ui.separator();

        let button = Button::new(fmt!("{ICON_DIALOGS} Edit description"))
            .shortcut_text(format_shortcut(shortcut::EDIT_DESCRIPTION));
        if ui.add(button).clicked() {
            queue.push_back(Message::EditDescription(post.id));
        }

        let button = Button::new(fmt!("{ICON_DIALOGS} Edit tags"))
            .shortcut_text(format_shortcut(shortcut::EDIT_TAGS));
        if ui.add(button).clicked() {
            queue.push_back(Message::EditTags(post.id));
        }

        let button = Button::new(fmt!("{ICON_DIALOGS} Edit species"))
            .shortcut_text(format_shortcut(shortcut::EDIT_SPECIES));
        if ui.add(button).clicked() {
            queue.push_back(Message::EditSpecies(post.id));
        }

        let enabled = db.can_undo_post(post.id);
        let button = Button::new(fmt!("{ICON_UNDO} Undo post changes"));
        if ui.add_enabled(enabled, button).clicked() {
            queue.push_back(Message::UndoPost(post.id));
        }

        let enabled = !post.published.as_bool();
        let button = Button::new(fmt!("{ICON_DIALOGS} Publish post"))
            .shortcut_text(format_shortcut(shortcut::PUBLISH));
        if ui.add_enabled(enabled, button).clicked() {
            queue.push_back(Message::Publish(post.id));
        }

        if !self.fullscreen.enabled {
            let button = Button::new(fmt!("{ICON_FULLSCREEN} Show fullscreen"))
                .shortcut_text(format_shortcut(shortcut::FULLSCREEN));
            if ui.add(button).clicked() {
                queue.push_back(Message::EnterFullScreen);
            }
        }

        if self.enabled_labels_count > 0 {
            ui.separator();

            let mut display_labels = |ui: &mut Ui| self.label_toggles(ui, post, queue, false);

            const INLINE_LABELS_COUNT: usize = 10;
            if self.enabled_labels_count < INLINE_LABELS_COUNT {
                ui.label(egui::RichText::new("Labels").italics());
                display_labels(ui);
            } else {
                ui.menu_button("Label...", |ui| display_labels(ui));
            }
        }
    }

    fn label_toggles(&self, ui: &mut Ui, post: &Post, queue: &mut MessageQueue, row: bool) {
        for entry in self.labels.values().filter(|entry| entry.enabled) {
            let mut show = |ui: &mut Ui| {
                let mut checked = post.labels.contains(&entry.label);
                let f1 = ui.checkbox(&mut checked, "").changed();

                let background = if checked {
                    entry.text_color
                } else {
                    entry.text_color.gamma_multiply(0.5)
                };
                let f2 = ui
                    .add(clickable_label_button(
                        &entry.label,
                        entry.color,
                        background,
                    ))
                    .clicked();

                if f1 || f2 {
                    let action = EditDetails::ToggleLabel(post.id, entry.label.clone());
                    queue.push_back(action.into());
                }
            };

            if row {
                show(ui);
            } else {
                ui.horizontal(show);
            }
        }
    }

    fn draw_image(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        post: &Post,
        show_labels: bool,
    ) {
        let resp = add_image(
            ui,
            &post.file,
            image_cache,
            style.image.preview_width,
            style.image.radius,
        );

        if post.published.as_bool() {
            add_overlay(
                ui,
                &resp,
                OverlayLocation::TopLeft,
                style.image.overlay.margin,
                |ui| ui.add(checkmark(true, style.copied_mark)),
            );
        }

        if show_labels {
            let entries: Vec<&LabelEntry> = post
                .labels
                .iter()
                .filter_map(|label| self.labels.get(label))
                .filter(|entry| entry.show_on_image)
                .collect();

            if !entries.is_empty() {
                let rect = resp.rect.shrink2(style.image.overlay.margin);
                let layout = Layout::bottom_up(Align::Max);
                let mut overlay = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
                for entry in entries {
                    overlay.add(label_button(&entry.label, entry.color, entry.text_color));
                }
            }
        }
    }

    fn draw_post_inner(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        post: &Post,
        db: &Database,
        queue: &mut MessageQueue,
        clipboard: &Clipboard,
    ) {
        ui.horizontal(|ui| {
            self.draw_image(ui, image_cache, style, post, false);

            ui.vertical(|ui| {
                ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                    ui.horizontal(|ui| {
                        let label = format!("{}", post.file.rel_path.display());
                        if db.is_post_modified(post.id) {
                            ui.colored_label(style.modified, RichText::new(label).heading());
                        } else {
                            ui.heading(label);
                        };
                        if button::copy(ui, true) {
                            let path = post.file.full_path.display().to_string();
                            queue.push_back(ClipboardValue::generic(path).into());
                        }
                    });
                });

                let inline_editor = self.inline_editors.get(&(post.id, Field::Polish));

                ui.horizontal(|ui| {
                    ui.horizontal(|ui| {
                        ui.set_min_width(self.label_width);
                        icon_pl(ui);
                    });

                    ui.horizontal(|ui| {
                        let msg = inline_edit(ui, post.id, &post.pl, Field::Polish, inline_editor);
                        if let Some(msg) = msg {
                            queue.push_back(msg);
                        }
                    });
                });

                let inline_editor = self.inline_editors.get(&(post.id, Field::English));

                ui.horizontal(|ui| {
                    ui.horizontal(|ui| {
                        ui.set_min_width(self.label_width);
                        icon_en(ui);
                    });

                    ui.horizontal(|ui| {
                        let msg = inline_edit(ui, post.id, &post.en, Field::English, inline_editor);
                        if let Some(msg) = msg {
                            queue.push_back(msg);
                        }
                    });
                });

                ui.horizontal(|ui| {
                    ui.horizontal(|ui| {
                        ui.set_min_width(self.label_width);
                        ui.label("tags");
                    });

                    self.show_tags(ui, style, post, db, queue, clipboard);
                });

                if post.species != PostSpecies::NotApplicable {
                    ui.horizontal(|ui| {
                        ui.horizontal(|ui| {
                            ui.set_min_width(self.label_width);
                            ui.label("species");
                        });

                        self.show_species(ui, post, db, queue, clipboard);
                    });
                }

                ui.horizontal(|ui| {
                    ui.horizontal(|ui| {
                        ui.set_min_width(self.label_width);
                        ui.label("labels");
                    });

                    self.show_labels(ui, post);
                });

                if !post.social_media.facebook_url.is_empty() {
                    ui.horizontal(|ui| {
                        ui.horizontal(|ui| {
                            ui.set_min_width(self.label_width);
                        });

                        Self::link(ui, "Facebook", &post.social_media.facebook_url, queue);
                    });
                }

                if !post.social_media.instagram_url.is_empty() {
                    ui.horizontal(|ui| {
                        ui.horizontal(|ui| {
                            ui.set_min_width(self.label_width);
                        });

                        Self::link(ui, "Instagram", &post.social_media.instagram_url, queue);
                    });
                }
            });
        });
    }

    fn link(ui: &mut Ui, title: &str, url: &str, queue: &mut MessageQueue) {
        ui.horizontal(|ui| {
            ui.label("published on");
            let resp = ui.hyperlink_to(title, url).on_hover_text(url);
            resp.context_menu(|ui| {
                if ui.button(fmt!("{ICON_CONTENT_COPY} Copy URL")).clicked() {
                    queue.push_back(ClipboardValue::generic(url.to_string()).into());
                }
            });
        });
    }

    fn show_tags(
        &self,
        ui: &mut Ui,
        style: &Style,
        post: &Post,
        db: &Database,
        queue: &mut MessageQueue,
        clipboard: &Clipboard,
    ) {
        ui.horizontal_wrapped(|ui| {
            if button::edit(ui) {
                queue.push_back(Message::EditTags(post.id));
            }

            let empty = post.tags.is_empty();
            if button::copy(ui, !empty) {
                queue.push_back(ClipboardValue::tags(post.tags_string.clone()).into());
            }

            if empty && clipboard.available(ClipboardKind::Tags) {
                let entries = clipboard.get(ClipboardKind::Tags);

                let resp = button::paste(ui, true);
                if resp.clicked() {
                    queue.push_back(Message::PasteTags(post.id, entries.last().unwrap().clone()));
                }

                resp.context_menu(|ui| {
                    for entry in entries.iter().rev() {
                        let button = Button::new(entry).truncate();
                        if ui.add(button).clicked() {
                            queue.push_back(Message::PasteTags(post.id, entry.clone()));
                        }
                    }
                });
            }

            for string in post.tags.iter() {
                ui.add(tag(string, style));
            }

            self.show_suggested_tags(ui, post, db, queue);
        });
    }

    fn show_suggested_tags(
        &self,
        ui: &mut Ui,
        post: &Post,
        db: &Database,
        queue: &mut MessageQueue,
    ) {
        let Some(suggestions) = &self.tag_suggestions else {
            return;
        };
        let suggested: Vec<&String> = suggestions
            .missing(&post.file.rel_path, &post.tags)
            .collect();
        let answered = suggestions.answered_count(&post.file.rel_path);
        if suggested.is_empty() && answered == 0 {
            if self.tag_job.is_pending(&post.file.rel_path) {
                ui.weak("looking for suggestions…");
            }
            return;
        }

        ui.weak("suggested:");
        if suggested.len() > 1 {
            let button = Button::new(fmt!("{ICON_DIALOGS} review"));
            if ui.add(button).clicked() {
                queue.push_back(Message::ReviewSuggestions(post.id));
            }
        }
        let mut accepted = None;
        for &string in &suggested {
            let can_fine = suggestions.can_answer(Answer::Fine);
            let can_wrong = suggestions.can_answer(Answer::Rejected);
            let answer = match suggestion_button(ui, string, can_fine, can_wrong) {
                Some(SuggestionAction::Add) => {
                    accepted = Some(string);
                    None
                }
                Some(SuggestionAction::Fine) => Some(Answer::Fine),
                Some(SuggestionAction::Wrong) => Some(Answer::Rejected),
                None => None,
            };
            if let Some(answer) = answer {
                queue.push_back(Message::AnswerTag(post.id, string.clone(), answer));
            }
        }
        if answered > 0 {
            let text = format!("{ICON_UNDO} {answered} answered");
            if ui.small_button(text).on_hover_text("restore").clicked() {
                queue.push_back(Message::RestoreTags(post.id));
            }
        }

        if let Some(accepted) = accepted {
            let tags = tag_suggestions::accept(&post.tags, [accepted], db);
            queue.push_back(EditDetails::SetTags(post.id, tags).into());
        }
    }

    fn show_species(
        &self,
        ui: &mut Ui,
        post: &Post,
        db: &Database,
        queue: &mut MessageQueue,
        clipboard: &Clipboard,
    ) {
        ui.horizontal(|ui| {
            if ui.button(ICON_EDIT).clicked() {
                queue.push_back(Message::EditSpecies(post.id));
            }
            let known = post.species.id();
            if button::copy(ui, known.is_some()) {
                let species_text = String::from(known.unwrap());
                queue.push_back(ClipboardValue::species(species_text).into());
            }
            if let Some(species_id) = known {
                if let Some(species) = db.species_by_id(species_id) {
                    let action = crate::species_view::singleline(ui, species);
                    if let Some(action) = action {
                        queue.push_back(action.into());
                    }

                    if post.is_example {
                        if ui.button("🗙 Not a good example").clicked() {
                            let msg = EditDetails::Example(post.id, false);
                            queue.push_back(msg.into());
                        }
                    } else {
                        if ui.button("✔ Set as an example").clicked() {
                            let msg = EditDetails::Example(post.id, true);
                            queue.push_back(msg.into());
                        }
                    }

                    if ui.button("Edit species").clicked() {
                        queue.push_back(Message::EditSpeciesDetails(species.index));
                    }
                } else {
                    let color = ui.visuals().error_fg_color;
                    ui.colored_label(color, format!("{species_id:?} does not exist"));
                }
            } else {
                if clipboard.available(ClipboardKind::Species) {
                    let entries = clipboard.get(ClipboardKind::Species);
                    let resp = button::paste(ui, true).on_hover_ui(|ui| {
                        ui.label(entries.last().unwrap());
                    });
                    if resp.clicked() {
                        queue.push_back(Message::PasteSpecies(
                            post.id,
                            entries.last().unwrap().clone(),
                        ));
                    }

                    if entries.len() > 1 {
                        resp.context_menu(|ui| {
                            for entry in entries.iter().rev() {
                                let button = Button::new(entry).truncate();
                                if ui.add(button).clicked() {
                                    queue.push_back(Message::PasteSpecies(post.id, entry.clone()));
                                }
                            }
                        });
                    }
                }

                if ui.button("Species not applicable").clicked() {
                    let msg = EditDetails::SetSpecies(post.id, PostSpecies::NotApplicable);
                    queue.push_back(msg.into());
                }

                if ui.button("Select species").clicked() {
                    queue.push_back(Message::EditSpecies(post.id));
                }
            }
        });
    }

    fn show_labels(&self, ui: &mut Ui, post: &Post) {
        ui.horizontal_wrapped(|ui| {
            for label in post.labels.iter() {
                if let Some(entry) = self.labels.get(label) {
                    ui.add(label_button(&entry.label, entry.color, entry.text_color));
                } else {
                    ui.label(label);
                }
            }
        });
    }

    fn draw_grid_row<'a>(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        queue: &mut MessageQueue,
        grid_columns: isize,
        mut iter: impl Iterator<Item = &'a PostId>,
    ) -> bool {
        if grid_columns == 0 {
            return true;
        }

        let mut empty = false;
        ui.horizontal(|ui| {
            for _ in 0..grid_columns {
                let Some(id) = iter.next() else {
                    empty = true;
                    break;
                };

                let post = db.post(id);
                let fill = self.fill(post, style);

                let resp = tight_frame(ui, fill, |ui| {
                    self.draw_image(ui, image_cache, style, post, true);
                });

                if self.scroll_to_selected && self.selected == Some(post.id) {
                    resp.scroll_to_me(Some(Align::Center));
                }

                if resp.contains_pointer() {
                    let hovered = Some(*id);
                    if hovered != self.hovered {
                        queue.push_back(Message::Hovered(hovered));
                    }
                }
                if resp.clicked() {
                    queue.push_back(Message::Select(post.id));
                }
                if resp.double_clicked() {
                    queue.push_back(Message::EnterFullScreen);
                }
                resp.context_menu(|ui| self.post_context_menu(ui, post, db, queue));
            }
        });

        empty
    }

    fn draw_grid(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        queue: &mut MessageQueue,
    ) {
        ScrollArea::both()
            .id_salt((ID_PREFIX, "scroll-main-grid", self.filter.get_current()))
            .show(ui, |ui| {
                let width = ui.available_size().x;
                let n = (width / (style.image.preview_width + 8.0)) as isize;
                if n != self.grid_columns {
                    queue.push_back(Message::SetGridColumns(n));
                }

                let mut it = self.view.iter();

                let mut empty = false;
                while !empty {
                    empty = self.draw_grid_row(ui, image_cache, style, db, queue, n, &mut it);
                }
            });
    }

    fn draw_grid_grouped(
        &self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        queue: &mut MessageQueue,
    ) {
        ScrollArea::both()
            .id_salt((ID_PREFIX, "scroll-main-grid", self.filter.get_current()))
            .show(ui, |ui| {
                let width = ui.available_size().x;
                let n = (width / (style.image.preview_width + 8.0)) as isize;
                if n != self.grid_columns {
                    queue.push_back(Message::SetGridColumns(n));
                }

                for (selector, view) in self.view_grouped.iter() {
                    let mut it = view.iter();

                    ui.heading(format_selector(selector, view.len()));

                    let mut empty = false;
                    while !empty {
                        empty = self.draw_grid_row(ui, image_cache, style, db, queue, n, &mut it);
                    }
                }
            });
    }

    fn fill(&self, post: &Post, style: &Style) -> Option<Color32> {
        if self.selected == Some(post.id) {
            Some(style.selected_post)
        } else if self.hovered == Some(post.id) {
            Some(style.hovered_frame)
        } else if post.published.as_bool() {
            Some(style.published_post)
        } else {
            None
        }
    }
}

fn format_selector(selector: &Selector, count: usize) -> String {
    let noun = if count != 1 { "images" } else { "image" };

    match selector {
        Selector::ByYear(year) => format!("{year} ({count} {noun})"),
        Selector::ByMonth(year, month) => format!("{month} {year} ({count} {noun})"),
        Selector::ByDate(date) => format!(
            "{}-{:02}-{:02} ({count} {noun})",
            date.year,
            date.month.as_u8(),
            date.day.as_u8()
        ),
    }
}

#[derive(Serialize, Deserialize)]
struct FullScreenView {
    enabled: bool,
    show_filename: bool,
    #[serde(default)]
    show_labels: bool,
    selected: FullScreenSelectedState,
}

impl FullScreenView {
    pub fn new() -> Self {
        Self {
            enabled: false,
            show_filename: true,
            show_labels: false,
            selected: FullScreenSelectedState::None,
        }
    }
}

#[derive(Serialize, Deserialize, Debug)]
enum FullScreenSelectedState {
    None,
    SelectedNone,
    SelectedSome(PostId),
}

struct SelectedState {
    id: PostId,
    position: usize,
}

fn inline_edit(
    ui: &mut Ui,
    id: PostId,
    current: &str,
    field: Field,
    inline: Option<&InlineEditor>,
) -> Option<Message> {
    let mut result: Option<Message> = None;
    if let Some(inline) = inline {
        let mut value = inline.text.clone();
        let edit = TextEdit::singleline(&mut value).id(inline.id);
        let resp = ui.add(edit);
        let changed = value != current;
        if resp.changed() {
            result = Some(Message::InlineEditChange { id, field, value });
        }

        if resp.lost_focus() {
            if ui.input(|input| input.key_pressed(Key::Enter)) {
                result = Some(Message::InlineSaveChange {
                    id,
                    field,
                    by_keyboard: true,
                });
            } else if !changed {
                result = Some(Message::InlineDiscardChanges { id, field });
            }
        }

        if ui.button(ICON_CHECK).clicked() {
            result = Some(Message::InlineSaveChange {
                id,
                field,
                by_keyboard: false,
            });
        }
        if ui.button(ICON_CLOSE).clicked() {
            result = Some(Message::InlineDiscardChanges { id, field });
        }
    } else {
        if ui.button(ICON_EDIT).clicked() {
            result = Some(Message::InlineEditStart { id, field });
        }
        if button::copy(ui, !current.is_empty()) {
            result = Some(ClipboardValue::generic(current.to_owned()).into());
        }

        let mut label = if current.is_empty() {
            let color = ui.visuals().weak_text_color();
            Label::new(RichText::new("<click to edit>").color(color))
        } else {
            Label::new(current)
        };

        label = label.selectable(false).sense(Sense::CLICK);
        if ui.add(label).clicked() {
            result = Some(Message::InlineEditStart { id, field });
        }
    }

    result
}

fn move_selection(view: &[PostId], selected: Option<PostId>, direction: isize) -> Option<PostId> {
    if view.is_empty() {
        return None;
    }

    let Some(selected) = selected else {
        return Some(view[0]);
    };

    if let Some(position) = view.iter().position(|post_id| *post_id == selected) {
        let position = position as isize + direction;

        let max = view.len() - 1;
        let id = position.clamp(0, max as isize);
        let id = id as usize;

        Some(view[id])
    } else {
        Some(view[0])
    }
}

fn mk_grouped_view(view: &[PostId], db: &Database, main: Selector) -> GroupedView {
    let mut res = GroupedView::new();

    if matches!(main, Selector::ByDate(_)) {
        res.push((main, view.to_owned()));
        return res;
    }

    let mut current_selector = Selector::ByYear(0);
    let mut group = Vec::<PostId>::new();
    for id in view {
        let post = db.post(id);
        let selector = match main {
            Selector::ByYear(_) => Selector::ByMonth(post.date.year, post.date.month),
            Selector::ByMonth(_, _) => Selector::ByDate(post.date),
            Selector::ByDate(_) => unreachable!(),
        };

        if selector != current_selector {
            if !group.is_empty() {
                let mut tmp = Vec::<PostId>::new();
                std::mem::swap(&mut tmp, &mut group);
                res.push((current_selector, tmp));
            }

            current_selector = selector;
        }

        group.push(*id);
    }

    if !group.is_empty() {
        res.push((current_selector, group));
    }

    res
}

fn format_shortcut(shortcut: KeyboardShortcut) -> String {
    crate::keyboard::format_shortcut(&shortcut.logical_key, &shortcut.modifiers)
}
