use std::{
    io::{BufRead as _, BufReader},
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::Deserialize;
use serde_json::Value;

const PROJECTS: [&str; 2] = [".claude", "projects"];
const TRANSCRIPT: &str = "jsonl";
const NEWEST_READ: usize = 60;
const SHORTEST_TELLING_LINE: usize = 12;
const EXCERPT_CHARS: usize = 60_000;
const EDIT_CHARS: usize = 3_000;
const ASKED_CHARS: usize = 4_000;
const TITLE_CHARS: usize = 60;
const UNTITLED: &str = "an untitled session";
const NEVER_TITLED: &str = "New session";
const TOOL_USE: &str = "\"tool_use\"";
const TITLE_LINE: &str = "\"custom-title\"";
const COMPACTED: &str = "\"compact_boundary\"";
const ASSISTANT: &str = "assistant";
const USER: &str = "user";
const TEXT: &str = "text";
const TOOL: &str = "tool_use";
const FILE_TOOLS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
const SHELL_TOOLS: [&str; 2] = ["Bash", "PowerShell"];
const FILE_PATH: [&str; 2] = ["file_path", "notebook_path"];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Looked<'a> {
    pub(crate) file: &'a str,
    pub(crate) code: &'a [String],
    pub(crate) commit: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Session {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) folder: PathBuf,
    pub(crate) transcript: PathBuf,
    pub(crate) remembers_the_edit: bool,
    pub(crate) wrote_the_lines: bool,
}

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(default, rename = "isSidechain")]
    sidechain: bool,
    #[serde(default, rename = "isMeta")]
    meta: bool,
    #[serde(rename = "customTitle")]
    custom_title: Option<String>,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    content: Option<Content>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Content {
    Text(String),
    Blocks(Vec<Value>),
}

impl Line {
    fn read(raw: &str) -> Option<Self> {
        serde_json::from_str(raw).ok()
    }

    fn is(&self, kind: &str) -> bool {
        !self.sidechain && self.kind.as_deref() == Some(kind)
    }

    fn blocks(&self) -> &[Value] {
        match self.message.as_ref().and_then(|message| message.content.as_ref()) {
            Some(Content::Blocks(blocks)) => blocks,
            _ => &[],
        }
    }

    fn typed_by_the_user(&self) -> Option<String> {
        if self.meta || !self.is(USER) {
            return None;
        }
        let texts: Vec<&str> = match self.message.as_ref()?.content.as_ref()? {
            Content::Text(text) => vec![text.as_str()],
            Content::Blocks(blocks) => blocks.iter().filter(|block| block["type"] == TEXT).filter_map(|block| block["text"].as_str()).collect(),
        };
        let typed: Vec<&str> = texts.into_iter().filter(|text| !text.trim().is_empty() && !text.trim_start().starts_with('<')).collect();
        (!typed.is_empty()).then(|| typed.join("\n"))
    }
}

pub(crate) fn projects_folder() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PROJECTS.iter().fold(PathBuf::from(home), |folder, part| folder.join(part)))
}

pub(crate) fn project_key(folder: &Path) -> String {
    folder
        .display()
        .to_string()
        .trim_end_matches(['\\', '/'])
        .chars()
        .map(|letter| if letter.is_ascii_alphanumeric() { letter } else { '-' })
        .collect()
}

