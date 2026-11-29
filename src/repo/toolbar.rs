use gpui_kit::{
    Anchor, AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
        notification::Notification,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::ui::nodding_logo;
use super::{
    operation::{Operated, Operation, Outcome},
    repository::Repository,
};
use crate::{
    git::{PullMode, Repo},
    ui::{Handler, Look as _, handler},
};

const HEIGHT: f32 = 48.;
const BUTTON_HEIGHT: f32 = 40.;
const BUTTON_MIN_WIDTH: f32 = 56.;
const FIND_INSET: f32 = 12.;
const CARET_WIDTH: f32 = 16.;
const SEPARATOR_HEIGHT: f32 = 24.;
const PULL_MENU_WIDTH: f32 = 280.;
const PULL_SPLIT: &str = "toolbar-pull-split";
const OTHER_HALF_HOVER_OPACITY: f32 = 0.25;
const FLOW_GROUP_AT: usize = 3;
const FLOW_TOOLTIP: &str = "Start and finish feature, release and hotfix branches";
const STOP: &str = "Stop";
const NO_FINISH: &str = "The checked-out branch has no finish";
const GROUPS: [&[Operation]; 3] = [
    &[Operation::Pull, Operation::Push],
    &[Operation::Branch],
    &[Operation::Stash, Operation::Pop],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlowAction {
    SetUp,
    Start,
    Finish,
    Settings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ToolbarState {
    open: bool,
    busy: bool,
    running: Option<Operation>,
    on_branch: bool,
    has_commit: bool,
    has_changes: bool,
    has_stash: bool,
    underway: bool,
    pull_mode: PullMode,
    flow_set: bool,
}

impl ToolbarState {
    pub(crate) fn of(repository: &Repository) -> Self {
        let history = repository.history();
        Self {
            open: history.is_some() && repository.repo().is_some_and(Repo::has_work_tree),
            busy: repository.is_writing(),
            running: repository.running(),
            on_branch: history.is_some_and(|history| history.branch.is_some()),
            has_commit: history.is_some_and(|history| history.head_id.is_some()),
            has_changes: repository.has_changes(),
            has_stash: repository.has_stash(),
            underway: repository.underway().is_some(),
            pull_mode: repository.pull_mode(),
            flow_set: repository.flow().is_some(),
        }
    }

    fn enabled(&self, operation: Operation) -> bool {
        let settled = !self.underway;
        let possible = match operation {
            Operation::Pull => settled && (self.on_branch || self.pull_mode == PullMode::FetchOnly),
            Operation::Push => settled && self.on_branch && self.has_commit,
            Operation::Branch => self.has_commit,
            Operation::Stash => settled && self.has_changes && self.has_commit,
            Operation::Pop => settled && self.has_stash,
        };
        self.open && !self.busy && possible
    }

    fn is_running(&self, operation: Operation) -> bool {
        self.running == Some(operation)
    }
}

#[derive(IntoElement)]
pub(crate) struct RepoToolbar {
    state: ToolbarState,
    on_run: Option<Handler<Operation>>,
    on_stop: Option<Handler<Operation>>,
    on_pull_mode: Option<Handler<PullMode>>,
    on_find: Option<Handler<()>>,
    on_flow: Option<Handler<FlowAction>>,
    flow_finish: Option<SharedString>,
    finding: bool,
}

impl RepoToolbar {
    pub(crate) fn new(state: ToolbarState) -> Self {
        Self {
            state,
            on_run: None,
            on_stop: None,
            on_pull_mode: None,
            on_find: None,
            on_flow: None,
            flow_finish: None,
            finding: false,
        }
    }

    pub(crate) fn on_find(
        mut self,
        finding: bool,
        callback: impl Fn(&(), &mut Window, &mut App) + 'static,
    ) -> Self {
        self.finding = finding;
        self.on_find = Some(handler(callback));
        self
    }

    fn find_button(&self) -> Option<AnyElement> {
        let on_find = self.on_find.clone()?;
        Some(
            div()
                .absolute()
                .top(px((HEIGHT - BUTTON_HEIGHT) / 2. - 1.))
                .right(px(FIND_INSET))
                .child(
                    Button::new("toolbar-find")
                        .ghost()
                        .h(px(BUTTON_HEIGHT))
                        .min_w(px(BUTTON_MIN_WIDTH))
                        .px_2()
                        .tooltip("Find in the graph, or in the file you opened  Ctrl+F")
                        .selected(self.finding)
                        .child(
                            v_flex()
                                .items_center()
                                .gap_0p5()
                                .child(Icon::new(IconName::Search))
                                .child(div().xs_text().child("Find")),
                        )
                        .on_click(move |_, window, cx| on_find(&(), window, cx)),
                )
                .into_any_element(),
        )
    }

    pub(crate) fn on_run(
        mut self,
        callback: impl Fn(&Operation, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_run = Some(handler(callback));
        self
    }

    pub(crate) fn on_stop(
        mut self,
        callback: impl Fn(&Operation, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_stop = Some(handler(callback));
        self
    }

    pub(crate) fn on_pull_mode(
        mut self,
        callback: impl Fn(&PullMode, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_pull_mode = Some(handler(callback));
        self
    }

    pub(crate) fn on_flow(
        mut self,
        callback: impl Fn(&FlowAction, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_flow = Some(handler(callback));
        self
    }

    pub(crate) fn flow_finish(mut self, finish: Option<SharedString>) -> Self {
        self.flow_finish = finish;
        self
    }

    fn flow_button(&self, cx: &App) -> AnyElement {
        let set = self.state.flow_set;
        let on_flow = self.on_flow.clone();
        let finish = self.flow_finish.clone();
        let muted = cx.theme().muted_foreground;
        Button::new("toolbar-flow")
            .ghost()
            .h(px(BUTTON_HEIGHT))
            .min_w(px(BUTTON_MIN_WIDTH))
            .px_2()
            .tooltip(FLOW_TOOLTIP)
            .disabled(!self.state.open || self.state.busy)
            .child(
                v_flex()
                    .items_center()
                    .gap_0p5()
                    .child(Icon::new(IconName::GitMerge))
                    .child(
                        h_flex()
                            .gap_0p5()
                            .child(div().xs_text().child("Flow"))
                            .child(Icon::new(IconName::ChevronDown).xsmall().text_color(muted)),
                    ),
            )
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                flow_menu(menu, set, finish.clone(), on_flow.clone())
            })
            .into_any_element()
    }

    fn control(&self, operation: Operation, cx: &App) -> AnyElement {
        match operation {
            Operation::Pull => self.pull_button(cx),
            _ => self.toolbar_button(operation).into_any_element(),
        }
    }

    fn toolbar_button(&self, operation: Operation) -> Button {
        let running = self.state.is_running(operation);
        let glyph = if running {
            nodding_logo().into_any_element()
        } else {
            Icon::new(icon(operation)).into_any_element()
        };
        let on_stop = self.on_stop.clone().filter(|_| running && operation.reaches_a_remote());
        let on_click = on_stop.clone().or_else(|| self.on_run.clone());
        let (label, tip) = match on_stop {
            Some(_) => (STOP, SharedString::from(format!("Stop this {}", operation.label().to_lowercase()))),
            None => (operation.label(), tooltip(operation, self.state.pull_mode)),
        };
        Button::new(button_id(operation))
            .ghost()
            .h(px(BUTTON_HEIGHT))
            .min_w(px(BUTTON_MIN_WIDTH))
            .px_2()
            .tooltip(tip)
            .loading(running && on_stop.is_none())
            .disabled(!running && !self.state.enabled(operation))
            .child(
                v_flex()
                    .items_center()
                    .gap_0p5()
                    .child(glyph)
                    .child(div().xs_text().child(label)),
            )
            .when_some(on_click, |button, on_click| {
                button.on_click(move |_, window, cx| on_click(&operation, window, cx))
            })
    }

    fn pull_button(&self, cx: &App) -> AnyElement {
        let other_half = cx.theme().accent.opacity(OTHER_HALF_HOVER_OPACITY);
        let pull_enabled = self.state.enabled(Operation::Pull);
        let mode = self.state.pull_mode;
        let on_pull_mode = self.on_pull_mode.clone();
        h_flex()
            .group(PULL_SPLIT)
            .child(
                self.toolbar_button(Operation::Pull)
                    .rounded_r(px(0.))
                    .when(pull_enabled, |button| {
                        button.group_hover(PULL_SPLIT, |style| style.bg(other_half))
                    }),
            )
            .child(
                Button::new("toolbar-pull-mode")
                    .ghost()
                    .xsmall()
                    .icon(IconName::ChevronDown)
                    .h(px(BUTTON_HEIGHT))
                    .w(px(CARET_WIDTH))
                    .rounded_l(px(0.))
                    .tooltip("Choose how Pull works")
                    .disabled(!self.state.open)
                    .when(self.state.open, |button| {
                        button.group_hover(PULL_SPLIT, |style| style.bg(other_half))
                    })
                    .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                        pull_mode_menu(menu, mode, on_pull_mode.clone())
                    }),
            )
            .into_any_element()
    }
}

impl RenderOnce for RepoToolbar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let border = cx.theme().border;
        let mut items = Vec::with_capacity(GROUPS.len() * 2);
        for (ix, group) in GROUPS.into_iter().enumerate() {
            if ix > 0 {
                items.push(separator(border));
            }
            let controls = group.iter().map(|&operation| self.control(operation, cx));
            items.push(h_flex().gap_1().children(controls).into_any_element());
        }
        if self.on_flow.is_some() {
            items.insert(FLOW_GROUP_AT, self.flow_button(cx));
            items.insert(FLOW_GROUP_AT, separator(border));
        }
        let find = self.find_button();
        h_flex()
            .relative()
            .flex_none()
            .h(px(HEIGHT))
            .justify_center()
            .gap_2()
            .bg(cx.theme().background)
            .border_b_1()
            .border_color(border)
            .children(items)
            .children(find)
    }
}

fn separator(color: gpui_kit::Hsla) -> AnyElement {
    div()
        .w(px(1.))
        .h(px(SEPARATOR_HEIGHT))
        .bg(color)
        .into_any_element()
}

fn flow_menu(
    menu: PopupMenu,
    set: bool,
    finish: Option<SharedString>,
    on_flow: Option<Handler<FlowAction>>,
) -> PopupMenu {
    let item = |label: SharedString, action: FlowAction| {
        let on_flow = on_flow.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            if let Some(on_flow) = &on_flow {
                on_flow(&action, window, cx)
            }
        })
    };
    match set {
        true => menu
            .item(item("Start…".into(), FlowAction::Start))
            .item(match finish {
                Some(finish) => item(finish, FlowAction::Finish),
                None => PopupMenuItem::new(NO_FINISH).disabled(true),
            })
            .separator()
            .item(item("Flow settings…".into(), FlowAction::Settings)),
        false => menu.item(item("Set up flow…".into(), FlowAction::SetUp)),
    }
}

