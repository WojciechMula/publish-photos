use clap::Parser;
use db::Database;
use db::Post;
use db::prepare_directory;
use std::path::Path;
use std::path::PathBuf;

#[derive(Parser, Debug)]
struct Options {
    /// Path to db.toml
    #[arg(value_name = "DB")]
    pub path: PathBuf,

    /// Labels
    #[arg(long, required = true, num_args=1..)]
    pub labels: Vec<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error + 'static>> {
    let opts = Options::parse();

    let path = PathBuf::from(opts.path);
    println!("loading {}", path.display());
    let db = Database::from_file(&path)?;

    let dst_dir = Path::new("/dev/shm/post");
    prepare_directory(dst_dir)?;

    let pred = |post: &&Post| -> bool { opts.labels.iter().all(|s| post.labels.contains(s)) };

    let mut n = 1;
    for post in db.posts.iter().filter(pred) {
        let src = &post.file.full_path;
        let dst = dst_dir.join(format!("{n:03}.jpg"));

        println!("copying {} => {}", src.display(), dst.display());
        std::fs::copy(src, dst)?;

        n += 1;
    }

    Ok(())
}
