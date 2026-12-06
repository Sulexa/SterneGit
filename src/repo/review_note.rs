use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Enter, Escape, InputEvent, Textarea, TextareaState},
        v_flex,
    },
    div,
    px,
};

use crate::{
    actions::CloseDiff,
    review::{NoteState, Placed},
    ui::{Handler, Look as _},
};

const EDITOR_ROWS: usize = 3;
const FOLLOW_UP_ROWS: usize = 2;
const WIDEST: f32 = 760.;
const PLACEHOLDER: &str = "What should change here?";
const KEYS: &str = "Ctrl+Enter saves · Esc cancels";
const SAVE: &str = "Save note";
const CANCEL: &str = "Cancel";
const EDIT: &str = "Edit";
const REMOVE: &str = "Delete this note";
const REOPEN: &str = "Reopen";
const REOPEN_TOOLTIP: &str = "Not good enough: the note is open again, with the reply kept under it";
const CLOSE: &str = "Close note";
const CLOSE_TOOLTIP: &str = "The change answers the note: it leaves the comparison and the list";
const REPLY: &str = "Reply";
const WRITTEN_ON: &str = "Written on";
pub(crate) const HANDLED: &str = "Handled";
pub(crate) const LINES_CHANGED: &str = "Lines changed";

pub(crate) fn lines_label(from: usize, to: usize) -> String {
    if to > from {
        format!("Lines {from}–{to}")
    } else {
        format!("Line {from}")
    }
}

pub(crate) fn state_label(placed: &Placed) -> Option<&'static str> {
    match placed.note.state {
        NoteState::Handled => Some(HANDLED),
        NoteState::Open if placed.lines_changed => Some(LINES_CHANGED),
        NoteState::Open => None,
    }
}

pub(crate) fn state_chip(label: &'static str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let color = if label == HANDLED { theme.green } else { theme.yellow };
    div()
        .flex_none()
        .px_1()
        .border_1()
        .border_color(color.opacity(0.45))
        .rounded_sm()
        .text_color(color)
        .text_size(px(10.))
        .line_height(px(14.))
        .font_semibold()
        .child(label)
        .into_any_element()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoteAction {
    Edit,
    Reopen,
    Remove,
}

pub(crate) enum NoteEdited {
    Saved(String),
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Wording {
    placeholder: &'static str,
    keys: &'static str,
    save: &'static str,
    icon: IconName,
    rows: usize,
    framed: bool,
}

impl Wording {
    pub(crate) const NOTE: Self = Self {
        placeholder: PLACEHOLDER,
        keys: KEYS,
        save: SAVE,
        icon: IconName::MessageSquare,
        rows: EDITOR_ROWS,
        framed: true,
    };
    pub(crate) const QUESTION: Self = Self {
        placeholder: "What do you want to know about these lines?",
        keys: "Ctrl+Enter asks · Esc cancels",
        save: "Ask",
        icon: IconName::MessageCircleQuestionMark,
        rows: EDITOR_ROWS,
        framed: true,
    };
    pub(crate) const FOLLOW_UP: Self = Self {
        placeholder: "Ask a follow-up…",
        rows: FOLLOW_UP_ROWS,
        framed: false,
        ..Self::QUESTION
    };
}

pub(crate) struct NoteEditor {
    wording: Wording,
    lines: (usize, usize),
    text: Entity<TextareaState>,
    _subscription: Subscription,
}

impl EventEmitter<NoteEdited> for NoteEditor {}

impl NoteEditor {
    pub(crate) fn new(wording: Wording, lines: (usize, usize), written: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| {
            let mut state = TextareaState::new(window, cx).placeholder(wording.placeholder).rows(wording.rows);
            state.set_value(written.to_owned(), window, cx);
            state
        });
        let subscription = cx.subscribe(&text, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify()
            }
        });
        Self {
            wording,
            lines,
            text,
            _subscription: subscription,
        }
    }

    pub(crate) fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.text.update(cx, |state, cx| state.focus(window, cx));
    }

    fn written(&self, cx: &Context<Self>) -> Option<String> {
        let text = self.text.read(cx).value();
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.written(cx) {
            cx.emit(NoteEdited::Saved(text));
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(NoteEdited::Cancelled);
    }
}

