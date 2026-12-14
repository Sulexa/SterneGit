mod behind_dialog;
mod branch_dialog;
mod branch_menu;
mod changes_list;
mod commit_files;
mod commit_find;
mod commit_form;
mod commit_menu;
mod commit_panel;
mod commit_search;
mod compare;
mod discard_dialog;
mod file_diff_panel;
mod file_history;
mod fix_preview;
mod file_menu;
mod file_tree;
mod flow_dialog;
mod flow_start_dialog;
mod flow_finish_dialog;
mod history_list;
mod hunk_actions;
mod long_lines;
mod merge_editor;
mod merge_objects;
mod merge_text;
mod message_editor;
mod navigation;
mod operation;
mod operation_bar;
mod patch_view;
mod picked_panel;
mod pulls;
mod reader_choice;
mod ref_menus;
mod ref_tree;
mod refs_list;
mod repository;
mod agent_answer;
mod review_note;
mod review_notes;
mod saved_folds;
mod several_refs;
mod squash_dialog;
mod stash_menu;
mod status_bar;
mod tag_dialog;
mod tag_menu;
mod toolbar;
mod worktree_bar;
mod worktree_dialog;
mod worktree_menu;
mod worktrees_panel;

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
};

use sternegit_protocol::{PullSummary, StateFilter};
use gix::ObjectId;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollStrategy,
    SharedString, Styled as _, Subscription, Task, UniformListScrollHandle, Window,
    component::{
        WindowExt as _,
        button::Button,
        diff::DiffFile,
        notification::Notification,
        resizable::{h_resizable, resizable_panel},
        v_flex,
    },
    div,
};

use crate::{
    accounts,
    actions::{
        CloseDiff, CopyHash, DiscardPicked, FILES_CONTEXT, Fetch, FileAbove, FileBelow, Find, FindNext,
        FindPrevious, NewerCommit, NextChange, NextFile, OlderCommit, PickNewerCommit,
        PickOlderCommit, PreviousChange, PreviousFile, Refresh, WholeWindow,
    },
    git::{
        Baseline, ChangeKind, Commit, FileChange, FileCommit, HISTORY_LIMIT, History, NamedRemote,
        PullMode, RefKind, RefLabel, ResetMode, Scope, Side, Stash, WorkingChanges, Worktree, short_id,
    },
    app::{connectors::Connectors, readers::Readers},
    hosting::{
        AccountQuestion, Fix, SignInStart, account_bar, account_question, open_publish,
        open_sign_in,
    },
    review::{self, NoteState, Placed},
    ui::{
        self, Failure, FileView, Folded, Handler, Look as _, Notice, Pick, Picked, PickedFor,
        counted, handler, run_in_background, thousands,
    },
};
use behind_dialog::{open_behind_dialog, open_rewritten_dialog};
use branch_dialog::{open_branch_dialog, open_branch_dialog_at};
use commit_menu::{
    CommitAction, CommitMenu, PickedAction, confirm_reset_hard, copy_commit_hashes,
    copy_commit_message, copy_commit_messages,
};
use tag_dialog::open_tag_dialog;
use tag_menu::{
    TagAction, TagMenu, confirm_delete as confirm_delete_tag,
    confirm_delete_there as confirm_delete_tag_there, copy_tag_name,
};
use stash_menu::{StashAction, StashMenu};
use branch_menu::{BranchAction, BranchMenu, PullOffers, confirm_delete, copy_branch_name, flow_starts};
use changes_list::{ChangesList, SideFolds, SideScrolls};
use discard_dialog::{Discarded, confirm_discard, confirm_discard_all, picked_to_discard};
use commit_find::CommitFind;
use commit_form::CommitForm;
use commit_panel::{CommitPanel, OpenCommitFile, ShowFileHistory, copy_commit_hash};
use compare::{Direction, FilePlace, Position};
use file_diff_panel::{CommitNames, FileDiffEvent, FileDiffPanel, Resolution};
use file_history::{FileHistory, HistorySource};
use commit_files::{commit_file_rows, side_files_of};
use file_tree::{FileTreeRow, file_rows, row_of_file};
use history_list::HistoryList;
use navigation::{OpenFile, Step, Target};
use operation::{Finish, Operation, Outcome};
use operation_bar::OperationBar;
use picked_panel::{PickedPanel, SelectPickedCommit};
use pulls::{
    CreatePull, Hosting, Listing, PullMarks, PullView, PullViewEvent, Pulls, PullsSection, Reach,
    SectionState, filter_label, marks_for, open_create_pull,
};
use ref_tree::RefGroup;
use refs_list::{RefsList, Several, WorktreeSection, shown_keys};
use several_refs::{PickedRefs, PickedRefsMenu, RefKey, RefPick, RefsAction, graph_pick};
pub(crate) use repository::{Repository, RepositoryEvent};
use message_editor::{NOT_SAVED, message_saved};
use repository::{Reworded, Squashed};
use squash_dialog::{NOT_SQUASHED, open_squash_dialog, squashed};
use saved_folds::LeftPaneFolds;
use status_bar::RepoStatusBar;
use toolbar::{RepoToolbar, ToolbarState, notification};
use worktree_bar::worktree_bar;
use worktree_dialog::open_worktree_dialog;
use flow_dialog::open_flow_dialog;
use flow_start_dialog::open_start_dialog;
use flow_finish_dialog::open_finish_dialog;
use worktree_menu::{WorktreeAction, WorktreeMenu, confirm_remove, open_lock_dialog};
use worktrees_panel::open_worktrees_panel;

#[derive(Clone)]
enum Openable {
    Working(Side, FileChange),
    Commit(DiffFile),
    Pull(DiffFile),
}

#[derive(Clone, Copy)]
enum Folds {
    Ignored,
    Kept,
}

impl Folds {
    fn applied<'a>(
        self,
        folded: &'a Folded<SharedString>,
        unfolded: &'a Folded<SharedString>,
    ) -> &'a Folded<SharedString> {
        match self {
            Folds::Ignored => unfolded,
            Folds::Kept => folded,
        }
    }
}

struct PullPane {
    view: Entity<PullView>,
    _subscriptions: [Subscription; 2],
}

pub(crate) enum RepoViewEvent {
    OpenWorktree(PathBuf),
}

struct Working {
    repository: Entity<Repository>,
    commit_form: Entity<CommitForm>,
    folded: SideFolds,
    scrolls: SideScrolls,
    picked: PickedFor<OpenFile>,
}

impl Working {
    fn new(repository: Entity<Repository>, commit_form: Entity<CommitForm>) -> Self {
        Self {
            repository,
            commit_form,
            folded: SideFolds::default(),
            scrolls: SideScrolls::default(),
            picked: PickedFor::default(),
        }
    }
}

struct Elsewhere {
    location: Arc<Path>,
    working: Working,
    _events: Subscription,
}

pub(crate) struct RepoView {
    repository: Entity<Repository>,
    target: Target,
    left_pane: LeftPaneFolds,
    ref_pick: RefPick,
    here: Working,
    elsewhere: Option<Elsewhere>,
    commit_panel: Entity<CommitPanel>,
    picked_panel: Entity<PickedPanel>,
    file_diff: Entity<FileDiffPanel>,
    file_history: Option<FileHistory>,
    whole_window: bool,
    whole_window_for_conflicts: bool,
    follow_conflicts: bool,
    middle_focus: FocusHandle,
    file_history_focus: FocusHandle,
    files_focus: FocusHandle,
    history_scroll: UniformListScrollHandle,
    refs_scroll: UniformListScrollHandle,
    remote_urls: Vec<String>,
    remotes_read: bool,
    account_question: Option<AccountQuestion>,
    question_dismissed: bool,
    connections_seen: usize,
    reading_remotes: Option<Task<()>>,
    pulls: Entity<Pulls>,
    pull_pane: Option<PullPane>,
    commit_find: CommitFind,
    _subscriptions: [Subscription; 10],
}

impl EventEmitter<RepoViewEvent> for RepoView {}

impl RepoView {
    pub(crate) fn new(path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let left_pane = LeftPaneFolds::load(&path);
        let repository = cx.new(|_| Repository::new(path));
        let commit_panel = cx.new(|_| CommitPanel::new(repository.clone()));
        let picked_panel = cx.new(|_| PickedPanel::default());
        let commit_form = cx.new(|cx| CommitForm::new(repository.clone(), window, cx));
        let file_diff = cx.new(|cx| FileDiffPanel::new(repository.clone(), cx));
        let pulls = cx.new(|cx| Pulls::new(repository.clone(), cx));
        let subscriptions = [
            cx.subscribe_in(&repository, window, |this, _, event, window, cx| match event {
                RepositoryEvent::HistoryRead => this.on_history_read(cx),
                RepositoryEvent::ChangesRead => this.on_changes_read(cx),
                RepositoryEvent::WorktreesRead => this.reread_worktree_if_stale(cx),
                RepositoryEvent::Committed | RepositoryEvent::Fetched => {}
                RepositoryEvent::Unpublished => open_publish(this.repository.clone(), window, cx),
                RepositoryEvent::Operated(operated) => {
                    match &operated.outcome {
                        Ok(Outcome::Stopped) => this.follow_conflicts = true,
                        Ok(Outcome::WorktreeAdded { open: Some(folder), .. }) => {
                            cx.emit(RepoViewEvent::OpenWorktree(folder.clone()))
                        }
                        Ok(Outcome::Behind(behind)) => open_behind_dialog(
                            this.repository.clone(),
                            behind.clone(),
                            window,
                            cx,
                        ),
                        Ok(Outcome::UpstreamRewritten {
                            rewritten,
                            then_push,
                        }) => open_rewritten_dialog(
                            this.repository.clone(),
                            rewritten.clone(),
                            *then_push,
                            window,
                            cx,
                        ),
                        _ => {}
                    }
                    if let Some(notification) = notification(operated) {
                        window.push_notification(notification, cx)
                    }
                }
                RepositoryEvent::Reworded(reworded) => this.on_reworded(reworded, window, cx),
                RepositoryEvent::Squashed(done) => this.on_squashed(done, window, cx),
                RepositoryEvent::PullModeNotSaved(failure) => window.push_notification(
                    Notification::error(failure.message())
                        .title("Couldn't save the pull mode")
                        .autohide(false),
                    cx,
                ),
            }),
            cx.subscribe_in(
                &file_diff,
                window,
                |this, _, event: &FileDiffEvent, window, cx| match event {
                    FileDiffEvent::Close => this.close(window, cx),
                    FileDiffEvent::WholeWindow => this.toggle_whole_window(window, cx),
                    FileDiffEvent::StepFile(direction) => {
                        this.step_file(*direction, Folds::Ignored, cx)
                    }
                    FileDiffEvent::Resolve(change, resolution) => {
                        this.resolve(change.clone(), resolution, cx)
                    }
                },
            ),
            cx.subscribe_in(&commit_panel, window, |this, _, OpenCommitFile(file), window, cx| {
                this.open_commit_file(file.clone(), cx);
                this.focus_files(window, cx)
            }),
            cx.subscribe_in(&commit_panel, window, |this, _, ShowFileHistory(file), window, cx| {
                this.open_commit_file_history(file.clone(), window, cx)
            }),
            cx.subscribe_in(&picked_panel, window, |this, _, OpenCommitFile(file), window, cx| {
                this.open_picked_file(file.clone(), cx);
                this.focus_files(window, cx)
            }),
            cx.subscribe(&picked_panel, |this, _, SelectPickedCommit(id), cx| {
                this.show_commit(*id, cx)
            }),
            cx.observe(&commit_panel, |this, _, cx| {
                this.open_history_file(cx);
                this.place_file(cx)
            }),
            cx.observe_global::<Readers>(|this, cx| {
                this.repository.update(cx, |repository, cx| repository.check_for_changes(cx));
                cx.notify();
            }),
            cx.observe_global::<Connectors>(|this, cx| {
                this.ask_which_account(cx);
                this.fetch_once_connected(cx);
            }),
            cx.observe(&pulls, |_, _, cx| cx.notify()),
        ];
        Self {
            repository: repository.clone(),
            target: Target::Nothing,
            left_pane,
            ref_pick: RefPick::default(),
            here: Working::new(repository.clone(), commit_form),
            elsewhere: None,
            commit_panel,
            picked_panel,
            file_diff,
            file_history: None,
            whole_window: false,
            whole_window_for_conflicts: false,
            follow_conflicts: false,
            middle_focus: cx.focus_handle().tab_stop(true),
            file_history_focus: cx.focus_handle(),
            files_focus: cx.focus_handle(),
            history_scroll: UniformListScrollHandle::new(),
            refs_scroll: UniformListScrollHandle::new(),
            remote_urls: Vec::new(),
            remotes_read: false,
            account_question: None,
            question_dismissed: false,
            connections_seen: Connectors::of(cx).connections(),
            reading_remotes: None,
            pulls,
            pull_pane: None,
            commit_find: CommitFind::default(),
            _subscriptions: subscriptions,
        }
    }