fn plain(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

fn file_name(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

fn strings_in(value: &Value, into: &mut String) {
    match value {
        Value::String(text) => {
            into.push_str(text);
            into.push('\n');
        }
        Value::Array(items) => items.iter().for_each(|item| strings_in(item, into)),
        Value::Object(fields) => fields.values().for_each(|field| strings_in(field, into)),
        _ => {}
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Wrote {
    TheFile,
    TheLines,
}

struct Needles<'a> {
    file: String,
    name: &'a str,
    lines: Vec<&'a str>,
}

impl<'a> Needles<'a> {
    fn of(looked: &Looked<'a>) -> Self {
        Self {
            file: plain(looked.file),
            name: file_name(looked.file),
            lines: looked
                .code
                .iter()
                .map(|line| line.trim())
                .filter(|line| line.len() >= SHORTEST_TELLING_LINE)
                .collect(),
        }
    }

    fn written_by(&self, block: &Value) -> Option<Wrote> {
        if block["type"] != TOOL {
            return None;
        }
        let tool = block["name"].as_str()?;
        let input = &block["input"];
        let on_the_file = if FILE_TOOLS.contains(&tool) {
            FILE_PATH.iter().filter_map(|field| input[*field].as_str()).any(|path| plain(path).ends_with(&self.file))
        } else if SHELL_TOOLS.contains(&tool) {
            let mut command = String::new();
            strings_in(input, &mut command);
            plain(&command).contains(&self.file)
        } else {
            false
        };
        if !on_the_file {
            return None;
        }
        let mut written = String::new();
        strings_in(input, &mut written);
        let the_lines = self.lines.iter().any(|line| written.contains(line));
        Some(if the_lines { Wrote::TheLines } else { Wrote::TheFile })
    }
}

#[derive(Default)]
struct Seen {
    wrote: Option<(Wrote, usize)>,
    compacted_at: Option<usize>,
    title: Option<String>,
    first_asked: Option<String>,
    commit_first_seen: Option<String>,
}

fn timestamp_of(raw: &str) -> Option<&str> {
    const FIELD: &str = "\"timestamp\":\"";
    let start = raw.find(FIELD)? + FIELD.len();
    let length = raw[start..].find('"')?;
    Some(&raw[start..start + length])
}

fn seen_in(transcript: &Path, needles: &Needles<'_>, commit: Option<&str>) -> Option<Seen> {
    let mut seen = Seen::default();
    let reader = BufReader::new(std::fs::File::open(transcript).ok()?);
    for (index, raw) in reader.lines().map_while(Result::ok).enumerate() {
        if let Some(commit) = commit
            && seen.commit_first_seen.is_none()
            && raw.contains(commit)
        {
            seen.commit_first_seen = timestamp_of(&raw).map(str::to_owned);
        }
        if raw.contains(COMPACTED) {
            seen.compacted_at = Some(index);
        } else if raw.contains(TITLE_LINE) {
            seen.title = Line::read(&raw).and_then(|line| line.custom_title).or(seen.title);
        } else if raw.contains(TOOL_USE) && raw.contains(needles.name) {
            let wrote = Line::read(&raw)
                .filter(|line| line.is(ASSISTANT))
                .and_then(|line| line.blocks().iter().filter_map(|block| needles.written_by(block)).max());
            if let Some(wrote) = wrote
                && seen.wrote.is_none_or(|(before, _)| wrote >= before)
            {
                seen.wrote = Some((wrote, index));
            }
        }
        if seen.first_asked.is_none() && raw.contains("\"user\"") {
            seen.first_asked = Line::read(&raw).and_then(|line| line.typed_by_the_user());
        }
    }
    Some(seen)
}

fn shortened(text: &str, chars: usize) -> String {
    let first_line = text.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim();
    if first_line.chars().count() <= chars {
        return first_line.to_owned();
    }
    let cut: String = first_line.chars().take(chars).collect();
    format!("{}…", cut.trim_end())
}

impl Seen {
    fn session(self, transcript: &Path, folder: &Path) -> Option<Session> {
        let (wrote, written_at) = self.wrote?;
        let title = self
            .title
            .filter(|title| title != NEVER_TITLED)
            .or_else(|| self.first_asked.as_deref().map(|asked| shortened(asked, TITLE_CHARS)))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| UNTITLED.to_owned());
        Some(Session {
            id: transcript.file_stem()?.to_str()?.to_owned(),
            title,
            folder: folder.to_owned(),
            transcript: transcript.to_owned(),
            remembers_the_edit: self.compacted_at.is_none_or(|compacted| written_at > compacted),
            wrote_the_lines: wrote == Wrote::TheLines,
        })
    }
}

fn newest_transcripts(projects: &Path, folders: &[PathBuf]) -> Vec<(PathBuf, PathBuf)> {
    let mut keys: Vec<(String, &PathBuf)> = Vec::new();
    for folder in folders {
        let key = project_key(folder);
        if !keys.iter().any(|(known, _)| known.eq_ignore_ascii_case(&key)) {
            keys.push((key, folder));
        }
    }
    let mut found: Vec<(SystemTime, PathBuf, PathBuf)> = Vec::new();
    for (key, folder) in keys {
        let Ok(entries) = std::fs::read_dir(projects.join(key)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|extension| extension == TRANSCRIPT)
                && let Ok(written) = entry.metadata().and_then(|facts| facts.modified())
            {
                found.push((written, path, folder.clone()));
            }
        }
    }
    found.sort_by(|one, other| other.0.cmp(&one.0));
    found.into_iter().take(NEWEST_READ).map(|(_, path, folder)| (path, folder)).collect()
}

pub(crate) fn find(projects: &Path, folders: &[PathBuf], looked: &Looked<'_>) -> Option<Session> {
    let needles = Needles::of(looked);
    let mut wrote_the_file: Option<Session> = None;
    let mut wrote_the_lines: Option<Session> = None;
    let mut made_the_commit: Option<(String, Session)> = None;
    for (transcript, folder) in newest_transcripts(projects, folders) {
        let Some(seen) = seen_in(&transcript, &needles, looked.commit) else {
            continue;
        };
        let Some((wrote, _)) = seen.wrote else {
            continue;
        };
        let first_seen = seen.commit_first_seen.clone();
        let Some(session) = seen.session(&transcript, &folder) else {
            continue;
        };
        if let Some(first_seen) = first_seen
            && made_the_commit.as_ref().is_none_or(|(earliest, _)| first_seen < *earliest)
        {
            made_the_commit = Some((first_seen, session.clone()));
        }
        match wrote {
            Wrote::TheLines if looked.commit.is_none() => return Some(session),
            Wrote::TheLines => wrote_the_lines = wrote_the_lines.or(Some(session)),
            Wrote::TheFile => wrote_the_file = wrote_the_file.or(Some(session)),
        }
    }
    match looked.commit {
        Some(_) => made_the_commit.map(|(_, session)| session).or(wrote_the_lines),
        None => wrote_the_lines.or(wrote_the_file),
    }
}

struct Turn {
    asked: String,
    said: Vec<String>,
    wrote: bool,
}

fn cut(text: &str, chars: usize) -> &str {
    match text.char_indices().nth(chars) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

fn last_chars(text: &str, chars: usize) -> &str {
    let count = text.chars().count();
    match text.char_indices().nth(count.saturating_sub(chars)) {
        Some((start, _)) => &text[start..],
        None => text,
    }
}

pub(crate) fn excerpt(transcript: &Path, file: &str) -> String {
    let needles = Needles {
        file: plain(file),
        name: file_name(file),
        lines: Vec::new(),
    };
    let Ok(opened) = std::fs::File::open(transcript) else {
        return String::new();
    };
    let mut turns: Vec<Turn> = Vec::new();
    for raw in BufReader::new(opened).lines().map_while(Result::ok) {
        if !raw.contains("\"user\"") && !raw.contains("\"assistant\"") {
            continue;
        }
        let Some(line) = Line::read(&raw) else {
            continue;
        };
        if let Some(asked) = line.typed_by_the_user() {
            turns.push(Turn {
                asked,
                said: Vec::new(),
                wrote: false,
            });
            continue;
        }
        let Some(turn) = turns.last_mut().filter(|_| line.is(ASSISTANT)) else {
            continue;
        };
        for block in line.blocks() {
            if block["type"] == TEXT {
                if let Some(text) = block["text"].as_str().map(str::trim).filter(|text| !text.is_empty()) {
                    turn.said.push(format!("### The agent said\n{text}"));
                }
            } else if needles.written_by(block).is_some() {
                let mut written = String::new();
                strings_in(&block["input"], &mut written);
                turn.wrote = true;
                turn.said.push(format!("### The agent ran {} on the file\n{}", block["name"].as_str().unwrap_or(TOOL), cut(written.trim(), EDIT_CHARS)));
            }
        }
    }
    let told: Vec<String> = turns
        .iter()
        .filter(|turn| turn.wrote)
        .map(|turn| format!("## The user asked\n{}\n{}", cut(&turn.asked, ASKED_CHARS), turn.said.join("\n")))
        .collect();
    last_chars(&told.join("\n\n"), EXCERPT_CHARS).to_owned()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use serde_json::json;

    use super::{Looked, excerpt, find, project_key};

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("sternegit-sessions-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    fn user(text: &str) -> String {
        json!({"type": "user", "timestamp": "2026-12-01T10:00:00Z", "message": {"role": "user", "content": text}}).to_string()
    }

    fn said(text: &str) -> String {
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}}).to_string()
    }

    fn edited(path: &str, new: &str) -> String {
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Edit", "input": {"file_path": path, "old_string": "", "new_string": new}}]}}).to_string()
    }

    fn ran(command: &str, at: &str) -> String {
        json!({"type": "assistant", "timestamp": at, "message": {"content": [{"type": "tool_use", "name": "Bash", "input": {"command": command}}]}}).to_string()
    }

    fn read_the_file(path: &str) -> String {
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Read", "input": {"file_path": path}}]}}).to_string()
    }

    fn compacted() -> String {
        json!({"type": "system", "subtype": "compact_boundary"}).to_string()
    }

    fn titled(title: &str) -> String {
        json!({"type": "custom-title", "customTitle": title}).to_string()
    }

    struct Sessions {
        projects: PathBuf,
        repo: PathBuf,
    }

    impl Sessions {
        fn new(name: &str) -> Self {
            let projects = scratch(name);
            Self {
                repo: PathBuf::from("E:\\Projects\\game"),
                projects,
            }
        }

        fn write(&self, id: &str, lines: &[String]) {
            let folder = self.projects.join(project_key(&self.repo));
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("{id}.jsonl")), lines.join("\n")).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }

        fn find(&self, code: &[&str], commit: Option<&str>) -> Option<super::Session> {
            let code: Vec<String> = code.iter().map(|line| (*line).to_owned()).collect();
            let found = find(
                &self.projects,
                std::slice::from_ref(&self.repo),
                &Looked {
                    file: "src/git/patch.rs",
                    code: &code,
                    commit,
                },
            );
            found
        }

        fn transcript(&self, id: &str) -> PathBuf {
            self.projects.join(project_key(&self.repo)).join(format!("{id}.jsonl"))
        }
    }

    impl Drop for Sessions {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.projects);
        }
    }

    const CHECK: &str = "        if change.kind == ChangeKind::Conflicted {";

    #[test]
    fn a_folder_becomes_the_name_of_its_sessions_folder() {
        assert_eq!(project_key(Path::new("E:\\Projects\\SterneGit")), "E--Projects-SterneGit");
        assert_eq!(project_key(Path::new("/home/me/my.repo/")), "-home-me-my-repo");
    }

    #[test]
    fn the_session_that_wrote_the_lines_wins_over_a_newer_one_that_only_wrote_the_file() {
        let sessions = Sessions::new("lines");
        sessions.write("wrote-lines", &[user("Show conflicts"), edited("E:\\Projects\\game\\src\\git\\patch.rs", CHECK), said("Done.")]);
        sessions.write("wrote-file", &[user("Rename"), edited("E:/Projects/game/src/git/patch.rs", "fn other() {}")]);
        sessions.write("only-read", &[user("Look"), read_the_file("E:/Projects/game/src/git/patch.rs")]);
        let found = sessions.find(&[CHECK], None).unwrap();
        assert_eq!((found.id.as_str(), found.title.as_str()), ("wrote-lines", "Show conflicts"));
        assert!(found.remembers_the_edit && found.wrote_the_lines);
        let wrote_the_file = sessions.find(&["    let unrelated_line = 1;"], None).unwrap();
        assert_eq!((wrote_the_file.id.as_str(), wrote_the_file.wrote_the_lines), ("wrote-file", false));
    }

    #[test]
    fn an_edit_made_in_a_worktree_or_by_a_script_counts() {
        let sessions = Sessions::new("worktree");
        sessions.write("in-worktree", &[user("Go"), edited("E:\\Projects\\game\\.claude\\worktrees\\x\\src\\git\\patch.rs", CHECK)]);
        assert_eq!(sessions.find(&[CHECK], None).unwrap().id, "in-worktree");
        let scripted = Sessions::new("scripted");
        scripted.write("by-script", &[titled("Conflicts"), user("Go"), ran(&format!("python edit.py src/git/patch.rs <<'EOF'\n{CHECK}\nEOF"), "2026-12-01T10:00:00Z")]);
        let found = scripted.find(&[CHECK], None).unwrap();
        assert_eq!((found.id.as_str(), found.title.as_str()), ("by-script", "Conflicts"));
    }

    #[test]
    fn a_commit_belongs_to_the_session_that_named_it_first() {
        let sessions = Sessions::new("commit");
        sessions.write("made-it", &[user("Go"), edited("src/git/patch.rs", CHECK), ran("git log -1 # 9c1e4a7", "2026-12-01T10:00:00Z")]);
        sessions.write("listed-it", &[user("Next"), edited("src/git/patch.rs", "fn later() {}"), ran("git show 9c1e4a7", "2026-12-02T10:00:00Z")]);
        assert_eq!(sessions.find(&[CHECK], Some("9c1e4a7")).unwrap().id, "made-it");
        assert!(sessions.find(&["    let unrelated_line = 1;"], Some("0000000")).is_none());
    }

    #[test]
    fn a_session_compacted_after_the_edit_no_longer_remembers_it() {
        let sessions = Sessions::new("compacted");
        sessions.write("long", &[user("Go"), edited("src/git/patch.rs", CHECK), compacted(), said("On we go.")]);
        assert!(!sessions.find(&[CHECK], None).unwrap().remembers_the_edit);
    }

    #[test]
    fn the_excerpt_keeps_the_turns_that_wrote_the_file() {
        let sessions = Sessions::new("excerpt");
        sessions.write(
            "long",
            &[
                user("Rename the toolbar"),
                said("Renamed."),
                user("Show conflicted files"),
                said("The check goes in file_patch because three callers need it."),
                edited("src/git/patch.rs", CHECK),
                read_the_file("src/git/patch.rs"),
            ],
        );
        let told = excerpt(&sessions.transcript("long"), "src/git/patch.rs");
        assert!(told.contains("Show conflicted files"));
        assert!(told.contains("three callers need it"));
        assert!(told.contains(CHECK.trim()));
        assert!(!told.contains("Rename the toolbar"));
    }
}
