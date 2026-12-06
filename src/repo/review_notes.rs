use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _,
    assets::IconName,
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        tooltip::Tooltip,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    agent_answer::{STATE_ASKING, STATE_FAILED, asked_label, state_of},
    review_note::{state_chip, state_label},
};
use crate::{
    ask::Asked,
    review::{NoteState, Placed},
    ui::{Handler, Look as _, SectionHeader, counted, file_name, list_row, nodding_logo, side_tag, thousands},
};

const TITLE: &str = "Review notes";
const COPY: &str = "Copy";
const COPY_TOOLTIP: &str = "Copy the open notes as Markdown";
const COMMAND: &str = "/review-notes";
const HINT_BEFORE: &str = "Type";
const HINT_AFTER: &str = "in your agent session: it reads the open notes, makes the changes and answers each one.";
const UNCOMMITTED: &str = "Uncommitted";
const STAGED: &str = "Staged";
const UNREADABLE: &str = "The notes file can't be read, so notes can't be saved";
const TALLEST: f32 = 0.34;
const SHORT_ID_LENGTH: usize = 7;

pub(crate) fn note_count(id: impl Into<ElementId>, count: usize, cx: &App) -> AnyElement {
    let tooltip = SharedString::from(format!("{} in this file", counted(count, "review note", "review notes")));
    h_flex()
        .id(id)
        .flex_none()
        .gap_0p5()
        .text_size(px(11.))
        .line_height(px(14.))
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(Icon::new(IconName::MessageSquare).xsmall())
        .child(SharedString::from(thousands(count)))
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .into_any_element()
}

fn noted_on(placed: &Placed) -> String {
    match placed.note.commit() {
        Some(commit) => commit.chars().take(SHORT_ID_LENGTH).collect(),
        None if placed.note.is_staged() => STAGED.to_owned(),
        None => UNCOMMITTED.to_owned(),
    }
}

fn asked_on(asked: &Asked) -> String {
    match asked.question.commit() {
        Some(commit) => commit.chars().take(SHORT_ID_LENGTH).collect(),
        None if asked.question.is_staged() => STAGED.to_owned(),
        None => UNCOMMITTED.to_owned(),
    }
}

fn question_state_chip(label: &'static str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let color = if label == STATE_FAILED { theme.red } else { theme.muted_foreground };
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

fn waiting(handled: usize) -> String {
    format!("{handled} handled, waiting for you")
}

pub(crate) struct Questions<'a> {
    pub(crate) asked: &'a [Asked],
    pub(crate) is_answering: &'a dyn Fn(&str) -> bool,
}

pub(crate) fn review_notes(
    notes: &[Placed],
    questions: Questions<'_>,
    problem: Option<&SharedString>,
    on_open: Handler<String>,
    on_copy: Handler<()>,
    cx: &App,
) -> Option<AnyElement> {
    if notes.is_empty() && questions.asked.is_empty() && problem.is_none() {
        return None;
    }
    let theme = cx.theme();
    let (muted, border, well, foreground, red, mono) = (
        theme.muted_foreground,
        theme.border,
        theme.secondary,
        theme.foreground,
        theme.red,
        theme.mono_font_family.clone(),
    );
    let handled = notes.iter().filter(|placed| placed.note.state == NoteState::Handled).count();
    let copy = Button::new("copy-review-notes")
        .ghost()
        .xsmall()
        .icon(IconName::Copy)
        .label(COPY)
        .tooltip(COPY_TOOLTIP)
        .on_click(move |_, window, cx| on_copy(&(), window, cx));
    let action = h_flex()
        .flex_none()
        .gap_2()
        .when(handled > 0, |this| {
            this.child(div().flex_none().xs_text().text_color(muted).child(waiting(handled)))
        })
        .child(copy);
    let rows = notes.iter().map(|placed| {
        let note = &placed.note;
        let id = note.id.clone();
        let on_open = on_open.clone();
        let icon = match note.state {
            NoteState::Handled => IconName::Check,
            NoteState::Open => IconName::MessageSquare,
        };
        let place = format!("{}:{}", file_name(&note.file), placed.from);
        list_row(SharedString::from(format!("review-note-{id}")), false)
            .pl_3()
            .pr_3()
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .child(Icon::new(icon).small().text_color(muted))
                    .child(div().flex_1().min_w_0().truncate().sm_text().child(SharedString::from(note.text.replace('\n', " "))))
                    .children(state_label(placed).map(|label| state_chip(label, cx)))
                    .child(
                        div()
                            .flex_none()
                            .font_family(mono.clone())
                            .xs_text()
                            .text_color(muted)
                            .child(SharedString::from(place)),
                    )
                    .child(side_tag(
                        SharedString::from(format!("review-note-on-{id}")),
                        &noted_on(placed),
                        SharedString::from(note.file.clone()),
                        cx,
                    )),
            )
            .on_click(move |_, window, cx| on_open(&id, window, cx))
    });
    let question_rows = questions.asked.iter().map(|asked| {
        let question = &asked.question;
        let id = question.id.clone();
        let on_open = on_open.clone();
        let state = state_of(asked, (questions.is_answering)(&id));
        let place = format!("{}:{}", file_name(&question.file), asked.from);
        list_row(SharedString::from(format!("question-{id}")), false)
            .pl_3()
            .pr_3()
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .map(|this| {
                        if state == STATE_ASKING {
                            this.child(nodding_logo())
                        } else {
                            this.child(Icon::new(IconName::MessageCircleQuestionMark).small().text_color(muted))
                        }
                    })
                    .child(div().flex_1().min_w_0().truncate().sm_text().child(asked_label(asked)))
                    .child(question_state_chip(state, cx))
                    .child(
                        div()
                            .flex_none()
                            .font_family(mono.clone())
                            .xs_text()
                            .text_color(muted)
                            .child(SharedString::from(place)),
                    )
                    .child(side_tag(
                        SharedString::from(format!("question-on-{id}")),
                        &asked_on(asked),
                        SharedString::from(question.file.clone()),
                        cx,
                    )),
            )
            .on_click(move |_, window, cx| on_open(&id, window, cx))
    });
    let hint = h_flex()
        .flex_none()
        .items_start()
        .gap_1()
        .px_3()
        .pt_1p5()
        .pb_2()
        .xs_text()
        .text_color(muted)
        .child(div().flex_none().child(HINT_BEFORE))
        .child(
            div()
                .flex_none()
                .px_1()
                .rounded_sm()
                .bg(well)
                .font_family(mono.clone())
                .text_color(foreground)
                .child(COMMAND),
        )
        .child(div().flex_1().min_w_0().child(HINT_AFTER));
    Some(
        v_flex()
            .flex_none()
            .max_h(gpui_kit::relative(TALLEST))
            .border_t_1()
            .border_color(border)
            .child(SectionHeader::new(format!("{TITLE} ({})", thousands(notes.len() + questions.asked.len()))).action(action))
            .when_some(problem, |this, problem| {
                this.child(
                    v_flex()
                        .px_3()
                        .pb_2()
                        .xs_text()
                        .text_color(red)
                        .child(UNREADABLE)
                        .child(div().text_color(muted).child(problem.clone())),
                )
            })
            .child(
                v_flex()
                    .id("review-notes-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .children(question_rows),
            )
            .when(!notes.is_empty(), |this| this.child(hint))
            .into_any_element(),
    )
}
