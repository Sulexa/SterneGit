use std::{
    collections::HashMap,
    ffi::OsStr,
    path::{Path, PathBuf},
    time::SystemTime,
};

use super::{
    note::{Draft, Note, NoteSide, NotedOn, Notes},
    place::{Placed, code_of},
    store::{StoredFile, Unreadable},
};
use crate::git::{Repo, Revision};

pub(crate) fn working_revision(staged: bool, side: NoteSide) -> Revision {
    match (staged, side) {
        (false, NoteSide::New) => Revision::WorkTree,
        (false, NoteSide::Old) | (true, NoteSide::New) => Revision::Index,
        (true, NoteSide::Old) => Revision::Head,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stamp(Vec<(PathBuf, Option<(SystemTime, u64)>)>);

pub(crate) fn stamp(repo: &Repo, shown: &[Placed]) -> Stamp {
    let working = shown.iter().filter(|placed| placed.note.commit().is_none()).map(|placed| placed.note.file.as_str());
    Stamp::of(repo, notes_file(repo).path(), working)
}

impl Stamp {
    pub(crate) fn of<'a>(repo: &Repo, kept_in: &Path, working_files: impl Iterator<Item = &'a str>) -> Self {
        let mut files = vec![kept_in.to_owned(), repo.index_file()];
        for working in working_files {
            let file = repo.location().join(working);
            if !files.contains(&file) {
                files.push(file);
            }
        }
        Self(
            files
                .into_iter()
                .map(|file| {
                    let written = std::fs::metadata(&file)
                        .ok()
                        .and_then(|facts| Some((facts.modified().ok()?, facts.len())));
                    (file, written)
                })
                .collect(),
        )
    }
}

pub(crate) fn read(repo: &Repo, worktree: &Path) -> Result<Vec<Placed>, Unreadable> {
    notes_file(repo).read().map(|notes| shown_in(repo, worktree, &notes))
}

pub(crate) fn add(repo: &Repo, worktree: &Path, draft: Draft, source: Option<Revision>) -> Result<Vec<Placed>, Unreadable> {
    let code = source
        .and_then(|revision| text_at(repo, revision, &draft.file))
        .map(|text| code_of(&text, draft.from.min(draft.to), draft.from.max(draft.to)))
        .unwrap_or_default();
    change(repo, worktree, |notes| drop(notes.add(draft, code)))
}

pub(crate) fn change(repo: &Repo, worktree: &Path, change: impl FnOnce(&mut Notes)) -> Result<Vec<Placed>, Unreadable> {
    notes_file(repo).change(change).map(|notes| shown_in(repo, worktree, &notes))
}

const FILE_NAME: &str = "review-notes.json";

fn notes_file(repo: &Repo) -> StoredFile<Notes> {
    StoredFile::in_git_folder(&repo.shared_git_folder(), FILE_NAME)
}

type TextsRead = HashMap<(bool, NoteSide, String), Option<String>>;

fn shown_in(repo: &Repo, worktree: &Path, notes: &Notes) -> Vec<Placed> {
    let mut texts = TextsRead::new();
    notes
        .iter()
        .filter(|note| note.commit().is_some() || note.is_in_worktree(worktree))
        .map(|note| placed(repo, note.clone(), &mut texts))
        .collect()
}

fn placed(repo: &Repo, note: Note, texts: &mut TextsRead) -> Placed {
    match note.noted_on() {
        NotedOn::Commit(_) => Placed::as_written(note),
        NotedOn::Working { staged, .. } => {
            let text = texts
                .entry((staged, note.side, note.file.clone()))
                .or_insert_with(|| text_at(repo, working_revision(staged, note.side), &note.file))
                .clone();
            Placed::in_text(note, text.as_deref())
        }
    }
}

pub(crate) fn text_at(repo: &Repo, revision: Revision, file: &str) -> Option<String> {
    repo.file_bytes(revision, OsStr::new(file)).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::{add, change, read, working_revision};
    use crate::{
        git::{Revision, scratch::ScratchRepo},
        review::{Draft, NoteSide, NotedOn},
    };

    fn draft(on: NotedOn, from: usize, to: usize) -> Draft {
        Draft {
            file: "a.txt".to_owned(),
            side: NoteSide::New,
            from,
            to,
            on,
            text: "Rename this.".to_owned(),
        }
    }

    #[test]
    fn each_side_of_a_working_comparison_reads_its_own_version() {
        assert_eq!(working_revision(false, NoteSide::New), Revision::WorkTree);
        assert_eq!(working_revision(false, NoteSide::Old), Revision::Index);
        assert_eq!(working_revision(true, NoteSide::New), Revision::Index);
        assert_eq!(working_revision(true, NoteSide::Old), Revision::Head);
    }

    #[test]
    fn a_note_on_the_working_file_records_its_code_and_follows_it() -> anyhow::Result<()> {
        let scratch = ScratchRepo::new("review-notes-follow")?;
        scratch.write("a.txt", "one\ntwo\nthree\n")?;
        scratch.commit("Start")?;
        let (repo, _) = scratch.open()?;
        let worktree = repo.location().to_owned();
        let on = NotedOn::working(&worktree, false);
        let added = add(&repo, &worktree, draft(on, 2, 3), Some(Revision::WorkTree)).unwrap();
        assert_eq!(added[0].note.code, ["two", "three"]);
        scratch.write("a.txt", "zero\none\ntwo\nthree\n")?;
        let moved = read(&repo, &worktree).unwrap();
        assert_eq!((moved[0].from, moved[0].to, moved[0].lines_changed), (3, 4, false));
        scratch.write("a.txt", "zero\none\n2\nthree\n")?;
        let changed = read(&repo, &worktree).unwrap();
        assert!(changed[0].lines_changed);
        Ok(())
    }

    #[test]
    fn a_worktree_shows_its_own_notes_and_those_on_commits() -> anyhow::Result<()> {
        let scratch = ScratchRepo::new("review-notes-shown")?;
        scratch.write("a.txt", "one\n")?;
        scratch.commit("Start")?;
        let (repo, _) = scratch.open()?;
        let worktree = repo.location().to_owned();
        let elsewhere = worktree.join("elsewhere");
        add(&repo, &worktree, draft(NotedOn::working(&worktree, false), 1, 1), None).unwrap();
        add(&repo, &worktree, draft(NotedOn::working(&elsewhere, false), 1, 1), None).unwrap();
        add(&repo, &worktree, draft(NotedOn::Commit("9c1e4a7".to_owned()), 1, 1), None).unwrap();
        let here: Vec<String> = read(&repo, &worktree).unwrap().into_iter().map(|placed| placed.note.id).collect();
        let there: Vec<String> = read(&repo, &elsewhere).unwrap().into_iter().map(|placed| placed.note.id).collect();
        assert_eq!(here, ["n1", "n3"]);
        assert_eq!(there, ["n2", "n3"]);
        let left = change(&repo, &worktree, |notes| notes.remove("n3")).unwrap();
        assert_eq!(left.len(), 1);
        Ok(())
    }
}
