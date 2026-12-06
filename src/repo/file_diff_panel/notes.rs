use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, Focusable as _, IntoElement as _,
    SharedString, Subscription, WeakEntity, Window,
    component::{
        diff::{Diff, DiffAnnotation, DiffLinePosition, DiffSide},
        menu::{PopupMenu, PopupMenuItem},
    },
};

use super::{Compared, FileDiffPanel};
use crate::{
    app::agent::agent_is_ready,
    ask::{Asked, Asking, Kind},
    git::{LineSide, Revision, Side},
    repo::{
        agent_answer::{ASK_A_QUESTION, ASK_THE_AGENT, AskAction, READY_QUESTIONS, ShownAnswer, answer_card, kind_label},
        hunk_actions::Pressed,
        repository::{NoteChange, QuestionChange},
        review_note::{NoteAction, NoteEdited, NoteEditor, Wording, note_card},
    },
    review::{Draft, NoteSide, NotedOn, Placed, working_revision},
    ui::{counted, handler},
};

const ADD: &str = "Add a note…";
const NEW_NOTE: &str = "new-note";
const NEW_QUESTION: &str = "new-question";
const FIRST_PROPOSAL: usize = 1;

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
    Question(NoteLines),
    FollowUp(String),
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
    Answer {
        asked: Asked,
        answering: bool,
        way: usize,
        follow_up: Option<Entity<NoteEditor>>,
    },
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

fn answer_id(question: &str) -> ElementId {
    ElementId::from(SharedString::from(format!("answer-{question}")))
}

fn note_menu_item(panel: WeakEntity<FileDiffPanel>, lines: NoteLines) -> PopupMenuItem {
    PopupMenuItem::new(lines.label()).on_click(move |_, window, cx| {
        let _ = panel.update(cx, |this, cx| {
            this.write_note(WritingOn::Lines(lines), Wording::NOTE, (lines.from, lines.to), "", window, cx)
        });
    })
}

fn ready_question_item(panel: WeakEntity<FileDiffPanel>, lines: NoteLines, kind: Kind) -> PopupMenuItem {
    PopupMenuItem::new(kind_label(kind)).on_click(move |_, _, cx| {
        let _ = panel.update(cx, |this, cx| this.ask_about(lines, kind, kind_label(kind).to_owned(), cx));
    })
}

fn typed_question_item(panel: WeakEntity<FileDiffPanel>, lines: NoteLines) -> PopupMenuItem {
    PopupMenuItem::new(ASK_A_QUESTION).on_click(move |_, window, cx| {
        let _ = panel.update(cx, |this, cx| {
            this.write_note(WritingOn::Question(lines), Wording::QUESTION, (lines.from, lines.to), "", window, cx)
        });
    })
}

