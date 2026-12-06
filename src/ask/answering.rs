use std::path::{Component, Path, PathBuf};

use super::{
    agent::{self, Failure, Run, Stop},
    choices::AgentChoices,
    prompt::{Knows, prompt},
    question::{Answer, Ended, Origin, Question},
    session::{self, Looked, Session},
};
use crate::git::Repo;

const SHORT_ID_LENGTH: usize = 7;
const SIGNED_OUT: &str = "The agent isn't signed in. Sign in under Settings › Agent, then try again.";
const MISSING: &str = "Couldn't find the claude program. Set its path in Settings › Agent.";
const NO_ANSWER: &str = "The agent gave no answer.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Reach {
    #[default]
    AsFitting,
    WholeSession,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stopped;

enum Source {
    Copy(Session),
    Excerpt(Session, String),
    Code,
}

fn without_steps_back(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                plain.pop();
            }
            Component::CurDir => {}
            part => plain.push(part),
        }
    }
    plain
}

fn folders_with_sessions(repo: &Repo) -> Vec<PathBuf> {
    let mut folders = vec![repo.location().to_owned()];
    if let Some(main) = without_steps_back(&repo.shared_git_folder()).parent()
        && main != repo.location()
    {
        folders.push(main.to_owned());
    }
    folders
}

fn source_for(repo: &Repo, question: &Question, reach: Reach) -> Source {
    let commit = question.commit();
    let short: Option<String> = commit.as_ref().map(|id| id.chars().take(SHORT_ID_LENGTH).collect());
    let looked = Looked {
        file: &question.file,
        code: &question.code,
        commit: short.as_deref(),
    };
    let found = session::projects_folder().and_then(|projects| session::find(&projects, &folders_with_sessions(repo), &looked));
    let Some(found) = found else {
        return Source::Code;
    };
    let copied = reach == Reach::WholeSession || found.remembers_the_edit;
    if copied {
        return Source::Copy(found);
    }
    let excerpt = session::excerpt(&found.transcript, &question.file);
    if excerpt.trim().is_empty() {
        Source::Copy(found)
    } else {
        Source::Excerpt(found, excerpt)
    }
}

fn failure_text(failure: Failure) -> String {
    match failure {
        Failure::Missing => MISSING.to_owned(),
        Failure::SignedOut => SIGNED_OUT.to_owned(),
        Failure::Other(told) if told.trim().is_empty() => NO_ANSWER.to_owned(),
        Failure::Other(told) => told,
        Failure::Stopped => String::new(),
    }
}

pub(crate) fn answer(repo: &Repo, question: &Question, reach: Reach, stop: &Stop) -> Result<Ended, Stopped> {
    let choices = AgentChoices::saved();
    let Some(program) = agent::program(choices.program.as_deref()) else {
        return Ok(Ended::Failed(MISSING.to_owned()));
    };
    let source = source_for(repo, question, reach);
    let (knows, origin, folder, copy_of) = match &source {
        Source::Copy(session) => (
            Knows::TheSession {
                wrote_the_lines: session.wrote_the_lines,
            },
            Origin::Session {
                title: session.title.clone(),
                wrote_the_lines: session.wrote_the_lines,
            },
            session.folder.clone(),
            Some(session.id.clone()),
        ),
        Source::Excerpt(session, excerpt) => (
            Knows::AnExcerpt {
                told: excerpt,
                wrote_the_lines: session.wrote_the_lines,
            },
            Origin::Excerpt {
                title: session.title.clone(),
                wrote_the_lines: session.wrote_the_lines,
            },
            repo.location().to_owned(),
            None,
        ),
        Source::Code => (Knows::TheCodeOnly, Origin::Code, repo.location().to_owned(), None),
    };
    let run = Run {
        program,
        also_reads: (folder != repo.location()).then(|| repo.location().to_owned()),
        folder,
        copy_of,
        model: choices.model.alias().to_owned(),
        prompt: prompt(question, knows),
    };
    match agent::ask(&run, stop) {
        Ok(reply) => Ok(Ended::Answered(Answer {
            text: reply.text,
            ways: reply.ways,
            origin,
        })),
        Err(Failure::Stopped) => Err(Stopped),
        Err(failure) => Ok(Ended::Failed(failure_text(failure))),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::without_steps_back;

    #[test]
    fn a_worktrees_shared_git_folder_leads_to_the_main_folder() {
        let shared = Path::new("E:\\Projects\\game\\.claude\\worktrees\\fix\\..\\..\\..\\.git");
        assert_eq!(without_steps_back(shared).parent(), Some(PathBuf::from("E:\\Projects\\game").as_path()));
    }
}
