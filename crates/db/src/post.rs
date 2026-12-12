use crate::Date;
use crate::LabelList;
use crate::LocalDateTime;
use crate::PostId;
use crate::SearchParts;
use crate::SpeciesId;
use crate::TagList;
use crate::edit_details::EditDetails;
use chrono::Local;
use serde::Deserialize;
use serde::Serialize;
use std::path::PathBuf;

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Post {
    pub published: PublishedState,
    pub file: FileMetadata,
    pub date: Date,
    #[serde(default)]
    pub pl: String,
    #[serde(default)]
    pub en: String,
    pub tags: TagList,
    #[serde(rename = "species")]
    pub species_id: Option<SpeciesId>,
    #[serde(default)]
    pub is_example: bool,
    #[serde(default)]
    pub social_media: SocialMediaState,
    pub labels: LabelList,

    // runtime parameters
    #[serde(skip)]
    pub id: PostId,

    #[serde(skip)]
    pub undo: Vec<EditDetails>,

    #[serde(skip)]
    pub tags_string: String,

    #[serde(skip)]
    pub search_parts: SearchParts,
}

impl Post {
    pub fn is_dirty(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn refresh(&mut self) {
        self.tags_string = self.tags.as_str();

        self.search_parts.clear();
        self.search_parts.add(&self.pl);
        self.search_parts.add(&self.en);
        for tag in self.tags.iter() {
            self.search_parts.add(&format!("#{tag}"));
        }
        for label in self.labels.iter() {
            self.search_parts.add(label);
        }
    }

    pub fn is_unpublished(&self) -> bool {
        !self.published.as_bool()
    }

    pub fn is_published(&self) -> bool {
        self.published.as_bool()
    }
}

#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct FileMetadata {
    pub rel_path: PathBuf,

    #[serde(skip)]
    pub uri: String,

    #[serde(skip)]
    pub full_path: PathBuf,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct SocialMediaState {
    pub facebook_url: String,
    pub instagram_url: String,
}

#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum PublishedState {
    #[default]
    None,
    Published,
    Timestamp(LocalDateTime),
}

impl PublishedState {
    pub fn timestamp_now() -> Self {
        Self::Timestamp(Local::now())
    }

    pub const fn as_bool(&self) -> bool {
        matches!(self, Self::Published | Self::Timestamp(_))
    }
}
