use db::PostId;
use egui::Vec2;
use std::collections::HashMap;

/// Sizes of posts on the main list, as seen when they were drawn for the last
/// time. They let us skip drawing of invisible posts.
///
/// An entry might be outdated, when a post was changed while being invisible.
/// It gets updated as soon as the post is drawn again.
#[derive(Default)]
pub struct HeightCache {
    preview_width: f32,
    sizes: HashMap<(PostId, u32), Vec2>,
}

impl HeightCache {
    /// Image size affects all posts, thus its change drops the whole cache.
    pub fn set_preview_width(&mut self, preview_width: f32) {
        if self.preview_width != preview_width {
            self.preview_width = preview_width;
            self.sizes.clear();
        }
    }

    /// Returns size of a post drawn in a view of the given width.
    pub fn get(&self, id: PostId, view_width: f32) -> Option<Vec2> {
        self.sizes.get(&Self::key(id, view_width)).copied()
    }

    pub fn insert(&mut self, id: PostId, view_width: f32, size: Vec2) {
        self.sizes.insert(Self::key(id, view_width), size);
    }

    fn key(id: PostId, view_width: f32) -> (PostId, u32) {
        (id, view_width.round() as u32)
    }
}
