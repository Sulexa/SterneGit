use std::sync::Arc;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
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

use super::{branch_menu::merge_mode_label, repository::Repository};
use crate::{
    flow::{Finish, Kind},
    git::{MergeMode, NameProblem, RefKind, RefLabel, new_tag_name},
    hosting::{Note, Picker, field},
    ui::Look as _,
};

const WIDTH: f32 = 600.;
const MODE_WIDTH: f32 = 220.;
const TAG_WIDTH: f32 = 150.;
const STEP_SIZE: f32 = 20.;
const ABOUT: &str = "Runs these steps in order. Uncommitted changes are set aside first and brought back at the end. If a merge stops on a conflict, the steps after it wait for you.";

pub(crate) type OpenPull = std::rc::Rc<dyn Fn(Finish, &mut Window, &mut App)>;

struct FinishTarget {
    branch: String,
    mode: MergeMode,
    instead: Option<String>,
}

struct FinishForm {
    kind: Kind,
    branch: String,
    targets: Vec<FinishTarget>,
    tag: Option<(Entity<InputState>, Entity<InputState>)>,
    delete: bool,
    push: bool,
    remote: Option<String>,
    shared: bool,
    by_pull: bool,
    via_pull: bool,
    refs: Arc<[RefLabel]>,
    _edits: Vec<Subscription>,
}

impl FinishForm {
    fn tag_problem(&self, cx: &App) -> Option<String> {
        let (name, _) = self.tag.as_ref()?;
        let typed = name.read(cx).value();
        match new_tag_name(&typed, &self.refs) {
            Ok(_) => None,
            Err(NameProblem::Empty) => Some("The tag needs a name.".to_owned()),
            Err(NameProblem::Taken) => Some(format!("There is already a tag named {}.", typed.trim())),
            Err(NameProblem::Refused) => Some(super::branch_dialog::REFUSED.to_owned()),
        }
    }

    fn ready(&self, cx: &App) -> Option<Finish> {
        if self.tag_problem(cx).is_some() {
            return None;
        }
        let tag = self.tag.as_ref().map(|(name, message)| {
            (
                name.read(cx).value().trim().to_owned(),
                message.read(cx).value().trim().to_owned(),
            )
        });
        Some(Finish {
            branch: self.branch.clone(),
            kind: self.kind.id.clone(),
            merges: self.targets.iter().map(|target| (target.branch.clone(), target.mode)).collect(),
            tag,
            delete: self.delete,
            push: self.push,
            remote: self.remote.clone(),
            merged_on_server: false,
        })
    }

    fn mode_picker(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let mode = self.targets[at].mode;
        let this = cx.entity().downgrade();
        Picker::new(("flow-finish-mode", at), merge_mode_label(mode))
            .menu(move |menu, _, _| {
                let groups = [MergeMode::KEEPING_COMMITS.as_slice(), MergeMode::MAKING_COMMITS.as_slice()];
                groups.into_iter().enumerate().fold(menu, |menu, (group, modes)| {
                    let menu = if group > 0 { menu.separator() } else { menu };
                    modes.iter().fold(menu, |menu, &choice| {
                        let this = this.clone();
                        menu.item(PopupMenuItem::new(merge_mode_label(choice)).checked(choice == mode).on_click(
                            move |_, _, cx| {
                                let _ = this.update(cx, |form, cx| {
                                    form.targets[at].mode = choice;
                                    cx.notify()
                                });
                            },
                        ))
                    })
                })
            })
            .into_any_element()
    }

    fn step(&self, number: usize, content: impl IntoElement, cx: &App) -> AnyElement {
        let theme = cx.theme();
        h_flex()
            .items_start()
            .gap_2p5()
            .child(
                div()
                    .flex_none()
                    .size(px(STEP_SIZE))
                    .mt_1p5()
                    .rounded_full()
                    .bg(theme.secondary)
                    .flex()
                    .items_center()
                    .justify_center()
                    .xs_text()
                    .text_color(theme.muted_foreground)
                    .child(number.to_string()),
            )
            .child(div().flex_1().min_w_0().child(content))
            .into_any_element()
    }
}

