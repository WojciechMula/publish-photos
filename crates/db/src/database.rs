use crate::FileMetadata;
use crate::LabelConfig;
use crate::PictureViews;
use crate::PictureViewsBuilder;
use crate::Post;
use crate::PostId;
use crate::PostList;
use crate::PostState;
use crate::Selector;
use crate::Species;
use crate::SpeciesId;
use crate::SpeciesIndex;
use crate::TagGroup;
use crate::TagGroupId;
use crate::TagGroupList;
use crate::TagTranslations;
use crate::TranslatedTag;
use crate::TranslatedTagsView;
use crate::Translation;
use crate::UndoStack;
use crate::Version;
use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;

#[derive(Default, Serialize, Deserialize)]
pub struct Database {
    pub posts: PostList,
    pub tag_translations: TagTranslations,
    pub species: Vec<Species>,
    pub tag_groups: TagGroupList,
    pub labels: Vec<LabelConfig>,

    #[serde(skip)]
    pub rootpath: PathBuf,

    #[serde(skip)]
    pub rootdir: PathBuf,

    #[serde(skip)]
    pub picture_views: PictureViews,

    #[serde(skip)]
    tags_views: BTreeMap<Selector, TranslatedTagsView>,

    #[serde(skip)]
    species2index: BTreeMap<SpeciesId, SpeciesIndex>,

    #[serde(skip)]
    saved_version: Version,

    #[serde(skip)]
    pub(crate) undo: UndoStack,

    /// Saved states of posts edited since the last save.
    #[serde(skip)]
    pub(crate) saved_posts: HashMap<PostId, PostState>,

    #[serde(skip)]
    pub current_version: Version,

    /// Set by changes that are not tracked by versions or saved post states.
    #[serde(skip)]
    dirty: bool,

    #[serde(skip)]
    cache_versions: CacheVersion,
}

struct CacheVersion {
    species_examples: u64,
    tags_views_posts: u64,
    tags_views_tag_translations: u64,
    tags_views_tag_groups: u64,
    species_lookup: u64,
}

impl Default for CacheVersion {
    fn default() -> Self {
        Self {
            species_examples: u64::MAX,
            tags_views_posts: u64::MAX,
            tags_views_tag_translations: u64::MAX,
            tags_views_tag_groups: u64::MAX,
            species_lookup: u64::MAX,
        }
    }
}

impl Database {
    pub fn from_file(path: &Path) -> Result<Self, Box<dyn std::error::Error + 'static>> {
        let contents = std::fs::read(path)?;
        let mut result: Self = toml::from_slice(&contents)?;

        result.rootpath = path.to_path_buf();
        result.rootdir = match path.parent() {
            Some(dir) => dir.to_path_buf(),
            None => unreachable!("path to a file always has a parent"),
        };

        result.refresh_all_records();
        result.refresh_caches();

