use crate::file_name;
use db::Database;
use db::Date;
use db::FileMetadata;
use db::Post;
use log::info;
use std::collections::BTreeSet;
use std::fs::read_dir;
use std::path::Path;
use std::path::PathBuf;

pub fn perform(
    rootdir: &Path,
    db: &mut Database,
) -> Result<usize, Box<dyn std::error::Error + 'static>> {
    let all_files = collect_paths(rootdir)?;
    let mut managed_files = collect_managed_paths(db);

    // Build all posts first, so a failure does not leave the database half updated.
    let mut new_posts = Vec::new();
    for path in all_files {
        if !managed_files.remove(&path) {
            info!("importing {}", path.display());
            new_posts.push(mk_post(&path)?);
        }
    }

    let count = new_posts.len();
    for post in new_posts {
        db.posts.push(post);
    }

    Ok(count)
}

/// Imports new photos into an already loaded database and refreshes all derived data.
pub fn refresh(db: &mut Database) -> Result<usize, Box<dyn std::error::Error + 'static>> {
    let rootdir = db.rootdir.clone();
    let count = perform(&rootdir, db)?;
    if count > 0 {
        db.refresh_all_records();
        db.force_refresh_caches();
        db.current_version.posts += 1;
        db.mark_dirty();
    }

    Ok(count)
}

fn date_from_path(path: &Path) -> Result<Date, Box<dyn std::error::Error + 'static>> {
    for part in path.iter() {
        let Some(part) = part.to_str() else {
            continue;
        };

        if let Ok(date) = part.parse::<Date>() {
            return Ok(date);
        }
    }

    db::err!(
        "{} does not contain date in form YYYY-MM-DD",
        path.display()
    )
}

fn mk_post(path: &Path) -> Result<Post, Box<dyn std::error::Error + 'static>> {
    let md = FileMetadata {
        rel_path: path.to_path_buf(),
        ..Default::default()
    };

    Ok(Post {
        file: md,
        date: date_from_path(path)?,
        ..Default::default()
    })
}

fn collect_managed_paths(db: &Database) -> BTreeSet<PathBuf> {
    let mut result = BTreeSet::<PathBuf>::new();
    for post in db.posts.iter() {
        result.insert(post.file.rel_path.to_path_buf());
    }

    result
}

fn collect_paths(
    rootdir: &Path,
) -> Result<BTreeSet<PathBuf>, Box<dyn std::error::Error + 'static>> {
    let mut files = BTreeSet::<PathBuf>::new();

    let mut stack: Vec<PathBuf> = vec![rootdir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path.to_path_buf());
                continue;
            }

            if !is_regular_file(&path) {
                continue;
            }

            if file_name(&path).ends_with("_small.jpg") {
                let p = strip_prefix(rootdir, &path);
                files.insert(p);
            }
        }
    }

    Ok(files)
}

fn is_regular_file(path: &Path) -> bool {
    !path.is_symlink() && path.is_file()
}

fn strip_prefix(prefix: &Path, path: &Path) -> PathBuf {
    let mut path_iter = path.iter();
    let mut prefix_iter = prefix.iter();

    loop {
        let Some(prefix) = prefix_iter.next() else {
            break;
        };

        let Some(part) = path_iter.next() else {
            break;
        };

        if prefix != part {
            break;
        }
    }

    path_iter.collect()
}
