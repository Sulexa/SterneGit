use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gix::ObjectId;
use gpui_kit::{
    Anchor, AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter,
    Focusable as _, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window,
    base::TextSelection,
    assets::IconName,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        diff::{
            Diff, DiffChangeIndicator, DiffChangeMark, DiffFile, DiffHoverHighlight,
            DiffHunkSeparator, DiffMatcher, DiffMode, DiffState,
        },
        h_flex,
        menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    Repository,
    compare::{
        ChangeRuler, ChangeStepper, Direction, FileBar, FileFacts, FilePlace, OtherFile,
        OtherFileView, PictureCompare, PictureMode, Pictures, Position, SoundCompare, SoundMode,
        Sounds, TemporaryCopy, TextOptions, UnityCompare, UnityEvent, UnityMode, Version, VersionTag,
        VideoCompare, VideoSide, Videos, ViewBar, modes_for, text_options_menu, unity_options_menu,
        version_picker,
    },
    hunk_actions::{HunkActions, Offers, Pressed, line_at, line_span},
    merge_editor::MergeEditor,
    navigation::OpenFile,
    patch_view::{
        PatchStats, PatchTexts, RedrawAfterMeasuring, change_kind, parse_patch, patch_content,
        renamed_from, WorkingPatch, working_patch,
    },
};
use sternegit_reader_protocol::{MergeInput, Merged};

use super::{
    fix_preview::{Preview, show_fix, show_fix_failure},
    merge_objects::{MergeByReader, ObjectMerge, ObjectMergeEvent},
    reader_choice::ask_for_reader,
};
use crate::{
    app::readers::{Chosen, Readers, Routed},
    read::Reader,
    git::{
        Baseline, ChangeKind, Conflicted, DifftoolTarget, FileChange, FilePatch, Hunks, Part,
        PartAction, Repo, Revision, Scope, Side, Version as Kept, Whitespace,
    },
    media::{
        Backdrop, MediaKind, Picture, Sound, VideoFacts, extension, ffmpeg_installed, media_kind,
        soundtrack, thumbnails, visible_changes,
    },
    ui::{
        self, FindBar, FindEvent, Found, Job, Load, Look as _, Matcher, SideUi as _, handler, nodding_logo,
        run_in_background,
    },
    unity::{self, NotUnityText, ReaderStopped, Shape as UnityShape, Source as UnitySource, UnityFiles},
};

const TEXTS: PatchTexts = PatchTexts {
    loading: "Reading changes…",
    failed: "Couldn't compare this file",
    empty: "No changes to show: only whitespace, line endings or file mode differ.",
};

const ROWS_ABOVE_A_CHANGE: usize = 8;
const SIDES_HEIGHT: f32 = 32.;
const FIND_IN_FILE: &str = "Find in this file";

mod notes;

use notes::{Writing, note_menu};

pub(crate) enum FileDiffEvent {
    Close,
    WholeWindow,
    StepFile(Direction),
    Resolve(FileChange, Resolution),
}

pub(crate) enum Resolution {
    Text(Vec<u8>),
    Keep(Kept),
}

enum Merging {
    Reading,
    Read(FileChange, String),
    Open(Entity<MergeEditor>),
    Objects(Entity<ObjectMerge>),
}

enum ConflictRead {
    Text(FileChange, String),
    Objects(FileChange, MergeByReader, [SharedString; 2], Merged),
    Versions(FileChange, bool, bool),
}

fn marker_labels(text: &str) -> [SharedString; 2] {
    let label = |marker: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(marker))
            .map_or_else(SharedString::default, |label| SharedString::from(label.trim().to_owned()))
    };
    [label("<<<<<<< "), label(">>>>>>> ")]
}

