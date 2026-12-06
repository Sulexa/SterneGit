use std::{
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::SystemTime,
};

use serde::Deserialize;

use super::question::Way;
use crate::git::without_console_window;

const NAMES: [&str; 3] = ["claude.exe", "claude.cmd", "claude"];
const BUNDLED: [&str; 2] = ["Claude", "claude-code"];
const SIGNED_OUT: &str = "Not logged in";
const SCRUBBED: [&str; 2] = ["CLAUDE", "ANTHROPIC"];
const READ_ONLY_TOOLS: &str = "Read,Grep,Glob";
const REPLY_SHAPE: &str = r#"{"type":"object","properties":{"answer":{"type":"string"},"ways":{"type":"array","items":{"type":"object","properties":{"name":{"type":"string"},"about":{"type":"string"},"code":{"type":"string"}},"required":["name","about","code"]}}},"required":["answer"]}"#;
const TOLD_CHARS: usize = 400;
const AUTH: &str = "auth";
const STATUS: [&str; 2] = ["status", "--json"];
const LOGIN: &str = "login";
const SIGN_IN_WINDOW: &str = "Sign in to Claude";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    Missing,
    SignedOut(PathBuf),
    Ready(PathBuf),
}

#[derive(Deserialize)]
struct Account {
    #[serde(default, rename = "loggedIn")]
    logged_in: bool,
}

fn says_signed_in(printed: &str) -> bool {
    serde_json::from_str::<Account>(printed.trim()).is_ok_and(|account| account.logged_in)
}

fn forgetting_the_session_it_runs_in(command: &mut Command) {
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|name| SCRUBBED.iter().any(|prefix| name.to_ascii_uppercase().starts_with(prefix))) {
            command.env_remove(name);
        }
    }
}

fn is_signed_in(program: &Path) -> bool {
    let mut command = Command::new(program);
    command.arg(AUTH).args(STATUS).stdin(Stdio::null()).stderr(Stdio::null());
    forgetting_the_session_it_runs_in(&mut command);
    without_console_window(&mut command);
    command
        .output()
        .is_ok_and(|output| says_signed_in(&String::from_utf8_lossy(&output.stdout)))
}

pub(crate) fn standing(chosen: Option<&str>) -> Standing {
    match program(chosen) {
        None => Standing::Missing,
        Some(program) if is_signed_in(&program) => Standing::Ready(program),
        Some(program) => Standing::SignedOut(program),
    }
}

#[cfg(windows)]
fn in_a_terminal(program: &Path) -> Command {
    let mut command = Command::new("cmd");
    command.args(["/c", "start", SIGN_IN_WINDOW]).arg(program).args([AUTH, LOGIN]);
    without_console_window(&mut command);
    command
}

#[cfg(target_os = "macos")]
fn in_a_terminal(program: &Path) -> Command {
    let typed = format!("'{}' {AUTH} {LOGIN}", program.display().to_string().replace('\'', "'\\''"));
    let script = format!("tell application \"Terminal\" to do script \"{}\"", typed.replace('\\', "\\\\").replace('"', "\\\""));
    let mut command = Command::new("osascript");
    command.args(["-e", &script, "-e", "tell application \"Terminal\" to activate"]);
    command
}

#[cfg(all(unix, not(target_os = "macos")))]
fn in_a_terminal(program: &Path) -> Command {
    let mut command = Command::new("x-terminal-emulator");
    command.arg("-e").arg(program).args([AUTH, LOGIN]);
    command
}

