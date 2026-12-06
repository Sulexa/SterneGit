use std::sync::Arc;

use gpui_kit::Context;

use super::Repository;
use crate::{
    ask::{self, Asked, Asking, Reach, Stop},
    git::{self, Repo},
    review::{Stamp, Unreadable},
    ui::run_in_background,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum QuestionChange {
    FollowUp(String, String),
    AskAgain(String, Reach),
    Stop(String),
    Remove(String),
}

impl Repository {
    pub(crate) fn questions(&self) -> &Arc<Vec<Asked>> {
        &self.questions
    }

    pub(crate) fn is_answering(&self, id: &str) -> bool {
        self.answering.contains_key(id)
    }

    pub(crate) fn ask(&mut self, asking: Asking, source: Option<git::Revision>, cx: &mut Context<Self>) {
        let Some(repo) = self.repo().cloned() else {
            return;
        };
        run_in_background(
            cx,
            move || ask::add(&repo, repo.location(), asking, source),
            |this, added, cx| {
                if let Ok((id, shown)) = added {
                    this.took_questions(shown, cx);
                    this.answer(id, Reach::AsFitting, cx);
                }
            },
        )
        .detach();
    }

    pub(crate) fn change_question(&mut self, change: QuestionChange, cx: &mut Context<Self>) {
        let (id, reach) = match &change {
            QuestionChange::FollowUp(id, _) => (id.clone(), Some(Reach::AsFitting)),
            QuestionChange::AskAgain(id, reach) => (id.clone(), Some(*reach)),
            QuestionChange::Stop(id) | QuestionChange::Remove(id) => (id.clone(), None),
        };
        if let Some(stop) = self.answering.remove(&id) {
            stop.stop();
        }
        self.write_questions(
            move |repo| {
                ask::change(repo, repo.location(), |questions| match change {
                    QuestionChange::FollowUp(id, asked) => questions.follow_up(&id, asked),
                    QuestionChange::AskAgain(id, _) => questions.ask_again(&id),
                    QuestionChange::Stop(id) => questions.give_up(&id),
                    QuestionChange::Remove(id) => questions.remove(&id),
                })
            },
            move |this, cx| {
                if let Some(reach) = reach {
                    this.answer(id, reach, cx);
                }
            },
            cx,
        );
        cx.notify();
    }

    fn write_questions(
        &mut self,
        write: impl FnOnce(&Repo) -> Result<Vec<Asked>, Unreadable> + Send + 'static,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.repo().cloned() else {
            return;
        };
        run_in_background(
            cx,
            move || write(&repo),
            |this, written, cx| {
                if let Ok(shown) = written {
                    this.took_questions(shown, cx);
                    then(this, cx);
                }
            },
        )
        .detach();
    }

    fn answer(&mut self, id: String, reach: Reach, cx: &mut Context<Self>) {
        let Some(repo) = self.repo().cloned() else {
            return;
        };
        let stop = Stop::default();
        self.answering.insert(id.clone(), stop.clone());
        let asked = id.clone();
        let watched = stop.clone();
        run_in_background(
            cx,
            move || {
                let question = ask::question(&repo, &asked)?;
                let ended = ask::answer(&repo, &question, reach, &watched).ok()?;
                ask::change(&repo, repo.location(), |questions| questions.end(&asked, ended)).ok()
            },
            move |this, shown, cx| {
                if this.answering.get(&id).is_some_and(|running| running.is(&stop)) {
                    this.answering.remove(&id);
                }
                if let Some(shown) = shown {
                    this.took_questions(shown, cx);
                }
                cx.notify();
            },
        )
        .detach();
        cx.notify();
    }

    pub(crate) fn check_questions(&mut self, cx: &mut Context<Self>) {
        if self.questions_read.is_running() {
            return;
        }
        let Some(repo) = self.repo().cloned() else {
            return;
        };
        let (shown, seen) = (self.questions.clone(), self.questions_seen.clone());
        let task = run_in_background(
            cx,
            move || {
                if ask::stamp(&repo, &shown) == seen {
                    return None;
                }
                let read = ask::read(&repo, repo.location()).ok()?;
                let seen = ask::stamp(&repo, &read);
                Some((read, seen))
            },
            |this, read, cx| {
                this.questions_read.finish();
                if let Some((read, seen)) = read {
                    this.questions_seen = seen;
                    this.took_questions(read, cx);
                }
            },
        );
        self.questions_read.run(task);
    }

    fn took_questions(&mut self, shown: Vec<Asked>, cx: &mut Context<Self>) {
        if shown == *self.questions {
            return;
        }
        self.questions = Arc::new(shown);
        self.questions_seen = Stamp::default();
        cx.notify();
    }
}