impl Render for FinishForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let mut steps = Vec::new();
        let choice = self.by_pull.then(|| {
            let into = self.targets.first().map_or_else(String::new, |target| target.branch.clone());
            let via_pull = self.via_pull;
            h_flex()
                .gap_4()
                .h_8()
                .child(
                    Radio::new("flow-finish-here")
                        .label("Merge here")
                        .checked(!via_pull)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.via_pull = false;
                            cx.notify()
                        })),
                )
                .child(
                    Radio::new("flow-finish-pull")
                        .label(format!("Open a pull request into {into}"))
                        .checked(via_pull)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.via_pull = true;
                            cx.notify()
                        })),
                )
        });
        for at in 0..self.targets.len() {
            let target = &self.targets[at];
            if at == 0 && self.via_pull {
                let text = format!("Push {} and open a pull request into {}", self.branch, target.branch);
                let later = "Once the pull request is merged, this branch's menu offers the steps below.";
                let row = v_flex()
                    .gap_0p5()
                    .child(div().sm_text().child(text))
                    .child(div().xs_text().text_color(muted).child(later));
                steps.push(self.step(steps.len() + 1, row, cx));
                if let Some((name, message)) = &self.tag {
                    let problem = self.tag_problem(cx).map(|problem| Note::Problem(problem.into()));
                    let fields = h_flex()
                        .gap_3()
                        .items_start()
                        .child(div().w(px(TAG_WIDTH)).flex_none().child(field("Tag", Input::new(name), problem, cx)))
                        .child(div().flex_1().min_w_0().child(field("Message", Input::new(message), None, cx)));
                    steps.push(self.step(steps.len() + 1, fields, cx));
                }
                continue;
            }
            let instead = target.instead.clone().map(|develop| {
                let note = format!(
                    "{} is open, so the fix goes there; it reaches {develop} when that branch finishes.",
                    target.branch
                );
                h_flex()
                    .gap_2()
                    .mt_1p5()
                    .child(div().flex_1().min_w_0().xs_text().text_color(muted).child(note))
                    .child(
                        Button::new(("flow-finish-instead", at))
                            .ghost()
                            .small()
                            .label(format!("Into {develop} instead"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(develop) = this.targets[at].instead.take() {
                                    this.targets[at].branch = develop;
                                }
                                cx.notify()
                            })),
                    )
            });
            let row = v_flex()
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().sm_text().child(format!("Merge into {}", target.branch)))
                        .child(div().w(px(MODE_WIDTH)).flex_none().child(self.mode_picker(at, cx))),
                )
                .children(instead);
            steps.push(self.step(steps.len() + 1, row, cx));
            if at == 0
                && let Some((name, message)) = &self.tag
            {
                let problem = self.tag_problem(cx).map(|problem| Note::Problem(problem.into()));
                let fields = h_flex()
                    .gap_3()
                    .items_start()
                    .child(div().w(px(TAG_WIDTH)).flex_none().child(field("Tag", Input::new(name), problem, cx)))
                    .child(div().flex_1().min_w_0().child(field("Message", Input::new(message), None, cx)));
                steps.push(self.step(steps.len() + 1, fields, cx));
            }
        }
        let delete_label = match (&self.remote, self.shared) {
            (Some(remote), true) => format!("Delete {} here and on {remote}", self.branch),
            _ => format!("Delete {}", self.branch),
        };
        let mut pushed: Vec<String> = self.targets.iter().map(|target| target.branch.clone()).collect();
        if let Some((name, _)) = &self.tag {
            pushed.push(name.read(cx).value().trim().to_owned());
        }
        let push = self.remote.as_ref().map(|remote| {
            Checkbox::new("flow-finish-push")
                .label(format!("Push {} to {remote}", pushed.join(" and ")))
                .checked(self.push)
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    this.push = *checked;
                    cx.notify()
                }))
        });
        v_flex()
            .gap_4()
            .mt_1()
            .child(div().sm_text().text_color(muted).child(ABOUT))
            .children(choice)
            .child(v_flex().gap_3().children(steps))
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        Checkbox::new("flow-finish-delete")
                            .label(delete_label)
                            .checked(self.delete)
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.delete = *checked;
                                cx.notify()
                            })),
                    )
                    .children(push),
            )
            .when(self.targets.is_empty(), |this| this.child(div().sm_text().child("This kind has no target.")))
    }
}