fn pull_mode_menu(
    menu: PopupMenu,
    current: PullMode,
    on_pull_mode: Option<Handler<PullMode>>,
) -> PopupMenu {
    let item = |mode: PullMode| {
        let on_pull_mode = on_pull_mode.clone();
        PopupMenuItem::element(move |_, cx| {
            v_flex().child(mode_label(mode)).child(
                div()
                    .xs_text()
                    .text_color(cx.theme().muted_foreground)
                    .child(mode_about(mode)),
            )
        })
        .checked(mode == current)
        .on_click(move |_, window, cx| {
            if let Some(on_pull_mode) = &on_pull_mode {
                on_pull_mode(&mode, window, cx)
            }
        })
    };
    menu.min_w(px(PULL_MENU_WIDTH))
        .label("Pull mode")
        .item(item(PullMode::FastForwardIfPossible))
        .item(item(PullMode::FastForwardOnly))
        .item(item(PullMode::Rebase))
        .separator()
        .item(item(PullMode::FetchOnly))
}

pub(crate) fn notification(operated: &Operated) -> Option<Notification> {
    Some(match &operated.outcome {
        Ok(Outcome::Done(message) | Outcome::WorktreeAdded { done: message, .. }) => {
            Notification::success(message.clone())
        }
        Ok(Outcome::Warning { title, message }) => Notification::warning(message.clone())
            .title(title.clone())
            .autohide(false),
        Ok(
            Outcome::Stopped
            | Outcome::Behind(_)
            | Outcome::UpstreamRewritten { .. }
            | Outcome::Quiet,
        ) => return None,
        Err(failure) => Notification::error(failure.message())
            .title(operated.failed.clone())
            .autohide(false),
    })
}

