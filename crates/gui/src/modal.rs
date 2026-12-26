use crate::application::MessageQueue;
use crate::image_cache::ImageCache;
use crate::keyboard::KeyboardMapping;
use crate::style::Style;
use db::Database;
use egui::Ui;
use std::fmt::Debug;

pub trait ModalWindowTrait: Debug + CloneModal {
    fn update(
        &mut self,
        ui: &mut Ui,
        image_cache: &mut ImageCache,
        style: &Style,
        db: &Database,
        queue: &mut MessageQueue,
    );

    fn keyboard_mapping(&self) -> &KeyboardMapping;
}

/// Makes `Box<dyn ModalWindowTrait>` cloneable; implemented for every window which is `Clone`.
pub trait CloneModal {
    fn clone_box(&self) -> Box<dyn ModalWindowTrait>;
}

impl<T: ModalWindowTrait + Clone + 'static> CloneModal for T {
    fn clone_box(&self) -> Box<dyn ModalWindowTrait> {
        Box::new(self.clone())
    }
}

impl Clone for Box<dyn ModalWindowTrait> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}