pub(crate) fn open_sign_in(program: &Path) -> std::io::Result<()> {
    let mut command = in_a_terminal(program);
    forgetting_the_session_it_runs_in(&mut command);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn().map(drop)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Run {
    pub(crate) program: PathBuf,
    pub(crate) folder: PathBuf,
    pub(crate) also_reads: Option<PathBuf>,
    pub(crate) copy_of: Option<String>,
    pub(crate) model: String,
    pub(crate) prompt: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reply {
    pub(crate) text: String,
    pub(crate) ways: Vec<Way>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    Missing,
    SignedOut,
    Stopped,
    Other(String),
}

#[derive(Default)]
struct Running {
    child: Option<Child>,
    stopped: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Stop(Arc<Mutex<Running>>);

impl Stop {
    pub(crate) fn stop(&self) {
        let mut running = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        running.stopped = true;
        if let Some(child) = running.child.as_mut() {
            let _ = child.kill();
        }
    }

    pub(crate) fn is(&self, other: &Stop) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    fn is_stopped(&self) -> bool {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).stopped
    }

    fn watch(&self, child: Child) -> bool {
        let mut running = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        running.child = Some(child);
        if running.stopped
            && let Some(child) = running.child.as_mut()
        {
            let _ = child.kill();
        }
        !running.stopped
    }

    fn reap(&self) {
        let child = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).child.take();
        if let Some(mut child) = child {
            let _ = child.wait();
        }
    }
}

fn newest_bundled(root: &Path) -> Option<PathBuf> {
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    for version in std::fs::read_dir(root).ok()?.flatten() {
        let Ok(builds) = std::fs::read_dir(version.path()) else {
            continue;
        };
        for build in builds.flatten() {
            for name in NAMES {
                let program = build.path().join(name);
                if let Ok(written) = std::fs::metadata(&program).and_then(|facts| facts.modified())
                    && newest.as_ref().is_none_or(|(known, _)| written > *known)
                {
                    newest = Some((written, program));
                }
            }
        }
    }
    newest.map(|(_, program)| program)
}

fn app_data_folders() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    [
        std::env::var_os("APPDATA").map(PathBuf::from),
        home.as_ref().map(|home| home.join("Library").join("Application Support")),
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        home.as_ref().map(|home| home.join(".config")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn on_the_path(path: &std::ffi::OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .flat_map(|folder| NAMES.map(|name| folder.join(name)))
        .find(|program| program.is_file())
}

pub(crate) fn program(chosen: Option<&str>) -> Option<PathBuf> {
    if let Some(chosen) = chosen.map(str::trim).filter(|chosen| !chosen.is_empty()) {
        return Some(PathBuf::from(chosen)).filter(|program| program.is_file());
    }
    std::env::var_os("PATH")
        .and_then(|path| on_the_path(&path))
        .or_else(|| {
            app_data_folders()
                .into_iter()
                .find_map(|folder| newest_bundled(&BUNDLED.iter().fold(folder, |folder, part| folder.join(part))))
        })
}

fn command(run: &Run) -> Command {
    let mut command = Command::new(&run.program);
    command
        .current_dir(&run.folder)
        .args(["-p", "--no-session-persistence", "--restricted", "--strict-mcp-config"])
        .args(["--tools", READ_ONLY_TOOLS])
        .args(["--model", &run.model])
        .args(["--output-format", "json"])
        .args(["--json-schema", REPLY_SHAPE]);
    if let Some(session) = &run.copy_of {
        command.args(["--resume", session, "--fork-session"]);
    }
    if let Some(folder) = &run.also_reads {
        command.arg("--add-dir").arg(folder);
    }
    forgetting_the_session_it_runs_in(&mut command);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    without_console_window(&mut command);
    command
}

#[derive(Deserialize)]
struct Printed {
    #[serde(default)]
    is_error: bool,
    #[serde(default)]
    result: Option<String>,
    #[serde(default)]
    structured_output: Option<Structured>,
}

#[derive(Deserialize)]
struct Structured {
    answer: String,
    #[serde(default)]
    ways: Vec<Way>,
}

fn told(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(TOLD_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

pub(crate) fn reply_in(printed: &str) -> Result<Reply, Failure> {
    let Ok(read) = serde_json::from_str::<Printed>(printed.trim()) else {
        return Err(Failure::Other(told(printed)));
    };
    let result = read.result.unwrap_or_default();
    if read.is_error {
        return Err(if result.contains(SIGNED_OUT) {
            Failure::SignedOut
        } else {
            Failure::Other(told(&result))
        });
    }
    let reply = match read.structured_output {
        Some(structured) => Reply {
            text: structured.answer.trim().to_owned(),
            ways: structured.ways.into_iter().filter(|way| !way.code.trim().is_empty()).collect(),
        },
        None => Reply {
            text: result.trim().to_owned(),
            ways: Vec::new(),
        },
    };
    if reply.text.is_empty() && reply.ways.is_empty() {
        return Err(Failure::Other(String::new()));
    }
    Ok(reply)
}

pub(crate) fn ask(run: &Run, stop: &Stop) -> Result<Reply, Failure> {
    if stop.is_stopped() {
        return Err(Failure::Stopped);
    }
    let mut child = command(run).spawn().map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => Failure::Missing,
        _ => Failure::Other(error.to_string()),
    })?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let watched = stop.watch(child);
    if let Some(mut stdin) = stdin {
        let _ = stdin.write_all(run.prompt.as_bytes());
    }
    let mut printed = Vec::new();
    if let Some(mut stdout) = stdout {
        let _ = stdout.read_to_end(&mut printed);
    }
    stop.reap();
    if !watched || stop.is_stopped() {
        return Err(Failure::Stopped);
    }
    reply_in(&String::from_utf8_lossy(&printed))
}

#[cfg(test)]
mod tests {
    use super::{Failure, newest_bundled, program, reply_in, says_signed_in};

    #[test]
    fn only_a_status_that_says_logged_in_counts_as_signed_in() {
        assert!(says_signed_in("{\n  \"loggedIn\": true,\n  \"authMethod\": \"claude.ai\"\n}"));
        assert!(!says_signed_in("{\"loggedIn\": false}"));
        assert!(!says_signed_in("{\"authMethod\": \"none\"}"));
        assert!(!says_signed_in("Not logged in"));
    }

    #[test]
    fn the_newest_program_the_desktop_app_keeps_is_found() {
        let root = std::env::temp_dir().join(format!("sternegit-bundled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let older = root.join("2.1.300").join("aaaa");
        let newer = root.join("2.1.335").join("bbbb");
        std::fs::create_dir_all(&older).unwrap();
        std::fs::create_dir_all(&newer).unwrap();
        std::fs::write(older.join("claude.exe"), "old").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(newer.join("claude.exe"), "new").unwrap();
        std::fs::write(root.join("notes.txt"), "not a version").unwrap();
        let found = newest_bundled(&root);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(found, Some(newer.join("claude.exe")));
        assert_eq!(newest_bundled(&root), None);
    }

    #[test]
    fn a_structured_answer_is_read_with_its_ways() {
        let printed = r#"{"is_error":false,"result":"{}","structured_output":{"answer":" Two ways. ","ways":[{"name":"Match","about":"One arm per kind.","code":"match kind {}"},{"name":"Empty","about":"","code":"  "}]}}"#;
        let reply = reply_in(printed).unwrap();
        assert_eq!(reply.text, "Two ways.");
        assert_eq!(reply.ways.len(), 1);
        assert_eq!(reply.ways[0].name, "Match");
    }

    #[test]
    fn a_plain_answer_is_read_from_the_result() {
        let reply = reply_in(r#"{"is_error":false,"result":"Because of conflicts."}"#).unwrap();
        assert_eq!((reply.text.as_str(), reply.ways.len()), ("Because of conflicts.", 0));
    }

    #[test]
    fn a_program_that_is_not_signed_in_says_so() {
        assert_eq!(reply_in(r#"{"is_error":true,"result":"Not logged in · Please run /login"}"#), Err(Failure::SignedOut));
        assert_eq!(reply_in(r#"{"is_error":true,"result":"Overloaded"}"#), Err(Failure::Other("Overloaded".to_owned())));
        assert_eq!(reply_in("claude: unknown option"), Err(Failure::Other("claude: unknown option".to_owned())));
    }

    #[test]
    fn a_chosen_program_that_does_not_exist_is_not_replaced_by_another() {
        assert_eq!(program(Some("Z:\\nowhere\\claude.exe")), None);
    }
}
