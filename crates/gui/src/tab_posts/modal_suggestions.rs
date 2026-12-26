//! Window to answer all tag suggestions of a post at once.

use crate::application::Message as MainMessage;
use crate::gui::add_image;
use crate::gui::button;
use crate::gui::tag;
use crate::help;
use crate::icons::ICON_CHECK;
use crate::icons::ICON_CLOSE;
use crate::image_cache::ImageCache;
use crate::keyboard::KeyboardMapping;
use crate::style::Style;
use crate::tab_posts::Message as TabMessage;
use crate::tab_posts::MessageQueue as TabMessageQueue;
use crate::tag_suggestions;
use crate::tag_suggestions::Answer;
use const_format::formatcp as fmt;
use db::edit_details::EditDetails;
use db::Database;
use db::PostId;
use egui::Align;
use egui::Button;
use egui::CentralPanel;
use egui::Color32;
use egui::Grid;
use egui::Key;
use egui::Layout;
use egui::Panel;
use egui::RichText;
use egui::ScrollArea;
use egui::Ui;
use std::collections::VecDeque;

const ID_PREFIX: &str = "post-suggestions";

const WRONG_COLOR: Color32 = Color32::from_rgb(0xb2, 0x22, 0x22);
const FINE_COLOR: Color32 = Color32::from_rgb(0x36, 0x64, 0x8b);
const CORRECT_COLOR: Color32 = Color32::DARK_GREEN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Wrong,
    /// The tag fits, but is not going to be added.
    Fine,
    Correct,
}

impl Verdict {
    const ALL: [Self; 3] = [Self::Wrong, Self::Fine, Self::Correct];

    const fn label(self) -> &'static str {
        match self {
            Self::Wrong => fmt!("{ICON_CLOSE} wrong"),
            Self::Fine => "fine",
            Self::Correct => fmt!("{ICON_CHECK} correct"),
        }
    }

    const fn color(self) -> Color32 {
        match self {
            Self::Wrong => WRONG_COLOR,
            Self::Fine => FINE_COLOR,
            Self::Correct => CORRECT_COLOR,
        }
    }

    /// How the verdict is stored, if not by adding the tag.
    const fn answer(self) -> Option<Answer> {
        match self {
            Self::Wrong => Some(Answer::Rejected),
            Self::Fine => Some(Answer::Fine),
            Self::Correct => None,
        }
    }
}

struct Row {
    tag: String,
    verdict: Option<Verdict>,
}

pub struct ModalSuggestions {
    id: PostId,
    rows: Vec<Row>,
    /// Unset for a verdict which cannot be saved.
    available: [bool; 3],

    pub queue: MessageQueue,
    pub keyboard_mapping: KeyboardMapping,
}

type MessageQueue = VecDeque<Message>;

#[derive(Clone, Debug)]
pub enum Message {
    Set(usize, Option<Verdict>),
    AcceptAll,
    RejectAll,
    Apply,
    Cancel,
}

impl From<Message> for TabMessage {
    fn from(val: Message) -> Self {
        Self::ModalSuggestions(val)
    }
}

impl ModalSuggestions {
    pub fn new(id: PostId, tags: Vec<String>, can_answer: impl Fn(Answer) -> bool) -> Self {
        Self {
            id,
            rows: tags
                .into_iter()
                .map(|tag| Row { tag, verdict: None })
                .collect(),
            available: Verdict::ALL.map(|v| v.answer().is_none_or(&can_answer)),
            queue: MessageQueue::new(),
            keyboard_mapping: Self::create_mapping(),
        }
    }

    fn create_mapping() -> KeyboardMapping {
        fn msg(msg: Message) -> MainMessage {
            MainMessage::TabPosts(TabMessage::ModalSuggestions(msg))
        }

        KeyboardMapping::default().key(Key::Escape, msg(Message::Cancel), help::SOFT_CLOSE)
    }

    fn set_all(&mut self, verdict: Verdict) {
        for row in &mut self.rows {
            row.verdict = Some(verdict);
        }
    }

    fn has_verdict(&self) -> bool {
        self.rows.iter().any(|row| row.verdict.is_some())
    }

    fn handle_message(&mut self, msg: Message, db: &Database, tab_queue: &mut TabMessageQueue) {
        match msg {
            Message::Set(index, verdict) => {
                self.rows[index].verdict = verdict;
            }
            Message::AcceptAll => {
                self.set_all(Verdict::Correct);
                self.apply(db, tab_queue);
            }
            Message::RejectAll => {
                self.set_all(Verdict::Wrong);
                self.apply(db, tab_queue);
            }
            Message::Apply => {
                self.apply(db, tab_queue);
            }
            Message::Cancel => {
                tab_queue.push_back(TabMessage::CloseModal);
            }
        }
    }