    fn read_remotes(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = self.repository.read(cx).repo().cloned() else {
            return;
        };
        self.reading_remotes = Some(run_in_background(
            cx,
            move || repo.named_remotes(),
            |this, remotes: Vec<NamedRemote>, cx| {
                this.reading_remotes = None;
                let urls: Vec<String> = remotes.iter().map(|remote| remote.url.clone()).collect();
                let remote_connected =
                    this.remotes_read && urls.iter().any(|url| !this.remote_urls.contains(url));
                this.remotes_read = true;
                this.pulls.update(cx, |pulls, cx| pulls.track(remotes, cx));
                if this.remote_urls != urls {
                    this.remote_urls = urls;
                    this.ask_which_account(cx);
                }
                if remote_connected {
                    this.repository
                        .update(cx, |repository, cx| repository.fetch_unattended(cx));
                }
            },
        ));
    }

    fn ask_which_account(&mut self, cx: &mut Context<Self>) {
        let asked = account_question(&self.remote_urls, cx);
        let same_question = |known: &AccountQuestion| {
            asked
                .as_ref()
                .is_some_and(|asked| asked.host == known.host && asked.owner == known.owner && asked.accounts == known.accounts)
        };
        if self.account_question.as_ref().is_some_and(same_question) {
            return;
        }
        self.account_question = asked;
        cx.notify();
    }

    fn fetch_once_connected(&mut self, cx: &mut Context<Self>) {
        let connectors = Connectors::of(cx);
        let connected = connectors.connected_after(self.connections_seen);
        if connected.is_empty() {
            return;
        }
        let book = connectors.book_copy();
        let serves_this_repository = connected
            .iter()
            .any(|account| accounts::serves(&book, &self.remote_urls, account));
        self.connections_seen = connectors.connections();
        if serves_this_repository {
            self.repository
                .update(cx, |repository, cx| repository.fetch_unattended(cx));
        }
    }

