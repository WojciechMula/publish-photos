//! Tags proposed by `tagger/suggest.py`, offered next to the tags of a post.
//! A suggestion can also be answered without changing the post. Such answers
//! are stored in separate files, which the script learns from.

use db::edit_tags::Action;
use db::Database;
use db::TagList;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

const FILE_NAME: &str = "tag-suggestions.toml";

/// Keyed by the path of a picture, relative to the database.
#[derive(Default, Deserialize)]
struct SuggestedFile {
    suggestions: HashMap<PathBuf, Vec<String>>,
}

type AnswerTable = BTreeMap<PathBuf, BTreeSet<String>>;

#[derive(Clone, Copy, Debug)]
pub enum Answer {
    /// The tag fits the picture, but is not going to be added to the post.
    Fine,
    /// The tag does not fit the picture.
    Rejected,
}

impl Answer {
    /// Name of the table in the file.
    const fn key(self) -> &'static str {
        match self {
            Self::Fine => "fine",
            Self::Rejected => "rejected",
        }
    }

    const fn file_name(self) -> &'static str {
        match self {
            Self::Fine => "tag-fine.toml",
            Self::Rejected => "tag-rejected.toml",
        }
    }
}

/// Answers of one kind, along with their file.
#[derive(Default)]
struct Answers {
    table: AnswerTable,
    /// Unset if the file exists, but cannot be understood; writing it would
    /// lose its contents.
    path: Option<PathBuf>,
}

impl Answers {
    fn load(rootdir: &Path, answer: Answer) -> Self {
        let path = rootdir.join(answer.file_name());
        match read::<BTreeMap<String, AnswerTable>>(&path) {
            Ok(mut file) => Self {
                table: file.remove(answer.key()).unwrap_or_default(),
                path: Some(path),
            },
            Err(()) => Self::default(),
        }
    }

    fn contains(&self, rel_path: &Path, tag: &str) -> bool {
        self.table.get(rel_path).is_some_and(|t| t.contains(tag))
    }

    fn save(&self, answer: Answer) {
        let Some(path) = &self.path else {
            return;
        };
        // replace the file as a whole, so it is never left half-written
        let tmp = path.with_extension("tmp");
        let result = toml::to_string(&BTreeMap::from([(answer.key(), &self.table)]))
            .map_err(std::io::Error::other)
            .and_then(|text| std::fs::write(&tmp, text))
            .and_then(|()| std::fs::rename(&tmp, path));
        if let Err(err) = result {
            log::error!("cannot save {}: {err}", path.display());
        }
    }
}

/// A missing file reads as an empty one.
fn read<T: Default + for<'de> Deserialize<'de>>(path: &Path) -> Result<T, ()> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(T::default()),
        Err(err) => {
            log::warn!("cannot read {}: {err}", path.display());
            return Err(());
        }
    };

    toml::from_str(&text).map_err(|err| {
        log::warn!("cannot parse {}: {err}", path.display());
    })
}

#[derive(Default)]
pub struct TagSuggestions {
    suggested: SuggestedFile,
    fine: Answers,
    rejected: Answers,
}

impl TagSuggestions {
    /// Loads the files from the database directory. All are optional.
    pub fn load(rootdir: &Path) -> Self {
        Self {
            suggested: read(&rootdir.join(FILE_NAME)).unwrap_or_default(),
            fine: Answers::load(rootdir, Answer::Fine),
            rejected: Answers::load(rootdir, Answer::Rejected),
        }
    }

    /// Whether the script has seen the picture, even if it suggested nothing.
    pub fn is_classified(&self, rel_path: &Path) -> bool {
        self.suggested.suggestions.contains_key(rel_path)
    }

