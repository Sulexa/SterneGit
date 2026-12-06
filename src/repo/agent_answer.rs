use gpui_kit::{
    AnyElement, App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
    assets::IconName as AppIcon,
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        text::TextView,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::review_note::{LINES_CHANGED, NoteEditor, card, lines_label, state_chip};
use crate::{
    ask::{Answer, Asked, Ended, Kind, Origin, Reach, Turn},
    ui::{Handler, Look as _, nodding_logo},
};

pub(crate) const ASK_THE_AGENT: &str = "Ask the agent";
pub(crate) const ASK_A_QUESTION: &str = "Ask a question…";
const EXPLAIN: &str = "Explain";
const WHY: &str = "Why this way?";
const WAYS: &str = "Other ways to write it";
const FOLLOW_UP: &str = "Ask a follow-up…";
const CANCEL: &str = "Cancel";
const TRY_AGAIN: &str = "Try again";
const REMOVE: &str = "Delete this answer";
const YOU: &str = "You";
const CURRENT: &str = "Current";
const REQUEST: &str = "Ask for this one";
const REQUEST_TOOLTIP: &str = "Adds a review note on these lines that asks the agent to rewrite them this way";
const UNTESTED: &str = "Written for this answer: not compiled, not tested.";
const ASKING: &str = "Asking the agent…";
const STOPPED: &str = "SterneGit closed before the answer came.";
const FROM_CODE: &str = "No session found for these lines: answered from the code alone, so the reasons are a guess.";
const WHOLE_SESSION: &str = "Ask the whole session";
const WHOLE_SESSION_TOOLTIP: &str = "Asks a copy of the session instead: it holds only a summary of the time it wrote these lines";
pub(crate) const STATE_ASKING: &str = "Asking";
pub(crate) const STATE_ANSWERED: &str = "Answered";
pub(crate) const STATE_FAILED: &str = "Failed";
const DELETED_MARK: &str = "−";
const ADDED_MARK: &str = "+";
const LINE_TINT: f32 = 0.16;

pub(crate) const READY_QUESTIONS: [Kind; 3] = [Kind::Explain, Kind::Why, Kind::Ways];

pub(crate) fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Explain => EXPLAIN,
        Kind::Why => WHY,
        Kind::Ways => WAYS,
        Kind::Question => ASK_A_QUESTION,
    }
}

pub(crate) fn asked_label(asked: &Asked) -> SharedString {
    SharedString::from(asked.question.first_asked().replace('\n', " "))
}

pub(crate) fn state_of(asked: &Asked, answering: bool) -> &'static str {
    match asked.question.turns.last().and_then(|turn| turn.ended.as_ref()) {
        Some(Ended::Answered(_)) => STATE_ANSWERED,
        Some(Ended::Failed(_)) => STATE_FAILED,
        None if answering => STATE_ASKING,
        None => STATE_FAILED,
    }
}

fn session_named(wrote_the_lines: bool) -> &'static str {
    if wrote_the_lines {
        "the session that wrote these lines"
    } else {
        "the last session that wrote to this file, which may not have written these lines"
    }
}

fn from_session(title: &str, wrote_the_lines: bool) -> String {
    format!("From {} · {title}", session_named(wrote_the_lines))
}

fn from_excerpt(title: &str, wrote_the_lines: bool) -> String {
    format!(
        "From an excerpt of {} · {title}. The session was summarised to make room after it worked on this file, so a copy of it no longer holds that work.",
        session_named(wrote_the_lines)
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AskAction {
    Stop,
    AskAgain(Reach),
    Remove,
    FollowUp,
    ShowWay(usize),
    RequestWay(usize),
}

pub(crate) struct ShownAnswer<'a> {
    pub(crate) asked: &'a Asked,
    pub(crate) answering: bool,
    pub(crate) way: usize,
    pub(crate) follow_up: Option<Entity<NoteEditor>>,
}

struct Acts {
    id: String,
    on_action: Handler<(String, AskAction)>,
}

impl Acts {
    fn on(&self, action: AskAction) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static {
        let (id, on_action) = (self.id.clone(), self.on_action.clone());
        move |_, window, cx| on_action(&(id.clone(), action), window, cx)
    }

    fn key(&self, part: &str) -> SharedString {
        SharedString::from(format!("{part}-{}", self.id))
    }
}

fn markdown(key: SharedString, text: &str) -> AnyElement {
    TextView::markdown(key, SharedString::from(text.to_owned())).into_any_element()
}

fn origin_line(answer: &Answer, last: bool, acts: &Acts, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, yellow) = (theme.muted_foreground, theme.yellow);
    match &answer.origin {
        Origin::Session { title, wrote_the_lines } => div()
            .xs_text()
            .text_color(muted)
            .child(from_session(title, *wrote_the_lines))
            .into_any_element(),
        Origin::Excerpt { title, wrote_the_lines } => h_flex()
            .gap_2()
            .items_start()
            .child(div().flex_1().min_w_0().xs_text().text_color(muted).child(from_excerpt(title, *wrote_the_lines)))
            .when(last, |this| {
                this.child(
                    Button::new(acts.key("whole-session"))
                        .ghost()
                        .xsmall()
                        .label(WHOLE_SESSION)
                        .tooltip(WHOLE_SESSION_TOOLTIP)
                        .on_click(acts.on(AskAction::AskAgain(Reach::WholeSession))),
                )
            })
            .into_any_element(),
        Origin::Code => h_flex()
            .gap_1p5()
            .items_start()
            .xs_text()
            .text_color(yellow)
            .child(Icon::new(AppIcon::TriangleAlert).xsmall())
            .child(div().flex_1().min_w_0().child(FROM_CODE))
            .into_any_element(),
    }
}

