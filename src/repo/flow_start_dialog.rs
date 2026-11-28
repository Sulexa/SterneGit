use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        dialog::{DialogAction, DialogClose, DialogFooter},
        h_flex,
        input::{Input, InputEvent, InputState},
        menu::PopupMenuItem,
        radio::Radio,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{branch_dialog::REFUSED, repository::Repository};
use crate::{
    flow::{Flow, Kind},
    git::{NameProblem, RefKind, RefLabel, new_branch_name},
    hosting::{Note, Picker, field},
    ui::{Look as _, nodding_logo},
};

const WIDTH: f32 = 600.;
const TITLE: &str = "Start a branch";
const ABOUT: &str = "The new branch starts from its kind's base and is checked out.";
const NAME_PLACEHOLDER: &str = "login-page";
const SET_BY_KIND: &str = "Set by the kind. Change it in Flow settings.";
const NO_TAG: &str = "There is no tag to start from yet.";
const PICK_A_TAG: &str = "Pick a tag";
const MENU_HEIGHT: f32 = 320.;
const FETCHING: &str = "Fetching…";

struct Start {
    name: String,
    base: String,
    update: bool,
}

struct StartForm {
    repository: Entity<Repository>,
    flow: Flow,
    kind: usize,
    name: Entity<InputState>,
    update: bool,
    tag: Option<SharedString>,
    _watches: [Subscription; 2],
}

impl StartForm {
    fn new(repository: Entity<Repository>, flow: Flow, kind: usize, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(NAME_PLACEHOLDER));
        let watches = [
            cx.subscribe(&name, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify()
                }
            }),
            cx.observe(&repository, |_, _, cx| cx.notify()),
        ];
        let tag = refs(&repository, cx)
            .into_iter()
            .find(|label| label.kind == RefKind::Tag)
            .map(|label| label.name);
        Self {
            repository,
            flow,
            kind,
            name,
            update: true,
            tag,
            _watches: watches,
        }
    }

    fn kind(&self) -> &Kind {
        &self.flow.kinds[self.kind]
    }

    fn full_name(&self, cx: &App) -> String {
        let typed = self.name.read(cx).value();
        match typed.trim().is_empty() {
            true => String::new(),
            false => format!("{}{}", self.kind().prefix, typed.trim()),
        }
    }

    fn checked(&self, cx: &App) -> Result<String, NameProblem> {
        let full = self.full_name(cx);
        new_branch_name(&full, &refs(&self.repository, cx)).map(str::to_owned)
    }

    fn problem(&self, cx: &App) -> Option<String> {
        match self.checked(cx) {
            Err(NameProblem::Taken) => Some(format!("There is already a branch named {}.", self.full_name(cx))),
            Err(NameProblem::Refused) => Some(REFUSED.to_owned()),
            Err(NameProblem::Empty) | Ok(_) => None,
        }
    }

    fn base(&self) -> Option<String> {
        self.flow
            .base(self.kind())
            .or_else(|| self.tag.as_ref().map(|tag| tag.to_string()))
    }

    fn base_label(&self, cx: &App) -> Option<RefLabel> {
        let base = self.flow.base(self.kind())?;
        refs(&self.repository, cx)
            .into_iter()
            .find(|label| label.kind == RefKind::LocalBranch && label.name.as_str() == base)
    }

    fn behind(&self, cx: &App) -> usize {
        self.base_label(cx)
            .and_then(|label| label.from_upstream)
            .filter(|apart| apart.rewritten.is_none() && apart.ahead == 0)
            .map_or(0, |apart| apart.behind)
    }

    fn ready(&self, cx: &App) -> Option<Start> {
        let name = self.checked(cx).ok()?;
        let base = self.base()?;
        Some(Start {
            name,
            base,
            update: self.update && self.behind(cx) > 0,
        })
    }

    fn choose_kind(&mut self, kind: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.kind = kind;
        self.name.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    fn tag_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let tags: Vec<SharedString> = refs(&self.repository, cx)
            .into_iter()
            .filter(|label| label.kind == RefKind::Tag)
            .map(|label| label.name)
            .collect();
        let this = cx.entity().downgrade();
        let value = self.tag.clone().unwrap_or_else(|| PICK_A_TAG.into());
        Picker::new("flow-start-tag", value)
            .lead(Icon::new(IconName::Tag).small().text_color(cx.theme().muted_foreground))
            .disabled(tags.is_empty())
            .menu(move |menu, _, _| {
                tags.iter().fold(menu.max_h(px(MENU_HEIGHT)).scrollable(true), |menu, tag| {
                    let (this, tag) = (this.clone(), tag.clone());
                    menu.item(PopupMenuItem::new(tag.clone()).on_click(move |_, _, cx| {
                        let _ = this.update(cx, |form, cx| {
                            form.tag = Some(tag.clone());
                            cx.notify()
                        });
                    }))
                })
            })
            .into_any_element()
    }
}