fn read_by_object(repo: &Repo, change: &FileChange, text: &str, by: Option<(String, Arc<Reader>, String)>) -> Option<ConflictRead> {
    let (name, reader, kind) = by?;
    let path = change.exact_path();
    let side = |version| {
        repo.file_bytes(Revision::Conflict(version), path)
            .ok()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    };
    let input = MergeInput {
        kind,
        path: path.to_string_lossy().into_owned(),
        base: repo.conflict_base(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
        current: side(Kept::Current)?,
        incoming: side(Kept::Incoming)?,
        choices: Vec::new(),
    };
    let by = MergeByReader { name, reader, input };
    let merged = by.run(repo, Vec::new()).ok()?;
    Some(ConflictRead::Objects(change.clone(), by, marker_labels(text), merged))
}

#[derive(Clone)]
pub(crate) struct CommitNames {
    pub(crate) shown_in: SharedString,
    pub(crate) after: SharedString,
}

impl CommitNames {
    pub(crate) fn one(name: SharedString) -> Self {
        Self {
            shown_in: name.clone(),
            after: name,
        }
    }
}

enum Compared {
    WorkingFile(OpenFile),
    CommitFile {
        id: ObjectId,
        baseline: Baseline,
        names: CommitNames,
        file: DiffFile,
        meta: Option<DiffFile>,
    },
}

struct WorkingParts {
    side: Side,
    hunks: Arc<Hunks>,
}

struct Heading {
    kind: ChangeKind,
    path: SharedString,
    original: Option<SharedString>,
    state: SharedString,
}

enum Media {
    Pictures(Entity<PictureCompare>),
    Sounds(Entity<SoundCompare>),
    Videos(Entity<VideoCompare>),
    Unity(Entity<UnityCompare>),
    Other(Arc<OtherFile>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MediaView {
    Pictures,
    Sounds,
    Videos,
    Unity,
    Other,
}

#[derive(Clone)]
struct VersionSource {
    revision: Revision,
    path: OsString,
}

#[derive(Clone)]
struct Sides {
    before: Option<VersionSource>,
    after: Option<VersionSource>,
}

#[derive(Clone)]
struct MediaRequest {
    view: MediaView,
    sides: Sides,
    sources: [SharedString; 2],
    extension: Option<String>,
    difftool: Option<DifftoolTarget>,
    path: OsString,
    meta: Option<Sides>,
}

pub(crate) struct FileDiffPanel {
    repository: Entity<Repository>,
    compared: Option<Compared>,
    patch: Load<PatchStats>,
    media: Load<Media>,
    media_view: Option<MediaView>,
    opened: Option<MediaRequest>,
    stored_with_lfs: bool,
    rereading: Job,
    opening: Job,
    diff: Entity<DiffState>,
    parts: Option<WorkingParts>,
    pressed: Option<Pressed>,
    stepped: Option<usize>,
    place: FilePlace,
    whitespace: Whitespace,
    redraw_after_measuring: RedrawAfterMeasuring,
    merging: Option<Merging>,
    merge_read: Job,
    merge_observer: Option<Subscription>,
    merge_events: Option<Subscription>,
    unity_mode: UnityMode,
    unity_text: Option<Arc<UnityFiles>>,
    not_unity: HashSet<SharedString>,
    stopped: HashMap<SharedString, ReaderStopped>,
    asking: Option<(String, Vec<Chosen>)>,
    reading_with: Option<SharedString>,
    by_text: HashSet<SharedString>,
    resolving: Option<gpui_kit::Task<()>>,
    fixing: Option<gpui_kit::Task<()>>,
    fixed: Option<(Result<Preview, String>, String)>,
    unity_events: Vec<Subscription>,
    imports: Option<unity::ImportChanges>,
    find: Option<Entity<FindBar>>,
    finding: bool,
    find_events: Option<Subscription>,
    writing: Option<Writing>,
    revealing: Option<String>,
    ways_shown: std::collections::HashMap<String, usize>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<FileDiffEvent> for FileDiffPanel {}

impl FileDiffPanel {
    pub(crate) fn new(repository: Entity<Repository>, cx: &mut Context<Self>) -> Self {
        let options = TextOptions::current(cx);
        let diff = cx.new(|cx| {
            DiffState::new([], cx)
                .with_mode(DiffMode::Split)
                .with_inline_unit(options.inline_unit())
                .with_context_lines(options.context_lines())
        });
        let subscriptions = [
            cx.observe(&diff, |_, _, cx| cx.notify()),
            cx.observe_global::<TextOptions>(|this, cx| this.apply_options(cx)),
            cx.observe_global::<Readers>(|this, cx| this.on_readers_changed(cx)),
        ];
        Self {
            repository,
            compared: None,
            patch: Load::Idle,
            media: Load::Idle,
            media_view: None,
            opened: None,
            stored_with_lfs: false,
            rereading: Job::default(),
            opening: Job::default(),
            diff,
            parts: None,
            pressed: None,
            stepped: None,
            place: FilePlace::default(),
            whitespace: options.whitespace(),
            redraw_after_measuring: RedrawAfterMeasuring::default(),
            merging: None,
            merge_read: Job::default(),
            merge_observer: None,
            merge_events: None,
            unity_mode: UnityMode::Main,
            unity_text: None,
            not_unity: HashSet::new(),
            stopped: HashMap::new(),
            asking: None,
            reading_with: None,
            by_text: HashSet::new(),
            resolving: None,
            fixing: None,
            fixed: None,
            unity_events: Vec::new(),
            imports: None,
            find: None,
            finding: false,
            find_events: None,
            writing: None,
            revealing: None,
            ways_shown: std::collections::HashMap::new(),
            _subscriptions: subscriptions,
        }
    }

    pub(crate) fn shows_text(&self) -> bool {
        self.compared.is_some() && (self.merging.is_some() || self.media_view.is_none())
    }

    pub(crate) fn is_finding(&self) -> bool {
        self.finding && self.shows_text()
    }

    pub(crate) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shows_text() {
            return;
        }
        let bar = match &self.find {
            Some(bar) => bar.clone(),
            None => {
                let panel = cx.entity().downgrade();
                let bar = cx.new(|cx| {
                    FindBar::new(
                        FIND_IN_FILE,
                        move |cx| {
                            panel
                                .upgrade()
                                .map_or_else(Found::default, |panel| panel.read(cx).found(cx))
                        },
                        window,
                        cx,
                    )
                });
                self.find_events = Some(cx.subscribe_in(&bar, window, |this, _, event, window, cx| {
                    match event {
                        FindEvent::Searched => this.search_text(cx),
                        FindEvent::Next => this.step_found(true, window, cx),
                        FindEvent::Previous => this.step_found(false, window, cx),
                        FindEvent::Closed => this.close_find(window, cx),
                    }
                }));
                self.find = Some(bar.clone());
                bar
            }
        };
        let selected = match &self.merging {
            Some(Merging::Open(editor)) => editor.read(cx).selected_text(window, cx),
            _ => None,
        }
        .unwrap_or_else(|| TextSelection::selected_text(window, cx));
        let reopened = !self.finding;
        self.finding = true;
        bar.update(cx, |bar, cx| bar.focus(&selected, window, cx));
        if reopened {
            self.search_text(cx);
        }
        cx.notify();
    }

    pub(crate) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.finding {
            return;
        }
        self.finding = false;
        self.diff.update(cx, |state, cx| state.find(None, cx));
        if let Some(Merging::Open(editor)) = &self.merging {
            editor.update(cx, |editor, cx| editor.find(None, cx));
        }
        window.focus(&self.diff.focus_handle(cx), cx);
        cx.notify();
    }

    pub(crate) fn step_found(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_finding() {
            self.open_find(window, cx);
            return;
        }
        if let Some(Merging::Open(editor)) = &self.merging {
            let editor = editor.clone();
            editor.update(cx, |editor, cx| editor.step_found(forward, cx));
            return;
        }
        self.diff.update(cx, |state, cx| {
            let count = state.found_count();
            if count == 0 {
                return;
            }
            let next = match state.current_found() {
                Some(at) if forward => (at + 1) % count,
                Some(at) => (at + count - 1) % count,
                None => first_found_in_view(state).unwrap_or(0),
            };
            state.show_found(next, ROWS_ABOVE_A_CHANGE, cx);
        });
    }

    fn searched(&self, cx: &App) -> Option<Matcher> {
        let bar = self.find.as_ref().filter(|_| self.finding)?;
        bar.read(cx).search(cx).matcher().ok().flatten()
    }

    fn search_text(&mut self, cx: &mut Context<Self>) {
        let matcher = self.searched(cx);
        let merging = match &self.merging {
            Some(Merging::Open(editor)) => {
                let matcher = matcher.clone();
                editor.update(cx, |editor, cx| editor.find(matcher, cx));
                true
            }
            _ => false,
        };
        let matcher = matcher.map(|matcher| Rc::new(move |text: &str| matcher.ranges(text)) as DiffMatcher);
        self.diff.update(cx, |state, cx| {
            state.find(matcher, cx);
            if !merging && let Some(first) = first_found_in_view(state) {
                state.show_found(first, ROWS_ABOVE_A_CHANGE, cx);
            }
        });
    }

    fn found(&self, cx: &App) -> Found {
        if let Some(Merging::Open(editor)) = &self.merging {
            return editor.read(cx).found(cx);
        }
        let state = self.diff.read(cx);
        Found {
            count: state.found_count(),
            current: state.current_found(),
        }
    }

    fn find_bar(&self) -> Option<Entity<FindBar>> {
        self.find.clone().filter(|_| self.is_finding())
    }

    pub(crate) fn use_repository(&mut self, repository: Entity<Repository>) {
        self.repository = repository;
    }

    pub(crate) fn place(&mut self, place: FilePlace, cx: &mut Context<Self>) {
        if self.place != place {
            self.place = place;
            cx.notify();
        }
    }

    pub(crate) fn open_working_file(
        &mut self,
        repo: &Repo,
        change: FileChange,
        side: Side,
        cx: &mut Context<Self>,
    ) {
        let file = OpenFile {
            side,
            path: change.path.clone(),
        };
        let staged_too = side == Side::Unstaged
            && self
                .repository
                .read(cx)
                .changes()
                .is_some_and(|changes| changes.find(Side::Staged, &change.path).is_some());
        let reload = matches!(&self.compared, Some(Compared::WorkingFile(shown)) if *shown == file);
        if change.kind == ChangeKind::Conflicted {
            self.open_conflict(repo, change, file, reload, cx);
            return;
        }
        self.leave_merge();
        self.ask_reader_for(&change.path, cx);
        if self.routes_to_unity(&change.path, cx) {
            let request = working_request(MediaView::Unity, &change, side, staged_too);
            if self.unity_mode == UnityMode::Text {
                self.open_working_text(repo, change, side, staged_too, Some(request), reload, cx);
            } else {
                self.unity_text = None;
                self.compared = Some(Compared::WorkingFile(file));
                self.open_media(repo, request, reload, cx);
            }
            return;
        }
        if let Some(view) = media_view(&change.path) {
            let request = working_request(view, &change, side, staged_too);
            self.compared = Some(Compared::WorkingFile(file));
            self.open_media(repo, request, reload, cx);
            return;
        }
        self.open_working_text(repo, change, side, staged_too, None, reload, cx);
    }

    fn routes_to_unity(&self, path: &SharedString, cx: &App) -> bool {
        !self.not_unity.contains(path) && matches!(Readers::of(cx).route(path), Routed::By(_))
    }

    fn ask_reader_for(&mut self, path: &SharedString, cx: &App) {
        if let Routed::Ask { extension, candidates } = Readers::of(cx).route(path) {
            self.asking = Some((extension, candidates));
        }
    }

    fn compared_path(&self) -> Option<SharedString> {
        match &self.compared {
            Some(Compared::WorkingFile(open)) => Some(open.path.clone()),
            Some(Compared::CommitFile { file, .. }) => Some(file.path().clone()),
            None => None,
        }
    }

    fn on_readers_changed(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.compared_path() else {
            return;
        };
        let shown_by_reader = self.media_view == Some(MediaView::Unity) || self.unity_text.is_some();
        if self.routes_to_unity(&path, cx) != shown_by_reader {
            self.reopen(cx);
        }
    }

    fn read_again(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.compared_path() {
            self.stopped.remove(&path);
            self.not_unity.remove(&path);
        }
        self.reopen(cx);
    }

    fn reader_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme();
        let (muted, red, sidebar, border) = (theme.muted_foreground, theme.red, theme.sidebar, theme.border);
        let bar = || h_flex().flex_none().gap_2().px_3().py_1p5().border_b_1().border_color(border);
        if self.media_view == Some(MediaView::Unity) && matches!(self.media, Load::Loading { .. }) {
            let reader = self.reading_with.clone()?;
            return Some(
                bar()
                    .bg(sidebar)
                    .child(nodding_logo())
                    .child(div().sm_text().child(format!("Reading with {reader}…")))
                    .into_any_element(),
            );
        }
        let stop = self.compared_path().and_then(|path| self.stopped.get(&path).cloned())?;
        let log = stop.log.clone();
        Some(
            bar()
                .bg(red.opacity(0.1))
                .child(Icon::new(IconName::CircleAlert).small().text_color(red))
                .child(div().flex_1().min_w_0().sm_text().ellipsis().child(format!("{stop}. Showing the text.")))
                .child(
                    Button::new("reader-log")
                        .small()
                        .label("Show log")
                        .on_click(move |_, window, cx| show_reader_log(&log, window, cx)),
                )
                .child(
                    Button::new("reader-again")
                        .small()
                        .ghost()
                        .icon(IconName::RefreshCw)
                        .label("Try again")
                        .on_click(cx.listener(|this, _, _, cx| this.read_again(cx))),
                )
                .child(div().text_color(muted))
                .into_any_element(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn open_working_text(
        &mut self,
        repo: &Repo,
        change: FileChange,
        side: Side,
        staged_too: bool,
        unity: Option<MediaRequest>,
        reload: bool,
        cx: &mut Context<Self>,
    ) {
        let file = OpenFile {
            side,
            path: change.path.clone(),
        };
        self.leave_media(cx);
        if unity.is_none() {
            self.unity_text = None;
        }
        let by = unity.as_ref().and_then(|request| by_reader(&request.path, cx));
        let binary = working_request(MediaView::Other, &change, side, staged_too);
        let repo_for_binary = repo.clone();
        let repo = repo.clone();
        let whitespace = TextOptions::current(cx).whitespace();
        let shown_path = change.path.clone();
        let task = run_in_background(
            cx,
            move || -> anyhow::Result<(WorkingPatch, Option<Arc<UnityFiles>>)> {
                let files = unity.as_ref().map(|request| read_unity(&repo, request, by.as_ref()).map(Arc::new)).transpose()?;
                let patch = spread_working(&repo, repo.file_patch_with(&change, side, whitespace)?, &change, side);
                let patch = match &files {
                    Some(files) => unity_patch(&repo, files, patch)?,
                    None => patch,
                };
                Ok((working_patch(patch)?, files))
            },
            move |this, result: anyhow::Result<(WorkingPatch, Option<Arc<UnityFiles>>)>, cx| {
                if let Err(error) = &result
                    && error.downcast_ref::<NotUnityText>().is_some()
                {
                    this.not_unity.insert(shown_path.clone());
                    this.reopen(cx);
                    return;
                }
                if let Ok((patch, _)) = &result
                    && patch.files.first().is_some_and(DiffFile::is_binary)
                {
                    this.open_media(&repo_for_binary, binary, false, cx);
                    return;
                }
                let stats = result.map(|(patch, files)| {
                    this.unity_text = files;
                    let stats = PatchStats::of(&patch.files);
                    this.parts = patch.hunks.map(|hunks| WorkingParts {
                        side,
                        hunks: Arc::new(hunks),
                    });
                    this.diff.update(cx, |state, cx| {
                        if reload {
                            state.refresh_files(patch.files, cx)
                        } else {
                            state.set_files(patch.files, cx)
                        }
                    });
                    if !reload {
                        this.jump_to_change(0, cx);
                    }
                    this.reveal_pending_note(cx);
                    this.redraw_after_measuring.files_changed();
                    stats
                });
                if stats.is_err() {
                    this.parts = None;
                }
                this.patch.finish(stats);
                cx.notify();
            },
        );
        self.rereading.cancel();
        if reload {
            self.patch.reload(task);
        } else {
            self.parts = None;
            self.stepped = None;
            self.diff.update(cx, |state, cx| state.set_files([], cx));
            self.patch.load(task);
        }
        self.whitespace = whitespace;
        self.compared = Some(Compared::WorkingFile(file));
        cx.notify();
    }

    fn open_conflict(
        &mut self,
        repo: &Repo,
        change: FileChange,
        file: OpenFile,
        reload: bool,
        cx: &mut Context<Self>,
    ) {
        self.compared = Some(Compared::WorkingFile(file));
        if reload
            && let Some(Merging::Open(editor)) = &self.merging
            && editor.read(cx).is_touched()
        {
            return;
        }
        let keep_shown = reload && matches!(self.merging, Some(Merging::Open(_)));
        if !keep_shown {
            self.leave_media(cx);
            self.rereading.cancel();
            self.parts = None;
            self.stepped = None;
            self.patch.clear();
            self.diff.update(cx, |state, cx| state.set_files([], cx));
            self.merging = Some(Merging::Reading);
        }
        let reading = repo.clone();
        let repo = repo.clone();
        let by_object = match Readers::of(cx).route(&change.path) {
            Routed::By(chosen) if chosen.merges && !self.by_text.contains(&change.path) => {
                Some((chosen.name, chosen.reader, chosen.kind.id))
            }
            _ => None,
        };
        let task = run_in_background(
            cx,
            move || {
                reading.read_conflicted(change.exact_path()).map(|read| match read {
                    Conflicted::Text(text) => {
                        read_by_object(&reading, &change, &text, by_object).unwrap_or(ConflictRead::Text(change, text))
                    }
                    Conflicted::Versions { current, incoming } => ConflictRead::Versions(change, current, incoming),
                })
            },
            move |this, result, cx| {
                this.merge_read.finish();
                match result {
                    Ok(ConflictRead::Text(change, text)) => {
                        this.merging = Some(Merging::Read(change, text));
                    }
                    Ok(ConflictRead::Objects(change, by, labels, merged)) => {
                        let merge = cx.new(|_| ObjectMerge::new(change, by, labels, merged));
                        this.merge_observer = Some(cx.observe(&merge, |_, _, cx| cx.notify()));
                        this.merge_events = Some(cx.subscribe(&merge, |this, _, event: &ObjectMergeEvent, cx| match event {
                            ObjectMergeEvent::AsText => this.merge_as_text(cx),
                        }));
                        this.merging = Some(Merging::Objects(merge));
                    }
                    Ok(ConflictRead::Versions(change, current, incoming)) => {
                        this.leave_merge();
                        let request = conflict_request(&change, current, incoming);
                        this.open_media(&repo, request, reload, cx);
                    }
                    Err(error) => {
                        this.leave_merge();
                        this.patch = Load::Failed(ui::Failure::git_reason(&error));
                    }
                }
                cx.notify();
            },
        );
        self.merge_read.run(task);
        cx.notify();
    }

    fn reopen(&mut self, cx: &mut Context<Self>) {
        match self.compared.take() {
            Some(Compared::WorkingFile(open)) => {
                let repository = self.repository.read(cx);
                let change = repository
                    .changes()
                    .and_then(|changes| changes.find(open.side, &open.path))
                    .cloned();
                match (repository.repo().cloned(), change) {
                    (Some(repo), Some(change)) => self.open_working_file(&repo, change, open.side, cx),
                    _ => self.compared = Some(Compared::WorkingFile(open)),
                }
            }
            Some(Compared::CommitFile { id, baseline, names, file, meta }) => {
                self.open_commit_file(id, baseline, names, file, meta, cx);
            }
            None => {}
        }
    }

    fn choose_unity_mode(&mut self, mode: UnityMode, cx: &mut Context<Self>) {
        self.unity_mode = mode;
        if let (Some(Media::Unity(view)), UnityMode::Main | UnityMode::Scene) = (self.media.value(), mode) {
            let view = view.clone();
            view.update(cx, |view, cx| view.set_mode(mode, cx));
            return;
        }
        self.reopen(cx);
    }

    fn on_unity_event(&mut self, event: &UnityEvent, cx: &mut Context<Self>) {
        let UnityEvent::Fix(id) = event;
        let Some(Media::Unity(view)) = self.media.value() else {
            return;
        };
        let Some(fixer) = view.read(cx).files().fixer.clone() else {
            return;
        };
        let Some(repo) = self.repository.read(cx).repo().cloned() else {
            return;
        };
        let reader = self.reading_with.clone().unwrap_or_default().to_string();
        let id = id.clone();
        self.fixing = Some(run_in_background(
            cx,
            move || -> anyhow::Result<Preview> {
                let fix = fixer.fix(&repo, &id)?;
                let patches = fix
                    .edits
                    .iter()
                    .map(|edit| {
                        let before = std::fs::read(repo.location().join(&edit.path))
                            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                            .unwrap_or_default();
                        let name = edit.path.rsplit('/').next().unwrap_or(&edit.path);
                        repo.texts_patch(&before, &edit.text, name).unwrap_or_default()
                    })
                    .collect();
                Ok(Preview { fix, patches })
            },
            move |this, result, cx| {
                this.fixing = None;
                this.fixed = Some((result.map_err(|error| error.to_string()), reader));
                cx.notify();
            },
        ));
    }

    fn unity_modes(&self, mut bar: ViewBar, shape: UnityShape, kind: &crate::read::FileKind, current: UnityMode, cx: &mut Context<Self>) -> ViewBar {
        for look in modes_for(shape, kind) {
            let mode = look.mode;
            bar = bar.mode(
                mode.id(),
                look.label.clone(),
                look.icon,
                look.tooltip,
                mode == current,
                cx.listener(move |this, _: &ClickEvent, _, cx| this.choose_unity_mode(mode, cx)),
            );
        }
        bar
    }

    fn unity_bar(&self, view: &Entity<UnityCompare>, cx: &mut Context<Self>) -> ViewBar {
        let unity = view.read(cx);
        let (shape, kind, current) = (unity.files().shape, unity.files().kind.clone(), unity.mode());
        let position = unity.change_position();
        let hidden = unity.hidden();
        let zoom = unity.has_zoom().then(|| (unity.zoom_percent(), unity.fits()));
        let shown = unity.shown();
        let muted = cx.theme().muted_foreground;
        let mut bar = self.unity_modes(ViewBar::new(), shape, &kind, current, cx);
        if let Some(shown) = shown {
            bar = bar.picker(version_picker(view, shown, cx));
        }
        if hidden > 0 {
            bar = bar.note(
                h_flex()
                    .gap_1p5()
                    .xs_text()
                    .text_color(muted)
                    .child(gpui_kit::component::Icon::new(IconName::EyeOff).xsmall())
                    .child(format!("{} Unity made on its own hidden", ui::counted(hidden, "change", "changes"))),
            );
        }
        let stepping = view.clone();
        bar = bar.stepper(ChangeStepper::new(
            position,
            handler(move |direction: &Direction, _, cx| stepping.update(cx, |view, cx| view.step_change(*direction, cx))),
        ));
        if let Some((percent, fits)) = zoom {
            let (zoom_out, zoom_in, fit) = (view.clone(), view.clone(), view.clone());
            bar = bar
                .tool(
                    Button::new("unity-zoom-out")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Minus)
                        .tooltip("Zoom out")
                        .on_click(move |_, _, cx| zoom_out.update(cx, |view, cx| view.zoom(-1., cx))),
                )
                .tool(
                    div()
                        .min_w(px(ZOOM_TEXT_WIDTH))
                        .text_center()
                        .xs_text()
                        .text_color(muted)
                        .child(percent.map(|percent| format!("{} %", ui::thousands(percent.round().max(0.) as usize))).unwrap_or_default()),
                )
                .tool(
                    Button::new("unity-zoom-in")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .tooltip("Zoom in, or hold Ctrl and turn the wheel")
                        .on_click(move |_, _, cx| zoom_in.update(cx, |view, cx| view.zoom(1., cx))),
                )
                .tool(
                    Button::new("unity-zoom-fit")
                        .ghost()
                        .xsmall()
                        .label("Fit")
                        .selected(fits)
                        .tooltip("Show everything")
                        .on_click(move |_, _, cx| fit.update(cx, |view, cx| view.fit(cx))),
                );
        }
        bar.tool(
            Button::new("unity-options")
                .ghost()
                .xsmall()
                .icon(IconName::Ellipsis)
                .tooltip("View options")
                .dropdown_menu_with_anchor(Anchor::TopRight, |menu, _, cx| unity_options_menu(menu, cx)),
        )
    }

    fn unity_text_bar(&self, files: &UnityFiles, cx: &mut Context<Self>) -> ViewBar {
        let state = self.diff.read(cx);
        let position = self.change_position(&state.change_marks(), state.top_row(), state.visible_rows());
        self.unity_modes(ViewBar::new(), files.shape, &files.kind, UnityMode::Text, cx)
            .stepper(ChangeStepper::new(
                position,
                handler(cx.listener(|this, direction: &Direction, window, cx| this.step_change(*direction, window, cx))),
            ))
            .tool(
                Button::new("text-options")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Ellipsis)
                    .tooltip("View options")
                    .dropdown_menu_with_anchor(Anchor::TopRight, |menu, _, cx| text_options_menu(menu, cx)),
            )
    }

    fn leave_merge(&mut self) {
        self.merging = None;
        self.merge_observer = None;
        self.merge_events = None;
        self.resolving = None;
        self.merge_read.cancel();
    }

    fn merge_as_text(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.compared_path() {
            self.by_text.insert(path);
        }
        self.leave_merge();
        self.reopen(cx);
    }

    fn render_object_merge(&mut self, heading: Heading, merge: Entity<ObjectMerge>, cx: &mut Context<Self>) -> AnyElement {
        let writing = self.repository.read(cx).is_writing() || self.resolving.is_some();
        let (resolved, facts) = {
            let merge = merge.read(cx);
            let chosen = merge.total() - merge.left();
            (merge.is_resolved(), format!("{chosen} of {} chosen", ui::counted(merge.total(), "field", "fields")))
        };
        let mark = Button::new("mark-resolved")
            .xsmall()
            .icon(IconName::Check)
            .label("Mark resolved")
            .when(resolved, |button| button.primary())
            .tooltip(if resolved { "Write the merged file and stage it" } else { "Choose every field first" })
            .disabled(writing || !resolved)
            .on_click(cx.listener(|this, _, _, cx| this.resolve_objects(cx)));
        let muted = cx.theme().muted_foreground;
        let file_bar = self
            .file_bar(heading, Some(mark.into_any_element()), cx)
            .facts(div().text_color(muted).child(facts).into_any_element());
        v_flex()
            .pane()
            .child(file_bar)
            .child(div().fill_height().child(merge))
            .into_any_element()
    }

    fn resolve_objects(&mut self, cx: &mut Context<Self>) {
        let Some(Merging::Objects(merge)) = &self.merging else {
            return;
        };
        let Some(repo) = self.repository.read(cx).repo().cloned() else {
            return;
        };
        let merge = merge.read(cx);
        let (change, by, choices) = (merge.change().clone(), merge.by().clone(), merge.choices());
        self.resolving = Some(run_in_background(
            cx,
            move || by.run(&repo, choices),
            move |this, result, cx| {
                this.resolving = None;
                match result.map(|merged| merged.text) {
                    Ok(Some(text)) => cx.emit(FileDiffEvent::Resolve(change, Resolution::Text(text.into_bytes()))),
                    Ok(None) | Err(_) => this.merge_as_text(cx),
                }
                cx.notify();
            },
        ));
        cx.notify();
    }

    fn merge_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<MergeEditor>> {
        if let Some(Merging::Read(change, text)) = &self.merging {
            let (change, text) = (change.clone(), text.clone());
            let editor = cx.new(|cx| MergeEditor::new(change, &text, window, cx));
            let matcher = self.searched(cx);
            editor.update(cx, |editor, cx| editor.find(matcher, cx));
            self.merge_observer = Some(cx.observe(&editor, |_, _, cx| cx.notify()));
            self.merging = Some(Merging::Open(editor));
        }
        match &self.merging {
            Some(Merging::Open(editor)) => Some(editor.clone()),
            _ => None,
        }
    }

    fn render_merge(&mut self, heading: Heading, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.merge_editor(window, cx);
        let writing = self.repository.read(cx).is_writing();
        let (resolved, facts, position) = match &editor {
            Some(editor) => {
                let editor = editor.read(cx);
                let facts = format!(
                    "{} of {} resolved",
                    editor.resolved_count(),
                    ui::counted(editor.total(), "conflict", "conflicts")
                );
                (editor.is_resolved(), Some(facts), editor.position())
            }
            None => (false, None, None),
        };
        let mark = Button::new("mark-resolved")
            .xsmall()
            .icon(IconName::Check)
            .label("Mark resolved")
            .when(resolved, |button| button.primary())
            .tooltip(if resolved {
                "Save the result and stage the file"
            } else {
                "Resolve every conflict in the result first"
            })
            .disabled(writing || !resolved || editor.is_none())
            .on_click(cx.listener(|this, _, _, cx| this.mark_resolved(cx)));
        let muted = cx.theme().muted_foreground;
        let mut file_bar = self.file_bar(heading, Some(mark.into_any_element()), cx);
        if let Some(facts) = facts {
            file_bar = file_bar.facts(div().text_color(muted).child(facts).into_any_element());
        }
        let view_bar = ViewBar::new()
            .stepper(
                ChangeStepper::new(
                    position,
                    handler(cx.listener(|this, direction: &Direction, window, cx| {
                        this.step_change(*direction, window, cx)
                    })),
                )
                .noun("Conflict"),
            )
            .tool(
                Button::new("text-options")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Ellipsis)
                    .tooltip("View options")
                    .dropdown_menu_with_anchor(Anchor::TopRight, |menu, _, cx| {
                        text_options_menu(menu, cx)
                    }),
            );
        let content = match editor {
            Some(editor) => editor.into_any_element(),
            None => ui::loading("Reading the conflicts…"),
        };
        v_flex()
            .pane()
            .child(file_bar)
            .child(view_bar)
            .children(self.find_bar())
            .child(div().fill_height().child(content))
            .into_any_element()
    }

    fn mark_resolved(&mut self, cx: &mut Context<Self>) {
        let Some(Merging::Open(editor)) = &self.merging else {
            return;
        };
        let editor = editor.read(cx);
        if !editor.is_resolved() {
            return;
        }
        let event = FileDiffEvent::Resolve(
            editor.change().clone(),
            Resolution::Text(editor.resolved_bytes()),
        );
        cx.emit(event);
    }

    fn keep(&mut self, version: Kept, cx: &mut Context<Self>) {
        let Some(Compared::WorkingFile(open)) = &self.compared else {
            return;
        };
        let change = self
            .repository
            .read(cx)
            .changes()
            .and_then(|changes| changes.find(open.side, &open.path))
            .cloned();
        if let Some(change) = change {
            cx.emit(FileDiffEvent::Resolve(change, Resolution::Keep(version)));
        }
    }

    fn keep_buttons(&self, cx: &mut Context<Self>) -> AnyElement {
        let writing = self.repository.read(cx).is_writing();
        let keep = |id: &'static str, label: &'static str, tooltip: &'static str, version: Kept, cx: &mut Context<Self>| {
            Button::new(id)
                .xsmall()
                .label(label)
                .tooltip(tooltip)
                .disabled(writing)
                .on_click(cx.listener(move |this, _, _, cx| this.keep(version, cx)))
        };
        h_flex()
            .gap_1()
            .child(keep(
                "keep-current",
                "Keep current",
                "Stage the current version of the file",
                Kept::Current,
                cx,
            ))
            .child(keep(
                "keep-incoming",
                "Keep incoming",
                "Stage the incoming version of the file",
                Kept::Incoming,
                cx,
            ))
            .into_any_element()
    }

    pub(crate) fn open_commit_file(
        &mut self,
        id: ObjectId,
        baseline: Baseline,
        names: CommitNames,
        file: DiffFile,
        meta: Option<DiffFile>,
        cx: &mut Context<Self>,
    ) {
        self.leave_merge();
        self.ask_reader_for(file.path(), cx);
        if self.routes_to_unity(file.path(), cx) {
            let reload = self.shows_commit_file(id, file.path());
            let request = commit_request(MediaView::Unity, &file, meta.as_ref(), id, baseline.commit(), &names);
            self.compared = Some(Compared::CommitFile { id, baseline, names, file, meta });
            if self.unity_mode == UnityMode::Text {
                self.leave_media(cx);
                self.parts = None;
                if !reload {
                    self.stepped = None;
                    self.patch.clear();
                    self.diff.update(cx, |state, cx| state.set_files([], cx));
                }
                self.reread_commit_file(!reload, cx);
            } else if let Some(repo) = self.repository.read(cx).repo().cloned() {
                self.unity_text = None;
                self.open_media(&repo, request, reload, cx);
            }
            cx.notify();
            return;
        }
        self.unity_text = None;
        let view = media_view(file.path()).or_else(|| file.is_binary().then_some(MediaView::Other));
        if let Some(view) = view {
            let reload = self.shows_commit_file(id, file.path());
            let request = commit_request(view, &file, meta.as_ref(), id, baseline.commit(), &names);
            self.compared = Some(Compared::CommitFile { id, baseline, names, file, meta });
            if let Some(repo) = self.repository.read(cx).repo().cloned() {
                self.open_media(&repo, request, reload, cx);
            }
            return;
        }
        self.leave_media(cx);
        let same = self.shows_commit_file(id, file.path());
        let stats = PatchStats::of(std::slice::from_ref(&file));
        self.diff.update(cx, |state, cx| {
            if same {
                state.refresh_files([file.clone()], cx)
            } else {
                state.set_files([file.clone()], cx)
            }
        });
        self.redraw_after_measuring.files_changed();
        self.patch = Load::Ready(stats);
        self.reveal_pending_note(cx);
        self.parts = None;
        if !same {
            self.stepped = None;
        }
        self.compared = Some(Compared::CommitFile { id, baseline, names, file, meta });
        self.reread_commit_file(!same, cx);
        cx.notify();
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        if self.compared.take().is_some() {
            if std::mem::take(&mut self.finding) {
                self.diff.update(cx, |state, cx| state.find(None, cx));
            }
            self.leave_media(cx);
            self.leave_merge();
            self.forget_note_being_written();
            self.unity_text = None;
            self.parts = None;
            self.pressed = None;
            self.stepped = None;
            self.rereading.cancel();
            self.patch.clear();
            self.diff.update(cx, |state, cx| state.set_files([], cx));
            cx.notify();
        }
    }

    pub(crate) fn step_change(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Merging::Open(editor)) = &self.merging {
            let editor = editor.clone();
            editor.update(cx, |editor, cx| editor.step(direction, window, cx));
            return;
        }
        match self.media.value() {
            Some(Media::Pictures(view)) => {
                let view = view.clone();
                view.update(cx, |view, cx| view.step_change(direction, cx));
                return;
            }
            Some(Media::Sounds(view)) => {
                let view = view.clone();
                view.update(cx, |view, cx| view.step_change(direction, cx));
                return;
            }
            Some(Media::Videos(view)) => {
                let view = view.clone();
                view.update(cx, |view, cx| view.step_change(direction, cx));
                return;
            }
            Some(Media::Unity(view)) => {
                let view = view.clone();
                view.update(cx, |view, cx| view.step_change(direction, cx));
                return;
            }
            _ => {}
        }
        let state = self.diff.read(cx);
        let marks = state.change_marks();
        let Some(current) = self.change_position(&marks, state.top_row(), state.visible_rows())
        else {
            return;
        };
        let target = match direction {
            Direction::Back => (current.index + current.count - 1) % current.count,
            Direction::Forward => (current.index + 1) % current.count,
        };
        self.jump_to_change(target, cx);
    }

    fn open_media(&mut self, repo: &Repo, mut request: MediaRequest, reload: bool, cx: &mut Context<Self>) {
        let mut note = None;
        if request.view == MediaView::Videos && !ffmpeg_installed() {
            request.view = MediaView::Other;
            note = Some(SharedString::from("Install FFmpeg, with ffmpeg and ffprobe on PATH, to compare videos frame by frame."));
        }
        self.rereading.cancel();
        if !reload {
            self.patch.clear();
            self.parts = None;
            self.stepped = None;
            self.diff.update(cx, |state, cx| state.set_files([], cx));
        }
        self.media_view = Some(request.view);
        self.opened = Some(request.clone());
        let repo = repo.clone();
        let unity_request = request.clone();
        let by = by_reader(&request.path, cx);
        self.reading_with = by.as_ref().map(|by| SharedString::from(by.name.clone()));
        let meta = request.meta.clone();
        let meta_reader = meta
            .as_ref()
            .and_then(|sides| sides.after.as_ref().or(sides.before.as_ref()))
            .and_then(|source| by_reader(&source.path, cx));
        let shown_path = SharedString::from(request.path.to_string_lossy().into_owned());
        let MediaRequest {
            view,
            sides,
            sources,
            extension,
            ..
        } = request;
        let task = run_in_background(
            cx,
            move || -> anyhow::Result<(Read, Option<unity::ImportChanges>)> {
                let read = match view {
                    MediaView::Pictures => read_pictures(&repo, sides, extension.as_deref()).map(Read::Pictures),
                    MediaView::Sounds => read_sounds(&repo, sides, extension.as_deref()).map(Read::Sounds),
                    MediaView::Videos => read_videos(&repo, sides, extension.as_deref()).map(Read::Videos),
                    MediaView::Other => read_other(&repo, sides, extension.as_deref(), note).map(Read::Other),
                    MediaView::Unity => read_unity(&repo, &unity_request, by.as_ref()).map(|files| Read::Unity(Arc::new(files))),
                }?;
                Ok((read, meta.zip(meta_reader).and_then(|(sides, by)| read_imports(&repo, &by, sides))))
            },
            move |this, result, cx| {
                let mut imports = None;
                let result = result.map(|(read, found)| {
                    imports = found;
                    read
                });
                this.imports = imports.clone();
                match result {
                    Err(error) if error.downcast_ref::<NotUnityText>().is_some() => {
                        this.not_unity.insert(shown_path.clone());
                        this.media.clear();
                        this.media_view = None;
                        this.reopen(cx);
                    }
                    Err(error) if error.downcast_ref::<ReaderStopped>().is_some() => {
                        if let Some(stop) = error.downcast_ref::<ReaderStopped>() {
                            this.stopped.insert(shown_path.clone(), stop.clone());
                        }
                        this.not_unity.insert(shown_path.clone());
                        this.media.clear();
                        this.media_view = None;
                        this.reopen(cx);
                    }
                    Ok(Read::Unity(files)) => {
                        this.stored_with_lfs = false;
                        let kept = match this.media.value() {
                            Some(Media::Unity(view)) if reload => Some(view.clone()),
                            _ => None,
                        };
                        let view = match kept {
                            Some(view) => {
                                view.update(cx, |view, cx| view.replace(files, sources, cx));
                                view
                            }
                            None => {
                                this.forget_media(cx);
                                let mode = this.unity_mode;
                                let view = cx.new(|cx| UnityCompare::new(files, sources, mode, cx));
                                this.unity_events = vec![
                                    cx.subscribe(&view, |this, _, event: &UnityEvent, cx| this.on_unity_event(event, cx)),
                                    cx.observe(&view, |_, _, cx| cx.notify()),
                                ];
                                view
                            }
                        };
                        this.media.finish(Ok(Media::Unity(view)));
                    }
                    Ok(Read::Sounds((sounds, stored_with_lfs))) => {
                        this.stored_with_lfs = stored_with_lfs;
                        this.forget_media(cx);
                        let view = cx.new(|cx| SoundCompare::new(sounds, sources, cx));
                        this.media.finish(Ok(Media::Sounds(view)));
                    }
                    Ok(Read::Videos((videos, stored_with_lfs))) => {
                        this.stored_with_lfs = stored_with_lfs;
                        this.forget_media(cx);
                        let view = cx.new(|cx| VideoCompare::new(videos, sources, cx));
                        this.media.finish(Ok(Media::Videos(view)));
                    }
                    Ok(Read::Other((file, stored_with_lfs))) => {
                        this.stored_with_lfs = stored_with_lfs;
                        this.forget_media(cx);
                        this.media.finish(Ok(Media::Other(Arc::new(file))));
                    }
                    Ok(Read::Pictures((pictures, stored_with_lfs))) => {
                        this.stored_with_lfs = stored_with_lfs;
                        let kept = match this.media.value() {
                            Some(Media::Pictures(view)) if reload => Some(view.clone()),
                            _ => None,
                        };
                        let view = match kept {
                            Some(view) => {
                                view.update(cx, |view, cx| view.replace(pictures, sources, cx));
                                view
                            }
                            None => {
                                this.forget_media(cx);
                                cx.new(|_| PictureCompare::new(pictures, sources))
                            }
                        };
                        this.media.finish(Ok(Media::Pictures(view)));
                    }
                    Err(error) => {
                        this.forget_media(cx);
                        this.media.finish(Err(error));
                    }
                }
                match this.media.value() {
                    Some(Media::Pictures(view)) => {
                        let view = view.clone();
                        view.update(cx, |view, _| view.set_imports(imports));
                    }
                    Some(Media::Sounds(view)) => {
                        let view = view.clone();
                        view.update(cx, |view, _| view.set_imports(imports));
                    }
                    _ => {}
                }
                cx.notify();
            },
        );
        if reload && self.media.value().is_some() {
            self.media.reload(task);
        } else {
            self.forget_media(cx);
            self.stored_with_lfs = false;
            self.media.load(task);
        }
        cx.notify();
    }

    fn forget_media(&mut self, cx: &mut Context<Self>) {
        match self.media.value() {
            Some(Media::Pictures(view)) => {
                let view = view.clone();
                view.update(cx, |view, cx| view.forget_images(cx));
            }
            Some(Media::Unity(view)) => {
                let view = view.clone();
                view.update(cx, |view, cx| view.forget_images(cx));
            }
            _ => {}
        }
    }

    fn leave_media(&mut self, cx: &mut Context<Self>) {
        self.forget_media(cx);
        self.media.clear();
        self.media_view = None;
        self.opened = None;
        self.opening.cancel();
        self.stored_with_lfs = false;
    }

    fn open_version(&mut self, version: Version, cx: &mut Context<Self>) {
        let Some(repo) = self.repository.read(cx).repo().cloned() else {
            return;
        };
        let Some(opened) = &self.opened else {
            return;
        };
        let source = match version {
            Version::Before => opened.sides.before.clone(),
            Version::After => opened.sides.after.clone(),
        };
        let Some(source) = source else {
            return;
        };
        if source.revision == Revision::WorkTree {
            cx.open_with_system(&repo.location().join(&source.path));
            return;
        }
        let task = run_in_background(
            cx,
            move || copy_version(&repo, &source, version),
            |this, result: anyhow::Result<PathBuf>, cx| {
                this.opening.finish();
                if let Ok(path) = result {
                    cx.open_with_system(&path);
                }
            },
        );
        self.opening.run(task);
    }

    fn run_difftool(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = self.repository.read(cx).repo().cloned() else {
            return;
        };
        let Some((target, path)) = self
            .opened
            .as_ref()
            .and_then(|opened| Some((opened.difftool.clone()?, opened.path.clone())))
        else {
            return;
        };
        let task = run_in_background(
            cx,
            move || repo.run_difftool(&target, &path),
            |this, _, _| this.opening.finish(),
        );
        self.opening.run(task);
    }

    fn picture_bar(&self, view: &Entity<PictureCompare>, cx: &mut Context<Self>) -> ViewBar {
        let picture = view.read(cx);
        let current = picture.mode();
        let position = picture.change_position();
        let percent = picture.zoom_percent();
        let fits = picture.fits();
        let backdrop = picture.backdrop();
        let mut bar = ViewBar::new();
        if picture.compares_both() {
            for mode in PictureMode::ALL {
                let view = view.clone();
                bar = bar.mode(
                    mode.id(),
                    mode.label(),
                    mode.icon(),
                    mode.tooltip(),
                    mode == current,
                    move |_, _, cx| view.update(cx, |view, cx| view.set_mode(mode, cx)),
                );
            }
            let view = view.clone();
            bar = bar.stepper(ChangeStepper::new(
                position,
                handler(move |direction: &Direction, _, cx| {
                    view.update(cx, |view, cx| view.step_change(*direction, cx))
                }),
            ));
        }
        let zoom_out = view.clone();
        let zoom_in = view.clone();
        let fit = view.clone();
        let choose_backdrop = view.clone();
        let muted = cx.theme().muted_foreground;
        bar.tool(
            Button::new("zoom-out")
                .ghost()
                .xsmall()
                .icon(IconName::Minus)
                .tooltip("Zoom out")
                .on_click(move |_, _, cx| zoom_out.update(cx, |view, cx| view.zoom_out(cx))),
        )
        .tool(
            div()
                .min_w(px(ZOOM_TEXT_WIDTH))
                .text_center()
                .xs_text()
                .text_color(muted)
                .child(percent.map(|percent| format!("{} %", ui::thousands(percent.round() as usize))).unwrap_or_default()),
        )
        .tool(
            Button::new("zoom-in")
                .ghost()
                .xsmall()
                .icon(IconName::Plus)
                .tooltip("Zoom in, or hold Ctrl and turn the wheel")
                .on_click(move |_, _, cx| zoom_in.update(cx, |view, cx| view.zoom_in(cx))),
        )
        .tool(
            Button::new("zoom-fit")
                .ghost()
                .xsmall()
                .label("Fit")
                .selected(fits)
                .tooltip("Make the pictures as large as the pane allows")
                .on_click(move |_, _, cx| fit.update(cx, |view, cx| view.fit(cx))),
        )
        .tool(
            Button::new("picture-backdrop")
                .ghost()
                .xsmall()
                .tooltip("What shows behind transparent pixels")
                .child(backdrop_swatch(backdrop, cx))
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                    Backdrop::ALL.into_iter().fold(menu, |menu, choice| {
                        let view = choose_backdrop.clone();
                        menu.item(
                            PopupMenuItem::new(choice.label())
                                .checked(choice == backdrop)
                                .on_click(move |_, _, cx| {
                                    view.update(cx, |view, cx| view.set_backdrop(choice, cx))
                                }),
                        )
                    })
                }),
        )
    }

    fn video_bar(&self, video: &Entity<VideoCompare>, cx: &mut Context<Self>) -> ViewBar {
        let frames = video.read(cx).frames().clone();
        let position = video.read(cx).change_position();
        let mut bar = self.picture_bar(&frames, cx).without_stepper();
        let stepping = video.clone();
        bar = bar.stepper(ChangeStepper::new(
            position,
            handler(move |direction: &Direction, _, cx| {
                stepping.update(cx, |video, cx| video.step_change(*direction, cx))
            }),
        ));
        bar
    }

    fn sound_bar(&self, view: &Entity<SoundCompare>, cx: &mut Context<Self>) -> ViewBar {
        let sound = view.read(cx);
        let current = sound.mode();
        let position = sound.change_position();
        let fits = sound.fits();
        let mut bar = ViewBar::new();
        if sound.compares_both() {
            for mode in SoundMode::ALL {
                let view = view.clone();
                bar = bar.mode(
                    mode.id(),
                    mode.label(),
                    mode.icon(),
                    mode.tooltip(),
                    mode == current,
                    move |_, _, cx| view.update(cx, |view, cx| view.set_mode(mode, cx)),
                );
            }
            let view = view.clone();
            bar = bar.stepper(ChangeStepper::new(
                position,
                handler(move |direction: &Direction, _, cx| {
                    view.update(cx, |view, cx| view.step_change(*direction, cx))
                }),
            ));
        }
        let zoom_out = view.clone();
        let zoom_in = view.clone();
        let fit = view.clone();
        bar.tool(
            Button::new("time-zoom-out")
                .ghost()
                .xsmall()
                .icon(IconName::Minus)
                .tooltip("Show more time")
                .on_click(move |_, _, cx| zoom_out.update(cx, |view, cx| view.zoom_out(cx))),
        )
        .tool(
            Button::new("time-zoom-in")
                .ghost()
                .xsmall()
                .icon(IconName::Plus)
                .tooltip("Show less time, or hold Ctrl and turn the wheel")
                .on_click(move |_, _, cx| zoom_in.update(cx, |view, cx| view.zoom_in(cx))),
        )
        .tool(
            Button::new("time-fit")
                .ghost()
                .xsmall()
                .label("Fit")
                .selected(fits)
                .tooltip("Show the whole length")
                .on_click(move |_, _, cx| fit.update(cx, |view, cx| view.fit(cx))),
        )
    }

    fn media_content(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = self.media_view;
        match &self.media {
            Load::Idle => div().into_any_element(),
            Load::Loading { .. } if view == Some(MediaView::Pictures) => ui::loading("Reading pictures…"),
            Load::Loading { .. } if view == Some(MediaView::Sounds) => ui::loading("Decoding both versions…"),
            Load::Loading { .. } if view == Some(MediaView::Videos) => ui::loading("Reading both videos with FFmpeg…"),
            Load::Loading { .. } if view == Some(MediaView::Unity) => ui::loading("Reading both versions of the Unity file…"),
            Load::Failed(failure) if view == Some(MediaView::Unity) => {
                ui::failure("Couldn't compare this Unity file", failure.message(), cx)
            }
            Load::Failed(failure) if view == Some(MediaView::Videos) => {
                ui::failure("Couldn't compare these videos", failure.message(), cx)
            }
            Load::Loading { .. } => ui::loading("Reading the file…"),
            Load::Failed(failure) if view == Some(MediaView::Pictures) => {
                ui::failure("Couldn't compare these pictures", failure.message(), cx)
            }
            Load::Failed(failure) if view == Some(MediaView::Sounds) => {
                ui::failure("Couldn't compare these sounds", failure.message(), cx)
            }
            Load::Failed(failure) => ui::failure("Couldn't read this file", failure.message(), cx),
            Load::Refreshing { value, .. } | Load::Ready(value) => match value {
                Media::Pictures(view) => view.clone().into_any_element(),
                Media::Sounds(view) => view.clone().into_any_element(),
                Media::Videos(view) => view.clone().into_any_element(),
                Media::Unity(view) => view.clone().into_any_element(),
                Media::Other(file) => {
                    let sources = self
                        .opened
                        .as_ref()
                        .map(|opened| opened.sources.clone())
                        .unwrap_or_default();
                    OtherFileView::new(
                        file.clone(),
                        sources,
                        handler(cx.listener(|this, version: &Version, _, cx| {
                            this.open_version(*version, cx)
                        })),
                        handler(cx.listener(|this, _: &(), _, cx| this.run_difftool(cx))),
                    )
                    .imports(self.imports.clone())
                    .into_any_element()
                }
            },
        }
    }

    pub(crate) fn shows_commit_file(&self, id: ObjectId, path: &SharedString) -> bool {
        matches!(&self.compared, Some(Compared::CommitFile { id: shown, file, .. }) if *shown == id && file.path() == path)
    }

    fn reread_commit_file(&mut self, from_the_top: bool, cx: &mut Context<Self>) {
        let Some(Compared::CommitFile { id, baseline, file, .. }) = &self.compared else {
            return;
        };
        let Some(repo) = self.repository.read(cx).repo().cloned() else {
            return;
        };
        let (id, baseline) = (*id, *baseline);
        let path = file.path().clone();
        let original = renamed_from(file).cloned();
        let kind = change_kind(file);
        let whitespace = TextOptions::current(cx).whitespace();
        let unity_request = match &self.compared {
            Some(Compared::CommitFile { names, file, meta, .. }) if self.unity_mode == UnityMode::Text && self.routes_to_unity(file.path(), cx) => {
                Some(commit_request(MediaView::Unity, file, meta.as_ref(), id, baseline.commit(), names))
            }
            _ => None,
        };
        let by = unity_request.as_ref().and_then(|request| by_reader(&request.path, cx));
        let task = run_in_background(
            cx,
            move || -> anyhow::Result<(Option<DiffFile>, Option<Arc<UnityFiles>>)> {
                let paths: Vec<&OsStr> = std::iter::once(&path)
                    .chain(&original)
                    .map(|path| OsStr::new(path.as_ref()))
                    .collect();
                let mut text = repo.commit_file_patch(id, baseline, &paths, whitespace)?;
                if spreads(kind) {
                    text = repo.with_whole_file(text, Revision::Commit(id), OsStr::new(path.as_ref()));
                }
                let mut files = None;
                if let Some(request) = &unity_request {
                    let read = Arc::new(read_unity(&repo, request, by.as_ref())?);
                    text = match unity_patch(&repo, &read, FilePatch::Diff { text, hunks: None })? {
                        FilePatch::Diff { text, .. } => text,
                        FilePatch::Conflicted { contents, .. } => contents,
                    };
                    files = Some(read);
                }
                let parsed = parse_patch(&text)?;
                let found = parsed.iter().find(|file| *file.path() == path).cloned().or_else(|| files.as_ref().and(parsed.into_iter().next()));
                Ok((found, files))
            },
            move |this, result, cx| {
                this.rereading.finish();
                if let Err(error) = &result
                    && error.downcast_ref::<NotUnityText>().is_some()
                    && let Some(Compared::CommitFile { file, .. }) = &this.compared
                {
                    this.not_unity.insert(file.path().clone());
                    this.reopen(cx);
                    return;
                }
                let Ok((reread, unity_files)) = result else {
                    return;
                };
                this.unity_text = unity_files;
                let Some(Compared::CommitFile { file: shown, .. }) = &mut this.compared else {
                    return;
                };
                let files: Vec<DiffFile> = reread.iter().cloned().collect();
                if let Some(reread) = reread
                    && this.unity_text.is_none()
                {
                    *shown = reread;
                }
                this.patch = Load::Ready(PatchStats::of(&files));
                this.diff.update(cx, |state, cx| {
                    if from_the_top {
                        state.set_files(files, cx)
                    } else {
                        state.refresh_files(files, cx)
                    }
                });
                if from_the_top {
                    this.jump_to_change(0, cx);
                }
                this.redraw_after_measuring.files_changed();
                cx.notify();
            },
        );
        self.whitespace = whitespace;
        self.rereading.run(task);
    }

    fn apply_options(&mut self, cx: &mut Context<Self>) {
        let options = TextOptions::current(cx);
        self.diff.update(cx, |state, cx| {
            state.set_inline_unit(options.inline_unit(), cx);
            state.set_context_lines(options.context_lines(), cx);
        });
        if options.whitespace() != self.whitespace {
            self.reread(cx);
        }
        cx.notify();
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        match &self.compared {
            Some(Compared::WorkingFile(open)) => {
                let open = open.clone();
                let repository = self.repository.read(cx);
                let change = repository
                    .changes()
                    .and_then(|changes| changes.find(open.side, &open.path))
                    .cloned();
                if let (Some(repo), Some(change)) = (repository.repo().cloned(), change) {
                    self.open_working_file(&repo, change, open.side, cx);
                }
            }
            Some(Compared::CommitFile { .. }) => self.reread_commit_file(false, cx),
            None => {}
        }
    }

    fn jump_to_change(&mut self, change: usize, cx: &mut Context<Self>) {
        let state = self.diff.read(cx);
        let Some(mark) = state.change_marks().get(change).copied() else {
            return;
        };
        let to = mark.first_row.saturating_sub(ROWS_ABOVE_A_CHANGE);
        self.stepped = Some(change);
        self.diff.update(cx, |state, cx| state.scroll_to_row(to, cx));
    }

    fn change_position(
        &self,
        marks: &[DiffChangeMark],
        top: usize,
        shown: std::ops::Range<usize>,
    ) -> Option<Position> {
        let count = marks.len();
        if count == 0 {
            return None;
        }
        let index = match self.stepped {
            Some(stepped)
                if marks
                    .get(stepped)
                    .is_some_and(|mark| shown.contains(&mark.first_row)) =>
            {
                stepped
            }
            _ => marks
                .partition_point(|mark| mark.first_row < top)
                .min(count - 1),
        };
        Some(Position { index, count })
    }

    fn set_mode(&mut self, mode: DiffMode, cx: &mut Context<Self>) {
        self.stepped = None;
        self.diff.update(cx, |state, cx| state.set_mode(mode, cx));
    }

    fn move_across(&mut self, cx: &mut Context<Self>) {
        let Some(Compared::WorkingFile(open)) = &self.compared else {
            return;
        };
        let open = open.clone();
        let change = self
            .repository
            .read(cx)
            .changes()
            .and_then(|changes| changes.find(open.side, &open.path))
            .cloned();
        if let Some(change) = change {
            self.repository.update(cx, |repository, cx| {
                repository.move_across(open.side, Scope::Files(vec![change]), cx)
            });
        }
    }

    fn apply(&mut self, action: PartAction, part: &Part, cx: &mut Context<Self>) {
        let Some(patch) = self
            .parts
            .as_ref()
            .and_then(|parts| parts.hunks.patch(part, action))
        else {
            return;
        };
        self.repository.update(cx, |repository, cx| {
            repository.apply_part(action, patch, cx)
        });
    }

    fn hunk_actions(&self, cx: &mut Context<Self>) -> Option<HunkActions> {
        let parts = self
            .parts
            .as_ref()
            .filter(|_| matches!(self.compared, Some(Compared::WorkingFile(_))))?;
        let selection = self
            .diff
            .read(cx)
            .selected_lines()
            .map(|range| line_span(&range));
        let enabled = !self.repository.read(cx).is_writing() && !self.patch.is_loading();
        let on_apply = handler(
            cx.listener(|this, (action, part): &(PartAction, Part), _, cx| {
                this.apply(*action, part, cx)
            }),
        );
        Some(HunkActions::new(
            Offers::new(parts.hunks.clone(), parts.side, selection),
            enabled,
            on_apply,
        ))
    }

    fn diff_view(&self, actions: Option<HunkActions>, cx: &mut Context<Self>) -> AnyElement {
        let diff = Diff::new(&self.diff)
            .line_number(true)
            .soft_wrap(TextOptions::current(cx).wraps())
            .header_visible(false)
            .hunk_separator(if self.unity_text.is_some() {
                DiffHunkSeparator::ScopeAlways
            } else {
                DiffHunkSeparator::Scope
            })
            .change_indicator(DiffChangeIndicator::Bars)
            .border_0();
        let diff = self.with_notes(diff, cx);
        let panel = cx.entity().downgrade();
        let on_line = panel.clone();
        let on_hunk = panel.clone();
        let diff = diff
            .hover_highlight(DiffHoverHighlight::Line)
            .on_line_secondary_press(move |position, _, cx| {
                let pressed = Pressed::Line(line_at(position));
                let _ = on_line.update(cx, |this, _| this.pressed = Some(pressed));
            })
            .on_hunk_secondary_press(move |_, hunk, _, cx| {
                let _ = on_hunk.update(cx, |this, _| this.pressed = Some(Pressed::Hunk(hunk)));
            });
        let diff = match actions.clone() {
            Some(buttons) => diff.render_hunk_suffix(move |_, hunk, _, _| buttons.buttons(hunk)),
            None => diff,
        };
        div()
            .id("working-diff")
            .size_full()
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
                if event.button == MouseButton::Right {
                    this.pressed = None;
                }
            }))
            .child(diff)
            .context_menu(move |menu, window, cx| {
                let Some(shown) = panel.upgrade() else {
                    return menu;
                };
                let at = shown.read(cx).pressed;
                let offered = actions.as_ref().is_some_and(|actions| actions.offers(at));
                let menu = match &actions {
                    Some(actions) => actions.menu(menu, at),
                    None => menu,
                };
                match shown.read(cx).lines_to_note(at, cx) {
                    Some(lines) if offered => note_menu(menu.separator(), panel.clone(), lines, window, cx),
                    Some(lines) => note_menu(menu, panel.clone(), lines, window, cx),
                    None => menu,
                }
            })
            .into_any_element()
    }

    fn text_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let actions = self.hunk_actions(cx);
        let diff_view = self.diff_view(actions, cx);
        let sides = self.sides_row(cx);
        let state = self.diff.read(cx);
        let ruler = ChangeRuler::new(
            state.change_marks(),
            state.row_count(),
            state.visible_rows(),
            handler(cx.listener(|this, change: &usize, _, cx| this.jump_to_change(*change, cx))),
        )
        .found(state.found_rows());
        h_flex()
            .size_full()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .children(sides)
                    .child(div().flex_1().min_h_0().child(diff_view)),
            )
            .child(ruler)
            .into_any_element()
    }

    fn text_sides(&self, cx: &App) -> Option<[SharedString; 2]> {
        match self.compared.as_ref()? {
            Compared::WorkingFile(open) => {
                let changes = self.repository.read(cx).changes()?;
                let change = changes.find(open.side, &open.path)?;
                let staged_too = open.side == Side::Unstaged
                    && changes.find(Side::Staged, &open.path).is_some();
                Some(working_sides(change, open.side, staged_too).1)
            }
            Compared::CommitFile {
                id,
                baseline,
                names,
                file,
                ..
            } => Some(commit_sides(file, *id, baseline.commit(), names).1),
        }
    }

    fn sides_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let [before, after] = self.text_sides(cx)?;
        let split = self.diff.read(cx).mode() == DiffMode::Split;
        let border = cx.theme().border;
        let before = VersionTag::new(Version::Before, before);
        let after = VersionTag::new(Version::After, after);
        let row = h_flex()
            .flex_none()
            .w_full()
            .h(px(SIDES_HEIGHT))
            .border_b_1()
            .border_color(border);
        Some(if split {
            let half = || h_flex().flex_1().min_w_0().h_full().px_2();
            row.child(half().child(before))
                .child(half().border_l_1().border_color(border).child(after))
                .into_any_element()
        } else {
            row.px_2().gap_2().child(before).child(after).into_any_element()
        })
    }

    fn move_button(&self, open: &OpenFile, listed: bool, cx: &mut Context<Self>) -> AnyElement {
        let labels = open.side.labels();
        let writing = self.repository.read(cx).is_writing();
        Button::new("diff-stage")
            .xsmall()
            .icon(labels.icon)
            .label(labels.verb)
            .tooltip(labels.open_file_tooltip)
            .disabled(writing || !listed)
            .on_click(cx.listener(|this, _, _, cx| this.move_across(cx)))
            .into_any_element()
    }

    fn file_bar(&self, heading: Heading, move_button: Option<AnyElement>, cx: &mut Context<Self>) -> FileBar {
        let shown_path = match &heading.original {
            Some(original) => SharedString::from(format!("{original} → {}", heading.path)),
            None => heading.path.clone(),
        };
        let stats = self.patch.value().copied();
        let facts = match (self.media_view, self.media.value()) {
            (_, Some(Media::Pictures(view))) => Some(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(view.read(cx).facts())
                    .into_any_element(),
            ),
            (_, Some(Media::Sounds(view))) => Some(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(view.read(cx).facts())
                    .into_any_element(),
            ),
            (_, Some(Media::Videos(view))) => Some(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(view.read(cx).facts())
                    .into_any_element(),
            ),
            (_, Some(Media::Unity(view))) => Some(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(view.read(cx).facts())
                    .into_any_element(),
            ),
            (_, Some(Media::Other(file))) => Some(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(file.facts())
                    .into_any_element(),
            ),
            (Some(_), None) => None,
            (None, _) => stats.map(|stats| {
                h_flex()
                    .gap_2()
                    .child(ui::additions(stats.additions, cx))
                    .child(ui::deletions(stats.deletions, cx))
                    .into_any_element()
            }),
        };
        let bar = FileBar::new(
            heading.kind,
            shown_path,
            heading.state,
            self.place,
            handler(cx.listener(|_, _: &(), _, cx| cx.emit(FileDiffEvent::WholeWindow))),
            handler(cx.listener(|_, direction: &Direction, _, cx| {
                cx.emit(FileDiffEvent::StepFile(*direction))
            })),
            handler(cx.listener(|_, _: &(), _, cx| cx.emit(FileDiffEvent::Close))),
        )
        .move_button(move_button)
        .stored_with_lfs(self.stored_with_lfs);
        match facts {
            Some(facts) => bar.facts(facts),
            None => bar,
        }
    }

    fn view_bar(&self, cx: &mut Context<Self>) -> ViewBar {
        let state = self.diff.read(cx);
        let mode = state.mode();
        let position =
            self.change_position(&state.change_marks(), state.top_row(), state.visible_rows());
        let choose = |mode: DiffMode| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| this.set_mode(mode, cx))
        };
        ViewBar::new()
            .mode(
                "diff-split",
                "Split",
                IconName::Columns2,
                "Compare side by side",
                mode == DiffMode::Split,
                choose(DiffMode::Split),
            )
            .mode(
                "diff-unified",
                "Unified",
                IconName::Rows2,
                "Show changes in one column",
                mode == DiffMode::Unified,
                choose(DiffMode::Unified),
            )
            .stepper(ChangeStepper::new(
                position,
                handler(cx.listener(|this, direction: &Direction, window, cx| {
                    this.step_change(*direction, window, cx)
                })),
            ))
            .tool(
                Button::new("text-options")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Ellipsis)
                    .tooltip("View options")
                    .dropdown_menu_with_anchor(Anchor::TopRight, |menu, _, cx| {
                        text_options_menu(menu, cx)
                    }),
            )
    }
}

