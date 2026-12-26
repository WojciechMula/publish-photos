pub mod application;
mod clipboard;
pub mod cmdline;
mod colors;
mod confirm;
mod git;
mod gui;
mod help;
mod icons;
mod image_cache;
mod image_counter;
mod keyboard;
mod labels;
mod modal;
mod modal_keyboard;
mod modal_settings;
mod panel_commit;
mod search_box;
mod select_tags;
mod species_view;
mod style;
pub mod sync_db;
mod tab_labels;
mod tab_posts;
mod tab_species;
mod tab_tag_groups;
mod tab_tag_translations;
mod tag_job;
mod tag_suggestions;
mod widgets;

pub use image_counter::ImageCounter;

pub type Error = Box<dyn std::error::Error>;
pub type Result<T> = std::result::Result<T, Error>;

// --------------------------------------------------

use std::path::Path;

pub fn file_name(path: &Path) -> String {
    let Some(stem) = path.file_name() else {
        return String::new();
    };

    if let Some(utf8stem) = stem.to_str() {
        utf8stem.to_owned()
    } else {
        String::new()
    }
}

pub fn file_stem(path: &Path) -> String {
    let Some(stem) = path.file_stem() else {
        return String::new();
    };

    if let Some(utf8stem) = stem.to_str() {
        utf8stem.to_owned()
    } else {
        String::new()
    }
}
