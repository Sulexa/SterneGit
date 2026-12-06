---
description: Handle the open review notes SterneGit saved for this repository, then answer each one
---

The reviewer wrote notes on lines of this repository in SterneGit. Handle every open note, then mark it handled with a short reply. SterneGit shows your reply under the note, and the reviewer closes or reopens it.

## Find the notes

1. Run `git rev-parse --git-common-dir`. The notes are in `sternegit/review-notes.json` inside that folder.
2. Run `git rev-parse --show-toplevel`. That is this working folder.
3. If the file is missing, or holds no note for you, say so and stop.

A note is for you when its `state` is `open` and either its `worktree` is this working folder or it has no `worktree`.

## Read a note

| Field | Meaning |
| --- | --- |
| `file` | Path from the top of the repository |
| `on` | `uncommitted`: the working file. `staged`: the staged version. Anything else: the id of the commit the note was written on |
| `side` | `new`: the version after the change. `old`: the version before it |
| `from`, `to` | The lines the note covers, as they were numbered when it was written |
| `code` | Those lines as they were. Find the place by this text, because line numbers move |
| `text` | What the reviewer asks |
| `reply` | Your earlier answer, when the reviewer reopened the note: it was not enough |

## Handle it

- Make the change in the working files.
- A note on a commit or on the `old` side still asks for a change to the current code, unless it only asks a question.
- When the note asks a question, or you think the change is wrong, change nothing and say why in the reply.
- When the remark does not fit the lines it is on, or reads two ways, do not guess: change nothing and ask in the reply.

## Answer it

After each note, read the notes file again, because SterneGit writes to it too. Then edit only that note:

- set `"state"` to `"handled"`;
- set `"reply"` to one or two sentences: what you changed and where, or why you changed nothing.

Keep the file valid JSON. Do not delete notes, reorder them, change their other fields, or touch notes of another working folder.

End with one line per note: its file, and what you did.