impl Render for FileDiffPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.redraw_after_measuring.request(window);
        if let Some((extension, candidates)) = self.asking.take() {
            window.defer(cx, move |window, cx| ask_for_reader(extension, candidates, window, cx));
        }
        if let Some((fixed, reader)) = self.fixed.take() {
            let repository = self.repository.clone();
            window.defer(cx, move |window, cx| match fixed {
                Ok(preview) => show_fix(preview, repository, reader, window, cx),
                Err(problem) => show_fix_failure(problem, window, cx),
            });
        }
        let (heading, move_button) = match &self.compared {
            None => return div().into_any_element(),
            Some(Compared::WorkingFile(open)) => {
                let change = self
                    .repository
                    .read(cx)
                    .changes()
                    .and_then(|changes| changes.find(open.side, &open.path))
                    .cloned();
                let listed = change.is_some();
                let conflicted = change
                    .as_ref()
                    .is_some_and(|change| change.kind == ChangeKind::Conflicted);
                let heading = working_heading(open, change);
                if let Some(Merging::Objects(merge)) = &self.merging {
                    let merge = merge.clone();
                    return self.render_object_merge(heading, merge, cx);
                }
                if self.merging.is_some() {
                    return self.render_merge(heading, window, cx);
                }
                let button = if conflicted {
                    self.keep_buttons(cx)
                } else {
                    self.move_button(open, listed, cx)
                };
                (heading, Some(button))
            }
            Some(Compared::CommitFile { names, file, .. }) => {
                (commit_heading(names, file), None)
            }
        };
        let mut file_bar = self.file_bar(heading, move_button, cx);
        let shown_pictures = match self.media.value() {
            Some(Media::Pictures(view)) => Some(view.clone()),
            _ => None,
        };
        let shown_sounds = match self.media.value() {
            Some(Media::Sounds(view)) => Some(view.clone()),
            _ => None,
        };
        let shown_videos = match self.media.value() {
            Some(Media::Videos(view)) => Some(view.clone()),
            _ => None,
        };
        let shown_unity = match self.media.value() {
            Some(Media::Unity(view)) => Some(view.clone()),
            _ => None,
        };
        let (view_bar, content) = match (self.media_view, shown_pictures, shown_sounds) {
            (_, _, _) if shown_unity.is_some() => {
                let view = shown_unity.clone().unwrap_or_else(|| unreachable!());
                (Some(self.unity_bar(&view, cx)), self.media_content(cx))
            }
            (Some(MediaView::Unity), None, None) => (Some(ViewBar::new()), self.media_content(cx)),
            (None, _, _) if self.unity_text.is_some() => {
                let files = self.unity_text.clone().unwrap_or_else(|| unreachable!());
                let bar = self.unity_text_bar(&files, cx);
                let text_view = self.patch.value().is_some().then(|| self.text_view(cx));
                let content = patch_content(
                    &self.patch,
                    |stats| *stats,
                    &TEXTS,
                    |_| text_view.unwrap_or_else(|| div().into_any_element()),
                    cx,
                );
                (Some(bar), content)
            }
            (_, Some(view), _) => (Some(self.picture_bar(&view, cx)), self.media_content(cx)),
            (_, _, Some(view)) => (Some(self.sound_bar(&view, cx)), self.media_content(cx)),
            (Some(MediaView::Videos), None, None) => match shown_videos {
                Some(video) => (Some(self.video_bar(&video, cx)), self.media_content(cx)),
                None => (Some(ViewBar::new()), self.media_content(cx)),
            },
            (Some(MediaView::Pictures | MediaView::Sounds), None, None) => (Some(ViewBar::new()), self.media_content(cx)),
            (Some(MediaView::Other), None, None) => (None, self.media_content(cx)),
            (None, _, _) => {
                file_bar = file_bar.view(self.view_bar(cx));
                let text_view = self
                    .patch
                    .value()
                    .is_some()
                    .then(|| self.text_view(cx));
                let content = patch_content(
                    &self.patch,
                    |stats| *stats,
                    &TEXTS,
                    |_| text_view.unwrap_or_else(|| div().into_any_element()),
                    cx,
                );
                (None, content)
            }
        };
        v_flex()
            .pane()
            .child(file_bar)
            .children(view_bar)
            .children(self.reader_banner(cx))
            .children(self.find_bar())
            .child(div().fill_height().child(content))
            .into_any_element()
    }
}