        Ok(result)
    }

    pub fn new(path: &Path) -> Self {
        let rootpath = path.to_path_buf();
        let rootdir = match path.parent() {
            Some(dir) => dir.to_path_buf(),
            None => unreachable!("path to a file always has a parent"),
        };

        let mut result = Self {
            rootpath,
            rootdir,
            ..Self::default()
        };

        result.refresh_all_records();

        result
    }

    pub fn save(&mut self, path: &Path) -> Result<(), Box<dyn std::error::Error + 'static>> {
        self.tag_translations.prune_empty();

        let contents = toml::to_string(self)?;

        std::fs::write(path, &contents)?;

        self.mark_saved();

        Ok(())
    }

    pub fn is_species_used(&self, id: &SpeciesId) -> bool {
        self.posts
            .iter()
            .any(|post| post.species_id.as_ref() == Some(id))
    }

    pub fn add_species(&mut self, data: &Species) {
        let index = SpeciesIndex(self.species.len());

        let mut entry = Species {
            index,
            ..Species::default()
        };
        entry.update(data);
        entry.refresh();

        self.species.push(entry);
        self.current_version.species += 1;
    }

    pub fn update_species(&mut self, data: &Species) {
        let entry = &mut self.species[data.index.0];
        let old_id = entry.id();
        let new_id = data.id();
        if new_id != old_id {
            self.undo.rename_species(&old_id, &new_id);
            for state in self.saved_posts.values_mut() {
                if state.species_id.as_ref() == Some(&old_id) {
                    state.species_id = Some(new_id.clone());
                }
            }
            let mut changed = false;
            let old_id = Some(old_id);
            for post in self
                .posts
                .iter_mut()
                .filter(|post| post.species_id == old_id)
            {
                post.species_id = Some(new_id.clone());
                changed = true;
            }

            if changed {
                self.current_version.posts += 1;
            }
        }
        if entry.update(data) {
            entry.refresh();
            self.current_version.species += 1;
        }
    }

    pub fn new_tag_translation(&mut self) -> usize {
        let id = self.tag_translations.0.len();

        self.tag_translations.0.push(Translation::default());
        self.current_version.tag_translations += 1;

        id
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn is_dirty(&self) -> bool {
        if self.dirty {
            return true;
        }

        const fn mktuple(v: &Version) -> (u64, u64, u64, u64) {
            (v.species, v.tag_groups, v.tag_translations, v.labels)
        }

        if mktuple(&self.current_version) != mktuple(&self.saved_version) {
            return true;
        }

        self.saved_posts.keys().any(|id| self.is_post_modified(*id))
    }

    /// Returns true if the post differs from its saved state.
    pub fn is_post_modified(&self, id: PostId) -> bool {
        self.saved_posts
            .get(&id)
            .is_some_and(|saved| *saved != PostState::of(self.post(&id)))
    }

    pub fn can_undo_post(&self, id: PostId) -> bool {
        self.undo.contains(id)
    }

    pub fn mark_saved(&mut self) {
        self.dirty = false;
        self.saved_posts.clear();
        self.saved_version = self.current_version.clone();
    }

    pub fn post(&self, id: &PostId) -> &Post {
        self.posts.0.get(id.0).unwrap()
    }

    pub fn post_mut(&mut self, id: &PostId) -> &mut Post {
        self.posts.0.get_mut(id.0).unwrap()
    }

    pub fn species_by_id(&self, key: &SpeciesId) -> Option<&Species> {
        let index = self.species2index.get(key)?;
        self.species.get(index.0)
    }

    pub fn species_by_maybe_id(&self, key: &Option<SpeciesId>) -> Option<&Species> {
        let key = key.as_ref()?;
        let index = self.species2index.get(key)?;
        self.species.get(index.0)
    }

    pub fn species_by_index(&self, id: &SpeciesIndex) -> Option<&Species> {
        self.species.get(id.0)
    }

    pub fn species_mut_by_index(&mut self, id: &SpeciesIndex) -> Option<&mut Species> {
        self.species.get_mut(id.0)
    }

    pub fn add_group(&mut self, group: TagGroup) -> Result<(), String> {
        self.tag_groups.add(group)?;
        self.current_version.tag_groups += 1;

        Ok(())
    }

    pub fn update_group(&mut self, group: TagGroup) -> Result<(), String> {
        if let Some(existing) = self.tag_groups.get_mut(&group.id) {
            if existing.update(group) {
                self.current_version.tag_groups += 1;
            }

            Ok(())
        } else {
            Err(format!("cannot find tag group {:?}", group.id))
        }
    }

    pub fn move_group_up(&mut self, id: &TagGroupId) {
        if self.tag_groups.move_up(id) {
            self.current_version.tag_groups += 1;
        }
    }

    pub fn move_group_down(&mut self, id: &TagGroupId) {
        if self.tag_groups.move_down(id) {
            self.current_version.tag_groups += 1;
        }
    }

    pub fn get_tags_view(&self, selector: &Selector) -> TranslatedTagsView {
        match self.tags_views.get(selector) {
            Some(tv) => tv.clone(),
            None => TranslatedTagsView::default(),
        }
    }

    // Views depend only on the set of posts and their dates, which do not change
    // once the records are loaded.
    fn refresh_picture_views(&mut self) {
        let mut builder = PictureViewsBuilder::default();

        for post in self.posts.iter() {
            builder.add(post);
        }

        self.picture_views = builder.capture();
    }

    fn refresh_species_examples(&mut self) {
        if self.cache_versions.species_examples == self.current_version.posts {
            return;
        }

        self.cache_versions.species_examples = self.current_version.posts;

        let mut tmp = HashMap::<SpeciesId, Vec<FileMetadata>>::new();
        for post in self
            .posts
            .iter()
            .filter(|post| post.is_example)
            .filter(|post| post.species_id.is_some())
        {
            let species = post.species_id.as_ref().unwrap();
            tmp.entry(species.clone())
                .and_modify(|list| {
                    list.push(post.file.clone());
                })
                .or_insert_with(|| vec![post.file.clone()]);
        }

        for species in self.species.iter_mut() {
            let id = species.id();
            if let Some(examples) = tmp.remove(&id) {
                species.examples = examples;
            } else {
                species.examples.clear();
            }
        }
    }

    pub fn force_refresh_caches(&mut self) {
        self.cache_versions = CacheVersion::default();
        self.refresh_caches();
    }

    pub fn refresh_caches(&mut self) {
        self.refresh_tags_views();
        self.refresh_species_lookup();
        self.refresh_species_examples();
    }

    fn refresh_species_lookup(&mut self) {
        if self.cache_versions.species_lookup == self.current_version.species {
            return;
        }

        self.cache_versions.species_lookup = self.current_version.species;
        self.species2index.clear();

        for species in &self.species {
            let inserted = self.species2index.insert(species.id(), species.index);
            assert!(inserted.is_none(), "species '{:?}' repeated", species.id());
        }
    }

    fn refresh_tags_views(&mut self) {
        let cv = &mut self.cache_versions;
        if cv.tags_views_posts == self.current_version.posts
            && cv.tags_views_tag_translations == self.current_version.tag_translations
            && cv.tags_views_tag_groups == self.current_version.tag_groups
        {
            return;
        }

        cv.tags_views_posts = self.current_version.posts;
        cv.tags_views_tag_translations = self.current_version.tag_translations;
        cv.tags_views_tag_groups = self.current_version.tag_groups;

        self.tags_views.clear();

        let mut tmp = Vec::<TranslatedTag>::new();
        for picture in self.posts.iter() {
            tmp.clear();
            tmp.reserve(picture.tags.len());
            for tag in picture.tags.iter() {
                tmp.push(self.tag_translations.as_tag(tag));
            }

            let selectors = [
                Selector::ByDate(picture.date),
                Selector::ByMonth(picture.date.year, picture.date.month),
                Selector::ByYear(picture.date.year),
            ];

            for selector in selectors {
                let view = self.tags_views.entry(selector).or_default();
                for tag in &tmp {
                    view.0.insert(tag.clone());
                }
            }
        }
    }

    pub fn refresh_all_records(&mut self) {
        for (id, entry) in self.posts.0.iter_mut().enumerate() {
            entry.id = PostId(id);
            entry.file.full_path = self.rootdir.join(&entry.file.rel_path);
            entry.file.uri = format!("file://{}", entry.file.full_path.display());

            entry.refresh();
        }

        for (id, entry) in self.species.iter_mut().enumerate() {
            entry.index = SpeciesIndex(id);
            entry.refresh();
        }

        self.refresh_picture_views();
        self.refresh_species_examples();
    }
}