    fn account_choice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let question = self.account_question.as_ref().filter(|_| !self.question_dismissed)?;
        Some(account_bar(
            question,
            ui::handler(cx.listener(|this, ix: &usize, _, cx| {
                if let Some(question) = &mut this.account_question {
                    question.chosen = *ix;
                    cx.notify();
                }
            })),
            ui::handler(cx.listener(|this, _: &(), _, cx| {
                this.question_dismissed = true;
                cx.notify();
            })),
            cx,
        ))
    }

    pub(crate) fn repository(&self) -> &Entity<Repository> {
        &self.repository
    }

    pub(crate) fn focus_handle(&self) -> FocusHandle {
        self.middle_focus.clone()
    }

    pub(crate) fn copy_hash(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.target.commit() {
            copy_commit_hash(id, window, cx);
        } else if let (Some(picked), Some(history)) = (self.target.several(), self.repository.read(cx).history()) {
            copy_commit_hashes(&history.in_graph_order(picked.keys()), window, cx);
        }
    }

    fn on_history_read(&mut self, cx: &mut Context<Self>) {
        self.reread_worktree_if_stale(cx);
        self.read_remotes(cx);
        self.find_commits_again(cx);
        if self.file_history.is_some() {
            self.reread_file_history(cx);
            return;
        }
        let repository = self.repository.read(cx);
        let changes = repository.changes().map(Arc::as_ref);
        let surviving = match repository.history() {
            Some(history) => self.target.after_history_read(history, changes),
            None => Target::Nothing,
        };
        let worktree_gone = self.elsewhere.as_ref().is_some_and(|elsewhere| {
            repository
                .history()
                .is_none_or(|history| history.worktree(&elsewhere.location).is_none())
        });
        if worktree_gone {
            self.elsewhere = None;
        }
        match surviving {
            Target::Commit { id, .. } => self.show_commit(id, cx),
            Target::Commits { .. } => self.show_picked(surviving, cx),
            Target::Nothing => {
                self.target = Target::Nothing;
                self.pull_pane = None;
                self.commit_panel.update(cx, |panel, cx| panel.clear(cx));
                self.file_diff.update(cx, |panel, cx| panel.close(cx));
            }
            working_tree => self.target = working_tree,
        }
        cx.notify();
    }

    fn on_changes_read(&mut self, cx: &mut Context<Self>) {
        let repository = self.repository.read(cx);
        let (Some(repo), Some(history), Some(changes)) = (
            repository.repo().cloned(),
            repository.history().cloned(),
            repository.changes().cloned(),
        ) else {
            return;
        };
        self.here
            .picked
            .retain(|file| changes.find(file.side, &file.path).is_some());
        let target = self.target.after_changes_read(&changes, &history);
        match target {
            Target::Commit { id, .. } if self.target.commit() != Some(id) => {
                self.show_commit(id, cx)
            }
            Target::WorkingTree { open } => {
                let followed = open.as_ref().and_then(|file| {
                    let change = changes.find(file.side, &file.path)?;
                    Some((file.side, change.clone()))
                });
                self.target = Target::WorkingTree { open };
                let here = self.repository.clone();
                self.file_diff.update(cx, |panel, cx| match followed {
                    Some((side, change)) => {
                        panel.use_repository(here);
                        panel.open_working_file(&repo, change, side, cx)
                    }
                    None => panel.close(cx),
                });
            }
            target => self.target = target,
        }
        if self.follow_conflicts {
            self.follow_conflicts_in(&changes, cx);
        }
        self.place_file(cx);
        cx.notify();
    }

    fn follow_conflicts_in(&mut self, changes: &WorkingChanges, cx: &mut Context<Self>) {
        let open = match &self.target {
            Target::WorkingTree { open } => open.clone(),
            _ => None,
        };
        let on_a_conflict = open
            .as_ref()
            .is_some_and(|open| open.side == Side::Unstaged && changes.is_conflicted(&open.path));
        if on_a_conflict {
            return;
        }
        match changes.conflicted.first().cloned() {
            Some(next) => self.open_working_file(Side::Unstaged, next, cx),
            None => {
                self.follow_conflicts = false;
                if !self.target.is_working_tree() {
                    self.target = Target::WorkingTree { open: None };
                }
                self.close_file(cx);
            }
        }
    }

    fn resolve(&mut self, change: FileChange, resolution: &Resolution, cx: &mut Context<Self>) {
        self.follow_conflicts = true;
        self.repository.update(cx, |repository, cx| match resolution {
            Resolution::Text(text) => repository.resolve(change, text.clone(), cx),
            Resolution::Keep(version) => repository.keep(change, *version, cx),
        });
    }

    fn finish_underway(&mut self, finish: Finish, cx: &mut Context<Self>) {
        if finish == Finish::Continue {
            self.follow_conflicts = true;
        }
        self.repository
            .update(cx, |repository, cx| repository.finish_underway(finish, cx));
    }

    fn on_reworded(&mut self, reworded: &Reworded, window: &mut Window, cx: &mut Context<Self>) {
        match reworded.outcome.as_ref() {
            Ok(now) => {
                window.push_notification(
                    Notification::success(message_saved(reworded.id, *now)),
                    cx,
                );
                if self.target.commit() == Some(reworded.id) {
                    self.target = Target::at_commit(*now);
                    self.file_diff.update(cx, |panel, cx| panel.close(cx));
                }
            }
            Err(failure) if !self.commit_panel.read(cx).is_editing(reworded.id, cx) => window
                .push_notification(
                    Notification::error(failure.message())
                        .title(NOT_SAVED)
                        .autohide(false),
                    cx,
                ),
            Err(_) => {}
        }
    }

    fn on_squashed(&mut self, done: &Squashed, window: &mut Window, cx: &mut Context<Self>) {
        match done.outcome.as_ref() {
            Ok(now) => {
                window.push_notification(Notification::success(squashed(done.count, *now)), cx);
                self.target = Target::at_commit(*now);
                self.file_diff.update(cx, |panel, cx| panel.close(cx));
            }
            Err(failure) => window.push_notification(
                Notification::error(failure.message())
                    .title(NOT_SQUASHED)
                    .autohide(false),
                cx,
            ),
        }
    }

    fn pick_commit(&mut self, id: ObjectId, pick: Pick, cx: &mut Context<Self>) {
        self.ref_pick = RefPick::default();
        if pick == Pick::Only {
            self.select_commit(id, cx);
            return;
        }
        let Some(history) = self.repository.read(cx).history().cloned() else {
            return;
        };
        if let Some(next) = self.target.after_pick(id, pick, &history.pickable()) {
            self.go_to(next, cx);
        }
    }

    fn grow_pick(&mut self, step: Step, cx: &mut Context<Self>) {
        if self.file_history.is_some() {
            return;
        }
        let Some(history) = self.repository.read(cx).history().cloned() else {
            return;
        };
        let Some(next) = self.target.grown(step, &history) else {
            return;
        };
        let cursor = next.picked().cursor().and_then(|id| history.row_of(id));
        self.go_to(next, cx);
        if let Some(row) = cursor {
            self.history_scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
    }

    fn go_to(&mut self, next: Target, cx: &mut Context<Self>) {
        match next {
            Target::Commit { id, .. } => self.show_commit(id, cx),
            Target::Commits { .. } => {
                self.pull_pane = None;
                self.file_diff.update(cx, |panel, cx| panel.close(cx));
                self.show_picked(next, cx);
            }
            Target::Nothing | Target::WorkingTree { .. } | Target::Worktree { .. } | Target::Pull { .. } => {}
        }
    }

    fn show_picked(&mut self, target: Target, cx: &mut Context<Self>) {
        let repository = self.repository.read(cx);
        let (Some(repo), Some(history), Some(picked)) =
            (repository.repo().cloned(), repository.history().cloned(), target.several().cloned())
        else {
            return;
        };
        let newest_first = history.in_graph_order(picked.keys());
        let line = history.line_of(&newest_first);
        let commits = history.picked_commits(&newest_first);
        if target.has_open_file() != self.target.has_open_file() || self.target.several() != Some(&picked) {
            self.file_diff.update(cx, |panel, cx| panel.close(cx));
        }
        self.target = target;
        self.picked_panel
            .update(cx, |panel, cx| panel.show(&repo, commits, line, cx));
        cx.notify();
    }

    fn scroll_to_working_file(&self, side: Side, path: &str, cx: &App) {
        let working = self.working();
        let Some(changes) = working.repository.read(cx).changes() else {
            return;
        };
        let paths = changes.files(side).iter().map(|change| change.path.as_ref());
        if let Some(row) = row_of_file(FileView::current(cx), paths, working.folded.of(side), path) {
            working
                .scrolls
                .of(side)
                .scroll_to_item(row, ScrollStrategy::Nearest);
        }
    }

    fn open_picked_file(&mut self, file: DiffFile, cx: &mut Context<Self>) {
        let (compared, count) = {
            let panel = self.picked_panel.read(cx);
            (panel.compared(), panel.count())
        };
        let Some((newest, base)) = compared else {
            return;
        };
        let Target::Commits { open, .. } = &mut self.target else {
            return;
        };
        let path = file.path().clone();
        *open = Some(path.clone());
        self.picked_panel
            .update(cx, |panel, cx| panel.mark_open(Some(path), cx));
        let names = CommitNames {
            shown_in: format!("{} commits", thousands(count)).into(),
            after: short_id(newest),
        };
        let meta = self.picked_panel.read(cx).files().and_then(|files| first_side_file(&files, &file, cx));
        let here = self.repository.clone();
        self.file_diff.update(cx, |panel, cx| {
            panel.use_repository(here);
            panel.open_commit_file(newest, Baseline::Commit(base), names, file, meta, cx)
        });
        self.place_file(cx);
        cx.notify();
    }

    fn select_commit(&mut self, id: ObjectId, cx: &mut Context<Self>) {
        if self.target.commit() == Some(id) {
            self.close_file(cx);
        } else {
            self.show_commit(id, cx);
        }
    }

    fn show_commit(&mut self, id: ObjectId, cx: &mut Context<Self>) {
        let repository = self.repository.read(cx);
        let (Some(repo), Some(history)) =
            (repository.repo().cloned(), repository.history().cloned())
        else {
            return;
        };
        let Some(row) = history.row_of(&id) else {
            return;
        };
        if self.target.commit() != Some(id) {
            self.target = Target::at_commit(id);
            self.pull_pane = None;
            self.file_diff.update(cx, |panel, cx| panel.close(cx));
        }
        self.commit_panel
            .update(cx, |panel, cx| panel.show(&repo, &history.commits[row], cx));
        self.history_scroll
            .scroll_to_item(row, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn select_working_tree(&mut self, cx: &mut Context<Self>) {
        if !self.target.is_working_tree() {
            self.close_file(cx);
            self.target = Target::WorkingTree { open: None };
            self.pull_pane = None;
            cx.notify();
        }
    }

    fn working(&self) -> &Working {
        match (&self.target, &self.elsewhere) {
            (Target::Worktree { location, .. }, Some(elsewhere)) if elsewhere.location == *location => {
                &elsewhere.working
            }
            _ => &self.here,
        }
    }

    fn working_mut(&mut self) -> &mut Working {
        let shows_elsewhere = match (&self.target, &self.elsewhere) {
            (Target::Worktree { location, .. }, Some(elsewhere)) => elsewhere.location == *location,
            _ => false,
        };
        match (&mut self.elsewhere, shows_elsewhere) {
            (Some(elsewhere), true) => &mut elsewhere.working,
            _ => &mut self.here,
        }
    }

    fn changed_in(&self, worktree: &Worktree, cx: &App) -> usize {
        let repository = self.repository.read(cx);
        let changes = match worktree.is_here {
            true => repository.changes(),
            false => repository.changes_elsewhere(&worktree.location),
        };
        changes.map_or(0, |changes| changes.file_count())
    }

    fn select_worktree(&mut self, location: Arc<Path>, window: &mut Window, cx: &mut Context<Self>) {
        let repository = self.repository.read(cx);
        let Some(history) = repository.history().cloned() else {
            return;
        };
        let Some(worktree) = history.worktree(&location).cloned() else {
            return;
        };
        let changed = self.changed_in(&worktree, cx) > 0;
        let head = match worktree.is_here {
            true => history.head_id,
            false => worktree.head,
        }
        .filter(|head| history.row_of(head).is_some());
        match (worktree.is_here, changed && !worktree.is_missing, head) {
            (true, true, _) => self.select_working_tree(cx),
            (false, true, _) => self.show_worktree(location, history, window, cx),
            (_, false, Some(head)) => {
                if let Some(row) = history.row_of(&head) {
                    self.reveal_row(head, row, cx)
                }
            }
            (_, false, None) => {}
        }
    }

    fn show_worktree(
        &mut self,
        location: Arc<Path>,
        history: Arc<History>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.target.worktree() == Some(&location) {
            self.close_file(cx);
            return;
        }
        if self.elsewhere.as_ref().is_none_or(|elsewhere| elsewhere.location != location) {
            let folder = location.to_path_buf();
            let repository = cx.new(|_| Repository::changes_of_worktree(folder, history.clone()));
            let commit_form = cx.new(|cx| CommitForm::new(repository.clone(), window, cx));
            let events = cx.subscribe(&repository, |this, _, event, cx| match event {
                RepositoryEvent::ChangesRead => this.on_worktree_changes_read(cx),
                RepositoryEvent::Committed => this
                    .repository
                    .update(cx, |repository, cx| repository.refresh(cx)),
                _ => {}
            });
            repository.update(cx, |repository, cx| repository.refresh(cx));
            self.elsewhere = Some(Elsewhere {
                location: location.clone(),
                working: Working::new(repository, commit_form),
                _events: events,
            });
        } else {
            self.reread_worktree_if_stale(cx);
        }
        self.close_file(cx);
        self.target = Target::Worktree {
            location: location.clone(),
            open: None,
        };
        self.pull_pane = None;
        if let Some(row) = history.changes_row_of(&location) {
            self.history_scroll
                .scroll_to_item(row, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    fn reread_worktree_if_stale(&mut self, cx: &mut Context<Self>) {
        let Some(elsewhere) = &self.elsewhere else {
            return;
        };
        let digest = |changes: Option<&Arc<WorkingChanges>>| changes.map(|changes| changes.digest);
        let read_by_the_poll = digest(self.repository.read(cx).changes_elsewhere(&elsewhere.location));
        let shown = elsewhere.working.repository.clone();
        if read_by_the_poll.is_some() && read_by_the_poll != digest(shown.read(cx).changes()) {
            shown.update(cx, |repository, cx| repository.check_for_changes(cx));
        }
    }

    fn on_worktree_changes_read(&mut self, cx: &mut Context<Self>) {
        let Some(elsewhere) = &self.elsewhere else {
            return;
        };
        let repository = elsewhere.working.repository.clone();
        repository.update(cx, |repository, cx| {
            repository.check_notes(cx);
            repository.check_questions(cx);
        });
        let read = repository.read(cx);
        let (Some(repo), Some(changes)) = (read.repo().cloned(), read.changes().cloned()) else {
            return;
        };
        if let Some(elsewhere) = &mut self.elsewhere {
            elsewhere
                .working
                .picked
                .retain(|file| changes.find(file.side, &file.path).is_some());
        }
        let shown = self.elsewhere.as_ref().map(|elsewhere| elsewhere.location.clone());
        if let Target::Worktree { location, open } = &self.target
            && Some(location) == shown.as_ref()
        {
            let open = open.as_ref().and_then(|file| file.follow(&changes));
            let followed = open.as_ref().and_then(|file| {
                let change = changes.find(file.side, &file.path)?;
                Some((file.side, change.clone()))
            });
            self.target = Target::Worktree {
                location: location.clone(),
                open,
            };
            self.file_diff.update(cx, |panel, cx| match followed {
                Some((side, change)) => {
                    panel.use_repository(repository);
                    panel.open_working_file(&repo, change, side, cx)
                }
                None => panel.close(cx),
            });
            self.place_file(cx);
        }
        cx.notify();
    }

    fn worktree_menu(&self, cx: &mut Context<Self>) -> WorktreeMenu {
        WorktreeMenu::new(self.repository.read(cx).is_writing()).on_action(cx.listener(
            |this, (worktree, action): &(Worktree, WorktreeAction), window, cx| {
                this.act_on_worktree(worktree.clone(), *action, window, cx)
            },
        ))
    }

    fn opens_worktree_tabs(cx: &mut Context<Self>) -> Handler<Arc<Path>> {
        handler(cx.listener(|_, location: &Arc<Path>, _, cx| {
            cx.emit(RepoViewEvent::OpenWorktree(location.to_path_buf()))
        }))
    }

    fn worktree_section(&self, history: &History, cx: &mut Context<Self>) -> WorktreeSection {
        WorktreeSection {
            changed: history
                .worktrees
                .iter()
                .map(|worktree| self.changed_in(worktree, cx))
                .collect(),
            selected: self.target.worktree().cloned(),
            menu: self.worktree_menu(cx),
            on_select: handler(cx.listener(|this, location: &Arc<Path>, window, cx| {
                this.select_worktree(location.clone(), window, cx)
            })),
            on_open: Self::opens_worktree_tabs(cx),
            on_open_panel: handler(cx.listener(|this, _: &(), window, cx| {
                this.show_worktrees_panel(window, cx)
            })),
        }
    }

    fn show_worktrees_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on_open = Self::opens_worktree_tabs(cx);
        open_worktrees_panel(self.repository.clone(), on_open, window, cx);
    }

    fn act_on_worktree(
        &mut self,
        worktree: Worktree,
        action: WorktreeAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let location = PathBuf::from(&*worktree.location);
        let repository = self.repository.clone();
        match action {
            WorktreeAction::OpenInTab => cx.emit(RepoViewEvent::OpenWorktree(location)),
            WorktreeAction::ShowInFolder => cx.reveal_path(&location),
            WorktreeAction::CopyPath => {
                cx.write_to_clipboard(ClipboardItem::new_string(location.display().to_string()));
                window.push_notification("Path copied", cx);
            }
            WorktreeAction::Lock => open_lock_dialog(repository, worktree, window, cx),
            WorktreeAction::Unlock => repository.update(cx, |repository, cx| {
                repository.lock_worktree(location, worktree.name.clone(), None, cx)
            }),
            WorktreeAction::Remove => {
                let changed = self.changed_in(&worktree, cx);
                confirm_remove(repository, worktree, changed, window, cx)
            }
            WorktreeAction::Forget => repository.update(cx, |repository, cx| {
                repository.remove_worktrees(vec![(location, worktree.name.clone())], None, cx)
            }),
        }
    }

    fn select_pull(&mut self, number: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.target.pull() == Some(number) {
            self.close_file(cx);
            return;
        }
        let pulls = self.pulls.read(cx);
        let (Some(hosting), Some(summary)) = (pulls.hosting().cloned(), pulls.find(number).cloned()) else {
            return;
        };
        self.show_pull(summary, hosting, window, cx);
    }

    fn show_pull(
        &mut self,
        summary: PullSummary,
        hosting: pulls::Hosting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.file_history = None;
        self.file_diff.update(cx, |panel, cx| panel.close(cx));
        self.target = Target::Pull {
            number: summary.number,
            open: None,
        };
        let repository = self.repository.clone();
        let view = cx.new(|cx| PullView::new(hosting, repository, summary, window, cx));
        let subscriptions = [
            cx.subscribe_in(&view, window, |this, _, event: &PullViewEvent, window, cx| match event {
                PullViewEvent::OpenFile(file) => {
                    this.open_pull_file(file.clone(), cx);
                    this.focus_files(window, cx)
                }
            }),
            cx.observe(&view, |_, _, cx| cx.notify()),
        ];
        self.pull_pane = Some(PullPane {
            view,
            _subscriptions: subscriptions,
        });
        self.middle_focus.focus(window, cx);
        cx.notify();
    }

    fn leave_pull(&mut self, cx: &mut Context<Self>) {
        let next = self
            .repository
            .read(cx)
            .history()
            .map_or(Target::Nothing, |history| Target::Nothing.after_history_read(history, None));
        self.target = Target::Nothing;
        self.pull_pane = None;
        match next.commit() {
            Some(id) => self.show_commit(id, cx),
            None => cx.notify(),
        }
    }

    fn open_pull_file(&mut self, file: DiffFile, cx: &mut Context<Self>) {
        let Some(pane) = &self.pull_pane else {
            return;
        };
        let view = pane.view.clone();
        let Some((head, merge_base)) = view.read(cx).compared() else {
            return;
        };
        let Target::Pull { number, open } = &mut self.target else {
            return;
        };
        let path = file.path().clone();
        *open = Some(path.clone());
        let label: SharedString = format!("#{number}").into();
        let meta = view.read(cx).files().and_then(|files| first_side_file(&files, &file, cx));
        view.update(cx, |view, cx| view.mark_open(Some(path), cx));
        let here = self.repository.clone();
        self.file_diff.update(cx, |panel, cx| {
            panel.use_repository(here);
            panel.open_commit_file(head, Baseline::Commit(merge_base), CommitNames::one(label), file, meta, cx)
        });
        self.place_file(cx);
        cx.notify();
    }

    fn pull_marks(&self, history: &History, cx: &Context<Self>) -> Arc<PullMarks> {
        let pulls = self.pulls.read(cx);
        let Some(hosting) = pulls.hosting() else {
            return Arc::default();
        };
        let mut marks = marks_for(pulls.open(), &history.refs, &hosting.remote, &hosting.repo);
        for pending in self.repository.read(cx).pending_pulls() {
            if pulls.pending_state(pending.number) == Some(sternegit_protocol::PullState::Merged) {
                marks.insert(
                    format!("refs/heads/{}", pending.finish.branch),
                    ui::PullMark {
                        number: pending.number,
                        draft: false,
                        merged: true,
                    },
                );
            }
        }
        Arc::new(marks)
    }

    fn pull_offers(&self, marks: Arc<PullMarks>, cx: &Context<Self>) -> Option<PullOffers> {
        let pulls = self.pulls.read(cx);
        let hosting = pulls.hosting()?;
        Some(PullOffers {
            marks,
            creates: hosting.creates,
            default_branch: pulls.default_branch().map(str::to_owned),
        })
    }

    fn merged_pending(&self, cx: &App) -> Vec<(SharedString, String)> {
        let pulls = self.pulls.read(cx);
        self.repository
            .read(cx)
            .pending_pulls()
            .iter()
            .filter(|pending| pulls.pending_state(pending.number) == Some(sternegit_protocol::PullState::Merged))
            .map(|pending| {
                let branch = &pending.finish.branch;
                let rest: Vec<String> = pending
                    .finish
                    .steps()
                    .iter()
                    .skip(1)
                    .filter(|step| !matches!(step, crate::flow::Step::Push { .. }))
                    .map(|step| operation::flow_step(step, branch))
                    .collect();
                (SharedString::from(branch.clone()), rest.join(", "))
            })
            .collect()
    }

    fn finish_flow_branch(&mut self, branch: String, window: &mut Window, cx: &mut Context<Self>) {
        let pulls = self.pulls.read(cx);
        let by_pull = pulls.hosting().filter(|hosting| hosting.creates).cloned().map(|hosting| {
            let this = cx.entity().downgrade();
            let open: flow_finish_dialog::OpenPull = std::rc::Rc::new(move |finish: crate::flow::Finish, window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |view, cx| view.open_finish_pull(hosting.clone(), finish, window, cx));
            });
            open
        });
        open_finish_dialog(self.repository.clone(), branch, by_pull, window, cx)
    }

    fn open_finish_pull(&mut self, hosting: Hosting, finish: crate::flow::Finish, window: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self
            .repository
            .read(cx)
            .history()
            .and_then(|history| history.refs.iter().find(|label| label.kind == RefKind::LocalBranch && label.name.as_str() == finish.branch).cloned())
        else {
            return;
        };
        let into = finish.merges.first().map(|(into, _)| into.clone());
        let created_in = hosting.clone();
        let request = CreatePull {
            hosting,
            repository: self.repository.clone(),
            from,
            into,
            on_created: ui::handler(cx.listener(move |this, summary: &PullSummary, window, cx| {
                let finish = finish.clone();
                this.repository
                    .update(cx, |repository, cx| repository.wait_for_pull(summary.number, finish, cx));
                this.pulls.update(cx, |pulls, cx| pulls.reread(cx));
                this.show_pull(summary.clone(), created_in.clone(), window, cx);
            })),
        };
        open_create_pull(request, window, cx);
    }

    fn create_pull(&mut self, label: RefLabel, window: &mut Window, cx: &mut Context<Self>) {
        let pulls = self.pulls.read(cx);
        let Some(hosting) = pulls.hosting().cloned() else {
            return;
        };
        let into = pulls.default_branch().map(str::to_owned);
        let created_in = hosting.clone();
        let request = CreatePull {
            hosting,
            repository: self.repository.clone(),
            from: label,
            into,
            on_created: ui::handler(cx.listener(move |this, summary: &PullSummary, window, cx| {
                this.pulls.update(cx, |pulls, cx| pulls.reread(cx));
                this.show_pull(summary.clone(), created_in.clone(), window, cx);
            })),
        };
        open_create_pull(request, window, cx);
    }

    fn pulls_section(&self, cx: &mut Context<Self>) -> Option<PullsSection> {
        let pulls = self.pulls.read(cx);
        let reach = pulls.reach().clone();
        let state = match &reach {
            Reach::Unclaimed => return None,
            Reach::NoAccount { service, server } => SectionState::no_account(service, server),
            Reach::Choosing => SectionState::choosing(),
            Reach::SignedOut { login, .. } => SectionState::signed_out(login),
            Reach::Hosted => match pulls.listing() {
                Listing::Idle | Listing::Reading(_) => SectionState::Reading,
                Listing::Read { pulls: listed, next } => SectionState::Listed {
                    pulls: listed.clone(),
                    more: next.is_some(),
                    loading_more: pulls.is_loading_more(),
                },
                Listing::Failed(trouble) => SectionState::failed(trouble),
            },
        };
        let account = match &reach {
            Reach::SignedOut { account, .. } => Some(account.clone()),
            _ => pulls.hosting().map(|hosting| hosting.account.clone()),
        };
        Some(PullsSection {
            state,
            filter: pulls.filter(),
            open: self.left_pane.pulls_open,
            selected: self.target.pull(),
            needs_an_account: matches!(reach, Reach::NoAccount { .. }),
            on_select: Some(ui::handler(cx.listener(|this, number: &u64, window, cx| {
                this.select_pull(*number, window, cx)
            }))),
            on_toggle: Some(ui::handler(cx.listener(|this, _: &(), _, cx| {
                this.left_pane.pulls_open = !this.left_pane.pulls_open;
                this.save_left_pane(cx);
            }))),
            on_filter: Some(ui::handler(cx.listener(|this, filter: &StateFilter, _, cx| {
                this.pulls.update(cx, |pulls, cx| pulls.choose_filter(*filter, cx))
            }))),
            on_more: Some(ui::handler(cx.listener(|this, _: &(), _, cx| {
                this.pulls.update(cx, |pulls, cx| pulls.load_more(cx))
            }))),
            on_fix: Some(ui::handler(cx.listener(move |this, fix: &Fix, window, cx| match fix {
                Fix::Retry => this.pulls.update(cx, |pulls, cx| pulls.retry(cx)),
                Fix::SignInAgain | Fix::SignInWithBrowser => {
                    let start = match &account {
                        Some(account) if !matches!(this.pulls.read(cx).reach(), Reach::NoAccount { .. }) => {
                            SignInStart::Again(account.clone())
                        }
                        _ => SignInStart::Fresh,
                    };
                    open_sign_in(start, window, cx)
                }
                Fix::CopyLog | Fix::Nothing => {}
            }))),
        })
    }

    fn pull_position(&self, cx: &Context<Self>) -> Option<String> {
        let number = self.target.pull()?;
        let pulls = self.pulls.read(cx);
        let filter = filter_label(pulls.filter()).to_lowercase();
        Some(format!("Pull request #{number} · {} {filter}", thousands(pulls.listed().len())))
    }

    fn open_working_file(&mut self, side: Side, change: FileChange, cx: &mut Context<Self>) {
        let repository = self.working().repository.clone();
        let Some(repo) = repository.read(cx).repo().cloned() else {
            return;
        };
        let conflicted = change.kind == ChangeKind::Conflicted;
        if conflicted && !self.whole_window {
            self.whole_window = true;
            self.whole_window_for_conflicts = true;
        } else if !conflicted && self.whole_window_for_conflicts {
            self.whole_window = false;
            self.whole_window_for_conflicts = false;
        }
        self.target = self.target.with_working_file(OpenFile {
            side,
            path: change.path.clone(),
        });
        self.working_mut().picked = PickedFor::default();
        self.scroll_to_working_file(side, &change.path, cx);
        self.file_diff.update(cx, |panel, cx| {
            panel.use_repository(repository);
            panel.open_working_file(&repo, change, side, cx)
        });
        self.place_file(cx);
        cx.notify();
    }

    fn open_commit_file(&mut self, file: DiffFile, cx: &mut Context<Self>) {
        if self.target.several().is_some() {
            self.open_picked_file(file, cx);
            return;
        }
        let Target::Commit { id, open } = &mut self.target else {
            return;
        };
        let path = file.path().clone();
        *open = Some(path.clone());
        let id = *id;
        if self
            .file_history
            .as_ref()
            .is_some_and(|history| !history.shows(id, &path))
        {
            self.file_history = None;
        }
        let parent = self.commit_panel.read(cx).first_parent_of(id);
        let meta = self.commit_panel.read(cx).files_of(id).and_then(|files| first_side_file(&files, &file, cx));
        self.commit_panel
            .update(cx, |panel, cx| panel.mark_open(Some(path), cx));
        let here = self.repository.clone();
        self.file_diff.update(cx, |panel, cx| {
            panel.use_repository(here);
            panel.open_commit_file(id, Baseline::FirstParent(parent), CommitNames::one(short_id(id)), file, meta, cx)
        });
        self.place_file(cx);
        cx.notify();
    }

    fn open_commit_file_history(
        &mut self,
        file: DiffFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(commit) = self.commit_panel.read(cx).commit().cloned() else {
            return;
        };
        let path = file.path().clone();
        let source = HistorySource {
            path: OsString::from(path.as_ref()),
            from: Some(commit.id),
        };
        if self.read_file_history(path.clone(), source, window, cx) {
            self.show_history_commit(&commit, path, cx);
        }
    }

    fn open_working_file_history(
        &mut self,
        change: FileChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(committed_path) = change.exact_paths().last().map(ToOwned::to_owned) else {
            return;
        };
        let shown = change.original_path.clone().unwrap_or(change.path);
        let source = HistorySource {
            path: committed_path,
            from: None,
        };
        self.read_file_history(shown, source, window, cx);
    }

    fn read_file_history(
        &mut self,
        shown: SharedString,
        source: HistorySource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(task) = self.file_history_task(&source, cx) else {
            return false;
        };
        self.file_history = Some(FileHistory::reading(shown, source, task));
        self.file_history_focus.focus(window, cx);
        cx.notify();
        true
    }

    fn reread_file_history(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.file_history.as_ref().map(|history| history.source().clone()) else {
            return;
        };
        let task = self.file_history_task(&source, cx);
        if let (Some(history), Some(task)) = (&mut self.file_history, task) {
            history.reread(task);
        }
        cx.notify();
    }

    fn file_history_task(
        &self,
        source: &HistorySource,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        let repository = self.repository.read(cx);
        let repo = repository.repo().cloned()?;
        let head = repository.history().and_then(|history| history.head_id);
        let mut tips: Vec<ObjectId> = head.into_iter().chain(source.from).collect();
        tips.dedup();
        let path = source.path.clone();
        Some(run_in_background(
            cx,
            move || repo.file_history(&path, &tips),
            |this, read: anyhow::Result<Vec<FileCommit>>, cx| this.on_file_history_read(read, cx),
        ))
    }

    fn on_file_history_read(
        &mut self,
        read: anyhow::Result<Vec<FileCommit>>,
        cx: &mut Context<Self>,
    ) {
        let Some(history) = &mut self.file_history else {
            return;
        };
        if let Some(change) = history.finish(read) {
            self.show_history_commit(&change.commit, change.path, cx);
        }
        cx.notify();
    }

    fn select_file_commit(&mut self, id: ObjectId, cx: &mut Context<Self>) {
        let chosen = self
            .file_history
            .as_mut()
            .and_then(|history| history.select_id(id));
        if let Some(change) = chosen {
            self.show_history_commit(&change.commit, change.path, cx);
        }
    }

    fn show_history_commit(&mut self, commit: &Commit, path: SharedString, cx: &mut Context<Self>) {
        let Some(repo) = self.repository.read(cx).repo().cloned() else {
            return;
        };
        self.target = Target::Commit {
            id: commit.id,
            open: Some(path.clone()),
        };
        self.commit_panel.update(cx, |panel, cx| {
            panel.show(&repo, commit, cx);
            panel.mark_open(Some(path), cx);
        });
        self.open_history_file(cx);
        cx.notify();
    }

    fn open_history_file(&mut self, cx: &mut Context<Self>) {
        let Target::Commit {
            id,
            open: Some(path),
        } = &self.target
        else {
            return;
        };
        let (id, path) = (*id, path.clone());
        let waiting = self
            .file_history
            .as_ref()
            .is_some_and(|history| history.shows(id, &path))
            && !self.file_diff.read(cx).shows_commit_file(id, &path);
        if !waiting {
            return;
        }
        let file = self
            .commit_panel
            .read(cx)
            .files_of(id)
            .and_then(|files| files.iter().find(|file| *file.path() == path).cloned());
        if let Some(file) = file {
            self.open_commit_file(file, cx);
        }
    }

    fn toggle_whole_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.whole_window = !self.whole_window;
        self.whole_window_for_conflicts = false;
        self.place_file(cx);
        if self.files_focus.is_focused(window) {
            self.focus_files(window, cx);
        }
        cx.notify();
    }

    fn focus_files(&self, window: &mut Window, cx: &mut App) {
        let shown = if self.whole_window && self.target.has_open_file() {
            &self.middle_focus
        } else {
            &self.files_focus
        };
        shown.focus(window, cx);
    }

    fn files_in_order(&self, folds: Folds, cx: &Context<Self>) -> Vec<Openable> {
        let view = FileView::current(cx);
        let unfolded = Folded::default();
        match &self.target {
            Target::WorkingTree { .. } | Target::Worktree { .. } => {
                let working = self.working();
                let Some(changes) = working.repository.read(cx).changes().cloned() else {
                    return Vec::new();
                };
                let conflicted = changes
                    .conflicted
                    .iter()
                    .map(|change| Openable::Working(Side::Unstaged, change.clone()));
                conflicted
                    .chain([Side::Staged, Side::Unstaged].into_iter().flat_map(|side| {
                        let files = changes.files(side);
                        let folded = folds.applied(working.folded.of(side), &unfolded);
                        file_rows(view, files.iter().map(|change| change.path.as_ref()), folded)
                            .into_iter()
                            .filter_map(|row| match row {
                                FileTreeRow::File { ix, .. } => {
                                    Some(Openable::Working(side, files[ix].clone()))
                                }
                                FileTreeRow::Folder { .. } => None,
                            })
                            .collect::<Vec<_>>()
                    }))
                    .collect()
            }
            Target::Commit { .. } | Target::Commits { .. } => {
                let (files, folded) = match &self.target {
                    Target::Commits { .. } => {
                        let panel = self.picked_panel.read(cx);
                        (panel.files(), panel.folded())
                    }
                    _ => {
                        let panel = self.commit_panel.read(cx);
                        (panel.files(), panel.folded())
                    }
                };
                let Some(files) = files else {
                    return Vec::new();
                };
                let folded = folds.applied(folded, &unfolded);
                commit_file_rows(view, &files, &Readers::side_files_in(cx), folded)
                    .into_iter()
                    .filter_map(|row| match row {
                        FileTreeRow::File { ix, .. } => Some(Openable::Commit(files[ix].clone())),
                        FileTreeRow::Folder { .. } => None,
                    })
                    .collect()
            }
            Target::Pull { .. } => {
                let Some(pull) = self.pull_pane.as_ref().map(|pane| pane.view.read(cx)) else {
                    return Vec::new();
                };
                let Some(files) = pull.files() else {
                    return Vec::new();
                };
                let folded = folds.applied(pull.folded(), &unfolded);
                commit_file_rows(view, &files, &Readers::side_files_in(cx), folded)
                    .into_iter()
                    .filter_map(|row| match row {
                        FileTreeRow::File { ix, .. } => Some(Openable::Pull(files[ix].clone())),
                        FileTreeRow::Folder { .. } => None,
                    })
                    .collect()
            }
            Target::Nothing => Vec::new(),
        }
    }

    fn open_position(&self, files: &[Openable]) -> Option<usize> {
        files.iter().position(|file| match (file, &self.target) {
            (
                Openable::Working(side, change),
                Target::WorkingTree { open: Some(open) } | Target::Worktree { open: Some(open), .. },
            ) => {
                *side == open.side && change.path == open.path
            }
            (Openable::Commit(file), Target::Commit { open: Some(path), .. } | Target::Commits { open: Some(path), .. })
            | (Openable::Pull(file), Target::Pull { open: Some(path), .. }) => file.path() == path,
            _ => false,
        })
    }

    fn place_file(&mut self, cx: &mut Context<Self>) {
        let files = self.files_in_order(Folds::Ignored, cx);
        let position = self.open_position(&files).map(|index| Position {
            index,
            count: files.len(),
        });
        let place = FilePlace {
            whole_window: self.whole_window,
            position,
        };
        self.file_diff.update(cx, |panel, cx| panel.place(place, cx));
    }

    fn step_file(&mut self, direction: Direction, folds: Folds, cx: &mut Context<Self>) {
        let files = self.files_in_order(folds, cx);
        let next = match (self.open_position(&files), direction) {
            (Some(current), Direction::Back) => current.checked_sub(1),
            (Some(current), Direction::Forward) => Some(current + 1),
            (None, Direction::Back) => files.len().checked_sub(1),
            (None, Direction::Forward) => Some(0),
        };
        match next.and_then(|next| files.get(next)).cloned() {
            Some(Openable::Working(side, change)) => self.open_working_file(side, change, cx),
            Some(Openable::Commit(file)) => self.open_commit_file(file, cx),
            Some(Openable::Pull(file)) => self.open_pull_file(file, cx),
            None => {}
        }
    }

    fn step_change(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        if self.target.has_open_file() {
            self.file_diff
                .update(cx, |panel, cx| panel.step_change(direction, window, cx));
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_find(window, cx) {
            return;
        }
        if self.files_focus.is_focused(window) {
            self.middle_focus.focus(window, cx);
        }
        if matches!(self.target, Target::Pull { open: None, .. }) {
            self.leave_pull(cx);
            self.middle_focus.focus(window, cx);
            return;
        }
        if let Some(Target::Commit { id, .. }) = self.target.back_to_one() {
            self.show_commit(id, cx);
            return;
        }
        let leaving_history = self.file_history.is_some();
        self.close_file(cx);
        if leaving_history {
            self.middle_focus.focus(window, cx);
        }
    }

    fn close_file(&mut self, cx: &mut Context<Self>) {
        self.working_mut().picked = PickedFor::default();
        if self.whole_window_for_conflicts {
            self.whole_window = false;
            self.whole_window_for_conflicts = false;
        }
        if self.file_history.take().is_some() {
            let row = self.target.commit().and_then(|id| {
                self.repository.read(cx).history()?.row_of(&id)
            });
            if let Some(row) = row {
                self.history_scroll
                    .scroll_to_item(row, ScrollStrategy::Center);
            }
            cx.notify();
        }
        if self.target.close_file() {
            self.commit_panel
                .update(cx, |panel, cx| panel.mark_open(None, cx));
            self.picked_panel
                .update(cx, |panel, cx| panel.mark_open(None, cx));
            if let Some(pane) = &self.pull_pane {
                pane.view.update(cx, |view, cx| view.mark_open(None, cx));
            }
            self.file_diff.update(cx, |panel, cx| panel.close(cx));
            cx.notify();
        }
    }

    fn step(&mut self, step: Step, cx: &mut Context<Self>) {
        if let Some(history) = &mut self.file_history {
            if let Some(change) = history.step(step) {
                self.show_history_commit(&change.commit, change.path, cx);
            }
            return;
        }
        let repository = self.repository.read(cx);
        let Some(history) = repository.history() else {
            return;
        };
        match self.target.step(step, history, repository.has_changes()) {
            Some(Target::Commit { id, .. }) => self.select_commit(id, cx),
            Some(Target::WorkingTree { .. }) => self.select_working_tree(cx),
            Some(Target::Nothing | Target::Commits { .. } | Target::Pull { .. } | Target::Worktree { .. }) | None => {}
        }
    }

    fn pick_ref(&mut self, key: RefKey, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let Some(history) = self.repository.read(cx).history().cloned() else {
            return;
        };
        let section: Vec<RefKey> = shown_keys(&history, &self.left_pane.refs)
            .into_iter()
            .filter(|shown| shown.same_section(&key))
            .collect();
        let before = self
            .ref_pick
            .current(&self.target.picked(), |kept| kept.exists_in(&history))
            .map(|picked| (*picked).clone())
            .unwrap_or_default();
        let picked = before.after(key.clone(), pick, &section);
        let label = history.refs.iter().find(|label| RefKey::of(label) == key);
        match (&key, label) {
            (RefKey::Stash(id), _) => self.reveal_stash(*id, cx),
            (RefKey::Ref(..), Some(label)) if pick == Pick::Only => self.reveal_ref(label, &history, window, cx),
            (RefKey::Ref(..), label) => {
                if let Some(next) = graph_pick(&picked, &key, &history) {
                    self.go_to(next, cx);
                }
                let row = label
                    .filter(|_| picked.contains(&key))
                    .and_then(|label| history.row_of(&label.target));
                if let Some(row) = row {
                    self.history_scroll.scroll_to_item(row, ScrollStrategy::Nearest);
                }
            }
        }
        self.ref_pick = RefPick::new(picked, &self.target.picked());
        cx.notify();
    }

    fn reveal_ref(&mut self, label: &RefLabel, history: &History, window: &mut Window, cx: &mut Context<Self>) {
        match history.row_of(&label.target) {
            Some(row) => self.reveal_row(label.target, row, cx),
            None => window.push_notification(
                format!(
                    "{} points to a commit older than the newest {} shown.",
                    label.name,
                    thousands(HISTORY_LIMIT)
                ),
                cx,
            ),
        }
    }

    fn reveal_stash(&mut self, id: ObjectId, cx: &mut Context<Self>) {
        let row = self
            .repository
            .read(cx)
            .history()
            .and_then(|history| history.row_of(&id));
        if let Some(row) = row {
            self.reveal_row(id, row, cx);
        }
    }

    fn reveal_row(&mut self, id: ObjectId, row: usize, cx: &mut Context<Self>) {
        self.select_commit(id, cx);
        self.history_scroll
            .scroll_to_item(row, ScrollStrategy::Center);
    }

    fn toggle_ref_fold(&mut self, group: RefGroup, cx: &mut Context<Self>) {
        self.left_pane.refs.toggle(group);
        self.save_left_pane(cx);
    }

    fn save_left_pane(&mut self, cx: &mut Context<Self>) {
        self.left_pane.save(self.repository.read(cx).path());
        cx.notify();
    }

    fn toggle_change_fold(&mut self, side: Side, folder: SharedString, cx: &mut Context<Self>) {
        self.working_mut().folded.of_mut(side).toggle(folder);
        cx.notify();
    }

    fn move_files(&mut self, from: Side, scope: Scope, cx: &mut Context<Self>) {
        self.working()
            .repository
            .clone()
            .update(cx, |repository, cx| repository.move_across(from, scope, cx));
    }

    fn pick_changes(&mut self, picked: Picked<OpenFile>, cx: &mut Context<Self>) {
        let open = self.target.working_file().cloned();
        self.working_mut().picked = PickedFor::new(open, picked);
        cx.notify();
    }

    fn confirm_discard(
        &mut self,
        changes: Vec<FileChange>,
        discarded: Discarded,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let repository = self.working().repository.clone();
        confirm_discard(repository, changes, discarded, window, cx);
    }

    fn discard_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.target, Target::WorkingTree { .. } | Target::Worktree { .. }) {
            return;
        }
        let working = self.working();
        if working.repository.read(cx).is_writing() {
            return;
        }
        let picked = working.picked.current(self.target.working_file());
        let shown = self
            .files_in_order(Folds::Kept, cx)
            .into_iter()
            .filter_map(|file| match file {
                Openable::Working(side, change) => Some((side, change)),
                Openable::Commit(_) | Openable::Pull(_) => None,
            });
        if let Some((changes, discarded)) = picked_to_discard(shown, &picked) {
            self.confirm_discard(changes, discarded, window, cx);
        }
    }

    fn confirm_discard_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let repository = self.working().repository.clone();
        let Some(changes) = repository.read(cx).changes().cloned() else {
            return;
        };
        confirm_discard_all(repository, &changes, window, cx);
    }

    fn run(&mut self, operation: Operation, window: &mut Window, cx: &mut Context<Self>) {
        let repository = self.repository.clone();
        match operation {
            Operation::Branch => open_branch_dialog(repository, None, window, cx),
            Operation::Pull => repository.update(cx, |repository, cx| repository.pull(cx)),
            Operation::Push => repository.update(cx, |repository, cx| repository.push(cx)),
            Operation::Stash => repository.update(cx, |repository, cx| repository.stash(cx)),
            Operation::Pop => repository.update(cx, |repository, cx| repository.pop_stash(cx)),
        }
    }

    fn act_on_stash(
        &mut self,
        stash: Stash,
        action: StashAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let repository = self.repository.clone();
        match action {
            StashAction::Apply | StashAction::Pop => repository
                .update(cx, |repository, cx| repository.act_on_stash(stash, action, cx)),
            StashAction::Delete => stash_menu::confirm_delete(repository, stash, window, cx),
        }
    }

    fn picked_refs_menu(&self, cx: &mut Context<Self>) -> PickedRefsMenu {
        let repository = self.repository.read(cx);
        PickedRefsMenu::new(
            repository.push_remote().map(SharedString::from),
            repository.is_writing(),
        )
        .on_action(cx.listener(
            |this, (picked, action): &(PickedRefs, RefsAction), window, cx| {
                several_refs::act(this.repository.clone(), picked.clone(), *action, window, cx)
            },
        ))
    }

    fn stash_menu(&self, cx: &mut Context<Self>) -> StashMenu {
        StashMenu::new(self.repository.read(cx).is_writing()).on_action(cx.listener(
            |this, (stash, action): &(Stash, StashAction), window, cx| {
                this.act_on_stash(stash.clone(), *action, window, cx)
            },
        ))
    }

    fn commit_menu(&self, history: &Arc<History>, cx: &mut Context<Self>) -> CommitMenu {
        let repository = self.repository.read(cx);
        CommitMenu::new(
            history.clone(),
            repository.is_writing(),
            repository.underway().is_some(),
        )
        .picked(self.target.picked())
        .on_action(cx.listener(
            |this, (id, action): &(ObjectId, CommitAction), window, cx| {
                this.act_on_commit(*id, *action, window, cx)
            },
        ))
        .on_picked(cx.listener(
            |this, (ids, action): &(Vec<ObjectId>, PickedAction), window, cx| {
                this.act_on_picked(ids.clone(), *action, window, cx)
            },
        ))
    }

    fn act_on_picked(
        &mut self,
        newest_first: Vec<ObjectId>,
        action: PickedAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let repository = self.repository.clone();
        match action {
            PickedAction::CherryPick => repository
                .update(cx, |repository, cx| repository.cherry_pick_several(newest_first, cx)),
            PickedAction::Revert => repository
                .update(cx, |repository, cx| repository.revert_several(newest_first, cx)),
            PickedAction::Squash => open_squash_dialog(repository, newest_first, window, cx),
            PickedAction::CopyHashes => copy_commit_hashes(&newest_first, window, cx),
            PickedAction::CopyMessages => {
                copy_commit_messages(&repository, &newest_first, window, cx)
            }
        }
    }

    fn act_on_commit(
        &mut self,
        id: ObjectId,
        action: CommitAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let repository = self.repository.clone();
        match action {
            CommitAction::CheckOut => {
                repository.update(cx, |repository, cx| repository.check_out_commit(id, cx))
            }
            CommitAction::BranchHere => open_branch_dialog_at(repository, id, window, cx),
            CommitAction::TagHere => open_tag_dialog(repository, id, window, cx),
            CommitAction::Revert => {
                repository.update(cx, |repository, cx| repository.revert(id, cx))
            }
            CommitAction::CherryPick => {
                repository.update(cx, |repository, cx| repository.cherry_pick(id, cx))
            }
            CommitAction::Reset(ResetMode::Hard) => confirm_reset_hard(repository, id, window, cx),
            CommitAction::Reset(mode) => {
                repository.update(cx, |repository, cx| repository.reset(id, mode, cx))
            }
            CommitAction::CopyHash => copy_commit_hash(id, window, cx),
            CommitAction::CopyMessage => copy_commit_message(&repository, id, window, cx),
        }
    }

    fn branch_menu(&self, history: &History, cx: &mut Context<Self>) -> BranchMenu {
        let marks = self.pull_marks(history, cx);
        let offers = self.pull_offers(marks, cx);
        let repository = self.repository.read(cx);
        BranchMenu::new(
            history.branch.clone(),
            repository.pull_mode(),
            repository.is_writing(),
        )
        .checked_out_elsewhere(
            history
                .refs
                .iter()
                .filter(|label| label.kind == RefKind::LocalBranch && label.worktree.is_some())
                .map(|label| label.name.clone()),
        )
        .pulls(offers)
        .flow_starts(flow_starts(repository.flow()))
        .flow(repository.flow().cloned())
        .flow_merged(self.merged_pending(cx))
        .on_action(cx.listener(
            |this, (label, action): &(RefLabel, BranchAction), window, cx| {
                this.act_on_branch(label.clone(), *action, window, cx)
            },
        ))
    }

    fn act_on_branch(
        &mut self,
        label: RefLabel,
        action: BranchAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let repository = self.repository.clone();
        match action {
            BranchAction::CheckOut => {
                repository.update(cx, |repository, cx| repository.check_out(label, cx))
            }
            BranchAction::Pull => {
                repository.update(cx, |repository, cx| repository.pull_branch(label, cx))
            }
            BranchAction::Push => {
                repository.update(cx, |repository, cx| repository.push_branch(label, cx))
            }
            BranchAction::Merge(mode) => {
                repository.update(cx, |repository, cx| repository.merge(label, mode, cx))
            }
            BranchAction::Rebase => {
                repository.update(cx, |repository, cx| repository.rebase_onto(label, cx))
            }
            BranchAction::BranchHere => {
                let start = (!label.is_head).then_some(label);
                open_branch_dialog(repository, start, window, cx)
            }
            BranchAction::NewWorktree | BranchAction::NewWorktreeFrom => {
                open_worktree_dialog(repository, Some(label), window, cx)
            }
            BranchAction::OpenWorktree => {
                let location = repository.read(cx).history().and_then(|history| {
                    history
                        .worktrees
                        .iter()
                        .find(|worktree| Some(&worktree.name) == label.worktree.as_ref())
                        .map(|worktree| worktree.location.to_path_buf())
                });
                if let Some(location) = location {
                    cx.emit(RepoViewEvent::OpenWorktree(location))
                }
            }
            BranchAction::CopyName => copy_branch_name(&label, window, cx),
            BranchAction::Delete => confirm_delete(repository, label, window, cx),
            BranchAction::ShowPull(number) => self.select_pull(number, window, cx),
            BranchAction::CreatePull => self.create_pull(label, window, cx),
            BranchAction::StartFlow(kind) => open_start_dialog(repository, Some(kind), window, cx),
            BranchAction::FinishFlow => self.finish_flow_branch(label.name.to_string(), window, cx),
            BranchAction::FinishMerged => repository.update(cx, |repository, cx| {
                repository.finish_merged_pull(label.name.to_string(), cx)
            }),
        }
    }

    fn tag_menu(&self, cx: &mut Context<Self>) -> TagMenu {
        let repository = self.repository.read(cx);
        TagMenu::new(
            repository.push_remote().map(SharedString::from),
            repository.is_writing(),
            repository.underway().is_some(),
        )
        .on_action(cx.listener(|this, (label, action): &(RefLabel, TagAction), window, cx| {
            this.act_on_tag(label.clone(), *action, window, cx)
        }))
    }

    fn act_on_tag(
        &mut self,
        label: RefLabel,
        action: TagAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let repository = self.repository.clone();
        let remote = repository.read(cx).push_remote();
        match (action, remote) {
            (TagAction::CheckOut, _) => {
                repository.update(cx, |repository, cx| repository.check_out_tag(label, cx))
            }
            (TagAction::Push, Some(remote)) => repository
                .update(cx, |repository, cx| repository.push_tag(label, remote, cx)),
            (TagAction::BranchHere, _) => open_branch_dialog(repository, Some(label), window, cx),
            (TagAction::CopyName, _) => copy_tag_name(&label, window, cx),
            (TagAction::Delete, _) => confirm_delete_tag(repository, label, window, cx),
            (TagAction::DeleteThere, Some(remote)) => {
                confirm_delete_tag_there(repository, label, remote, window, cx)
            }
            (TagAction::Push | TagAction::DeleteThere, None) => {}
        }
    }

    fn operation_bar(&self, cx: &mut Context<Self>) -> Option<OperationBar> {
        let repository = self.repository.read(cx);
        let underway = repository.underway()?.clone();
        let conflicts = repository
            .changes()
            .map_or(0, |changes| changes.conflicted.len());
        let flow = repository.finish_plan().filter(|plan| plan.stopped_on(&underway)).map(|plan| {
            SharedString::from(format!(
                "Finishing {}, step {} of {}",
                plan.finish.branch,
                plan.next + 1,
                plan.finish.steps().len()
            ))
        });
        Some(
            OperationBar::new(underway, conflicts)
                .flow(flow)
                .finishing(repository.finishing(), repository.is_writing())
                .on_finish(cx.listener(|this, finish: &Finish, _, cx| {
                    this.finish_underway(*finish, cx)
                })),
        )
    }

    fn finish_left_bar(&self, cx: &mut Context<Self>) -> Option<operation_bar::FinishLeftBar> {
        let repository = self.repository.read(cx);
        if repository.underway().is_some() {
            return None;
        }
        let plan = repository.finish_plan()?;
        let branch = &plan.finish.branch;
        let left: Vec<String> = plan.left().iter().map(|step| operation::flow_step(step, branch)).collect();
        let title = format!("The finish of {branch} stopped");
        let left = format!("Left to do: {}", left.join(", "));
        Some(
            operation_bar::FinishLeftBar::new(title, left, repository.is_writing()).on_choose(cx.listener(
                |this, choice: &operation_bar::FinishLeft, _, cx| {
                    this.repository.update(cx, |repository, cx| match choice {
                        operation_bar::FinishLeft::Rest => repository.finish_the_rest(cx),
                        operation_bar::FinishLeft::Drop => repository.drop_finish(cx),
                    })
                },
            )),
        )
    }

    fn flow_finish_label(&self, cx: &App) -> Option<SharedString> {
        let repository = self.repository.read(cx);
        let head = repository.history()?.branch.clone()?;
        let kind = repository.flow()?.finishes(&head)?;
        Some(format!("Finish {} {head}…", kind.name.to_lowercase()).into())
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> RepoToolbar {
        RepoToolbar::new(ToolbarState::of(self.repository.read(cx)))
            .on_run(cx.listener(|this, operation: &Operation, window, cx| {
                this.run(*operation, window, cx)
            }))
            .on_stop(cx.listener(|this, _: &Operation, _, cx| {
                this.repository.update(cx, |repository, cx| repository.stop_reaching_the_remote(cx))
            }))
            .on_pull_mode(cx.listener(|this, mode: &PullMode, _, cx| {
                this.repository
                    .update(cx, |repository, cx| repository.choose_pull_mode(*mode, cx))
            }))
            .flow_finish(self.flow_finish_label(cx))
            .on_flow(cx.listener(|this, action: &toolbar::FlowAction, window, cx| {
                let repository = this.repository.clone();
                match action {
                    toolbar::FlowAction::Start => open_start_dialog(repository, None, window, cx),
                    toolbar::FlowAction::Finish => {
                        let head = repository.read(cx).history().and_then(|history| history.branch.clone());
                        if let Some(head) = head {
                            this.finish_flow_branch(head.to_string(), window, cx)
                        }
                    }
                    toolbar::FlowAction::SetUp | toolbar::FlowAction::Settings => {
                        open_flow_dialog(repository, window, cx)
                    }
                }
            }))
            .on_find(
                self.is_finding(cx),
                cx.listener(|this, _: &(), window, cx| this.find(window, cx)),
            )
    }

    fn render_body(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let repository = self.repository.read(cx);
        let Some(history) = repository.history().cloned() else {
            return if repository.failure().is_none() {
                ui::loading("Reading history…")
            } else {
                self.render_failure(cx)
            };
        };
        if self.whole_window && self.target.has_open_file() {
            return div()
                .pane()
                .track_focus(&self.middle_focus)
                .child(self.file_diff.clone())
                .into_any_element();
        }
        let rem = window.rem_size();
        let comparing = self.target.has_open_file() && self.file_history.is_none();
        let left = (!comparing).then(|| {
            resizable_panel()
                .size(rem * 14.)
                .size_range(rem * 10. ..rem * 30.)
                .child(match &self.file_history {
                    Some(file_history) => file_history
                        .list(self.file_history_focus.clone())
                        .on_select(cx.listener(|this, id: &ObjectId, _, cx| {
                            this.select_file_commit(*id, cx)
                        }))
                        .into_any_element(),
                    None => self.refs_list(history.clone(), cx).into_any_element(),
                })
        });
        let panes = match left {
            Some(left) => h_resizable("sternegit-panes").child(left),
            None => h_resizable("sternegit-file-panes"),
        };
        panes
            .child(resizable_panel().size_range(rem * 30. ..rem * 400.).child(
                match (&self.target, &self.pull_pane) {
                    _ if self.target.has_open_file() => div()
                        .pane()
                        .track_focus(&self.middle_focus)
                        .child(self.file_diff.clone())
                        .into_any_element(),
                    (Target::Pull { .. }, Some(pane)) => div()
                        .pane()
                        .track_focus(&self.middle_focus)
                        .child(pane.view.clone())
                        .into_any_element(),
                    _ => v_flex()
                        .pane()
                        .children(self.commit_find.bar())
                        .child(div().fill_height().child(self.history_list(history, cx)))
                        .into_any_element(),
                },
            ))
            .child(
                resizable_panel()
                    .size(rem * 30.)
                    .size_range(rem * 22. ..rem * 90.)
                    .child(
                        v_flex()
                            .pane()
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .track_focus(&self.files_focus)
                                    .key_context(FILES_CONTEXT)
                                    .child(self.files_panel(cx)),
                            )
                            .children(self.review_notes(cx)),
                    ),
            )
            .into_any_element()
    }

    fn review_notes(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let repository = self.working().repository.read(cx);
        let notes = repository.notes().clone();
        let asked = repository.questions().clone();
        let problem = repository.notes_problem().cloned();
        review_notes::review_notes(
            &notes,
            review_notes::Questions {
                asked: &asked,
                is_answering: &|id| repository.is_answering(id),
            },
            problem.as_ref(),
            handler(cx.listener(|this, id: &String, window, cx| this.open_note(id, window, cx))),
            handler(cx.listener(|this, _: &(), window, cx| this.copy_notes(window, cx))),
            cx,
        )
    }

    fn copy_notes(&self, window: &mut Window, cx: &mut Context<Self>) {
        let open: Vec<Placed> = self
            .working()
            .repository
            .read(cx)
            .notes()
            .iter()
            .filter(|placed| placed.note.state == NoteState::Open)
            .cloned()
            .collect();
        cx.write_to_clipboard(ClipboardItem::new_string(review::as_markdown(&open)));
        window.push_notification(SharedString::from(format!("{} copied", counted(open.len(), "open note", "open notes"))), cx);
    }

    fn open_note(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let repository = self.working().repository.read(cx);
        let noted = repository
            .notes()
            .iter()
            .find(|placed| placed.note.id == id)
            .map(|placed| (placed.note.file.clone(), placed.note.commit(), placed.note.is_staged()));
        let asked = || {
            repository
                .questions()
                .iter()
                .find(|asked| asked.question.id == id)
                .map(|asked| (asked.question.file.clone(), asked.question.commit(), asked.question.is_staged()))
        };
        let Some((file, on_commit, staged)) = noted.or_else(asked) else {
            return;
        };
        match on_commit.as_deref().and_then(|commit| ObjectId::from_hex(commit.as_bytes()).ok()) {
            Some(commit) => {
                let shown = self.file_diff.read(cx).shows_commit_file(commit, &SharedString::from(file.clone()));
                if !shown {
                    self.show_commit(commit, cx);
                }
            }
            None if on_commit.is_some() => return,
            None => {
                let side = if staged { Side::Staged } else { Side::Unstaged };
                let Some(change) = repository.changes().and_then(|changes| changes.find(side, &file)).cloned() else {
                    return;
                };
                if !matches!(self.target, Target::WorkingTree { .. } | Target::Worktree { .. }) {
                    self.select_working_tree(cx);
                }
                self.open_working_file(side, change, cx);
                self.focus_files(window, cx);
            }
        }
        self.file_diff.update(cx, |panel, cx| panel.reveal_note(id, cx));
    }

    fn files_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        match (&self.target, self.pull_pane.as_ref().map(|pane| pane.view.clone())) {
            (Target::WorkingTree { open } | Target::Worktree { open, .. }, _) => {
                self.changes_list(open.clone(), cx).into_any_element()
            }
            (Target::Commit { .. }, _) => self.commit_panel.clone().into_any_element(),
            (Target::Commits { .. }, _) => self.picked_panel.clone().into_any_element(),
            (Target::Pull { .. }, Some(view)) => view.update(cx, |view, cx| view.files_panel(cx)),
            (Target::Pull { .. } | Target::Nothing, _) => {
                ui::hint("Select a commit to see its changes.", cx)
            }
        }
    }

    fn render_failure(&self, cx: &mut Context<Self>) -> AnyElement {
        let reason = self
            .repository
            .read(cx)
            .failure()
            .map(Failure::message)
            .unwrap_or_default();
        Notice::new(
            "Couldn't open this repository",
            reason,
            Button::new("retry")
                .label("Retry")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.repository
                        .update(cx, |repository, cx| repository.refresh(cx))
                })),
        )
        .into_any_element()
    }

    fn refs_list(&self, history: Arc<History>, cx: &mut Context<Self>) -> RefsList {
        let ref_pick = self
            .ref_pick
            .current(&self.target.picked(), |key| key.exists_in(&history));
        let several = ref_pick
            .as_ref()
            .filter(|keys| keys.len() > 1)
            .and_then(|keys| {
                PickedRefs::of(keys, &history).map(|refs| Several {
                    keys: keys.clone(),
                    refs,
                    menu: self.picked_refs_menu(cx),
                })
            });
        let branch_menu = self.branch_menu(&history, cx);
        let tag_menu = self.tag_menu(cx);
        let stash_menu = self.stash_menu(cx);
        let marks = self.pull_marks(&history, cx);
        let section = self.pulls_section(cx);
        let worktrees = self.worktree_section(&history, cx);
        RefsList::new(history, &self.left_pane.refs, self.refs_scroll.clone())
            .pulls(section, marks)
            .worktrees(worktrees)
            .picked(self.target.picked())
            .ref_pick(ref_pick, several)
            .branch_menu(branch_menu)
            .tag_menu(tag_menu)
            .stash_menu(stash_menu)
            .on_pick(cx.listener(|this, (key, pick): &(RefKey, Pick), window, cx| {
                this.pick_ref(key.clone(), *pick, window, cx)
            }))
            .on_check_out(cx.listener(|this, label: &RefLabel, window, cx| {
                this.act_on_branch(label.clone(), BranchAction::CheckOut, window, cx)
            }))
            .on_toggle(
                cx.listener(|this, group: &RefGroup, _, cx| {
                    this.toggle_ref_fold(group.clone(), cx)
                }),
            )
    }

    fn history_list(&self, history: Arc<History>, cx: &mut Context<Self>) -> HistoryList {
        let changes = self.repository.read(cx).changes().cloned();
        let branch_menu = self.branch_menu(&history, cx);
        let tag_menu = self.tag_menu(cx);
        let stash_menu = self.stash_menu(cx);
        let commit_menu = self.commit_menu(&history, cx);
        let marks = self.pull_marks(&history, cx);
        let worktree_menu = self.worktree_menu(cx);
        let elsewhere: Vec<_> = history
            .worktrees
            .iter()
            .filter_map(|worktree| {
                let changes = self.repository.read(cx).changes_elsewhere(&worktree.location)?;
                Some(crate::git::WorktreeChanges {
                    location: worktree.location.clone(),
                    changes: changes.clone(),
                })
            })
            .collect();
        let selected_worktree = self.target.worktree().cloned();
        HistoryList::new(
            history,
            self.middle_focus.clone(),
            self.history_scroll.clone(),
        )
        .branch_menu(branch_menu)
        .tag_menu(tag_menu)
        .stash_menu(stash_menu)
        .commit_menu(commit_menu)
        .marks(marks)
        .finding(self.commit_find.finding())
        .picked(self.target.picked())
        .uncommitted(changes, self.target.is_working_tree())
        .worktrees(elsewhere, selected_worktree.as_deref(), worktree_menu)
        .on_select_worktree(cx.listener(|this, location: &Arc<Path>, window, cx| {
            this.select_worktree(location.clone(), window, cx)
        }))
        .on_select_commit(cx.listener(|this, (id, pick): &(ObjectId, Pick), _, cx| {
            this.pick_commit(*id, *pick, cx)
        }))
        .on_select_uncommitted(cx.listener(|this, _: &(), _, cx| this.select_working_tree(cx)))
        .on_check_out(cx.listener(|this, label: &RefLabel, window, cx| {
            this.act_on_branch(label.clone(), BranchAction::CheckOut, window, cx)
        }))
    }

    fn changes_list(&self, open: Option<OpenFile>, cx: &mut Context<Self>) -> ChangesList {
        let header = self.target.worktree().and_then(|location| {
            let history = self.repository.read(cx).history()?.clone();
            let worktree = history.worktree(location)?;
            Some(worktree_bar(worktree, Self::opens_worktree_tabs(cx), cx))
        });
        let working = self.working();
        let repository = working.repository.read(cx);
        ChangesList::new(
            repository.changes().cloned(),
            working.commit_form.clone(),
            FileView::current(cx),
            &working.folded,
            working.scrolls.clone(),
        )
        .header(header)
        .root(repository.repo().map(|repo| Arc::from(repo.location())))
        .noted(repository.notes().clone())
        .underway(repository.underway().is_some())
        .picked(working.picked.current(open.as_ref()))
        .open(open)
        .writing(repository.is_writing())
        .on_open(
            cx.listener(|this, (side, change): &(Side, FileChange), window, cx| {
                this.open_working_file(*side, change.clone(), cx);
                this.focus_files(window, cx)
            }),
        )
        .on_move(cx.listener(|this, (side, scope): &(Side, Scope), _, cx| {
            this.move_files(*side, scope.clone(), cx)
        }))
        .on_pick(cx.listener(|this, picked: &Picked<OpenFile>, _, cx| {
            this.pick_changes(picked.clone(), cx)
        }))
        .on_discard(cx.listener(|this, changes: &Vec<FileChange>, window, cx| {
            this.confirm_discard(changes.clone(), Discarded::Unstaged, window, cx)
        }))
        .on_discard_to_last_commit(cx.listener(|this, changes: &Vec<FileChange>, window, cx| {
            this.confirm_discard(changes.clone(), Discarded::ToLastCommit, window, cx)
        }))
        .on_discard_all(cx.listener(|this, _: &(), window, cx| this.confirm_discard_all(window, cx)))
        .on_history(cx.listener(|this, change: &FileChange, window, cx| {
            this.open_working_file_history(change.clone(), window, cx)
        }))
        .on_fold(
            cx.listener(|this, (side, folder): &(Side, SharedString), _, cx| {
                this.toggle_change_fold(*side, folder.clone(), cx)
            }),
        )
    }
}