fn first_found_in_view(state: &DiffState) -> Option<usize> {
    let rows = state.found_rows();
    let top = state.top_row();
    rows.iter()
        .position(|row| *row >= top)
        .or_else(|| (!rows.is_empty()).then_some(0))
}


const ZOOM_TEXT_WIDTH: f32 = 52.;
const SWATCH: f32 = 12.;
const SWATCH_SQUARE: f32 = 4.;

enum Read {
    Pictures((Pictures, bool)),
    Sounds((Sounds, bool)),
    Videos((Videos, bool)),
    Unity(Arc<UnityFiles>),
    Other((OtherFile, bool)),
}

fn unity_source(source: Option<VersionSource>) -> Option<UnitySource> {
    source.map(|source| UnitySource {
        revision: source.revision,
        path: source.path,
    })
}

fn read_unity(repo: &Repo, request: &MediaRequest, by: Option<&unity::ByReader>) -> anyhow::Result<UnityFiles> {
    let path = request.path.to_string_lossy().into_owned();
    unity::read(
        repo,
        &path,
        unity_source(request.sides.before.clone()),
        unity_source(request.sides.after.clone()),
        by,
    )
}

fn show_reader_log(log: &[String], window: &mut Window, cx: &mut App) {
    let lines: Vec<SharedString> = if log.is_empty() {
        vec!["The reader wrote nothing to its log.".into()]
    } else {
        log.iter().map(|line| SharedString::from(line.clone())).collect()
    };
    let mono = cx.theme().mono_font_family.clone();
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .w(px(640.))
            .title("Reader log")
            .child(v_flex().gap_0p5().font_family(mono.clone()).xs_text().children(lines.iter().cloned().map(|line| div().child(line))))
    });
}