fn changed_lines(code: &[String], mark: &'static str, tint: gpui_kit::Hsla, muted: gpui_kit::Hsla) -> impl Iterator<Item = AnyElement> {
    code.iter().map(move |line| {
        h_flex()
            .items_start()
            .bg(tint.opacity(LINE_TINT))
            .child(div().flex_none().w(px(18.)).text_center().text_color(muted).child(mark))
            .child(div().flex_1().min_w_0().whitespace_normal().child(SharedString::from(line.replace('\t', "    ").replace(' ', "\u{a0}"))))
            .into_any_element()
    })
}

fn ways(turn_ix: usize, answer: &Answer, shown: &ShownAnswer<'_>, acts: &Acts, cx: &App) -> Option<AnyElement> {
    if answer.ways.is_empty() {
        return None;
    }
    let theme = cx.theme();
    let (muted, border, foreground, red, green, mono) = (
        theme.muted_foreground,
        theme.border,
        theme.foreground,
        theme.red,
        theme.green,
        theme.mono_font_family.clone(),
    );
    let chosen = shown.way.min(answer.ways.len());
    let tab = |ix: usize, label: SharedString| {
        div()
            .id(acts.key(&format!("way-{turn_ix}-{ix}")))
            .px_2p5()
            .py_1()
            .border_b_2()
            .xs_text()
            .map(|this| {
                if ix == chosen {
                    this.border_color(foreground).text_color(foreground).font_semibold()
                } else {
                    this.border_color(gpui_kit::transparent_black()).text_color(muted)
                }
            })
            .child(label)
            .on_click(acts.on(AskAction::ShowWay(ix)))
    };
    let tabs = h_flex()
        .border_b_1()
        .border_color(border)
        .child(tab(0, SharedString::from(CURRENT)))
        .children(answer.ways.iter().enumerate().map(|(ix, way)| tab(ix + 1, SharedString::from(way.name.clone()))));
    let body = chosen.checked_sub(1).and_then(|ix| answer.ways.get(ix).map(|way| (ix, way))).map(|(ix, way)| {
        let proposed: Vec<String> = way.code.lines().map(str::to_owned).collect();
        v_flex()
            .gap_2()
            .child(markdown(acts.key(&format!("way-about-{turn_ix}-{ix}")), &way.about))
            .child(
                v_flex()
                    .border_1()
                    .border_color(border)
                    .rounded_sm()
                    .overflow_hidden()
                    .font_family(mono)
                    .xs_text()
                    .children(changed_lines(&shown.asked.question.code, DELETED_MARK, red, muted))
                    .children(changed_lines(&proposed, ADDED_MARK, green, muted)),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().min_w_0().xs_text().text_color(muted).child(UNTESTED))
                    .child(
                        Button::new(acts.key(&format!("request-way-{turn_ix}-{ix}")))
                            .xsmall()
                            .icon(AppIcon::MessageSquare)
                            .label(REQUEST)
                            .tooltip(REQUEST_TOOLTIP)
                            .on_click(acts.on(AskAction::RequestWay(ix))),
                    ),
            )
    });
    Some(v_flex().gap_2().child(tabs).children(body).into_any_element())
}