impl Render for RepoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status_bar = RepoStatusBar::new(self.repository.read(cx), self.target.commit())
            .picked(self.target.several().map(|picked| picked.len()))
            .in_file_history(self.file_history.as_ref().and_then(FileHistory::place))
            .at_pull(self.pull_position(cx));
        v_flex()
            .pane()
            .on_action(cx.listener(|this, _: &OlderCommit, _, cx| this.step(Step::Older, cx)))
            .on_action(cx.listener(|this, _: &NewerCommit, _, cx| this.step(Step::Newer, cx)))
            .on_action(cx.listener(|this, _: &PickOlderCommit, _, cx| {
                this.grow_pick(Step::Older, cx)
            }))
            .on_action(cx.listener(|this, _: &PickNewerCommit, _, cx| {
                this.grow_pick(Step::Newer, cx)
            }))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| {
                this.repository
                    .update(cx, |repository, cx| repository.refresh(cx))
            }))
            .on_action(cx.listener(|this, _: &Fetch, _, cx| {
                this.repository
                    .update(cx, |repository, cx| repository.fetch(cx))
            }))
            .on_action(cx.listener(|this, _: &CopyHash, window, cx| this.copy_hash(window, cx)))
            .on_action(cx.listener(|this, _: &Find, window, cx| this.find(window, cx)))
            .on_action(cx.listener(|this, _: &FindNext, window, cx| {
                this.find_again(true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &FindPrevious, window, cx| {
                this.find_again(false, window, cx)
            }))

            .on_action(cx.listener(|this, _: &CloseDiff, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &PreviousChange, window, cx| {
                this.step_change(Direction::Back, window, cx)
            }))
            .on_action(cx.listener(|this, _: &NextChange, window, cx| {
                this.step_change(Direction::Forward, window, cx)
            }))
            .on_action(cx.listener(|this, _: &PreviousFile, _, cx| {
                this.step_file(Direction::Back, Folds::Ignored, cx)
            }))
            .on_action(cx.listener(|this, _: &NextFile, _, cx| {
                this.step_file(Direction::Forward, Folds::Ignored, cx)
            }))
            .on_action(cx.listener(|this, _: &FileAbove, window, cx| {
                this.step_file(Direction::Back, Folds::Kept, cx);
                this.focus_files(window, cx)
            }))
            .on_action(cx.listener(|this, _: &FileBelow, window, cx| {
                this.step_file(Direction::Forward, Folds::Kept, cx);
                this.focus_files(window, cx)
            }))
            .on_action(cx.listener(|this, _: &DiscardPicked, window, cx| {
                this.discard_picked(window, cx)
            }))
            .on_action(cx.listener(|this, _: &WholeWindow, window, cx| {
                this.toggle_whole_window(window, cx)
            }))
            .child(self.toolbar(cx))
            .children(self.account_choice(cx))
            .children(self.operation_bar(cx))
            .children(self.finish_left_bar(cx))
            .child(div().fill_height().child(self.render_body(window, cx)))
            .child(status_bar)
    }
}

fn first_side_file(files: &[DiffFile], file: &DiffFile, cx: &App) -> Option<DiffFile> {
    side_files_of(files, file, &Readers::side_files_in(cx)).first().map(|side| (*side).clone())
}
