use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        dialog::{DialogAction, DialogClose, DialogFooter},
        h_flex,
        input::{Input, InputEvent, InputState},
        menu::PopupMenuItem,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{branch_menu::merge_mode_label, repository::Repository};
use crate::{
    flow::{Flow, Kind, Place, Target},
    git::{MergeMode, RefKind},
    hosting::{Note, Picker, field},
    ui::Look as _,
};

const WIDTH: f32 = 720.;
const MODE_WIDTH: f32 = 210.;
const NAME_WIDTH: f32 = 72.;
const PREFIX_WIDTH: f32 = 80.;
const TAG_PREFIX_WIDTH: f32 = 120.;
const MENU_HEIGHT: f32 = 320.;
const SET_UP_TITLE: &str = "Set up flow";
const SETTINGS_TITLE: &str = "Flow settings";
const SET_UP_ABOUT: &str = "Pick the main and develop branches and the kinds of branches you start from them. It is saved in this repository's git config, in the gitflow keys other tools read too.";
const SETTINGS_ABOUT: &str = "Saved in this repository's git config: gitflow.* for main, develop and the git-flow prefixes, sternegit-flow.* for the rest.";
const PRESET_KIND: &str = "A git-flow kind: it can be changed, not removed";
const NEW_KIND: &str = "New kind";
const A_TAG: &str = "a tag";

struct KindRow {
    kind: Kind,
    name: Entity<InputState>,
    prefix: Entity<InputState>,
}

struct FlowForm {
    setup: bool,
    main: String,
    develop: String,
    branches: Vec<SharedString>,
    shared: Option<String>,
    tag_prefix: Entity<InputState>,
    rows: Vec<KindRow>,
    open: Option<usize>,
    saved_ids: Vec<String>,
    edits: Vec<Subscription>,
}

impl FlowForm {
    fn new(
        flow: Flow,
        setup: bool,
        branches: Vec<SharedString>,
        shared: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tag_prefix = cx.new(|cx| InputState::new(window, cx).default_value(flow.tag_prefix.clone()));
        let mut form = Self {
            setup,
            main: flow.main,
            develop: flow.develop,
            branches,
            shared,
            tag_prefix: tag_prefix.clone(),
            rows: Vec::new(),
            open: None,
            saved_ids: flow.kinds.iter().map(|kind| kind.id.clone()).collect(),
            edits: Vec::new(),
        };
        form.watch(&tag_prefix, cx);
        for kind in flow.kinds {
            form.push_row(kind, window, cx);
        }
        form
    }

