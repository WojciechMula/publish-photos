use crate::Date;
use crate::LabelList;
use crate::LocalDateTime;
use crate::PostId;
use crate::PostSpecies;
use crate::SearchParts;
use crate::TagList;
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
    #[serde(default, skip_serializing_if = "PostSpecies::is_unset")]
    pub species: PostSpecies,
    #[serde(default)]
    pub is_example: bool,
    #[serde(default)]
    pub social_media: SocialMediaState,
    pub labels: LabelList,

    // runtime parameters
    #[serde(skip)]
    pub id: PostId,

    #[serde(skip)]
    pub tags_string: String,

    #[serde(skip)]
    pub search_parts: SearchParts,
}

impl Post {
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
        if let Some(stem) = self.file.rel_path.file_stem() {
            let stem = stem.to_string_lossy();
            self.search_parts.add(&stem);
        }
    }

    pub fn is_unpublished(&self) -> bool {
        !self.published.as_bool()
    }

    pub fn is_published(&self) -> bool {
        self.published.as_bool()
    }
}

/// The editable part of a post.
#[derive(PartialEq)]
pub(crate) struct PostState {
    published: PublishedState,
    pl: String,
    en: String,
    tags: TagList,
    pub species: PostSpecies,
    is_example: bool,
    social_media: SocialMediaState,
    labels: Vec<String>,
}

impl PostState {
    pub fn of(post: &Post) -> Self {
        // Toggling a label off and on moves it, which is not a real change.
        let mut labels: Vec<String> = post.labels.iter().cloned().collect();
        labels.sort();

        Self {
            published: post.published.clone(),
            pl: post.pl.clone(),
            en: post.en.clone(),
            tags: post.tags.clone(),
            species: post.species.clone(),
            is_example: post.is_example,
            social_media: post.social_media.clone(),
            labels,
        }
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

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
