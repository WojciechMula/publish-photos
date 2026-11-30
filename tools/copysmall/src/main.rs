use clap::Parser;
use db::Database;
use db::Post;
use std::path::Path;
use std::path::PathBuf;

type Error = Box<dyn std::error::Error + 'static>;

#[macro_export]
macro_rules! err {
    ($($arg:expr),*) => {
        Err(format!($($arg,)*).into())
    }
}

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
    if !dst_dir.exists() {
        println!("creating {}", dst_dir.display());
        std::fs::create_dir_all(dst_dir)?;
    } else {
        clean_directory(dst_dir)?;
    }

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

fn clean_directory(dst_dir: &Path) -> Result<(), Error> {
    for entry in dst_dir.read_dir()? {
        let entry = entry?;
        let path = entry.path();
        println!("removing {}", path.display());
        std::fs::remove_file(path)?;
    }

    Ok(())
}