    fn watch(&mut self, input: &Entity<InputState>, cx: &mut Context<Self>) {
        self.edits.push(cx.subscribe(input, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify()
            }
        }));
    }

    fn push_row(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| InputState::new(window, cx).default_value(kind.name.clone()));
        let prefix = cx.new(|cx| InputState::new(window, cx).default_value(kind.prefix.clone()));
        self.watch(&name, cx);
        self.watch(&prefix, cx);
        self.rows.push(KindRow { kind, name, prefix });
    }

    fn flow(&self, cx: &App) -> Flow {
        let read = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let mut flow = Flow {
            main: self.main.clone(),
            develop: self.develop.clone(),
            tag_prefix: read(&self.tag_prefix),
            kinds: Vec::with_capacity(self.rows.len()),
        };
        for row in &self.rows {
            let name = read(&row.name);
            let id = match self.saved_ids.contains(&row.kind.id) {
                true => row.kind.id.clone(),
                false => flow.fresh_id(&name),
            };
            flow.kinds.push(Kind {
                id,
                name,
                prefix: read(&row.prefix),
                ..row.kind.clone()
            });
        }
        flow
    }

    fn ready(&self, cx: &App) -> Option<Flow> {
        let flow = self.flow(cx);
        flow.problem().is_none().then_some(flow)
    }

    fn develop_is_new(&self) -> bool {
        !self.branches.iter().any(|branch| branch.as_str() == self.develop)
    }

    fn toggle(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.open = match self.open == Some(ix) {
            true => None,
            false => Some(ix),
        };
        cx.notify();
    }

    fn add_kind(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let flow = self.flow(cx);
        let id = flow.fresh_id(NEW_KIND);
        let prefix = format!("{id}/");
        self.push_row(Kind::custom(id, NEW_KIND.to_owned(), prefix), window, cx);
        self.open = Some(self.rows.len() - 1);
        cx.notify();
    }

    fn remove_open_kind(&mut self, cx: &mut Context<Self>) {
        let Some(ix) = self.open.filter(|&ix| !self.rows[ix].kind.is_preset()) else {
            return;
        };
        self.rows.remove(ix);
        self.open = None;
        cx.notify();
    }

    fn change(&mut self, ix: usize, cx: &mut Context<Self>, change: impl FnOnce(&mut Kind)) {
        if let Some(row) = self.rows.get_mut(ix) {
            change(&mut row.kind);
            cx.notify();
        }
    }

    fn place_label(&self, place: &Place) -> String {
        match place {
            Place::Main => self.main.clone(),
            Place::Develop => self.develop.clone(),
            Place::Tag => A_TAG.to_owned(),
            Place::Branch(name) => name.clone(),
        }
    }

    fn places(&self, with_tag: bool) -> Vec<Place> {
        let mut places = vec![Place::Main, Place::Develop];
        if with_tag {
            places.push(Place::Tag);
        }
        places.extend(
            self.branches
                .iter()
                .filter(|branch| branch.as_str() != self.main && branch.as_str() != self.develop)
                .map(|branch| Place::Branch(branch.to_string())),
        );
        places
    }

    fn branch_picker(
        &self,
        id: impl Into<gpui_kit::ElementId>,
        value: &str,
        choose: impl Fn(&mut Self, String) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut choices = self.branches.clone();
        if !choices.iter().any(|branch| branch.as_str() == value) {
            choices.insert(0, value.to_owned().into());
        }
        let this = cx.entity().downgrade();
        let choose = std::rc::Rc::new(choose);
        Picker::new(id, value.to_owned())
            .lead(Icon::new(IconName::GitBranch).small().text_color(cx.theme().muted_foreground))
            .menu(move |menu, _, _| {
                choices.iter().fold(menu.max_h(px(MENU_HEIGHT)).scrollable(true), |menu, branch| {
                    let (this, choose, branch) = (this.clone(), choose.clone(), branch.to_string());
                    menu.item(PopupMenuItem::new(branch.clone()).on_click(move |_, _, cx| {
                        let _ = this.update(cx, |form, cx| {
                            choose(form, branch.clone());
                            cx.notify()
                        });
                    }))
                })
            })
            .into_any_element()
    }

    fn place_picker(
        &self,
        id: impl Into<gpui_kit::ElementId>,
        value: &Place,
        with_tag: bool,
        choose: impl Fn(&mut Kind, Place) + 'static,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let choices: Vec<(Place, String)> = self
            .places(with_tag)
            .into_iter()
            .map(|place| {
                let label = self.place_label(&place);
                (place, label)
            })
            .collect();
        let this = cx.entity().downgrade();
        let choose = std::rc::Rc::new(choose);
        Picker::new(id, self.place_label(value))
            .lead(Icon::new(IconName::GitBranch).small().text_color(cx.theme().muted_foreground))
            .menu(move |menu, _, _| {
                choices.iter().fold(menu.max_h(px(MENU_HEIGHT)).scrollable(true), |menu, (place, label)| {
                    let (this, choose, place) = (this.clone(), choose.clone(), place.clone());
                    menu.item(PopupMenuItem::new(label.clone()).on_click(move |_, _, cx| {
                        let place = place.clone();
                        let choose = choose.clone();
                        let _ = this.update(cx, |form, cx| form.change(ix, cx, |kind| choose(kind, place)));
                    }))
                })
            })
            .into_any_element()
    }

    fn mode_picker(&self, ix: usize, at: usize, mode: MergeMode, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        Picker::new(("flow-mode", ix * 100 + at), merge_mode_label(mode))
            .menu(move |menu, _, _| {
                let groups = [MergeMode::KEEPING_COMMITS.as_slice(), MergeMode::MAKING_COMMITS.as_slice()];
                groups.into_iter().enumerate().fold(menu, |menu, (group, modes)| {
                    let menu = if group > 0 { menu.separator() } else { menu };
                    modes.iter().fold(menu, |menu, &choice| {
                        let this = this.clone();
                        menu.item(PopupMenuItem::new(merge_mode_label(choice)).checked(choice == mode).on_click(
                            move |_, _, cx| {
                                let _ = this.update(cx, |form, cx| {
                                    form.change(ix, cx, |kind| {
                                        if let Some(target) = kind.into.get_mut(at) {
                                            target.mode = choice
                                        }
                                    })
                                });
                            },
                        ))
                    })
                })
            })
            .into_any_element()
    }

    fn kind_header(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, mono) = (theme.muted_foreground, theme.mono_font_family.clone());
        let row = &self.rows[ix];
        let open = self.open == Some(ix);
        let from = self.place_label(&row.kind.from);
        let into = match row.kind.into.is_empty() {
            true => "no finish".to_owned(),
            false => format!(
                "into {}",
                row.kind
                    .into
                    .iter()
                    .map(|target| self.place_label(&target.place))
                    .collect::<Vec<_>>()
                    .join(", then ")
            ),
        };
        h_flex()
            .id(("flow-kind", ix))
            .h(px(32.))
            .px_2p5()
            .gap_2()
            .when(open, |this| this.bg(theme.secondary))
            .hover(|style| style.bg(theme.secondary))
            .child(
                Icon::new(if open { IconName::ChevronDown } else { IconName::ChevronRight })
                    .xsmall()
                    .text_color(muted),
            )
            .child(div().w(px(NAME_WIDTH)).flex_none().sm_text().font_semibold().ellipsis().child(row.name.read(cx).value().to_string()))
            .child(
                div()
                    .w(px(PREFIX_WIDTH))
                    .flex_none()
                    .xs_text()
                    .font_family(mono)
                    .text_color(muted)
                    .ellipsis()
                    .child(row.prefix.read(cx).value().to_string()),
            )
            .child(div().flex_1().min_w_0().xs_text().text_color(muted).ellipsis().child(format!("from {from} · {into}")))
            .when(row.kind.is_preset(), |this| {
                this.child(
                    div()
                        .id(("flow-kind-lock", ix))
                        .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(PRESET_KIND).build(window, cx))
                        .child(Icon::new(IconName::Lock).xsmall().text_color(muted)),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(ix, cx)))
            .into_any_element()
    }

    fn kind_fields(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = &self.rows[ix];
        let kind = row.kind.clone();
        let from = self.place_picker(("flow-from", ix), &kind.from, true, |kind, place| kind.from = place, ix, cx);
        let targets = kind.into.iter().enumerate().map(|(at, target)| {
            let place = self.place_picker(
                ("flow-into", ix * 100 + at),
                &target.place,
                false,
                move |kind, place| {
                    if let Some(target) = kind.into.get_mut(at) {
                        target.place = place
                    }
                },
                ix,
                cx,
            );
            let mode = self.mode_picker(ix, at, target.mode, cx);
            let remove = Button::new(("flow-into-remove", ix * 100 + at))
                .ghost()
                .small()
                .icon(IconName::Close)
                .tooltip("Remove this target")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(ix, cx, |kind| {
                        kind.into.remove(at);
                    })
                }));
            let opens_first = kind.open_first.is_some();
            let open_first = (target.place == Place::Develop)
                .then(|| kind.may_open_first())
                .flatten()
                .map(|other| {
                    let other_name = self
                        .rows
                        .iter()
                        .find(|row| row.kind.id == other)
                        .map_or(other.clone(), |row| row.name.read(cx).value().to_lowercase());
                    Checkbox::new(("flow-open-first", ix))
                        .label(format!(
                            "Into the open {other_name} branch instead of {}, when there is one",
                            self.develop
                        ))
                        .checked(opens_first)
                        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                            let checked = *checked;
                            this.change(ix, cx, |kind| {
                                kind.open_first = match checked {
                                    true => kind.may_open_first(),
                                    false => None,
                                }
                            })
                        }))
                });
            v_flex()
                .gap_1p5()
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(place))
                        .child(div().w(px(MODE_WIDTH)).flex_none().child(mode))
                        .child(remove),
                )
                .children(open_first)
                .into_any_element()
        });
        let targets: Vec<AnyElement> = targets.collect();
        let add_target = Button::new(("flow-add-target", ix))
            .ghost()
            .small()
            .icon(IconName::Plus)
            .label("Add a target")
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change(ix, cx, |kind| {
                    kind.into.push(Target {
                        place: Place::Develop,
                        mode: MergeMode::MergeCommit,
                    })
                })
            }));
        let theme = cx.theme();
        v_flex()
            .gap_3()
            .pl_8()
            .pr_3()
            .pt_3()
            .pb(px(14.))
            .bg(theme.secondary)
            .border_t_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(div().flex_1().child(field("Name", Input::new(&row.name), None, cx)))
                    .child(div().flex_1().child(field("Prefix", Input::new(&row.prefix), None, cx)))
                    .child(div().flex_1().child(field("Starts from", from, None, cx))),
            )
            .child(field(
                "Finishes into",
                v_flex().gap_1p5().children(targets).child(h_flex().child(add_target)),
                None,
                cx,
            ))
            .child(
                Checkbox::new(("flow-tag", ix))
                    .label("Tag when it finishes")
                    .checked(kind.tag)
                    .on_click(cx.listener(move |this, tag: &bool, _, cx| {
                        let tag = *tag;
                        this.change(ix, cx, |kind| kind.tag = tag)
                    })),
            )
            .into_any_element()
    }
}

