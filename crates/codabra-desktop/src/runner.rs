//! Long commands of a target (`codabra dev`, `codabra build`), run by the `codabra` program
//! itself so that they behave exactly as in a terminal, with their output kept for the log.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// Lines kept for the log; older ones are dropped.
const KEEP: usize = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Running,
    Finished(bool),
}

pub struct Run {
    pub title: String,
    child: Option<Child>,
    lines: Arc<Mutex<Vec<String>>>,
    pub state: State,
}

/// The `codabra` program: next to this one, or on `PATH`.
pub fn codabra() -> Option<PathBuf> {
    let file = format!("codabra{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join(&file))).filter(|path| path.is_file());
    beside.or_else(|| {
        std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|dir| dir.join(&file)).find(|path| path.is_file()))
    })
}

impl Run {
    /// Starts `codabra --dir <root> <args>`.
    pub fn start(title: impl Into<String>, root: &Path, args: &[&str]) -> anyhow::Result<Run> {
        let Some(program) = codabra() else {
            anyhow::bail!("the codabra command is not installed: install it to run targets from here");
        };
        let mut command = Command::new(program);
        command.arg("--dir").arg(root).args(args).current_dir(root).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // Its own process group, so that stopping it also stops the servers it started.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command.spawn()?;
        let lines = Arc::new(Mutex::new(Vec::new()));
        if let Some(stdout) = child.stdout.take() {
            pipe(stdout, lines.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            pipe(stderr, lines.clone());
        }
        Ok(Run { title: title.into(), child: Some(child), lines, state: State::Running })
    }

    /// Updates the state; true when it changed.
    pub fn poll(&mut self) -> bool {
        let Some(child) = self.child.as_mut() else { return false };
        match child.try_wait() {
            Ok(Some(status)) => {
                self.state = State::Finished(status.success());
                self.child = None;
                true
            }
            Ok(None) => false,
            Err(_) => {
                self.state = State::Finished(false);
                self.child = None;
                true
            }
        }
    }

    pub fn lines(&self) -> Vec<String> {
        self.lines.lock().map(|lines| lines.clone()).unwrap_or_default()
    }

    pub fn line_count(&self) -> usize {
        self.lines.lock().map(|lines| lines.len()).unwrap_or_default()
    }

    /// Stops the command and what it started.
    pub fn stop(&mut self) {
        let Some(child) = self.child.as_mut() else { return };
        let pid = child.id().to_string();
        #[cfg(unix)]
        let stopped = Command::new("kill").args(["-TERM", &format!("-{pid}")]).status().is_ok_and(|status| status.success());
        #[cfg(windows)]
        let stopped = Command::new("taskkill").args(["/T", "/F", "/PID", &pid]).status().is_ok_and(|status| status.success());
        #[cfg(not(any(unix, windows)))]
        let stopped = false;
        if !stopped {
            let _ = child.kill();
        }
        let _ = child.wait();
        self.child = None;
        self.state = State::Finished(false);
        if let Ok(mut lines) = self.lines.lock() {
            lines.push("Stopped.".into());
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.stop();
    }
}

fn pipe(stream: impl Read + Send + 'static, lines: Arc<Mutex<Vec<String>>>) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut buffer = Vec::new();
        while reader.read_until(b'\n', &mut buffer).is_ok_and(|read| read > 0) {
            let line = strip_ansi(String::from_utf8_lossy(&buffer).trim_end_matches(['\n', '\r']));
            buffer.clear();
            if let Ok(mut lines) = lines.lock() {
                lines.push(line);
                if lines.len() > KEEP {
                    let extra = lines.len() - KEEP;
                    lines.drain(..extra);
                }
            }
        }
    });
}

/// `text` without terminal colour codes, which tools print even into a pipe.
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                chars.next();
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_colour_codes() {
        assert_eq!(strip_ansi("\u{1b}[32m✔\u{1b}[0m api: 3 created"), "✔ api: 3 created");
        assert_eq!(strip_ansi("plain"), "plain");
    }
}