fn waiting(shown: &ShownAnswer<'_>, acts: &Acts, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, red) = (theme.muted_foreground, theme.red);
    if shown.answering {
        return h_flex()
            .gap_2()
            .child(nodding_logo())
            .child(div().flex_1().min_w_0().text_color(muted).child(ASKING))
            .child(Button::new(acts.key("stop-asking")).ghost().xsmall().label(CANCEL).on_click(acts.on(AskAction::Stop)))
            .into_any_element();
    }
    failed(STOPPED, red, acts)
}

fn failed(reason: &str, red: gpui_kit::Hsla, acts: &Acts) -> AnyElement {
    h_flex()
        .gap_2()
        .items_start()
        .child(Icon::new(AppIcon::CircleX).small().text_color(red))
        .child(div().flex_1().min_w_0().child(SharedString::from(reason.to_owned())))
        .child(
            Button::new(acts.key("ask-again"))
                .xsmall()
                .label(TRY_AGAIN)
                .on_click(acts.on(AskAction::AskAgain(Reach::AsFitting))),
        )
        .into_any_element()
}

fn turn(ix: usize, turn: &Turn, shown: &ShownAnswer<'_>, acts: &Acts, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, border, well, red) = (theme.muted_foreground, theme.border, theme.secondary, theme.red);
    let last = ix + 1 == shown.asked.question.turns.len();
    let asked_again = (ix > 0).then(|| {
        v_flex()
            .gap_0p5()
            .px_2()
            .py_1p5()
            .rounded_sm()
            .bg(well.opacity(0.7))
            .child(div().xs_text().text_color(muted).child(YOU))
            .child(div().child(SharedString::from(turn.asked.clone())))
    });
    let before = ix.checked_sub(1).and_then(|before| shown.asked.question.turns.get(before)).and_then(Turn::answer);
    let ended = match &turn.ended {
        Some(Ended::Answered(answer)) => v_flex()
            .gap_2()
            .when(before.is_none_or(|before| before.origin != answer.origin), |this| {
                this.child(origin_line(answer, last, acts, cx))
            })
            .child(markdown(acts.key(&format!("answer-{ix}")), &answer.text))
            .children(ways(ix, answer, shown, acts, cx))
            .into_any_element(),
        Some(Ended::Failed(reason)) => failed(reason, red, acts),
        None => waiting(shown, acts, cx),
    };
    v_flex()
        .gap_2()
        .px_2p5()
        .pb_2p5()
        .when(ix > 0, |this| this.pt_2().border_t_1().border_color(border))
        .children(asked_again)
        .child(ended)
        .into_any_element()
}

pub(crate) fn answer_card(shown: ShownAnswer<'_>, on_action: Handler<(String, AskAction)>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, border, input, well) = (theme.muted_foreground, theme.border, theme.input, theme.secondary);
    let asked = shown.asked;
    let acts = Acts {
        id: asked.question.id.clone(),
        on_action,
    };
    let answered = asked.question.turns.last().is_some_and(|turn| turn.answer().is_some());
    let head = h_flex()
        .gap_2()
        .min_h(px(30.))
        .pl_2p5()
        .pr_1()
        .text_color(muted)
        .child(Icon::new(AppIcon::MessageCircleQuestionMark).small())
        .child(div().flex_none().xs_text().child(lines_label(asked.from, asked.to)))
        .child(div().min_w_0().truncate().font_semibold().text_color(theme.foreground).child(asked_label(asked)))
        .when(asked.lines_changed, |this| this.child(state_chip(LINES_CHANGED, cx)))
        .child(div().flex_1())
        .child(
            Button::new(acts.key("remove-answer"))
                .ghost()
                .xsmall()
                .icon(AppIcon::Trash)
                .tooltip(REMOVE)
                .on_click(acts.on(AskAction::Remove)),
        );
    let follow_up = answered.then(|| match &shown.follow_up {
        Some(editor) => editor.clone().into_any_element(),
        None => div()
            .border_t_1()
            .border_color(border)
            .px_2p5()
            .py_2()
            .child(
                div()
                    .id(acts.key("follow-up"))
                    .px_2()
                    .py_1()
                    .border_1()
                    .border_color(input)
                    .rounded_md()
                    .bg(well)
                    .text_color(muted)
                    .child(FOLLOW_UP)
                    .on_click(acts.on(AskAction::FollowUp)),
            )
            .into_any_element(),
    });
    card(input, cx)
        .child(head)
        .children(asked.question.turns.iter().enumerate().map(|(ix, each)| turn(ix, each, &shown, &acts, cx)))
        .children(follow_up)
        .into_any_element()
}
