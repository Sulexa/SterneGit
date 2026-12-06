use super::place::Placed;

const TITLE: &str = "# Review notes";
const FENCE: &str = "```";

pub(crate) fn as_markdown(notes: &[Placed]) -> String {
    let mut text = String::from(TITLE);
    for placed in notes {
        text.push_str("\n\n");
        text.push_str(&section(placed));
    }
    text.push('\n');
    text
}

fn section(placed: &Placed) -> String {
    let note = &placed.note;
    let lines = if placed.to > placed.from {
        format!("lines {}-{}", placed.from, placed.to)
    } else {
        format!("line {}", placed.from)
    };
    let on = match note.commit() {
        Some(commit) => format!("commit {commit}"),
        None if note.is_staged() => "staged".to_owned(),
        None => "uncommitted".to_owned(),
    };
    let mut text = format!("## {}, {lines} ({on})", note.file);
    if !note.code.is_empty() {
        text.push_str(&format!("\n\n{FENCE}\n{}\n{FENCE}", note.code.join("\n")));
    }
    text.push_str("\n\n");
    text.push_str(note.text.trim());
    if let Some(reply) = note.reply.as_deref().filter(|reply| !reply.trim().is_empty()) {
        text.push_str("\n\nEarlier reply: ");
        text.push_str(reply.trim());
    }
    text
}

#[cfg(test)]
mod tests {
    use super::as_markdown;
    use crate::review::{Notes, Placed};

    #[test]
    fn each_note_names_its_file_lines_and_code_before_the_remark() {
        let notes: Notes = serde_json::from_str(
            r#"{ "notes": [
                { "id": "n1", "file": "src/a.rs", "side": "new", "from": 16, "to": 18, "on": "uncommitted",
                  "worktree": "E:/game", "code": ["if x {", "}"], "text": "Move this.\n" },
                { "id": "n2", "file": "src/b.rs", "side": "new", "from": 3, "to": 3, "on": "9c1e4a7",
                  "text": "Rename.", "reply": "Done." }
            ] }"#,
        )
        .unwrap();
        let placed: Vec<Placed> = notes.iter().cloned().map(Placed::as_written).collect();
        assert_eq!(
            as_markdown(&placed),
            "# Review notes\n\n## src/a.rs, lines 16-18 (uncommitted)\n\n```\nif x {\n}\n```\n\nMove this.\n\n## src/b.rs, line 3 (commit 9c1e4a7)\n\nRename.\n\nEarlier reply: Done.\n"
        );
    }
}
