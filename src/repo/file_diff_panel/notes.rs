use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, Focusable as _, IntoElement as _,
    SharedString, Subscription, WeakEntity, Window,
    component::{
        diff::{Diff, DiffAnnotation, DiffLinePosition, DiffSide},
        menu::PopupMenuItem,
    },
};

use super::{Compared, FileDiffPanel};
use crate::{
    git::{LineSide, Revision, Side},
    repo::{
        hunk_actions::Pressed,
        repository::NoteChange,
        review_note::{NoteAction, NoteEdited, NoteEditor, note_card},
    },
    review::{Draft, NoteSide, NotedOn, Placed, working_revision},
    ui::{counted, handler},
};

const ADD: &str = "Add a note…";
const NEW_NOTE: &str = "new-note";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NoteLines {
    side: NoteSide,
    from: usize,
    to: usize,
}

impl NoteLines {
    fn label(self) -> String {
        match self.to - self.from + 1 {
            1 => ADD.to_owned(),
            lines => format!("Add a note on {}…", counted(lines, "line", "lines")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum WritingOn {
    Lines(NoteLines),
    Note(String),
}

pub(super) struct Writing {
    on: WritingOn,
    file: SharedString,
    noted_on: NotedOn,
    editor: Entity<NoteEditor>,
    _events: Subscription,
}

enum Card {
    Note(Placed),
    Editor(Entity<NoteEditor>),
}

fn note_side(side: LineSide) -> NoteSide {
    match side {
        LineSide::Old => NoteSide::Old,
        LineSide::New => NoteSide::New,
    }
}

fn diff_side(side: NoteSide) -> DiffSide {
    match side {
        NoteSide::Old => DiffSide::Original,
        NoteSide::New => DiffSide::Modified,
    }
}

fn card_id(note: &str) -> ElementId {
    ElementId::from(SharedString::from(format!("note-{note}")))
}

pub(super) fn note_menu_item(panel: WeakEntity<FileDiffPanel>, lines: NoteLines) -> PopupMenuItem {
    PopupMenuItem::new(lines.label()).on_click(move |_, window, cx| {
        let _ = panel.update(cx, |this, cx| this.write_note(WritingOn::Lines(lines), (lines.from, lines.to), "", window, cx));
    })
}

impl FileDiffPanel {
    fn noted(&self, cx: &App) -> Option<(NotedOn, SharedString)> {
        if !self.shows_text() {
            return None;
        }
        match self.compared.as_ref()? {
            Compared::WorkingFile(open) => {
                let worktree = self.repository.read(cx).repo()?.location();
                Some((NotedOn::working(worktree, open.side == Side::Staged), open.path.clone()))
            }
            Compared::CommitFile { id, file, .. } => Some((NotedOn::Commit(id.to_string()), file.path().clone())),
        }
    }

    fn source_of(&self, side: NoteSide) -> Option<Revision> {
        match self.compared.as_ref()? {
            Compared::WorkingFile(open) => Some(working_revision(open.side == Side::Staged, side)),
            Compared::CommitFile { id, baseline, .. } => match side {
                NoteSide::New => Some(Revision::Commit(*id)),
                NoteSide::Old => baseline.commit().map(Revision::Commit),
            },
        }
    }

    fn notes_here(&self, cx: &App) -> Vec<Placed> {
        let Some((noted_on, file)) = self.noted(cx) else {
            return Vec::new();
        };
        self.repository
            .read(cx)
            .notes()
            .iter()
            .filter(|placed| placed.note.file == file.as_ref() && placed.note.is_on(&noted_on))
            .cloned()
            .collect()
    }

    fn written_here(&self, cx: &App) -> Option<&Writing> {
        let (noted_on, file) = self.noted(cx)?;
        self.writing
            .as_ref()
            .filter(|writing| writing.file == file && writing.noted_on == noted_on)
    }

    pub(super) fn lines_to_note(&self, pressed: Option<Pressed>, cx: &App) -> Option<NoteLines> {
        let Pressed::Line(at) = pressed? else {
            return None;
        };
        self.noted(cx)?;
        let side = note_side(at.side);
        let selected = self.diff.read(cx).selected_lines().and_then(|range| {
            let (from, to) = (range.start().min(range.end()), range.start().max(range.end()));
            let covers = range.side() == range.end_side() && range.side() == diff_side(side) && (from..=to).contains(&at.line);
            covers.then_some(NoteLines { side, from, to })
        });
        Some(selected.unwrap_or(NoteLines {
            side,
            from: at.line,
            to: at.line,
        }))
    }

    fn write_note(&mut self, on: WritingOn, lines: (usize, usize), written: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((noted_on, file)) = self.noted(cx) else {
            return;
        };
        let editor = cx.new(|cx| NoteEditor::new(lines, written, window, cx));
        let events = cx.subscribe_in(&editor, window, |this, _, event, window, cx| this.note_edited(event, window, cx));
        let focused = editor.clone();
        window.defer(cx, move |window, cx| focused.update(cx, |editor, cx| editor.focus(window, cx)));
        self.writing = Some(Writing {
            on,
            file,
            noted_on,
            editor,
            _events: events,
        });
        cx.notify();
    }

    fn note_edited(&mut self, edited: &NoteEdited, window: &mut Window, cx: &mut Context<Self>) {
        let Some(writing) = self.writing.take() else {
            return;
        };
        if let NoteEdited::Saved(text) = edited {
            let text = text.clone();
            match writing.on {
                WritingOn::Lines(lines) => {
                    let draft = Draft {
                        file: writing.file.to_string(),
                        side: lines.side,
                        from: lines.from,
                        to: lines.to,
                        on: writing.noted_on,
                        text,
                    };
                    let source = self.source_of(lines.side);
                    self.repository.update(cx, |repository, cx| repository.add_note(draft, source, cx));
                }
                WritingOn::Note(id) => self
                    .repository
                    .update(cx, |repository, cx| repository.change_note(NoteChange::Reword(id, text), cx)),
            }
        }
        window.focus(&self.diff.focus_handle(cx), cx);
        cx.notify();
    }

    fn act_on_note(&mut self, id: &str, action: NoteAction, window: &mut Window, cx: &mut Context<Self>) {
        let change = match action {
            NoteAction::Edit => {
                let placed = self.notes_here(cx).into_iter().find(|placed| placed.note.id == id);
                if let Some(placed) = placed {
                    self.write_note(WritingOn::Note(id.to_owned()), (placed.from, placed.to), &placed.note.text, window, cx);
                }
                return;
            }
            NoteAction::Reopen => NoteChange::Reopen(id.to_owned()),
            NoteAction::Remove => NoteChange::Remove(id.to_owned()),
        };
        self.repository.update(cx, |repository, cx| repository.change_note(change, cx));
    }

    pub(super) fn forget_note_being_written(&mut self) {
        self.writing = None;
        self.revealing = None;
    }

    pub(super) fn with_notes(&self, diff: Diff, cx: &mut Context<Self>) -> Diff {
        let Some(path) = self.diff.read(cx).files().first().map(|file| file.path().clone()) else {
            return diff;
        };
        let writing = self.written_here(cx);
        let at = |side: NoteSide, line: usize| DiffLinePosition::new(path.clone(), diff_side(side), line);
        let mut cards: Vec<(ElementId, DiffLinePosition, Card)> = self
            .notes_here(cx)
            .into_iter()
            .map(|placed| {
                let position = at(placed.note.side, placed.to);
                let card = match writing {
                    Some(Writing { on: WritingOn::Note(id), editor, .. }) if *id == placed.note.id => Card::Editor(editor.clone()),
                    _ => Card::Note(placed.clone()),
                };
                (card_id(&placed.note.id), position, card)
            })
            .collect();
        if let Some(Writing { on: WritingOn::Lines(lines), editor, .. }) = writing {
            cards.push((ElementId::from(NEW_NOTE), at(lines.side, lines.to), Card::Editor(editor.clone())));
        }
        if cards.is_empty() {
            return diff;
        }
        let annotations: Vec<DiffAnnotation> = cards
            .iter()
            .map(|(id, position, _)| DiffAnnotation::line(id.clone(), position.clone()))
            .collect();
        let on_action = handler(cx.listener(|this, (id, action): &(String, NoteAction), window, cx| {
            this.act_on_note(id, *action, window, cx)
        }));
        diff.annotations(annotations).render_annotation(move |annotation, _, cx| {
            match cards.iter().find(|(id, _, _)| id == annotation.id()) {
                Some((_, _, Card::Note(placed))) => note_card(placed, on_action.clone(), cx),
                Some((_, _, Card::Editor(editor))) => editor.clone().into_any_element(),
                None => gpui_kit::div().into_any_element(),
            }
        })
    }

    pub(crate) fn reveal_note(&mut self, id: &str, cx: &mut Context<Self>) {
        self.revealing = Some(id.to_owned());
        self.reveal_pending_note(cx);
    }

    pub(super) fn reveal_pending_note(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.revealing.as_deref() else {
            return;
        };
        let Some(path) = self.diff.read(cx).files().first().map(|file| file.path().clone()) else {
            return;
        };
        let Some(placed) = self.notes_here(cx).into_iter().find(|placed| placed.note.id == id) else {
            return;
        };
        self.revealing = None;
        let position = DiffLinePosition::new(path, diff_side(placed.note.side), placed.to);
        self.diff.update(cx, |state, cx| state.scroll_to_line(position, cx));
    }
}