pub(super) fn note_menu(
    menu: PopupMenu,
    panel: WeakEntity<FileDiffPanel>,
    lines: NoteLines,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let menu = menu.item(note_menu_item(panel.clone(), lines));
    if !agent_is_ready(cx) {
        return menu;
    }
    menu.submenu(ASK_THE_AGENT, window, cx, move |submenu, _, _| {
        READY_QUESTIONS
            .into_iter()
            .fold(submenu, |submenu, kind| submenu.item(ready_question_item(panel.clone(), lines, kind)))
            .separator()
            .item(typed_question_item(panel.clone(), lines))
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

    fn questions_here(&self, cx: &App) -> Vec<Asked> {
        let Some((asked_on, file)) = self.noted(cx) else {
            return Vec::new();
        };
        self.repository
            .read(cx)
            .questions()
            .iter()
            .filter(|asked| asked.question.file == file.as_ref() && asked.question.asked_on().is_same_comparison(&asked_on))
            .cloned()
            .collect()
    }

    fn ask_about(&mut self, lines: NoteLines, kind: Kind, asked: String, cx: &mut Context<Self>) {
        let Some((on, file)) = self.noted(cx) else {
            return;
        };
        let asking = Asking {
            file: file.to_string(),
            side: lines.side,
            from: lines.from,
            to: lines.to,
            on,
            kind,
            asked,
        };
        let source = self.source_of(lines.side);
        self.repository.update(cx, |repository, cx| repository.ask(asking, source, cx));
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

    fn write_note(
        &mut self,
        on: WritingOn,
        wording: Wording,
        lines: (usize, usize),
        written: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((noted_on, file)) = self.noted(cx) else {
            return;
        };
        let editor = cx.new(|cx| NoteEditor::new(wording, lines, written, window, cx));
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
                WritingOn::Question(lines) => self.ask_about(lines, Kind::Question, text, cx),
                WritingOn::FollowUp(id) => self
                    .repository
                    .update(cx, |repository, cx| repository.change_question(QuestionChange::FollowUp(id, text), cx)),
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
                    self.write_note(
                        WritingOn::Note(id.to_owned()),
                        Wording::NOTE,
                        (placed.from, placed.to),
                        &placed.note.text,
                        window,
                        cx,
                    );
                }
                return;
            }
            NoteAction::Reopen => NoteChange::Reopen(id.to_owned()),
            NoteAction::Remove => NoteChange::Remove(id.to_owned()),
        };
        self.repository.update(cx, |repository, cx| repository.change_note(change, cx));
    }

    fn act_on_answer(&mut self, id: &str, action: AskAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asked) = self.questions_here(cx).into_iter().find(|asked| asked.question.id == id) else {
            return;
        };
        let change = match action {
            AskAction::Stop => QuestionChange::Stop(id.to_owned()),
            AskAction::AskAgain(reach) => QuestionChange::AskAgain(id.to_owned(), reach),
            AskAction::Remove => QuestionChange::Remove(id.to_owned()),
            AskAction::FollowUp => {
                self.write_note(WritingOn::FollowUp(id.to_owned()), Wording::FOLLOW_UP, (asked.from, asked.to), "", window, cx);
                return;
            }
            AskAction::ShowWay(way) => {
                self.ways_shown.insert(id.to_owned(), way);
                cx.notify();
                return;
            }
            AskAction::RequestWay(way) => {
                self.request_way(&asked, way, cx);
                return;
            }
        };
        self.repository.update(cx, |repository, cx| repository.change_question(change, cx));
    }

    fn request_way(&mut self, asked: &Asked, way: usize, cx: &mut Context<Self>) {
        let proposed = asked.question.turns.iter().rev().filter_map(|turn| turn.answer()).find_map(|answer| answer.ways.get(way));
        let (Some(way), Some((on, file))) = (proposed, self.noted(cx)) else {
            return;
        };
        let draft = Draft {
            file: file.to_string(),
            side: asked.question.side,
            from: asked.from,
            to: asked.to,
            on,
            text: format!("Rewrite these lines this way ({}):\n{}", way.name, way.code),
        };
        let source = self.source_of(asked.question.side);
        self.repository.update(cx, |repository, cx| repository.add_note(draft, source, cx));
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
        match writing {
            Some(Writing { on: WritingOn::Lines(lines), editor, .. }) => {
                cards.push((ElementId::from(NEW_NOTE), at(lines.side, lines.to), Card::Editor(editor.clone())));
            }
            Some(Writing { on: WritingOn::Question(lines), editor, .. }) => {
                cards.push((ElementId::from(NEW_QUESTION), at(lines.side, lines.to), Card::Editor(editor.clone())));
            }
            _ => {}
        }
        let repository = self.repository.read(cx);
        for asked in self.questions_here(cx) {
            let id = asked.question.id.clone();
            let follow_up = match writing {
                Some(Writing { on: WritingOn::FollowUp(on), editor, .. }) if *on == id => Some(editor.clone()),
                _ => None,
            };
            let card = Card::Answer {
                answering: repository.is_answering(&id),
                way: self.ways_shown.get(&id).copied().unwrap_or(FIRST_PROPOSAL),
                follow_up,
                asked: asked.clone(),
            };
            cards.push((answer_id(&id), at(asked.question.side, asked.to), card));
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
        let on_answer = handler(cx.listener(|this, (id, action): &(String, AskAction), window, cx| {
            this.act_on_answer(id, *action, window, cx)
        }));
        diff.annotations(annotations).render_annotation(move |annotation, _, cx| {
            match cards.iter().find(|(id, _, _)| id == annotation.id()) {
                Some((_, _, Card::Note(placed))) => note_card(placed, on_action.clone(), cx),
                Some((_, _, Card::Editor(editor))) => editor.clone().into_any_element(),
                Some((_, _, Card::Answer { asked, answering, way, follow_up })) => answer_card(
                    ShownAnswer {
                        asked,
                        answering: *answering,
                        way: *way,
                        follow_up: follow_up.clone(),
                    },
                    on_answer.clone(),
                    cx,
                ),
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
        let noted = self.notes_here(cx).into_iter().find(|placed| placed.note.id == id).map(|placed| (placed.note.side, placed.to));
        let asked = || self.questions_here(cx).into_iter().find(|asked| asked.question.id == id).map(|asked| (asked.question.side, asked.to));
        let Some((side, line)) = noted.or_else(asked) else {
            return;
        };
        self.revealing = None;
        let position = DiffLinePosition::new(path, diff_side(side), line);
        self.diff.update(cx, |state, cx| state.scroll_to_line(position, cx));
    }
}