impl Render for StartForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, mono) = (theme.muted_foreground, theme.mono_font_family.clone());
        let kinds = h_flex().gap_4().h_8().children(self.flow.kinds.iter().enumerate().map(|(ix, kind)| {
            Radio::new(("flow-start-kind", ix))
                .label(kind.name.clone())
                .checked(ix == self.kind)
                .on_click(cx.listener(move |this, _, window, cx| this.choose_kind(ix, window, cx)))
        }));
        let problem = self.problem(cx).map(|problem| Note::Problem(problem.into()));
        let name = Input::new(&self.name).prefix(
            div()
                .xs_text()
                .font_family(mono)
                .text_color(muted)
                .child(self.kind().prefix.clone()),
        );
        let fetching = self.repository.read(cx).is_fetching();
        let from = match self.flow.base(self.kind()) {
            Some(base) => Picker::new("flow-start-from", base)
                .lead(Icon::new(IconName::GitBranch).small().text_color(muted))
                .disabled(true)
                .menu(|menu, _, _| menu)
                .into_any_element(),
            None => self.tag_picker(cx),
        };
        let from_note = match (self.flow.base(self.kind()).is_none(), self.tag.is_none()) {
            (true, true) => Note::Problem(NO_TAG.into()),
            _ => Note::Plain(SET_BY_KIND.into()),
        };
        let behind = self.behind(cx);
        let update = (behind > 0).then(|| {
            let base = self.flow.base(self.kind()).unwrap_or_default();
            let upstream = self
                .base_label(cx)
                .and_then(|label| label.upstream)
                .map_or_else(|| "its upstream".to_owned(), |upstream| upstream.to_string());
            let commits = match behind {
                1 => "1 commit".to_owned(),
                n => format!("{n} commits"),
            };
            Checkbox::new("flow-start-update")
                .label(format!("Update {base} first: {upstream} has {commits} it lacks"))
                .checked(self.update)
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    this.update = *checked;
                    cx.notify()
                }))
        });
        v_flex()
            .gap_4()
            .mt_1()
            .child(div().sm_text().text_color(muted).child(ABOUT))
            .child(field("Kind", kinds, None, cx))
            .child(field("Name", name, problem, cx))
            .child(
                v_flex()
                    .relative()
                    .child(field("Starts from", from, Some(from_note), cx))
                    .when(fetching, |this| {
                        this.child(
                            h_flex()
                                .absolute()
                                .top_0()
                                .right_0()
                                .gap_1()
                                .xs_text()
                                .text_color(muted)
                                .child(nodding_logo())
                                .child(FETCHING),
                        )
                    }),
            )
            .children(update)
    }
}

fn refs(repository: &Entity<Repository>, cx: &App) -> Vec<RefLabel> {
    repository
        .read(cx)
        .history()
        .map(|history| history.refs.clone())
        .unwrap_or_default()
}

pub(crate) fn open_start_dialog(repository: Entity<Repository>, kind: Option<usize>, window: &mut Window, cx: &mut App) {
    let Some(flow) = repository.read(cx).flow().cloned() else {
        return;
    };
    if flow.kinds.is_empty() {
        return;
    }
    let kind = kind.filter(|&kind| kind < flow.kinds.len()).unwrap_or(0);
    repository.update(cx, |repository, cx| repository.fetch(cx));
    let form = cx.new(|cx| StartForm::new(repository.clone(), flow, kind, window, cx));
    let name = form.read(cx).name.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let ready = form.read(cx).ready(cx).is_some();
        let kind_name = form.read(cx).kind().name.to_lowercase();
        let form_on_ok = form.clone();
        let repository = repository.clone();
        dialog
            .title(TITLE)
            .w(px(WIDTH))
            .child(form.clone())
            .footer(
                DialogFooter::new()
                    .child(DialogClose::new().trigger(|button| button.label("Cancel")))
                    .child(
                        DialogAction::new().child(
                            Button::new("start-flow-branch")
                                .primary()
                                .icon(IconName::GitBranchPlus)
                                .label(format!("Start {kind_name}"))
                                .disabled(!ready),
                        ),
                    ),
            )
            .on_ok(move |_, _, cx| {
                let Some(start) = form_on_ok.read(cx).ready(cx) else {
                    return false;
                };
                repository.update(cx, |repository, cx| {
                    repository.start_flow_branch(start.name, start.base, start.update, cx)
                });
                true
            })
    });
    window.defer(cx, move |window, cx| name.update(cx, |state, cx| state.focus(window, cx)));
}