impl Render for FlowForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        let main = self.branch_picker("flow-main", &self.main.clone(), |form, branch| form.main = branch, cx);
        let develop = self.branch_picker("flow-develop", &self.develop.clone(), |form, branch| form.develop = branch, cx);
        let develop_note = (self.setup && self.develop_is_new()).then(|| {
            let pushed = self
                .shared
                .as_ref()
                .map(|remote| format!(" and pushed to {remote}"))
                .unwrap_or_default();
            Note::Plain(format!("{} doesn't exist yet: it will be made from {}{pushed}.", self.develop, self.main).into())
        });
        let rows: Vec<AnyElement> = (0..self.rows.len())
            .flat_map(|ix| {
                let header = self.kind_header(ix, cx);
                let fields = (self.open == Some(ix)).then(|| self.kind_fields(ix, cx));
                std::iter::once(
                    div()
                        .when(ix > 0, |this| this.border_t_1().border_color(border))
                        .child(header)
                        .into_any_element(),
                )
                .chain(fields)
            })
            .collect();
        let removable = self.open.is_some_and(|ix| !self.rows[ix].kind.is_preset());
        let problem = self.flow(cx).problem().map(|problem| Note::Problem(problem.into()));
        let kinds = v_flex()
            .gap_1p5()
            .child(v_flex().border_1().border_color(border).rounded_lg().overflow_hidden().children(rows))
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("flow-add-kind")
                            .ghost()
                            .small()
                            .icon(IconName::Plus)
                            .label("Add kind")
                            .on_click(cx.listener(|this, _, window, cx| this.add_kind(window, cx))),
                    )
                    .child(
                        Button::new("flow-remove-kind")
                            .ghost()
                            .small()
                            .icon(IconName::Trash)
                            .label("Remove")
                            .disabled(!removable)
                            .on_click(cx.listener(|this, _, _, cx| this.remove_open_kind(cx))),
                    ),
            );
        v_flex()
            .gap_4()
            .mt_1()
            .child(div().sm_text().text_color(muted).child(match self.setup {
                true => SET_UP_ABOUT,
                false => SETTINGS_ABOUT,
            }))
            .child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(div().flex_1().min_w_0().child(field("Main", main, None, cx)))
                    .child(div().flex_1().min_w_0().child(field("Develop", develop, develop_note, cx)))
                    .child(
                        div()
                            .w(px(TAG_PREFIX_WIDTH))
                            .flex_none()
                            .child(field("Tag prefix", Input::new(&self.tag_prefix), None, cx)),
                    ),
            )
            .child(field("Kinds", kinds, problem, cx))
    }
}

