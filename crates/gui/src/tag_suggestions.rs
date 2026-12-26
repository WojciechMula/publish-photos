//! Tags proposed by `tagger/suggest.py`, offered next to the tags of a post.

use db::edit_tags::Action;
use db::Database;
use db::TagList;
use serde::Deserialize;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

const FILE_NAME: &str = "tag-suggestions.toml";

#[derive(Default, Deserialize)]
pub struct TagSuggestions {
    /// Keyed by the path of a picture, relative to the database.
    suggestions: HashMap<PathBuf, Vec<String>>,
}

impl TagSuggestions {
    /// Loads the file from the database directory. The file is optional.
    pub fn load(rootdir: &Path) -> Self {
        let path = rootdir.join(FILE_NAME);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                if err.kind() != ErrorKind::NotFound {
                    log::warn!("cannot read {}: {err}", path.display());
                }
                return Self::default();
            }
        };

        toml::from_str(&text).unwrap_or_else(|err| {
            log::warn!("cannot parse {}: {err}", path.display());
            Self::default()
        })
    }

    /// Suggested tags for the picture which are not among `tags` yet.
    pub fn missing<'a>(
        &'a self,
        rel_path: &Path,
        tags: &'a TagList,
    ) -> impl Iterator<Item = &'a String> {
        self.suggestions
            .get(rel_path)
            .into_iter()
            .flatten()
            .filter(|tag| !tags.contains(tag))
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

    #[test]
    fn present_tags_are_not_suggested() {
        let s: TagSuggestions =
            toml::from_str("[suggestions]\n\"a/b.jpg\" = [\"forest\", \"grass\"]\n").unwrap();
        let tags = TagList(vec!["forest".to_owned()]);

        let missing: Vec<_> = s.missing(Path::new("a/b.jpg"), &tags).collect();
        assert_eq!(missing, ["grass"]);
        assert_eq!(s.missing(Path::new("other.jpg"), &tags).count(), 0);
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