fn button_id(operation: Operation) -> &'static str {
    match operation {
        Operation::Pull => "toolbar-pull",
        Operation::Push => "toolbar-push",
        Operation::Branch => "toolbar-branch",
        Operation::Stash => "toolbar-stash",
        Operation::Pop => "toolbar-pop",
    }
}

fn icon(operation: Operation) -> IconName {
    match operation {
        Operation::Pull => IconName::ArrowDownToLine,
        Operation::Push => IconName::ArrowUpFromLine,
        Operation::Branch => IconName::GitBranchPlus,
        Operation::Stash => IconName::Archive,
        Operation::Pop => IconName::ArchiveRestore,
    }
}

fn tooltip(operation: Operation, mode: PullMode) -> SharedString {
    match operation {
        Operation::Pull => format!("Pull: {}", mode_label(mode).to_lowercase()).into(),
        Operation::Push => "Send your new commits to the upstream branch".into(),
        Operation::Branch => "Create a branch where HEAD is and switch to it".into(),
        Operation::Stash => "Put every uncommitted change aside, untracked files included".into(),
        Operation::Pop => "Bring back the latest stash and drop it".into(),
    }
}

pub(super) fn mode_label(mode: PullMode) -> &'static str {
    match mode {
        PullMode::FastForwardIfPossible => "Fast-forward if possible",
        PullMode::FastForwardOnly => "Fast-forward only",
        PullMode::Rebase => "Rebase",
        PullMode::FetchOnly => "Fetch only",
    }
}