    /// Saves the verdicts and closes the window. Tags without one are left to
    /// be answered later.
    fn apply(&self, db: &Database, tab_queue: &mut TabMessageQueue) {
        tab_queue.push_back(TabMessage::CloseModal);

        let mut accepted = Vec::new();
        for row in &self.rows {
            match row.verdict {
                Some(Verdict::Correct) => accepted.push(&row.tag),
                Some(verdict) => {
                    if let Some(answer) = verdict.answer() {
                        let msg = TabMessage::AnswerTag(self.id, row.tag.clone(), answer);
                        tab_queue.push_back(msg);
                    }
                }
                None => (),
            }
        }

        if !accepted.is_empty() {
            let tags = tag_suggestions::accept(&db.post(&self.id).tags, accepted, db);
            let changes = vec![EditDetails::SetTags(self.id, tags)];
            tab_queue.push_back(TabMessage::EditDetails(changes));
        }
    }

    pub fn update(
        &mut self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        tab_queue: &mut TabMessageQueue,
    ) {
        while let Some(msg) = self.queue.pop_front() {
            self.handle_message(msg, db, tab_queue);
        }

        let post = db.post(&self.id);

        Panel::left(fmt!("{ID_PREFIX}-left"))
            .resizable(false)
            .show(ui, |ui| {
                add_image(
                    ui,
                    &post.file,
                    image_cache,
                    style.image.thumbnail_width,
                    style.image.radius,
                );
            });

        Panel::bottom(fmt!("{ID_PREFIX}-buttons")).show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                let apply = Button::new(fmt!("{ICON_CHECK} Apply")).fill(style.button.save);
                if ui.add_enabled(self.has_verdict(), apply).clicked() {
                    self.queue.push_back(Message::Apply);
                }
                if button::cancel(ui) {
                    self.queue.push_back(Message::Cancel);
                }
                ui.separator();
                let [can_reject, _, _] = self.available;
                if ui.button("Accept all").clicked() {
                    self.queue.push_back(Message::AcceptAll);
                }
                if ui
                    .add_enabled(can_reject, Button::new("Reject all"))
                    .clicked()
                {
                    self.queue.push_back(Message::RejectAll);
                }
            });
        });

        CentralPanel::default().show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt(fmt!("{ID_PREFIX}-scroll"))
                .show(ui, |ui| {
                    Grid::new(fmt!("{ID_PREFIX}-grid"))
                        .striped(true)
                        .show(ui, |ui| self.show_rows(ui, style));
                });
        });
    }

    fn show_rows(&mut self, ui: &mut Ui, style: &Style) {
        for (index, row) in self.rows.iter().enumerate() {
            ui.add(tag(&row.tag, style));
            ui.horizontal(|ui| {
                for (verdict, available) in Verdict::ALL.into_iter().zip(self.available) {
                    let selected = row.verdict == Some(verdict);
                    let button = if selected {
                        let text = RichText::new(verdict.label()).color(Color32::WHITE);
                        Button::new(text).fill(verdict.color())
                    } else {
                        Button::new(verdict.label())
                    };

                    if ui.add_enabled(available, button).clicked() {
                        // the second click takes the verdict back
                        let new = (!selected).then_some(verdict);
                        self.queue.push_back(Message::Set(index, new));
                    }
                }
            });
            ui.end_row();
        }
    }

    pub fn try_close(&mut self) {
        self.queue.push_back(Message::Cancel);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use db::Post;
    use std::path::Path;

    fn answered(msg: Message) -> Vec<TabMessage> {
        let mut db = Database::new(Path::new("/nonexistent/db.toml"));
        db.posts.push(Post::default());
        db.refresh_all_records();

        let tags = vec!["forest".to_owned(), "grass".to_owned()];
        let mut window = ModalSuggestions::new(PostId(0), tags, |_| true);
        let mut queue = TabMessageQueue::new();
        window.handle_message(msg, &db, &mut queue);

        queue.into()
    }

    #[test]
    fn accept_all_adds_tags_and_closes() {
        let queue = answered(Message::AcceptAll);

        let [TabMessage::CloseModal, TabMessage::EditDetails(changes)] = &queue[..] else {
            panic!("{queue:?}");
        };
        let [EditDetails::SetTags(_, tags)] = &changes[..] else {
            panic!("{changes:?}");
        };
        assert_eq!(tags.0, ["forest", "grass"]);
    }

    #[test]
    fn reject_all_answers_each_tag_and_closes() {
        let queue = answered(Message::RejectAll);

        assert!(matches!(
            &queue[..],
            [
                TabMessage::CloseModal,
                TabMessage::AnswerTag(_, _, Answer::Rejected),
                TabMessage::AnswerTag(_, _, Answer::Rejected),
            ]
        ));
    }

    #[test]
    fn cancel_only_closes() {
        let queue = answered(Message::Cancel);

        assert!(matches!(&queue[..], [TabMessage::CloseModal]));
    }
}