impl Render for NoteEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.written(cx).is_some();
        let theme = cx.theme();
        let (muted, ring, border) = (theme.muted_foreground, theme.ring, theme.border);
        let (from, to) = self.lines;
        let wording = self.wording;
        let frame = if wording.framed {
            card(ring, cx).child(head(wording.icon, from, to, muted))
        } else {
            v_flex().pt_2().border_t_1().border_color(border)
        };
        frame
            .capture_action(cx.listener(|this, enter: &Enter, _, cx| {
                if enter.secondary {
                    cx.stop_propagation();
                    this.save(cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                cx.stop_propagation();
                this.cancel(cx);
            }))
            .capture_action(cx.listener(|this, _: &CloseDiff, _, cx| {
                cx.stop_propagation();
                this.cancel(cx);
            }))
            .child(div().px_2p5().pb_2().child(Textarea::new(&self.text)))
            .child(
                h_flex()
                    .gap_2()
                    .px_2p5()
                    .pb_2()
                    .child(div().flex_1().xs_text().text_color(muted).child(wording.keys))
                    .child(
                        Button::new("cancel-note")
                            .ghost()
                            .small()
                            .label(CANCEL)
                            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                    )
                    .child(
                        Button::new("save-note")
                            .primary()
                            .small()
                            .label(wording.save)
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    ),
            )
    }
}

pub(crate) fn card(border: Hsla, cx: &App) -> gpui_kit::Div {
    let theme = cx.theme();
    v_flex()
        .max_w(px(WIDEST))
        .border_1()
        .border_color(border)
        .rounded_md()
        .bg(theme.popover)
        .font_family(theme.font_family.clone())
        .text_color(theme.foreground)
        .sm_text()
}

fn head(icon: IconName, from: usize, to: usize, muted: Hsla) -> gpui_kit::Div {
    h_flex()
        .gap_2()
        .min_h(px(30.))
        .pl_2p5()
        .pr_1()
        .text_color(muted)
        .child(Icon::new(icon).small())
        .child(div().flex_none().xs_text().child(lines_label(from, to)))
}

pub(crate) fn note_card(placed: &Placed, on_action: Handler<(String, NoteAction)>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, border, input, well, mono) = (
        theme.muted_foreground,
        theme.border,
        theme.input,
        theme.secondary,
        theme.mono_font_family.clone(),
    );
    let note = &placed.note;
    let act = |action: NoteAction| {
        let (id, on_action) = (note.id.clone(), on_action.clone());
        move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| on_action(&(id.clone(), action), window, cx)
    };
    let id = SharedString::from(note.id.clone());
    let buttons = match note.state {
        NoteState::Handled => h_flex()
            .gap_1()
            .child(
                Button::new(SharedString::from(format!("reopen-note-{id}")))
                    .ghost()
                    .xsmall()
                    .label(REOPEN)
                    .tooltip(REOPEN_TOOLTIP)
                    .on_click(act(NoteAction::Reopen)),
            )
            .child(
                Button::new(SharedString::from(format!("close-note-{id}")))
                    .xsmall()
                    .icon(IconName::Check)
                    .label(CLOSE)
                    .tooltip(CLOSE_TOOLTIP)
                    .on_click(act(NoteAction::Remove)),
            ),
        NoteState::Open => h_flex()
            .gap_1()
            .child(
                Button::new(SharedString::from(format!("edit-note-{id}")))
                    .ghost()
                    .xsmall()
                    .label(EDIT)
                    .on_click(act(NoteAction::Edit)),
            )
            .child(
                Button::new(SharedString::from(format!("remove-note-{id}")))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Trash)
                    .tooltip(REMOVE)
                    .on_click(act(NoteAction::Remove)),
            ),
    };
    let was = (placed.lines_changed && !note.code.is_empty()).then(|| {
        v_flex()
            .gap_0p5()
            .mx_2p5()
            .mb_2()
            .px_2()
            .py_1p5()
            .rounded_sm()
            .bg(well)
            .child(div().xs_text().text_color(muted).child(WRITTEN_ON))
            .child(
                v_flex()
                    .font_family(mono)
                    .xs_text()
                    .text_color(muted)
                    .overflow_hidden()
                    .children(note.code.iter().map(|line| div().whitespace_nowrap().child(SharedString::from(line.clone())))),
            )
    });
    let reply = note.reply.as_ref().filter(|reply| !reply.trim().is_empty()).map(|reply| {
        v_flex()
            .gap_0p5()
            .px_2p5()
            .pt_2()
            .pb_2p5()
            .border_t_1()
            .border_color(border)
            .bg(well.opacity(0.7))
            .rounded_b_md()
            .child(div().xs_text().text_color(muted).child(REPLY))
            .child(div().child(SharedString::from(reply.trim().to_owned())))
    });
    card(input, cx)
        .child(
            head(IconName::MessageSquare, placed.from, placed.to, muted)
                .children(state_label(placed).map(|label| state_chip(label, cx)))
                .child(div().flex_1())
                .child(buttons),
        )
        .children(was)
        .child(div().px_2p5().pb_2p5().child(SharedString::from(note.text.clone())))
        .children(reply)
        .into_any_element()
}