pub(crate) fn open_finish_dialog(
    repository: Entity<Repository>,
    branch: String,
    by_pull: Option<OpenPull>,
    window: &mut Window,
    cx: &mut App,
) {
    let read = repository.read(cx);
    let (Some(flow), Some(history)) = (read.flow().cloned(), read.history().cloned()) else {
        return;
    };
    let Some(kind) = flow.finishes(&branch).cloned() else {
        return;
    };
    let locals: Vec<&str> = history
        .refs
        .iter()
        .filter(|label| label.kind == RefKind::LocalBranch)
        .map(|label| label.name.as_str())
        .collect();
    let targets = flow
        .targets(&kind, &locals)
        .into_iter()
        .map(|(branch, mode, instead)| FinishTarget { branch, mode, instead })
        .collect();
    let tag = flow.tag_for(&kind, &branch);
    let shared = history
        .refs
        .iter()
        .any(|label| label.kind == RefKind::LocalBranch && label.name.as_str() == branch && label.upstream.is_some());
    let remote = read.push_remote();
    let title = format!("Finish {} {branch}", kind.name.to_lowercase());
    let button = format!("Finish {}", kind.name.to_lowercase());
    let refs: Arc<[RefLabel]> = history.refs.clone().into();
    let form = cx.new(|cx| {
        let tag = tag.map(|(name, message)| {
            (
                cx.new(|cx| InputState::new(window, cx).default_value(name)),
                cx.new(|cx| InputState::new(window, cx).default_value(message)),
            )
        });
        let edits = tag
            .iter()
            .flat_map(|(name, message)| [name.clone(), message.clone()])
            .map(|input| {
                cx.subscribe(&input, |_, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify()
                    }
                })
            })
            .collect();
        FinishForm {
            delete: kind.delete,
            push: kind.push,
            kind,
            branch,
            targets,
            tag,
            remote,
            shared,
            by_pull: by_pull.is_some(),
            via_pull: false,
            refs,
            _edits: edits,
        }
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let ready = form.read(cx).ready(cx).is_some();
        let via_pull = form.read(cx).via_pull;
        let form_on_ok = form.clone();
        let repository = repository.clone();
        let by_pull = by_pull.clone();
        let (label, icon) = match via_pull {
            true => ("Push and open pull request".to_owned(), IconName::GitPullRequest),
            false => (button.clone(), IconName::GitMerge),
        };
        dialog
            .title(title.clone())
            .w(px(WIDTH))
            .child(form.clone())
            .footer(
                DialogFooter::new()
                    .child(DialogClose::new().trigger(|button| button.label("Cancel")))
                    .child(
                        DialogAction::new().child(
                            Button::new("finish-flow-branch")
                                .primary()
                                .icon(icon)
                                .label(label)
                                .disabled(!ready),
                        ),
                    ),
            )
            .on_ok(move |_, window, cx| {
                let Some(finish) = form_on_ok.read(cx).ready(cx) else {
                    return false;
                };
                match (form_on_ok.read(cx).via_pull, by_pull.clone()) {
                    (true, Some(open)) => window.defer(cx, move |window, cx| open(finish, window, cx)),
                    _ => repository.update(cx, |repository, cx| repository.finish_flow(finish, cx)),
                }
                true
            })
    });
}
