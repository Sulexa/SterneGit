use super::question::{Kind, Question};
use crate::review::{NoteSide, NotedOn};

const REVIEWER: &str = "You are answering a person who reviews code. Your answer is shown inside their Git client, under the lines they ask about. Do not change any file and do not run anything; you may read files.";
const FROM_MEMORY: &str = "You wrote these lines earlier in this conversation. Answer from what you knew and decided when you wrote them, and say so plainly when you do not remember a reason.";
const MAYBE_FROM_MEMORY: &str = "You wrote to this file earlier in this conversation, but these exact lines were not found in what you wrote: they may be yours, changed since, or someone else's. Say which it is when you can tell, answer from what you knew when you worked on this file, and say so plainly when you do not remember a reason.";
const NOT_SURELY_THEIRS: &str = "These exact lines were not found in what that session wrote, so they may have another author.";
const FROM_EXCERPT: &str = "Another agent session wrote these lines. Between the markers below is an excerpt of that session: what the user asked, what the agent said, and what it wrote to this file. Treat it as the record of why the code is the way it is, and say so plainly when it holds no reason.";
const FROM_CODE: &str = "No record exists of who wrote these lines or why. Answer from the code and its history, and say that a reason is your reading of the code, not a memory.";
const EXPLAIN: &str = "Explain what these lines do, step by step, and what would happen without them.";
const WHY: &str = "Say why the code is written this way, and which other solutions were considered or set aside.";
const WAYS: &str = "Propose two or three other ways to write these lines that keep the behaviour. Put one sentence of overview in `answer`. For each way give a short `name`, say in `about` what it trades against the current code, and put in `code` the complete replacement for the selected lines, with their indentation. Do not compile or test them.";
const SHAPE: &str = "Keep it short, about 120 words unless the reviewer asks for more: they read it between two lines of code. Write Markdown paragraphs, with backticks around names and fenced blocks for code; no headings and no preamble.";
const IN_THE_USERS_LANGUAGE: &str = "Answer in the language of the user's own earlier messages in this conversation or in the excerpt; the wording of this request does not count. Without any such message, answer in English.";
const IN_THE_REVIEWERS_LANGUAGE: &str = "Answer in the language the reviewer wrote their question in.";
const EXCERPT_OPENS: &str = "<session-excerpt>";
const EXCERPT_CLOSES: &str = "</session-excerpt>";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Knows<'a> {
    TheSession { wrote_the_lines: bool },
    AnExcerpt { told: &'a str, wrote_the_lines: bool },
    TheCodeOnly,
}

fn where_asked(question: &Question) -> String {
    let version = match question.side {
        NoteSide::New => "the new version",
        NoteSide::Old => "the old version",
    };
    let comparison = match question.asked_on() {
        NotedOn::Working { staged: false, .. } => "the uncommitted changes".to_owned(),
        NotedOn::Working { staged: true, .. } => "the staged changes".to_owned(),
        NotedOn::Commit(id) => format!("commit {id}"),
    };
    let lines = if question.to > question.from {
        format!("Lines {}–{}", question.from, question.to)
    } else {
        format!("Line {}", question.from)
    };
    format!("File: {}\n{lines} of {version}, in {comparison}:", question.file)
}

fn first_question(question: &Question) -> &str {
    match question.kind {
        Kind::Explain => EXPLAIN,
        Kind::Why => WHY,
        Kind::Ways => WAYS,
        Kind::Question => question.first_asked(),
    }
}

