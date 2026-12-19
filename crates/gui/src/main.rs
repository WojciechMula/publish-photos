use clap::Parser;
use db::err;
use db::Database;
use env_logger::Builder;
use log::LevelFilter;
use photos::application::Application;
use photos::cmdline::Options;
use std::path::absolute;

fn main() -> Result<(), Box<dyn std::error::Error + 'static>> {
    let mut builder = Builder::from_default_env();
    builder.filter_level(LevelFilter::Info).init();

    let opts = Options::parse();
    let path = absolute(&opts.path).unwrap_or_else(|_| opts.path.to_path_buf());
    if !path.is_file() {
        return err!("Database file '{}' not found", path.display());
    }
    let mut db = Database::from_file(&path)?;

    if opts.update_db {
        photos::sync_db::refresh(&mut db)?;
    }

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_fullscreen(false),
        ..Default::default()
    };

    Ok(eframe::run_native(
        &format!("Publish photos: {}", path.display()),
        native_options,
        Box::new(|_cc| Ok(Box::new(Application::new(db)))),
    )?)
}