fn mode_about(mode: PullMode) -> &'static str {
    match mode {
        PullMode::FastForwardIfPossible => "Merges when the branches have diverged",
        PullMode::FastForwardOnly => "Stops when the branches have diverged",
        PullMode::Rebase => "Replays your commits on top of the upstream ones",
        PullMode::FetchOnly => "Updates the remote branches, leaves yours alone",
    }
}

#[cfg(test)]
mod tests {
    use super::{Operation, ToolbarState};
    use crate::git::PullMode;

    fn ready() -> ToolbarState {
        ToolbarState {
            open: true,
            on_branch: true,
            has_commit: true,
            has_changes: true,
            ..ToolbarState::default()
        }
    }

    fn enabled(state: ToolbarState) -> Vec<Operation> {
        [
            Operation::Pull,
            Operation::Push,
            Operation::Branch,
            Operation::Stash,
            Operation::Pop,
        ]
        .into_iter()
        .filter(|&operation| state.enabled(operation))
        .collect()
    }

    #[test]
    fn pop_waits_for_a_stash_and_stash_for_changes() {
        use Operation::*;
        assert_eq!(enabled(ready()), [Pull, Push, Branch, Stash]);
        let clean_with_a_stash = ToolbarState {
            has_changes: false,
            has_stash: true,
            ..ready()
        };
        assert_eq!(enabled(clean_with_a_stash), [Pull, Push, Branch, Pop]);
    }

    #[test]
    fn a_detached_head_can_only_fetch_branch_and_stash() {
        use Operation::*;
        let detached = ToolbarState {
            on_branch: false,
            ..ready()
        };
        assert_eq!(enabled(detached), [Branch, Stash]);
        let fetching = ToolbarState {
            pull_mode: PullMode::FetchOnly,
            ..detached
        };
        assert_eq!(enabled(fetching), [Pull, Branch, Stash]);
    }

    #[test]
    fn nothing_runs_while_git_writes_or_before_the_repository_is_read() {
        let writing = ToolbarState {
            busy: true,
            running: Some(Operation::Pull),
            ..ready()
        };
        assert!(enabled(writing).is_empty());
        assert!(writing.is_running(Operation::Pull));
        let unread = ToolbarState {
            open: false,
            ..ready()
        };
        assert!(enabled(unread).is_empty());
    }
}
