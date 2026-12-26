//! Classifies new pictures in the background, with `tagger/suggest.py --new`.

use egui::Context;
use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;

/// The script and its Python environment live in the source tree.
const TAGGER_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tagger");

#[derive(Default)]
pub struct TagJob {
    /// Pictures already passed to the script; none is tried twice.
    requested: HashSet<PathBuf>,
    running: Option<Running>,
}

struct Running {
    pictures: HashSet<PathBuf>,
    done: Receiver<Result<(), String>>,
}

impl TagJob {
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn is_pending(&self, rel_path: &Path) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| r.pictures.contains(rel_path))
    }

    /// Classifies the pictures which were not requested before. Does nothing
    /// while a job is running, or when the tagger is not set up.
    pub fn start<'a>(
        &mut self,
        ctx: &Context,
        database_dir: &Path,
        pictures: impl Iterator<Item = &'a Path>,
    ) {
        if self.is_running() {
            return;
        }
        let tagger = Path::new(TAGGER_DIR);
        let python = tagger.join(".venv/bin/python");
        if !python.is_file() {
            return;
        }
        let pictures: HashSet<PathBuf> = pictures
            .filter(|path| !self.requested.contains(*path))
            .map(Path::to_owned)
            .collect();
        if pictures.is_empty() {
            return;
        }
        self.requested.extend(pictures.iter().cloned());

        let mut command = Command::new(python);
        command
            .arg(tagger.join("suggest.py"))
            .arg(database_dir.join("db.toml"))
            .arg("--new");
        let input = json_array(pictures.iter());

        log::info!("classifying {} new pictures", pictures.len());
        let (sender, done) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // the receiver is gone only when the application quits
            let _ = sender.send(run(command, &input));
            ctx.request_repaint();
        });
        self.running = Some(Running { pictures, done });
    }

    /// Returns `true` once, when a job has succeeded.
    pub fn finished(&mut self) -> bool {
        let Some(running) = &self.running else {
            return false;
        };
        let result = match running.done.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("the job has died".to_owned()),
        };
        self.running = None;

        match result {
            Ok(()) => true,
            Err(err) => {
                log::warn!("cannot classify new pictures: {err}");
                false
            }
        }
    }
}

fn run(mut command: Command, input: &str) -> Result<(), String> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| err.to_string())?;
    // the script reads all of its input before it writes anything
    let written = child
        .stdin
        .take()
        .map_or(Ok(()), |mut stdin| stdin.write_all(input.as_bytes()));
    let output = child.wait_with_output().map_err(|err| err.to_string())?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last = stderr.trim().lines().last().unwrap_or_default();
        return Err(format!("{}: {last}", output.status));
    }

    written.map_err(|err| err.to_string())
}

fn json_array<'a>(paths: impl Iterator<Item = &'a PathBuf>) -> String {
    let strings: Vec<String> = paths.map(|p| json_string(&p.to_string_lossy())).collect();

    format!("[{}]", strings.join(","))
}

fn json_string(s: &str) -> String {
    let mut result = String::from('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => result.extend(['\\', c]),
            c if c < ' ' => result.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => result.push(c),
        }
    }
    result.push('"');

    result
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn paths_are_escaped() {
        let paths = [PathBuf::from("a/\"b\"\\c\n.jpg")];

        assert_eq!(json_array(paths.iter()), r#"["a/\"b\"\\c\u000a.jpg"]"#);
    }
}