pub(crate) fn open_flow_dialog(repository: Entity<Repository>, window: &mut Window, cx: &mut App) {
    let read = repository.read(cx);
    let Some(history) = read.history().cloned() else {
        return;
    };
    let locals: Vec<_> = history
        .refs
        .iter()
        .filter(|label| label.kind == RefKind::LocalBranch)
        .collect();
    let branches: Vec<SharedString> = locals.iter().map(|label| label.name.clone()).collect();
    let (flow, setup) = match read.flow().cloned() {
        Some(flow) => (flow, false),
        None => {
            let main = ["main", "master"]
                .into_iter()
                .find(|name| branches.iter().any(|branch| branch.as_str() == *name))
                .map(str::to_owned)
                .or_else(|| history.branch.as_ref().map(|branch| branch.to_string()));
            (Flow::preset(main.as_deref()), true)
        }
    };
    let shared = locals
        .iter()
        .find(|label| label.name.as_str() == flow.main)
        .and_then(|label| label.upstream.as_ref())
        .and_then(|upstream| upstream.split_once('/'))
        .map(|(remote, _)| remote.to_owned());
    let form = cx.new(|cx| FlowForm::new(flow, setup, branches, shared, window, cx));
    window.open_dialog(cx, move |dialog, _, cx| {
        let ready = form.read(cx).ready(cx).is_some();
        let form_on_ok = form.clone();
        let repository = repository.clone();
        dialog
            .title(if setup { SET_UP_TITLE } else { SETTINGS_TITLE })
            .w(px(WIDTH))
            .child(form.clone())
            .footer(
                DialogFooter::new()
                    .child(DialogClose::new().trigger(|button| button.label("Cancel")))
                    .child(
                        DialogAction::new().child(
                            Button::new("save-flow")
                                .primary()
                                .label(if setup { SET_UP_TITLE } else { "Save" })
                                .disabled(!ready),
                        ),
                    ),
            )
            .on_ok(move |_, _, cx| {
                let Some(flow) = form_on_ok.read(cx).ready(cx) else {
                    return false;
                };
                repository.update(cx, |repository, cx| match setup {
                    true => repository.set_up_flow(flow, cx),
                    false => repository.save_flow(flow, cx),
                });
                true
            })
    });
}
