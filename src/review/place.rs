use super::note::Note;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    pub(crate) note: Note,
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) lines_changed: bool,
}

impl Placed {
    pub(crate) fn as_written(note: Note) -> Self {
        Self {
            from: note.from,
            to: note.to,
            lines_changed: false,
            note,
        }
    }

    pub(crate) fn in_text(note: Note, text: Option<&str>) -> Self {
        let now = Followed::in_text(&note.code, (note.from, note.to), text);
        Self {
            from: now.from,
            to: now.to,
            lines_changed: now.lines_changed,
            note,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Followed {
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) lines_changed: bool,
}

impl Followed {
    pub(crate) fn as_written((from, to): (usize, usize)) -> Self {
        Self {
            from,
            to,
            lines_changed: false,
        }
    }

    pub(crate) fn in_text(code: &[String], written: (usize, usize), text: Option<&str>) -> Self {
        if code.is_empty() {
            return Self::as_written(written);
        }
        let (from, to) = written;
        let lines: Vec<&str> = text.map(|text| text.lines().collect()).unwrap_or_default();
        if let Some(start) = where_the_code_is(&lines, code, from.saturating_sub(1)) {
            return Self {
                from: start + 1,
                to: start + code.len(),
                lines_changed: false,
            };
        }
        let last = lines.len().max(1);
        Self {
            from: from.clamp(1, last),
            to: to.clamp(1, last),
            lines_changed: true,
        }
    }
}

fn where_the_code_is(lines: &[&str], code: &[String], written_at: usize) -> Option<usize> {
    if code.len() > lines.len() {
        return None;
    }
    let mut copies = (0..=lines.len() - code.len()).filter(|&start| holds(&lines[start..start + code.len()], code));
    let first = copies.next()?;
    let others: Vec<usize> = copies.collect();
    if first == written_at || others.contains(&written_at) {
        return Some(written_at);
    }
    others.is_empty().then_some(first)
}

fn holds(lines: &[&str], code: &[String]) -> bool {
    lines
        .iter()
        .zip(code)
        .all(|(line, noted)| line.trim_end_matches('\r') == noted.trim_end_matches('\r'))
}

pub(crate) fn code_of(text: &str, from: usize, to: usize) -> Vec<String> {
    text.lines()
        .skip(from.saturating_sub(1))
        .take(to.saturating_sub(from) + 1)
        .map(|line| line.trim_end_matches('\r').to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Placed, code_of};
    use crate::review::note::{Draft, Note, NoteSide, NotedOn, Notes};

    const FILE: &str = "one\ntwo\nthree\nfour\nfive\n";

    fn note(from: usize, to: usize, code: &[&str]) -> Note {
        let mut notes = Notes::default();
        notes.add(
            Draft {
                file: "a.rs".to_owned(),
                side: NoteSide::New,
                from,
                to,
                on: NotedOn::Commit("9c1e4a7".to_owned()),
                text: "x".to_owned(),
            },
            code.iter().map(|line| (*line).to_owned()).collect(),
        );
        notes.iter().next().unwrap().clone()
    }

    fn place(from: usize, to: usize, code: &[&str], text: Option<&str>) -> (usize, usize, bool) {
        let placed = Placed::in_text(note(from, to, code), text);
        (placed.from, placed.to, placed.lines_changed)
    }

    #[test]
    fn the_code_of_a_note_is_its_lines_without_line_endings() {
        assert_eq!(code_of("one\r\ntwo\r\nthree\r\n", 2, 3), ["two", "three"]);
        assert_eq!(code_of(FILE, 5, 9), ["five"]);
    }

    #[test]
    fn a_note_stays_on_lines_that_did_not_move() {
        assert_eq!(place(2, 3, &["two", "three"], Some(FILE)), (2, 3, false));
    }

    #[test]
    fn a_note_follows_its_lines_when_they_move() {
        assert_eq!(place(2, 3, &["four", "five"], Some(FILE)), (4, 5, false));
        assert_eq!(place(2, 2, &["two"], Some("zero\r\none\r\ntwo\r\n")), (3, 3, false));
    }

    #[test]
    fn a_note_does_not_hop_to_another_copy_of_its_lines() {
        let text = "x\nsame\ny\ny\ny\nsame\n";
        assert_eq!(place(2, 2, &["same"], Some(text)), (2, 2, false));
        assert_eq!(place(6, 6, &["same"], Some(text)), (6, 6, false));
        assert_eq!(place(5, 5, &["same"], Some(text)), (5, 5, true));
    }

    #[test]
    fn a_note_whose_lines_are_gone_says_so_and_stays_inside_the_file() {
        assert_eq!(place(2, 3, &["two", "3"], Some(FILE)), (2, 3, true));
        assert_eq!(place(8, 9, &["eight", "nine"], Some(FILE)), (5, 5, true));
        assert_eq!(place(2, 3, &["two", "three"], None), (1, 1, true));
    }

    #[test]
    fn a_note_without_recorded_code_stays_where_it_was_written() {
        assert_eq!(place(40, 41, &[], Some(FILE)), (40, 41, false));
    }
}
