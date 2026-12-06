use serde::{Deserialize, Serialize};

use crate::review::{NoteSide, NotedOn};

const FORMAT_VERSION: u32 = 1;
const ID_PREFIX: &str = "q";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Explain,
    Why,
    Ways,
    Question,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Way {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) about: String,
    #[serde(default)]
    pub(crate) code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "lowercase")]
pub(crate) enum Origin {
    Session {
        title: String,
        #[serde(default = "yes")]
        wrote_the_lines: bool,
    },
    Excerpt {
        title: String,
        #[serde(default = "yes")]
        wrote_the_lines: bool,
    },
    Code,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Answer {
    pub(crate) text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) ways: Vec<Way>,
    pub(crate) origin: Origin,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Ended {
    Answered(Answer),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Turn {
    pub(crate) asked: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) ended: Option<Ended>,
}

impl Turn {
    pub(crate) fn answer(&self) -> Option<&Answer> {
        match self.ended.as_ref()? {
            Ended::Answered(answer) => Some(answer),
            Ended::Failed(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Question {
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
    pub(crate) kind: Kind,
    pub(crate) turns: Vec<Turn>,
}

impl Question {
    pub(crate) fn asked_on(&self) -> NotedOn {
        NotedOn::read(&self.on, self.worktree.as_deref())
    }

    pub(crate) fn commit(&self) -> Option<String> {
        match self.asked_on() {
            NotedOn::Commit(id) => Some(id),
            NotedOn::Working { .. } => None,
        }
    }

    pub(crate) fn is_staged(&self) -> bool {
        matches!(self.asked_on(), NotedOn::Working { staged: true, .. })
    }

    pub(crate) fn first_asked(&self) -> &str {
        self.turns.first().map_or("", |turn| turn.asked.as_str())
    }

    pub(crate) fn waits_for_an_answer(&self) -> bool {
        self.turns.last().is_some_and(|turn| turn.ended.is_none())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asking {
    pub(crate) file: String,
    pub(crate) side: NoteSide,
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) on: NotedOn,
    pub(crate) kind: Kind,
    pub(crate) asked: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Questions {
    #[serde(default = "format_version")]
    version: u32,
    #[serde(default)]
    questions: Vec<Question>,
}

fn format_version() -> u32 {
    FORMAT_VERSION
}

impl Default for Questions {
    fn default() -> Self {
        Self {
            version: FORMAT_VERSION,
            questions: Vec::new(),
        }
    }
}

impl Questions {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Question> {
        self.questions.iter()
    }

    pub(crate) fn get(&self, id: &str) -> Option<&Question> {
        self.questions.iter().find(|question| question.id == id)
    }

    pub(crate) fn add(&mut self, asking: Asking, code: Vec<String>) -> String {
        let id = self.free_id();
        let (on, worktree) = asking.on.written();
        self.questions.push(Question {
            id: id.clone(),
            file: asking.file,
            side: asking.side,
            from: asking.from.min(asking.to),
            to: asking.from.max(asking.to),
            on,
            worktree,
            code,
            kind: asking.kind,
            turns: vec![Turn {
                asked: asking.asked,
                ended: None,
            }],
        });
        id
    }

    pub(crate) fn follow_up(&mut self, id: &str, asked: String) {
        if let Some(question) = self.question_mut(id)
            && !question.waits_for_an_answer()
        {
            question.turns.push(Turn { asked, ended: None });
        }
    }

    pub(crate) fn ask_again(&mut self, id: &str) {
        if let Some(turn) = self.question_mut(id).and_then(|question| question.turns.last_mut()) {
            turn.ended = None;
        }
    }

    pub(crate) fn end(&mut self, id: &str, ended: Ended) {
        if let Some(turn) = self.question_mut(id).and_then(|question| question.turns.last_mut())
            && turn.ended.is_none()
        {
            turn.ended = Some(ended);
        }
    }

    pub(crate) fn give_up(&mut self, id: &str) {
        let Some(question) = self.question_mut(id) else {
            return;
        };
        if question.waits_for_an_answer() {
            question.turns.pop();
        }
        if question.turns.is_empty() {
            self.remove(id);
        }
    }

    pub(crate) fn remove(&mut self, id: &str) {
        self.questions.retain(|question| question.id != id);
    }

    fn question_mut(&mut self, id: &str) -> Option<&mut Question> {
        self.questions.iter_mut().find(|question| question.id == id)
    }

    fn free_id(&self) -> String {
        let highest = self
            .questions
            .iter()
            .filter_map(|question| question.id.strip_prefix(ID_PREFIX)?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        format!("{ID_PREFIX}{}", highest + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::{Answer, Asking, Ended, Kind, Origin, Questions, Way};
    use crate::review::{NoteSide, NotedOn};

    fn asking() -> Asking {
        Asking {
            file: "src/git/patch.rs".to_owned(),
            side: NoteSide::New,
            from: 18,
            to: 16,
            on: NotedOn::Commit("9c1e4a7".to_owned()),
            kind: Kind::Why,
            asked: "Why this way?".to_owned(),
        }
    }

    fn answer(text: &str) -> Ended {
        Ended::Answered(Answer {
            text: text.to_owned(),
            ways: vec![Way {
                name: "Match".to_owned(),
                about: "One arm per kind.".to_owned(),
                code: "match kind {}".to_owned(),
            }],
            origin: Origin::Session {
                title: "Show conflicts".to_owned(),
                wrote_the_lines: true,
            },
        })
    }

    #[test]
    fn a_new_question_waits_for_its_answer_with_ordered_lines() {
        let mut questions = Questions::default();
        let id = questions.add(asking(), vec!["a".to_owned()]);
        let question = questions.get(&id).unwrap();
        assert_eq!((id.as_str(), question.from, question.to), ("q1", 16, 18));
        assert!(question.waits_for_an_answer());
        assert_eq!(question.commit().as_deref(), Some("9c1e4a7"));
    }

    #[test]
    fn a_follow_up_waits_until_the_answer_before_it_came() {
        let mut questions = Questions::default();
        let id = questions.add(asking(), Vec::new());
        questions.follow_up(&id, "And stashes?".to_owned());
        assert_eq!(questions.get(&id).unwrap().turns.len(), 1);
        questions.end(&id, answer("Because."));
        questions.follow_up(&id, "And stashes?".to_owned());
        let question = questions.get(&id).unwrap();
        assert_eq!(question.turns.len(), 2);
        assert_eq!(question.turns[0].answer().map(|answer| answer.text.as_str()), Some("Because."));
        assert!(question.waits_for_an_answer());
    }

    #[test]
    fn an_answer_that_comes_after_another_ended_the_turn_is_dropped() {
        let mut questions = Questions::default();
        let id = questions.add(asking(), Vec::new());
        questions.end(&id, Ended::Failed("Stopped".to_owned()));
        questions.end(&id, answer("Late."));
        assert_eq!(questions.get(&id).unwrap().turns[0].ended, Some(Ended::Failed("Stopped".to_owned())));
        questions.ask_again(&id);
        assert!(questions.get(&id).unwrap().waits_for_an_answer());
    }

    #[test]
    fn giving_up_drops_the_waiting_turn_and_a_question_left_without_turns() {
        let mut questions = Questions::default();
        let id = questions.add(asking(), Vec::new());
        questions.end(&id, answer("Because."));
        questions.follow_up(&id, "And stashes?".to_owned());
        questions.give_up(&id);
        assert_eq!(questions.get(&id).unwrap().turns.len(), 1);
        let other = questions.add(asking(), Vec::new());
        questions.give_up(&other);
        assert!(questions.get(&other).is_none());
    }

    #[test]
    fn written_questions_read_back_the_same() {
        let mut questions = Questions::default();
        let id = questions.add(asking(), vec!["let a = 1;".to_owned()]);
        questions.end(&id, answer("Because."));
        let text = serde_json::to_string(&questions).unwrap();
        assert_eq!(serde_json::from_str::<Questions>(&text).unwrap(), questions);
    }
}