    /// Suggested tags for the picture which are neither among `tags` nor
    /// answered already.
    pub fn missing<'a>(
        &'a self,
        rel_path: &'a Path,
        tags: &'a TagList,
    ) -> impl Iterator<Item = &'a String> {
        self.suggested
            .suggestions
            .get(rel_path)
            .into_iter()
            .flatten()
            .filter(move |tag| {
                !tags.contains(tag)
                    && !self.fine.contains(rel_path, tag)
                    && !self.rejected.contains(rel_path, tag)
            })
    }

    pub fn can_answer(&self, answer: Answer) -> bool {
        self.answers(answer).path.is_some()
    }

    pub fn answered_count(&self, rel_path: &Path) -> usize {
        [&self.fine, &self.rejected]
            .iter()
            .filter_map(|a| a.table.get(rel_path))
            .map(BTreeSet::len)
            .sum()
    }

    /// Records the answer and saves it.
    pub fn answer(&mut self, rel_path: &Path, tag: String, answer: Answer) {
        let answers = self.answers_mut(answer);
        answers
            .table
            .entry(rel_path.to_owned())
            .or_default()
            .insert(tag);
        answers.save(answer);
    }

    /// Forgets all answers given for the picture.
    pub fn restore(&mut self, rel_path: &Path) {
        for answer in [Answer::Fine, Answer::Rejected] {
            let answers = self.answers_mut(answer);
            if answers.table.remove(rel_path).is_some() {
                answers.save(answer);
            }
        }
    }

    fn answers(&self, answer: Answer) -> &Answers {
        match answer {
            Answer::Fine => &self.fine,
            Answer::Rejected => &self.rejected,
        }
    }

    fn answers_mut(&mut self, answer: Answer) -> &mut Answers {
        match answer {
            Answer::Fine => &mut self.fine,
            Answer::Rejected => &mut self.rejected,
        }
    }
}

/// Returns `tags` extended with the given ones, along with their translations.
pub fn accept<'a>(
    tags: &TagList,
    accepted: impl IntoIterator<Item = &'a String>,
    db: &Database,
) -> TagList {
    let mut result = tags.clone();
    for tag in accepted {
        Action::AddTag(db.tag_translations.as_tag(tag)).apply(&mut result, db);
    }

    result
}

#[cfg(test)]
mod test {
    use super::*;
    use db::Translation;

    /// A fresh directory with a file of suggestions.
    fn directory(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("photos-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(FILE_NAME),
            "[suggestions]\n\"a/b.jpg\" = [\"forest\", \"grass\"]\n",
        )
        .unwrap();

        dir
    }

    fn missing(s: &TagSuggestions, path: &str, tags: &[&str]) -> Vec<String> {
        let tags = TagList(tags.iter().map(|&t| t.to_owned()).collect());
        s.missing(Path::new(path), &tags).cloned().collect()
    }

    #[test]
    fn present_tags_are_not_suggested() {
        let dir = directory("present");
        let s = TagSuggestions::load(&dir);

        assert_eq!(missing(&s, "a/b.jpg", &["forest"]), ["grass"]);
        assert!(missing(&s, "other.jpg", &[]).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn answers_are_remembered_and_can_be_restored() {
        let dir = directory("answers");
        let picture = Path::new("a/b.jpg");
        let mut s = TagSuggestions::load(&dir);
        s.answer(picture, "forest".to_owned(), Answer::Fine);
        s.answer(picture, "grass".to_owned(), Answer::Rejected);

        let mut s = TagSuggestions::load(&dir);
        assert!(missing(&s, "a/b.jpg", &[]).is_empty());
        assert_eq!(s.answered_count(picture), 2);
        assert!(s.fine.contains(picture, "forest"));
        assert!(s.rejected.contains(picture, "grass"));

        s.restore(picture);
        let s = TagSuggestions::load(&dir);
        assert_eq!(missing(&s, "a/b.jpg", &[]), ["forest", "grass"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn broken_file_of_answers_is_not_overwritten() {
        let dir = directory("broken");
        let path = dir.join(Answer::Rejected.file_name());
        std::fs::write(&path, "not toml [").unwrap();

        let mut s = TagSuggestions::load(&dir);
        assert!(!s.can_answer(Answer::Rejected));
        assert!(s.can_answer(Answer::Fine));
        s.answer(Path::new("a/b.jpg"), "grass".to_owned(), Answer::Rejected);

        assert_eq!(std::fs::read_to_string(path).unwrap(), "not toml [");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn accepted_tag_comes_with_translation() {
        let mut db = Database::new(Path::new("/nonexistent/db.toml"));
        db.tag_translations.0.push(Translation {
            en: "forest".to_owned(),
            pl: "las".to_owned(),
        });

        let tags = accept(&TagList::default(), [&"forest".to_owned()], &db);
        assert_eq!(tags.0, ["forest", "las"]);
    }
}