fn by_reader(path: &OsStr, cx: &App) -> Option<unity::ByReader> {
    let chosen = Readers::of(cx).for_path(&path.to_string_lossy())?;
    Some(unity::ByReader {
        name: chosen.name,
        reader: chosen.reader,
        kind: chosen.kind,
    })
}

fn unity_patch(repo: &Repo, files: &UnityFiles, patch: FilePatch) -> anyhow::Result<FilePatch> {
    let FilePatch::Diff { text, hunks } = patch else {
        return Ok(patch);
    };
    if files.shape != UnityShape::Graph {
        return Ok(FilePatch::Diff {
            text: files.annotate(&text),
            hunks,
        });
    }
    let pretty = |version: Option<&unity::UnityVersion>| version.and_then(|version| version.text.clone()).unwrap_or_default();
    let name = Path::new(&files.path)
        .file_name()
        .map_or_else(|| "graph.json".to_owned(), |name| format!("{}.json", name.to_string_lossy()));
    let text = repo.texts_patch(&pretty(files.before.as_ref()), &pretty(files.after.as_ref()), &name)?;
    Ok(FilePatch::Diff { text, hunks: None })
}

fn media_view(path: &str) -> Option<MediaView> {
    match media_kind(path)? {
        MediaKind::Picture => Some(MediaView::Pictures),
        MediaKind::Sound => Some(MediaView::Sounds),
        MediaKind::Video => Some(MediaView::Videos),
    }
}