pub(crate) fn prompt(question: &Question, knows: Knows<'_>) -> String {
    let mut parts = vec![REVIEWER.to_owned()];
    match knows {
        Knows::TheSession { wrote_the_lines: true } => parts.push(FROM_MEMORY.to_owned()),
        Knows::TheSession { wrote_the_lines: false } => parts.push(MAYBE_FROM_MEMORY.to_owned()),
        Knows::AnExcerpt { told, wrote_the_lines } => {
            let doubt = if wrote_the_lines { String::new() } else { format!(" {NOT_SURELY_THEIRS}") };
            parts.push(format!("{FROM_EXCERPT}{doubt}\n{EXCERPT_OPENS}\n{told}\n{EXCERPT_CLOSES}"));
        }
        Knows::TheCodeOnly => parts.push(FROM_CODE.to_owned()),
    }
    parts.push(format!("{}\n```\n{}\n```", where_asked(question), question.code.join("\n")));
    let (asked_now, earlier) = match question.turns.split_last() {
        Some((last, earlier)) => (last.asked.as_str(), earlier),
        None => ("", &[][..]),
    };
    if earlier.is_empty() {
        parts.push(first_question(question).to_owned());
    } else {
        let mut thread = vec!["Earlier in this thread:".to_owned()];
        for (index, turn) in earlier.iter().enumerate() {
            let asked = if index == 0 { first_question(question) } else { turn.asked.as_str() };
            thread.push(format!("The reviewer asked: {asked}"));
            if let Some(answer) = turn.answer() {
                thread.push(format!("You answered: {}", answer.text));
                for way in &answer.ways {
                    thread.push(format!("You proposed “{}”: {}\n```\n{}\n```", way.name, way.about, way.code));
                }
            }
        }
        parts.push(thread.join("\n"));
        parts.push(format!("The reviewer now asks: {asked_now}"));
    }
    let typed = !earlier.is_empty() || question.kind == Kind::Question;
    let language = if typed { IN_THE_REVIEWERS_LANGUAGE } else { IN_THE_USERS_LANGUAGE };
    parts.push(format!("{SHAPE} {language}"));
    parts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::{Knows, prompt};
    use crate::{
        ask::question::{Answer, Asking, Ended, Kind, Origin, Questions},
        review::{NoteSide, NotedOn},
    };

    fn questions(kind: Kind, asked: &str) -> (Questions, String) {
        let mut questions = Questions::default();
        let id = questions.add(
            Asking {
                file: "src/git/patch.rs".to_owned(),
                side: NoteSide::New,
                from: 16,
                to: 18,
                on: NotedOn::Commit("9c1e4a7".to_owned()),
                kind,
                asked: asked.to_owned(),
            },
            vec!["if conflicted {".to_owned(), "}".to_owned()],
        );
        (questions, id)
    }

    #[test]
    fn a_ready_question_carries_its_instruction_the_lines_and_where_they_are() {
        let (questions, id) = questions(Kind::Why, "Why this way?");
        let text = prompt(questions.get(&id).unwrap(), Knows::TheSession { wrote_the_lines: true });
        assert!(text.contains("Lines 16–18 of the new version, in commit 9c1e4a7:"));
        assert!(text.contains("if conflicted {\n}"));
        assert!(text.contains("which other solutions were considered"));
        assert!(text.contains("You wrote these lines earlier"));
        assert!(text.contains("the user's own earlier messages"));
        assert!(!text.contains("Why this way?"));
        let unsure = prompt(questions.get(&id).unwrap(), Knows::TheSession { wrote_the_lines: false });
        assert!(unsure.contains("these exact lines were not found in what you wrote"));
        assert!(!unsure.contains("You wrote these lines earlier"));
    }

    #[test]
    fn an_excerpt_is_fenced_and_a_typed_question_is_passed_as_typed() {
        let (questions, id) = questions(Kind::Question, "Can this fail?");
        let told = "## The user asked\nShow conflicts";
        let text = prompt(questions.get(&id).unwrap(), Knows::AnExcerpt { told, wrote_the_lines: true });
        let unsure = prompt(questions.get(&id).unwrap(), Knows::AnExcerpt { told, wrote_the_lines: false });
        assert!(unsure.contains("may have another author") && !text.contains("may have another author"));
        assert!(text.contains("<session-excerpt>\n## The user asked\nShow conflicts\n</session-excerpt>"));
        assert!(text.contains("Can this fail?"));
        assert!(prompt(questions.get(&id).unwrap(), Knows::TheCodeOnly).contains("not a memory"));
    }

    #[test]
    fn a_follow_up_replays_the_thread_before_it() {
        let (mut questions, id) = questions(Kind::Explain, "Explain");
        questions.end(
            &id,
            Ended::Answered(Answer {
                text: "It stops before the diff.".to_owned(),
                ways: Vec::new(),
                origin: Origin::Code,
            }),
        );
        questions.follow_up(&id, "And for stashes?".to_owned());
        let text = prompt(questions.get(&id).unwrap(), Knows::TheCodeOnly);
        assert!(text.contains("The reviewer asked: Explain what these lines do"));
        assert!(text.contains("You answered: It stops before the diff."));
        assert!(text.contains("The reviewer now asks: And for stashes?"));
        assert!(text.contains("the language the reviewer wrote their question in"));
    }
}
