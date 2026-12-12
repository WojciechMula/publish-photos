use std::io;
use std::path::Path;

/// Creates the directory, or removes all files from it if it already exists.
pub fn prepare_directory(dir: &Path) -> io::Result<()> {
    if !dir.exists() {
        println!("creating {}", dir.display());
        return std::fs::create_dir_all(dir);
    }

    for entry in dir.read_dir()? {
        let path = entry?.path();
        println!("removing {}", path.display());
        std::fs::remove_file(path)?;
    }

    Ok(())
}
