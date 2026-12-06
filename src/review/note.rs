use std::path::Path;

use serde::{Deserialize, Serialize};

const UNCOMMITTED: &str = "uncommitted";
const STAGED: &str = "staged";
const OPEN: &str = "open";
const HANDLED: &str = "handled";
const FORMAT_VERSION: u32 = 1;
const ID_PREFIX: &str = "n";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum NoteSide {
    Old,
    New,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub(crate) enum NoteState {
    #[default]
    Open,
    Handled,
}

impl From<String> for NoteState {
    fn from(written: String) -> Self {
        if written.trim().eq_ignore_ascii_case(OPEN) {
            Self::Open
        } else {
            Self::Handled
        }
    }
}

impl From<NoteState> for String {
    fn from(state: NoteState) -> Self {
        match state {
            NoteState::Open => OPEN.to_owned(),
            NoteState::Handled => HANDLED.to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NotedOn {
    Working { worktree: String, staged: bool },
    Commit(String),
}

impl NotedOn {
    pub(crate) fn working(worktree: &Path, staged: bool) -> Self {
        Self::Working {
            worktree: folder_text(worktree),
            staged,
        }
    }

    pub(crate) fn read(on: &str, worktree: Option<&str>) -> Self {
        let worktree = worktree.unwrap_or_default().to_owned();
        match on {
            UNCOMMITTED => Self::Working { worktree, staged: false },
            STAGED => Self::Working { worktree, staged: true },
            commit => Self::Commit(commit.to_owned()),
        }
    }

    pub(crate) fn is_same_comparison(&self, shown: &NotedOn) -> bool {
        match (self, shown) {
            (Self::Commit(noted), Self::Commit(shown)) => noted == shown,
            (
                Self::Working { worktree: noted, staged: noted_staged },
                Self::Working { worktree: shown, staged: shown_staged },
            ) => noted_staged == shown_staged && same_folder(noted, shown),
            _ => false,
        }
    }

    pub(crate) fn is_in_worktree(&self, worktree: &Path) -> bool {
        match self {
            Self::Working { worktree: noted, .. } => same_folder(noted, &folder_text(worktree)),
            Self::Commit(_) => false,
        }
    }

    pub(crate) fn written(&self) -> (String, Option<String>) {
        match self {
            Self::Working { worktree, staged: false } => (UNCOMMITTED.to_owned(), Some(worktree.clone())),
            Self::Working { worktree, staged: true } => (STAGED.to_owned(), Some(worktree.clone())),
            Self::Commit(id) => (id.clone(), None),
        }
    }
}

pub(crate) fn folder_text(folder: &Path) -> String {
    folder.display().to_string().replace('\\', "/")
}

fn same_folder(one: &str, other: &str) -> bool {
    let plain = |folder: &str| folder.replace('\\', "/").trim_end_matches('/').to_lowercase();
    plain(one) == plain(other)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Note {
    pub(crate) id: String,
    pub(crate) file: String,
    pub(crate) side: NoteSide,
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) on: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) worktree: Option<String>,
    #[serde(default)]
    pub(crate) code: Vec<String>,
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) state: NoteState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reply: Option<String>,
}

impl Note {
    pub(crate) fn noted_on(&self) -> NotedOn {
        NotedOn::read(&self.on, self.worktree.as_deref())
    }

    pub(crate) fn is_on(&self, shown: &NotedOn) -> bool {
        self.noted_on().is_same_comparison(shown)
    }

    pub(crate) fn is_in_worktree(&self, worktree: &Path) -> bool {
        self.noted_on().is_in_worktree(worktree)
    }

    pub(crate) fn commit(&self) -> Option<String> {
        match self.noted_on() {
            NotedOn::Commit(id) => Some(id),
            NotedOn::Working { .. } => None,
        }
    }

    pub(crate) fn is_staged(&self) -> bool {
        matches!(self.noted_on(), NotedOn::Working { staged: true, .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Draft {
    pub(crate) file: String,
    pub(crate) side: NoteSide,
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) on: NotedOn,
    pub(crate) text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Notes {
    #[serde(default = "format_version")]
    version: u32,
    #[serde(default)]
    notes: Vec<Note>,
}

fn format_version() -> u32 {
    FORMAT_VERSION
}

impl Default for Notes {
    fn default() -> Self {
        Self {
            version: FORMAT_VERSION,
            notes: Vec::new(),
        }
    }
}

impl Notes {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Note> {
        self.notes.iter()
    }

    pub(crate) fn add(&mut self, draft: Draft, code: Vec<String>) -> String {
        let id = self.free_id();
        let (on, worktree) = draft.on.written();
        self.notes.push(Note {
            id: id.clone(),
            file: draft.file,
            side: draft.side,
            from: draft.from.min(draft.to),
            to: draft.from.max(draft.to),
            on,
            worktree,
            code,
            text: draft.text,
            state: NoteState::Open,
            reply: None,
        });
        id
    }

    pub(crate) fn reword(&mut self, id: &str, text: String) {
        if let Some(note) = self.note_mut(id) {
            note.text = text;
        }
    }

    pub(crate) fn reopen(&mut self, id: &str) {
        if let Some(note) = self.note_mut(id) {
            note.state = NoteState::Open;
        }
    }

    pub(crate) fn remove(&mut self, id: &str) {
        self.notes.retain(|note| note.id != id);
    }

    fn note_mut(&mut self, id: &str) -> Option<&mut Note> {
        self.notes.iter_mut().find(|note| note.id == id)
    }

    fn free_id(&self) -> String {
        let highest = self
            .notes
            .iter()
            .filter_map(|note| note.id.strip_prefix(ID_PREFIX)?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        format!("{ID_PREFIX}{}", highest + 1)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Draft, NoteSide, NoteState, NotedOn, Notes};

    fn draft(on: NotedOn) -> Draft {
        Draft {
            file: "src/git/patch.rs".to_owned(),
            side: NoteSide::New,
            from: 18,
            to: 16,
            on,
            text: "Move this check to the caller.".to_owned(),
        }
    }

    fn working(staged: bool) -> NotedOn {
        NotedOn::working(Path::new("E:\\Projects\\game"), staged)
    }

    #[test]
    fn a_new_note_is_open_ordered_and_gets_the_next_free_id() {
        let mut notes = Notes::default();
        assert_eq!(notes.add(draft(working(false)), Vec::new()), "n1");
        assert_eq!(notes.add(draft(working(false)), Vec::new()), "n2");
        notes.remove("n1");
        assert_eq!(notes.add(draft(working(false)), Vec::new()), "n3");
        let note = notes.iter().next().unwrap();
        assert_eq!((note.from, note.to, note.state), (16, 18, NoteState::Open));
    }

    #[test]
    fn a_note_belongs_to_the_comparison_it_was_written_on() {
        let mut notes = Notes::default();
        notes.add(draft(working(false)), Vec::new());
        notes.add(draft(NotedOn::Commit("9c1e4a7".to_owned())), Vec::new());
        let [uncommitted, commit] = [0, 1].map(|ix| notes.iter().nth(ix).unwrap());
        assert!(uncommitted.is_on(&NotedOn::working(Path::new("e:/projects/game/"), false)));
        assert!(!uncommitted.is_on(&working(true)));
        assert!(!uncommitted.is_on(&NotedOn::working(Path::new("E:/Projects/other"), false)));
        assert!(uncommitted.is_in_worktree(Path::new("E:/Projects/game")));
        assert!(commit.is_on(&NotedOn::Commit("9c1e4a7".to_owned())));
        assert!(!commit.is_in_worktree(Path::new("E:/Projects/game")));
        assert_eq!(commit.commit().as_deref(), Some("9c1e4a7"));
    }

    #[test]
    fn a_reopened_note_keeps_its_reply() {
        let mut notes: Notes = serde_json::from_str(
            r#"{ "notes": [{ "id": "n4", "file": "a.rs", "side": "new", "from": 2, "to": 2, "on": "staged",
                "worktree": "E:/Projects/game", "text": "Why?", "state": "handled", "reply": "Because." }] }"#,
        )
        .unwrap();
        notes.reopen("n4");
        notes.reword("n4", "Why here?".to_owned());
        let note = notes.iter().next().unwrap();
        assert_eq!(note.state, NoteState::Open);
        assert_eq!(note.reply.as_deref(), Some("Because."));
        assert_eq!(note.text, "Why here?");
        assert!(note.is_staged());
    }

    #[test]
    fn any_state_an_agent_writes_other_than_open_counts_as_handled() {
        let read = |state: &str| {
            let text = format!(
                r#"{{ "version": 1, "notes": [{{ "id": "n1", "file": "a.rs", "side": "old", "from": 1, "to": 1,
                    "on": "uncommitted", "text": "x", "state": "{state}" }}] }}"#
            );
            serde_json::from_str::<Notes>(&text).unwrap().iter().next().unwrap().state
        };
        assert_eq!(read("open"), NoteState::Open);
        assert_eq!(read(" Open "), NoteState::Open);
        assert_eq!(read("handled"), NoteState::Handled);
        assert_eq!(read("done"), NoteState::Handled);
    }

    #[test]
    fn written_notes_read_back_the_same() {
        let mut notes = Notes::default();
        notes.add(draft(working(true)), vec!["    if x {".to_owned()]);
        notes.add(draft(NotedOn::Commit("9c1e4a7".to_owned())), Vec::new());
        let text = serde_json::to_string_pretty(&notes).unwrap();
        assert!(text.contains(r#""state": "open""#));
        assert!(text.contains(r#""on": "staged""#));
        assert_eq!(serde_json::from_str::<Notes>(&text).unwrap(), notes);
    }
}