fn working_request(view: MediaView, change: &FileChange, side: Side, staged_too: bool) -> MediaRequest {
    let (sides, sources) = working_sides(change, side, staged_too);
    MediaRequest {
        view,
        sides,
        sources,
        extension: extension(&change.path),
        difftool: Some(match side {
            Side::Unstaged => DifftoolTarget::Unstaged,
            Side::Staged => DifftoolTarget::Staged,
        }),
        path: change.exact_path().to_owned(),
        meta: change.side_files().first().map(|meta| working_sides(meta, side, staged_too).0),
    }
}

fn read_imports(repo: &Repo, by: &unity::ByReader, sides: Sides) -> Option<unity::ImportChanges> {
    let name = sides
        .after
        .as_ref()
        .or(sides.before.as_ref())
        .and_then(|source| Path::new(&source.path).file_name().map(|name| name.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let before = unity_source(sides.before)?;
    let after = unity_source(sides.after)?;
    unity::imports(repo, by, &before, &after, &name)
}

fn commit_request(
    view: MediaView,
    file: &DiffFile,
    meta: Option<&DiffFile>,
    id: ObjectId,
    parent: Option<ObjectId>,
    names: &CommitNames,
) -> MediaRequest {
    let (sides, sources) = commit_sides(file, id, parent, names);
    MediaRequest {
        view,
        sides,
        sources,
        extension: extension(file.path()),
        difftool: parent.map(|parent| DifftoolTarget::Commit { parent, id }),
        path: OsString::from(file.path().as_ref()),
        meta: meta.map(|meta| commit_sides(meta, id, parent, names).0),
    }
}

fn copy_version(repo: &Repo, source: &VersionSource, version: Version) -> anyhow::Result<PathBuf> {
    let bytes = repo.file_version(source.revision, &source.path)?.bytes;
    let name = Path::new(&source.path)
        .file_name()
        .map_or_else(|| OsString::from("file"), ToOwned::to_owned);
    let folder = std::env::temp_dir()
        .join("sternegit")
        .join(format!("{}-{}", version.label().to_lowercase(), std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let copy = folder.join(name);
    std::fs::write(&copy, bytes)?;
    Ok(copy)
}

fn read_sounds(repo: &Repo, sides: Sides, extension: Option<&str>) -> anyhow::Result<(Sounds, bool)> {
    let mut stored_with_lfs = false;
    let mut read = |source: Option<VersionSource>| -> anyhow::Result<Option<Sound>> {
        let Some(source) = source else {
            return Ok(None);
        };
        let version = repo.file_version(source.revision, &source.path)?;
        stored_with_lfs |= version.stored_with_lfs;
        Sound::decode(version.bytes, extension).map(Some)
    };
    let before = read(sides.before)?;
    let after = read(sides.after)?;
    Ok((Sounds::between(before, after), stored_with_lfs))
}

fn video_on_disk(
    repo: &Repo,
    source: &VersionSource,
    extension: Option<&str>,
) -> anyhow::Result<(PathBuf, Option<TemporaryCopy>, bool)> {
    if source.revision == Revision::WorkTree {
        return Ok((repo.location().join(&source.path), None, false));
    }
    let bytes = repo.file_bytes(source.revision, &source.path)?;
    if let Some(object) = repo.lfs_object(&bytes) {
        return Ok((object, None, true));
    }
    let bytes = repo.resolve_lfs(bytes)?.bytes;
    static COPIES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let number = COPIES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let folder = std::env::temp_dir().join("sternegit");
    std::fs::create_dir_all(&folder)?;
    let copy = folder.join(format!(
        "video-{}-{number}.{}",
        std::process::id(),
        extension.unwrap_or("video")
    ));
    std::fs::write(&copy, bytes)?;
    Ok((copy.clone(), Some(TemporaryCopy(copy)), false))
}

fn read_videos(repo: &Repo, sides: Sides, extension: Option<&str>) -> anyhow::Result<(Videos, bool)> {
    let mut stored_with_lfs = false;
    let mut thumbs = Vec::new();
    let mut read = |source: Option<VersionSource>| -> anyhow::Result<Option<VideoSide>> {
        let Some(source) = source else {
            return Ok(None);
        };
        let (file, copy, lfs) = video_on_disk(repo, &source, extension)?;
        stored_with_lfs |= lfs;
        let facts = VideoFacts::probe(&file)?;
        let sound = soundtrack(&file)?.map(Arc::new);
        thumbs.push((thumbnails(&file)?, facts.duration));
        Ok(Some(VideoSide {
            file,
            facts,
            sound,
            _copy: copy,
        }))
    };
    let before = read(sides.before)?;
    let after = read(sides.after)?;
    let changes = match (before.is_some() && after.is_some(), thumbs.as_slice()) {
        (true, [(before, before_length), (after, after_length)]) => {
            visible_changes(before, after, (*before_length, *after_length))
        }
        _ => Vec::new(),
    };
    Ok((
        Videos {
            before,
            after,
            changes,
        },
        stored_with_lfs,
    ))
}

fn read_other(
    repo: &Repo,
    sides: Sides,
    extension: Option<&str>,
    note: Option<SharedString>,
) -> anyhow::Result<(OtherFile, bool)> {
    let mut stored_with_lfs = false;
    let mut facts = |source: Option<VersionSource>| -> anyhow::Result<Option<FileFacts>> {
        let Some(source) = source else {
            return Ok(None);
        };
        let size = repo.file_size(source.revision, &source.path)?;
        stored_with_lfs |= size.stored_with_lfs;
        Ok(Some(FileFacts {
            size: size.bytes,
            last_change: repo.last_change(source.revision, &source.path)?,
        }))
    };
    let before = facts(sides.before)?;
    let after = facts(sides.after)?;
    let type_name = extension.map_or_else(|| "these".to_owned(), str::to_uppercase);
    Ok((
        OtherFile {
            type_name: type_name.into(),
            before,
            after,
            diff_tool: repo.diff_tool(),
            note,
        },
        stored_with_lfs,
    ))
}

fn backdrop_swatch(backdrop: Backdrop, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let square = |light: bool| {
        div()
            .size(px(SWATCH_SQUARE))
            .bg(if light { gpui_kit::white() } else { gpui_kit::hsla(0., 0., 0.45, 1.) })
    };
    let fill = match backdrop {
        Backdrop::Checkerboard => None,
        Backdrop::Black => Some(gpui_kit::black()),
        Backdrop::White => Some(gpui_kit::white()),
        Backdrop::Panel => Some(theme.background),
    };
    let swatch = div()
        .size(px(SWATCH))
        .rounded(px(2.))
        .overflow_hidden()
        .border_1()
        .border_color(theme.ring);
    match fill {
        Some(fill) => swatch.bg(fill).into_any_element(),
        None => swatch
            .child(
                h_flex()
                    .child(v_flex().child(square(true)).child(square(false)).child(square(true)))
                    .child(v_flex().child(square(false)).child(square(true)).child(square(false)))
                    .child(v_flex().child(square(true)).child(square(false)).child(square(true))),
            )
            .into_any_element(),
    }
}

fn exact_original(change: &FileChange) -> OsString {
    change
        .exact_paths()
        .nth(1)
        .unwrap_or(change.exact_path())
        .to_owned()
}

fn working_sides(change: &FileChange, side: Side, staged_too: bool) -> (Sides, [SharedString; 2]) {
    let new = || change.exact_path().to_owned();
    let deleted = change.kind == ChangeKind::Deleted;
    let added = matches!(change.kind, ChangeKind::Added | ChangeKind::Untracked);
    match side {
        Side::Unstaged => (
            Sides {
                before: (!added).then(|| VersionSource {
                    revision: Revision::Index,
                    path: new(),
                }),
                after: (!deleted).then(|| VersionSource {
                    revision: Revision::WorkTree,
                    path: new(),
                }),
            },
            [
                if staged_too { "Staged" } else { "HEAD" }.into(),
                "Working copy".into(),
            ],
        ),
        Side::Staged => (
            Sides {
                before: (!added).then(|| VersionSource {
                    revision: Revision::Head,
                    path: exact_original(change),
                }),
                after: (!deleted).then(|| VersionSource {
                    revision: Revision::Index,
                    path: new(),
                }),
            },
            ["HEAD".into(), "Staged".into()],
        ),
    }
}

fn commit_sides(
    file: &DiffFile,
    id: ObjectId,
    parent: Option<ObjectId>,
    names: &CommitNames,
) -> (Sides, [SharedString; 2]) {
    let kind = change_kind(file);
    let path = OsString::from(file.path().as_ref());
    let original = renamed_from(file).map_or_else(|| path.clone(), |original| OsString::from(original.as_ref()));
    let before = parent
        .filter(|_| kind != ChangeKind::Added)
        .map(|parent| VersionSource {
            revision: Revision::Commit(parent),
            path: original,
        });
    let after = (kind != ChangeKind::Deleted).then(|| VersionSource {
        revision: Revision::Commit(id),
        path,
    });
    let parent_name = parent.map_or_else(SharedString::default, crate::git::short_id);
    (Sides { before, after }, [parent_name, names.after.clone()])
}

fn read_pictures(repo: &Repo, sides: Sides, extension: Option<&str>) -> anyhow::Result<(Pictures, bool)> {
    let mut stored_with_lfs = false;
    let mut read = |source: Option<VersionSource>| -> anyhow::Result<Option<Picture>> {
        let Some(source) = source else {
            return Ok(None);
        };
        let version = repo.file_version(source.revision, &source.path)?;
        stored_with_lfs |= version.stored_with_lfs;
        Picture::decode(&version.bytes, extension).map(Some)
    };
    let before = read(sides.before)?;
    let after = read(sides.after)?;
    Ok((Pictures::between(before, after), stored_with_lfs))
}

fn spreads(kind: ChangeKind) -> bool {
    matches!(
        kind,
        ChangeKind::Modified | ChangeKind::Renamed | ChangeKind::Copied
    )
}

fn new_side(side: Side) -> Revision {
    match side {
        Side::Unstaged => Revision::WorkTree,
        Side::Staged => Revision::Index,
    }
}

fn spread_working(repo: &Repo, patch: FilePatch, change: &FileChange, side: Side) -> FilePatch {
    match patch {
        FilePatch::Diff { text, hunks } if spreads(change.kind) => FilePatch::Diff {
            text: repo.with_whole_file(text, new_side(side), change.exact_path()),
            hunks,
        },
        patch => patch,
    }
}

fn working_heading(open: &OpenFile, change: Option<FileChange>) -> Heading {
    let kind = change
        .as_ref()
        .map_or(ChangeKind::Modified, |change| change.kind);
    let state = if kind == ChangeKind::Conflicted {
        "conflicted"
    } else {
        open.side.labels().state
    };
    Heading {
        kind,
        path: open.path.clone(),
        original: change.and_then(|change| change.original_path),
        state: state.into(),
    }
}

fn conflict_request(change: &FileChange, current: bool, incoming: bool) -> MediaRequest {
    let side = |present: bool, version: Kept| {
        present.then(|| VersionSource {
            revision: Revision::Conflict(version),
            path: change.exact_path().to_owned(),
        })
    };
    MediaRequest {
        view: media_view(&change.path).unwrap_or(MediaView::Other),
        sides: Sides {
            before: side(current, Kept::Current),
            after: side(incoming, Kept::Incoming),
        },
        sources: ["Current".into(), "Incoming".into()],
        extension: extension(&change.path),
        difftool: None,
        path: change.exact_path().to_owned(),
        meta: None,
    }
}

fn commit_heading(names: &CommitNames, file: &DiffFile) -> Heading {
    Heading {
        kind: change_kind(file),
        path: file.path().clone(),
        original: renamed_from(file).cloned(),
        state: format!("in {}", names.shown_in).into(),
    }
}
