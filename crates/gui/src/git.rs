//! Thin wrapper around the `git` command line tool.

use std::path::Path;
use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + 'static>>;

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub hash: String,
    pub subject: String,
}

fn run(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git").arg("-C").arg(dir).args(args).output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let text = if stderr.trim().is_empty() {
            stdout
        } else {
            stderr
        };
        return Err(format!("git {}: {}", args.join(" "), text.trim()).into());
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn parent_and_name(file: &Path) -> Result<(&Path, &str)> {
    let dir = file.parent().ok_or("path has no parent")?;
    let name = file
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("path has no valid file name")?;

    Ok((dir, name))
}

/// Tells whether the file is located inside a git working tree.
pub fn is_under_git(file: &Path) -> bool {
    let Ok((dir, _)) = parent_and_name(file) else {
        return false;
    };

    matches!(
        run(dir, &["rev-parse", "--is-inside-work-tree"]),
        Ok(out) if out.trim() == "true"
    )
}

/// Returns up to `count` commits touching the file, skipping `skip` newest ones.
pub fn log(file: &Path, skip: usize, count: usize) -> Result<Vec<LogEntry>> {
    let (dir, name) = parent_and_name(file)?;
    let skip = skip.to_string();
    let count = count.to_string();

    // A repository without commits has no log; treat it as empty.
    if run(dir, &["rev-parse", "--verify", "-q", "HEAD"]).is_err() {
        return Ok(Vec::new());
    }

    let out = run(
        dir,
        &[
            "log",
            "--skip",
            &skip,
            "-n",
            &count,
            "--format=%h%x09%s",
            "--",
            name,
        ],
    )?;

    Ok(out
        .lines()
        .filter_map(|line| {
            let (hash, subject) = line.split_once('\t')?;
            Some(LogEntry {
                hash: hash.to_owned(),
                subject: subject.to_owned(),
            })
        })
        .collect())
}

/// Textual diff of the file in the working tree against the last commit.
pub fn diff(file: &Path) -> Result<String> {
    let (dir, name) = parent_and_name(file)?;

    if run(dir, &["rev-parse", "--verify", "-q", "HEAD"]).is_err() {
        return Ok(String::new());
    }

    // An untracked file has no diff against HEAD; mark it intent-to-add is
    // intrusive, so show it against /dev/null instead.
    let tracked = run(dir, &["ls-files", "--error-unmatch", "--", name]).is_ok();
    if tracked {
        run(dir, &["diff", "--no-color", "HEAD", "--", name])
    } else {
        // `--no-index` exits with 1 when files differ, which `run` reports as error.
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["diff", "--no-color", "--no-index", "--", "/dev/null", name])
            .output()?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

/// Stages the file and commits it (only this file) with the given message.
pub fn commit(file: &Path, message: &str) -> Result<()> {
    let (dir, name) = parent_and_name(file)?;
    run(dir, &["add", "--", name])?;
    run(dir, &["commit", "-m", message, "--only", "--", name])?;

    Ok(())
}
