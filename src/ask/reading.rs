use std::{collections::HashMap, path::Path};

use super::question::{Asking, Question, Questions};
use crate::{
    git::{Repo, Revision},
    review::{Followed, NoteSide, NotedOn, Stamp, StoredFile, Unreadable, code_of, text_at, working_revision},
};

const FILE_NAME: &str = "questions.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    pub(crate) question: Question,
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) lines_changed: bool,
}

fn questions_file(repo: &Repo) -> StoredFile<Questions> {
    StoredFile::in_git_folder(&repo.shared_git_folder(), FILE_NAME)
}

pub(crate) fn stamp(repo: &Repo, shown: &[Asked]) -> Stamp {
    let working = shown
        .iter()
        .filter(|asked| asked.question.commit().is_none())
        .map(|asked| asked.question.file.as_str());
    Stamp::of(repo, questions_file(repo).path(), working)
}

pub(crate) fn read(repo: &Repo, worktree: &Path) -> Result<Vec<Asked>, Unreadable> {
    questions_file(repo).read().map(|questions| shown_in(repo, worktree, &questions))
}

pub(crate) fn add(repo: &Repo, worktree: &Path, asking: Asking, source: Option<Revision>) -> Result<(String, Vec<Asked>), Unreadable> {
    let code = source
        .and_then(|revision| text_at(repo, revision, &asking.file))
        .map(|text| code_of(&text, asking.from.min(asking.to), asking.from.max(asking.to)))
        .unwrap_or_default();
    let mut id = String::new();
    let shown = change(repo, worktree, |questions| id = questions.add(asking, code))?;
    Ok((id, shown))
}

static ONE_WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn change(repo: &Repo, worktree: &Path, change: impl FnOnce(&mut Questions)) -> Result<Vec<Asked>, Unreadable> {
    let written = {
        let _writing = ONE_WRITER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        questions_file(repo).change(change)
    };
    written.map(|questions| shown_in(repo, worktree, &questions))
}

pub(crate) fn question(repo: &Repo, id: &str) -> Option<Question> {
    questions_file(repo).read().ok()?.get(id).cloned()
}

type TextsRead = HashMap<(bool, NoteSide, String), Option<String>>;

fn shown_in(repo: &Repo, worktree: &Path, questions: &Questions) -> Vec<Asked> {
    let mut texts = TextsRead::new();
    questions
        .iter()
        .filter(|question| match question.asked_on() {
            NotedOn::Commit(_) => true,
            on => on.is_in_worktree(worktree),
        })
        .map(|question| placed(repo, question.clone(), &mut texts))
        .collect()
}

fn placed(repo: &Repo, question: Question, texts: &mut TextsRead) -> Asked {
    let written = (question.from, question.to);
    let now = match question.asked_on() {
        NotedOn::Commit(_) => Followed::as_written(written),
        NotedOn::Working { staged, .. } => {
            let text = texts
                .entry((staged, question.side, question.file.clone()))
                .or_insert_with(|| text_at(repo, working_revision(staged, question.side), &question.file))
                .clone();
            Followed::in_text(&question.code, written, text.as_deref())
        }
    };
    Asked {
        question,
        from: now.from,
        to: now.to,
        lines_changed: now.lines_changed,
    }
}

#[cfg(test)]
mod tests {
    use super::{add, change, read};
    use crate::{
        ask::question::{Asking, Ended, Kind},
        git::{Revision, scratch::ScratchRepo},
        review::{NoteSide, NotedOn},
    };

    #[test]
    fn a_question_records_its_lines_follows_them_and_keeps_its_own_file() -> anyhow::Result<()> {
        let scratch = ScratchRepo::new("questions-follow")?;
        scratch.write("a.txt", "one\ntwo\nthree\n")?;
        scratch.commit("Start")?;
        let (repo, _) = scratch.open()?;
        let worktree = repo.location().to_owned();
        let asking = Asking {
            file: "a.txt".to_owned(),
            side: NoteSide::New,
            from: 2,
            to: 3,
            on: NotedOn::working(&worktree, false),
            kind: Kind::Explain,
            asked: "Explain".to_owned(),
        };
        let (id, shown) = add(&repo, &worktree, asking, Some(Revision::WorkTree)).unwrap();
        assert_eq!(shown[0].question.code, ["two", "three"]);
        scratch.write("a.txt", "zero\none\ntwo\nthree\n")?;
        let moved = read(&repo, &worktree).unwrap();
        assert_eq!((moved[0].from, moved[0].to, moved[0].lines_changed), (3, 4, false));
        let failed = change(&repo, &worktree, |questions| questions.end(&id, Ended::Failed("Stopped".to_owned()))).unwrap();
        assert!(!failed[0].question.waits_for_an_answer());
        assert!(repo.shared_git_folder().join("sternegit").join("questions.json").is_file());
        assert!(!repo.shared_git_folder().join("sternegit").join("review-notes.json").exists());
        assert!(crate::review::read(&repo, &worktree).unwrap().is_empty());
        Ok(())
    }
}
