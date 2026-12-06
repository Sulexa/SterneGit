const Screens = (() => {
  const { history, tracked, stashed, collapsed, changes, partlyStaged, draft, commitDetails, commitFileDiff, fileHistory, fileDiff, partlyStagedDiff, selectedLines, tabs } = Sample;
  const { starfall, assets, slimeDiff, introDiff, themeDiff, modelDiff } = Sample;
  const selected = 2;
  const position = (row) => `Commit ${thousands(row + 1)} of ${thousands(history.total)}`;

  const topBar = (extra = {}) => C.TopBar({ repository: history.name, head: history.head, ...extra });
  const dragTabs = [...tabs.slice(0, 2), { name: 'linux', state: 'ready' }, { name: 'starfall', state: 'ready' }];
  const tabStrip = (overrides = {}) => C.TabStrip({ tabs: tabs.map((tab, ix) => ({ ...tab, ...(overrides[ix] || {}) })), active: 0 });

  const repo = ({ left, middle, right, selectedRow = null, picked = [], wipSelected = false, status = {}, toolbar }) =>
    C.RepoView({
      toolbar,
      left: left ?? C.RefsList({ refs: history.refs, selectedRow, picked, collapsed }),
      middle: middle || C.HistoryList({ history, selectedRow, picked, changes, wipSelected }),
      right,
      status: C.RepoStatusBar({
        summary: historySummary(history),
        position: selectedRow === null ? '' : position(selectedRow),
        ...status,
      }),
    });

  const commitSelected = (status, panel = {}, toolbar) =>
    repo({
      selectedRow: selected,
      right: C.CommitPanel({ commit: history.commits[selected], details: commitDetails, ...panel }),
      status,
      toolbar,
    });

  const stashSelected = () =>
    repo({
      left: C.RefsList({ refs: stashed.history.refs, stashes: stashed.history.stashes, selectedRow: 3, collapsed }),
      middle: C.HistoryList({ history: stashed.history, selectedRow: 3, changes }),
      right: C.CommitPanel({ commit: stashed.history.commits[3], details: stashed.details }),
      status: { summary: historySummary(stashed.history), position: 'Stash 2 of 2' },
      toolbar: C.RepoToolbar({ unavailable: [] }),
    });

  const commitFileComparison = () =>
    repo({
      selectedRow: selected,
      left: false,
      middle: C.FileDiffPanel({ diff: commitFileDiff, mode: 'split' }),
      right: C.CommitPanel({ commit: history.commits[selected], details: commitDetails, open: commitFileDiff.change.path }),
    });

  const fileHistoryView = () =>
    repo({
      selectedRow: selected,
      left: C.FileHistoryList({ history: fileHistory, selected: 2 }),
      middle: C.FileDiffPanel({ diff: commitFileDiff, mode: 'split' }),
      right: C.CommitPanel({ commit: history.commits[selected], details: commitDetails, open: fileHistory.path }),
      status: { position: Texts.historyPosition(3, fileHistory.entries.length, splitPath(fileHistory.path)[0]) },
    });

  const onBlame = (() => {
    const name = 'feature/blame';
    const upstream = 'origin/feature/blame';
    const refs = [
      ...history.refs.map((label) => ({ ...label, head: label.name === name, ...(label.name === name ? { ahead: 2, upstream } : {}) })),
      { name: upstream, kind: 'remote', row: 10 },
    ];
    const commits = history.commits.map((commit, row) => ({
      ...commit,
      head: row === 9,
      refs: [...(commit.refs || []).map(([ref, kind]) => (ref === name ? [ref, kind, true] : [ref, kind])), ...(row === 10 ? [[upstream, 'remote']] : [])],
    }));
    const flip = (id) => id.split('').reverse().join('');
    const longer = [...commits.slice(0, -1), ...commits.slice(11, -1).map((commit) => ({ ...commit, id: flip(commit.id), refs: [] })), commits[commits.length - 1]];
    return { name, color: LaneColors[commits[9].graph[0] % LaneColors.length], history: { ...history, head: name, refs, commits }, longer: { ...history, head: name, refs, commits: longer } };
  })();

  const onDetached = (() => {
    const row = 11;
    const id = history.commits[row].id;
    const refs = [{ name: HeadTexts.detachedAt(id), kind: 'local', row, head: true, detached: true }, ...onBlame.history.refs.map((label) => ({ ...label, head: false, ahead: 0 }))];
    const commits = onBlame.history.commits.map((commit, ix) => ({
      ...commit,
      head: ix === row,
      refs: [...(ix === row ? [[HeadTexts.detached, 'detached', true]] : []), ...commit.refs.map(([ref, kind]) => [ref, kind])],
    }));
    return { id, color: LaneColors[commits[row].graph[0] % LaneColors.length], history: { ...history, head: HeadTexts.detachedAt(id), refs, commits } };
  })();

  const headScreen = ({ shown = onBlame.history, color = onBlame.color, pill = onBlame.name, on, from = 0, jump, light = false } = {}) =>
    C.SterneGit({
      topBar: topBar({ head: pill }),
      tabStrip: tabStrip(),
      body: repo({
        left: C.RefsList({ refs: shown.refs, selectedRow: selected, collapsed, headColor: color }),
        middle: C.HistoryList({ history: shown, selectedRow: selected, changes, on, from, jump }),
        right: C.CommitPanel({ commit: shown.commits[selected], details: commitDetails }),
        selectedRow: selected,
      }),
      light,
    });

  const openFile = { side: fileDiff.side, path: fileDiff.change.path };

  const fileComparison = (mode, extra = {}) =>
    repo({
      wipSelected: true,
      left: false,
      middle: C.FileDiffPanel({ diff: extra.diff || fileDiff, mode, selection: extra.selection, pointed: extra.pointed, menuOpen: extra.menuOpen, hot: extra.hot, look: extra.look, find: extra.find }),
      right: C.ChangesList({ changes: extra.changes || changes, open: openFile, view: extra.view }),
      toolbar: extra.find ? C.RepoToolbar({ finding: true }) : undefined,
    });

  const commitsFound = (find) =>
    repo({
      selectedRow: find.row,
      middle: C.HistoryList({ history, selectedRow: find.row, changes, find }),
      right: C.CommitPanel({ commit: history.commits[find.row], details: commitDetails }),
      status: { position: position(find.row) },
      toolbar: C.RepoToolbar({ finding: true }),
    });

  const { pickedLine, pickedApart, pickedHead } = Sample;
  const rowsOf = (from, pick) => pick.rows.map((row) => from.commits[row]);
  const pickStatus = (pick) => ({ position: Texts.commitsPicked(pick.rows.length) });

  const commitsPicked = (pick, { open, middle } = {}) =>
    repo({
      picked: pick.rows,
      left: middle ? false : undefined,
      middle,
      right: C.PickedCommitsPanel({ commits: rowsOf(history, pick), together: pick.files && pick, open }),
      status: pickStatus(pick),
    });

  const headPicked = () =>
    repo({
      left: C.RefsList({ refs: tracked.refs, selectedRow: null, picked: pickedHead.rows, collapsed }),
      middle: C.HistoryList({ history: tracked, selectedRow: null, picked: pickedHead.rows, changes }),
      right: C.PickedCommitsPanel({ commits: rowsOf(tracked, pickedHead), together: pickedHead }),
      status: pickStatus(pickedHead),
    });

  const firstUnstaged = changes.unstaged[0];
  const pickedFiles = { side: 'unstaged', paths: changes.unstaged.slice(1).map((change) => change.path) };
  const ref = (name) => history.refs.find((label) => label.name === name);

  const refsPicked = (names) => {
    const rows = [...new Set(names.map((name) => ref(name).row))].sort((a, b) => a - b);
    return repo({
      left: C.RefsList({ refs: history.refs, refPick: names, collapsed }),
      picked: rows,
      right: C.PickedCommitsPanel({ commits: rows.map((row) => history.commits[row]) }),
      status: pickStatus({ rows }),
    });
  };
  const pickedBranches = ['feature/blame', 'feature/diff-view', 'topic/tabs'];
  const pickedRemotes = ['origin/feature/diff-view', 'origin/feature/stash'];
  const pickedTags = ['v0.1.0', 'v0.2.0'];
  const stashesPicked = () =>
    repo({
      left: C.RefsList({ refs: stashed.history.refs, stashes: stashed.history.stashes, refPick: stashed.history.stashes.map((stash) => stash.name), collapsed }),
      middle: C.HistoryList({ history: stashed.history, selectedRow: stashed.history.stashes[0].row, changes }),
      right: C.CommitPanel({ commit: stashed.history.commits[stashed.history.stashes[0].row], details: stashed.details }),
      status: { summary: historySummary(stashed.history), position: 'Stash 1 of 2' },
      toolbar: C.RepoToolbar({ unavailable: [] }),
    });

  const gameTabs = [...tabs, { name: starfall.name, state: 'ready' }];

  const { rebasing, rebase, squash, rebaseFastForward, starfallMerge, rebaseChanges, rebaseResolved, statusConflicts, statusMerged, slimeConflict, starfallConflicts } = Sample;
  const busyDuringOperation = ['pull', 'push', 'stash', 'pop'];

  const mergeStopped = (operation, incoming) =>
    C.SterneGit({
      topBar: topBar(),
      tabStrip: tabStrip(),
      body: C.RepoView({
        toolbar: C.RepoToolbar({ unavailable: busyDuringOperation }),
        operation: C.OperationBar({ operation, conflicts: rebaseChanges.conflicted.length }),
        expanded: true,
        left: C.RefsList({ refs: history.refs, selectedRow: null, collapsed }),
        middle: C.FileDiffPanel({ diff: { ...statusConflicts, labels: { current: 'HEAD', incoming } }, expanded: true, filePosition: [1, 2] }),
        right: C.ChangesList({ changes: rebaseChanges, open: { side: 'conflicted', path: statusConflicts.change.path }, operation }),
        status: C.RepoStatusBar({ summary: historySummary(history) }),
      }),
    });

  const notice = (kind, message, title) => `<div class="toasts">${C.Notification({ kind, message, title })}</div>`;

  const { flowed } = Sample;
  const flowRef = (name, view = flowed.history) => view.refs.find((label) => label.name === name);
  const flowScreen = ({ view = flowed.history, overlays = '', flow = { open: false }, operation, conflicts = 0 }) =>
    C.SterneGit({
      topBar: C.TopBar({ repository: history.name, head: view.head }),
      tabStrip: tabStrip(),
      overlays,
      body: C.RepoView({
        toolbar: C.RepoToolbar({ flow, unavailable: operation ? busyDuringOperation : ['pop'] }),
        operation: operation ? C.OperationBar({ operation, conflicts }) : '',
        expanded: Boolean(operation),
        left: C.RefsList({ refs: view.refs, selectedRow: null, collapsed: [] }),
        middle: operation
          ? C.FileDiffPanel({ diff: { ...statusConflicts, labels: { current: 'HEAD', incoming: operation.from } }, expanded: true, filePosition: [1, 2] })
          : C.HistoryList({ history: view, selectedRow: null }),
        right: operation ? C.ChangesList({ changes: rebaseChanges, open: { side: 'conflicted', path: statusConflicts.change.path }, operation }) : C.Hint({ message: Texts.selectCommit }),
        status: C.RepoStatusBar({ summary: historySummary(view) }),
      }),
    });
  const flowMenuAt = { left: 738, top: 112 };
  const releaseTargets = flowed.kinds[1].into;
  const hotfixTargets = [{ branch: 'main', mode: 'merge-commit' }, { branch: 'release/0.3.0', mode: 'merge-commit', instead: 'develop' }];

  const rebaseView = ({ middle, changes, open, conflicts, expanded = false }) =>
    C.SterneGit({
      topBar: C.TopBar({ repository: rebasing.name, head: rebasing.head }),
      tabStrip: tabStrip(),
      body: C.RepoView({
        toolbar: C.RepoToolbar({ unavailable: busyDuringOperation }),
        operation: C.OperationBar({ operation: rebase, conflicts }),
        expanded,
        left: C.RefsList({ refs: rebasing.refs, selectedRow: null, collapsed }),
        middle,
        right: C.ChangesList({ changes, open, operation: rebase }),
        status: C.RepoStatusBar({ summary: historySummary(rebasing) }),
      }),
    });
  const changedFiles = [...assets.staged, ...assets.unstaged];

  const assetComparison = (diff, { mode = 'split', expanded = false, view } = {}) =>
    C.SterneGit({
      topBar: C.TopBar({ repository: starfall.name, head: starfall.head }),
      tabStrip: C.TabStrip({ tabs: gameTabs, active: gameTabs.length - 1 }),
      body: C.RepoView({
        expanded,
        left: false,
        middle: C.FileDiffPanel({ diff, mode, expanded, view, filePosition: [changedFiles.indexOf(diff.change) + 1, changedFiles.length] }),
        right: C.ChangesList({ changes: assets, open: { side: diff.side, path: diff.change.path } }),
        status: C.RepoStatusBar({ summary: historySummary(starfall) }),
      }),
    });

  const { unity } = Sample;
  const unityFiles = [...unity.work.staged, ...unity.work.unstaged];

  const unityComparison = (diff, mode, { menuOpen = false, hot, view = {}, find, banner = '', overlays = '' } = {}) =>
    C.SterneGit({
      overlays,
      topBar: C.TopBar({ repository: starfall.name, head: starfall.head }),
      tabStrip: C.TabStrip({ tabs: gameTabs, active: gameTabs.length - 1 }),
      body: C.RepoView({
        toolbar: find ? C.RepoToolbar({ finding: true }) : undefined,
        left: false,
        middle: C.FileDiffPanel({ diff, mode, menuOpen, hot, view, find, banner, filePosition: [unityFiles.indexOf(diff.change) + 1, unityFiles.length] }),
        right: C.ChangesList({ changes: unity.work, open: { side: diff.side, path: diff.change.path } }),
        status: C.RepoStatusBar({ summary: historySummary(starfall) }),
      }),
    });

  const noteAnchors = {
    binary: { hunk: 1, line: 3, from: 33, to: 33 },
    caller: { hunk: 0, line: 5, from: 16, to: 18 },
  };
  const noteTexts = {
    binary: 'A conflicted file is not always text. read_to_string fails on a binary one: read the bytes and fall back to lossy text.',
    caller: 'file_patch should not know about conflicts. Move this check to the caller in patch_view.',
    command: 'This unwrap panics when git is not on the PATH. Return the error instead.',
    panel: 'Two selected commits can share a file: this key must hold the commit id too.',
  };
  const fileNote = (name, extra = {}) => ({ path: fileDiff.change.path, text: noteTexts[name], ...noteAnchors[name], ...extra });
  const commandNote = { path: 'src/git/command.rs', from: 88, to: 88, text: noteTexts.command };
  const panelNote = { path: commitFileDiff.change.path, commit: history.commits[selected].id, hunk: 0, line: 3, from: commitFileDiff.hunks[0].lines[3][2], to: commitFileDiff.hunks[0].lines[3][2], text: noteTexts.panel };
  const rewritten = (diff, hunkIx, lineIx, text) => ({
    ...diff,
    hunks: diff.hunks.map((h, hx) => (hx === hunkIx ? { ...h, lines: h.lines.map((entry, ix) => (ix === lineIx ? [...entry.slice(0, 3), text] : entry)) } : h)),
  });
  const noteReply = 'Reads the bytes and falls back to String::from_utf8_lossy. Added a test with a binary conflicted file.';
  const lossyDiff = rewritten(fileDiff, 1, 3, '        let contents = String::from_utf8_lossy(&std::fs::read(self.workdir().join(&change.path))?).into_owned();');
  const movedDiff = rewritten(fileDiff, 0, 3, '        if change.is_conflicted() {');
  const noteScreen = ({ shown = [], list = shown, diff = fileDiff, mode = 'split', pointed, selection, light = false }) =>
    C.SterneGit({
      topBar: topBar(),
      tabStrip: tabStrip(),
      light,
      body: repo({
        wipSelected: true,
        left: false,
        middle: C.FileDiffPanel({ diff, mode, pointed, selection, notes: shown, look: { whole: false } }),
        right: C.ChangesList({ changes, open: openFile, notes: { list } }),
      }),
    });
  const openNotes = [fileNote('caller'), fileNote('binary')];

  const writingSession = { kind: 'session', title: 'Show conflicted files in the changes list' };
  const longSession = { kind: 'excerpt', title: 'Show conflicted files in the changes list' };
  const asked = (name, kind, extra = {}) => ({ path: fileDiff.change.path, ...noteAnchors[name], ask: kind, origin: writingSession, ...extra });
  const answers = {
    explain: [
      'A conflicted file has no single diff: git holds three versions of it. These lines stop `file_patch` before it builds the `git diff` arguments and hand the file to `conflicted`, which reads it from the working folder with its markers.',
      'Without them, `git diff` would print a combined diff (`@@@`) that the patch parser does not read.',
    ],
    why: [
      'The first version made this check in `patch_view`. `file_patch` is also called by the commit panel and by the stash view, and each one would have needed the same check, so it moved here.',
      'Set aside: a `FilePatch::Combined` variant that parses the combined diff. It shows both sides, but it needs a second parser and a third column in the comparison.',
    ],
    ways: ['Two other ways to write these lines. Both keep the behaviour; they differ in who knows about conflicts.'],
    followUp: ['Yes: `Repo::conflicted` only reads the file, so a stash or a commit never reaches it. The early return costs one comparison per file.'],
  };
  const otherWays = [
    {
      name: 'Check in the caller',
      about: '`file_patch` stays a plain wrapper around `git diff`; `patch_view` decides. Simpler here, but the commit panel and the stash view must repeat the check.',
      lines: [
        ['-', '        if change.kind == ChangeKind::Conflicted {'],
        ['-', '            return self.conflicted(change);'],
        ['-', '        }'],
        [' ', '        let args = diff_args(change, side)?;'],
      ],
    },
    {
      name: 'Match on the kind',
      about: 'One `match` picks the reader for every kind, so a new kind cannot be forgotten: the compiler asks for its arm.',
      lines: [
        ['-', '        if change.kind == ChangeKind::Conflicted {'],
        ['-', '            return self.conflicted(change);'],
        ['-', '        }'],
        ['+', '        match change.kind {'],
        ['+', '            ChangeKind::Conflicted => return self.conflicted(change),'],
        ['+', '            _ => {}'],
        ['+', '        }'],
      ],
    },
  ];
  const askScreen = (note, { more = [], light = false, pointed, selection } = {}) => noteScreen({ shown: note ? [note, ...more] : more, list: note ? [note, ...more, commandNote] : [commandNote], light, pointed, selection });

  return [
    {
      id: 'welcome',
      title: 'Welcome',
      about: 'No repository is open: SterneGit started outside a repository, or the last tab was closed. The tab strip and the status bar are hidden. Clone repository… opens the clone dialog, as File → Clone Repository… does.',
      source: 'src/app/window.rs',
      render: () =>
        C.SterneGit({
          topBar: C.TopBar(),
          body: C.Notice({
            title: Texts.welcomeTitle,
            description: Texts.welcomeDescription,
            action: `<div class="h actions">${C.Button({ label: 'Open repository…', variant: 'primary', size: 'md' })}${C.Button({ label: Texts.cloneRepository, icon: 'download', size: 'md' })}</div>`,
          }),
        }),
    },
    {
      id: 'reading',
      title: 'Reading history',
      about: 'A repository was just opened. Its tab shows the nodding tern and the whole body waits for the first read of refs and history.',
      source: 'src/repo/mod.rs',
      render: () =>
        C.SterneGit({
          topBar: C.TopBar({ repository: 'linux' }),
          tabStrip: C.TabStrip({ tabs, active: 2 }),
          body: C.RepoView({
            toolbar: C.RepoToolbar({ ready: false }),
            body: C.Loading({ message: Texts.readingHistory }),
            status: C.RepoStatusBar({ summary: Texts.readingHistory }),
          }),
        }),
    },
    {
      id: 'open-failed',
      title: "Couldn't open repository",
      about: 'Reading the repository failed. The tab shows a warning and the body explains why, with a Retry button.',
      source: 'src/repo/mod.rs',
      render: () =>
        C.SterneGit({
          topBar: C.TopBar({ repository: 'old-site' }),
          tabStrip: C.TabStrip({ tabs: [...tabs.slice(0, 2), { name: 'old-site', state: 'failed' }], active: 2 }),
          body: C.RepoView({
            toolbar: C.RepoToolbar({ ready: false }),
            body: C.Notice({
              title: Texts.openFailedTitle,
              description: "could not open repository at 'D:\\Archive\\old-site': not a git repository",
              action: C.Button({ label: 'Retry', size: 'md' }),
            }),
            status: C.RepoStatusBar({}),
          }),
        }),
    },
    {
      id: 'tab-drag',
      title: 'Dragging a tab',
      about: 'A tab moves by dragging it along the strip. Once the pointer has moved a few pixels with the button down, a copy of the tab follows it, lifted and slightly see-through, and the tab under the pointer gets a bar on its left edge: let go and the dragged tab takes that place, here starfall goes between sternegit and website. Dragging does not switch tabs: the tab that was showing stays showing, wherever it ends up. Letting go anywhere else leaves the order as it was. The new order is kept, so the tabs come back in it the next time SterneGit starts.',
      source: 'src/app/tab_strip.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: C.TabStrip({ tabs: dragTabs, active: 0, drag: { from: 3, over: 1, left: 136 } }),
          body: commitSelected(),
        }),
    },
    {
      id: 'tab-drag-end',
      title: 'Dragging a tab past the last one',
      about: 'The space right of the last tab, + button included, stands for the end of the strip: while a tab is dragged over it, the bar shows right after the last tab, and letting go there makes the dragged tab the last one.',
      source: 'src/app/tab_strip.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: C.TabStrip({ tabs: dragTabs, active: 0, drag: { from: 1, over: dragTabs.length, left: 540 } }),
          body: commitSelected(),
        }),
    },
    {
      id: 'history',
      title: 'History — commit selected',
      about: 'The main screen. Under the tabs, the header holds Pull, Push, Branch, Stash and Pop. Then refs on the left, split into folders at each slash, the commit graph in the middle, the selected commit and the files it changes on the right. The refs pointing at the selected commit are highlighted too. Click a section or a folder to fold it.',
      source: 'src/repo/mod.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: commitSelected() }),
    },
    {
      id: 'history-light',
      title: 'History — light theme',
      about: 'The same screen in the light theme, Perle: near-white panes, pale neutral grey bars, near-black text and mid grey for what is secondary. The picked rows are tinted light grey, as they are tinted pearl in the dark theme, Graphite; lane, ref and file colors are darker so they read on white.',
      source: 'src/repo/mod.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: commitSelected(), light: true }),
    },
    {
      id: 'head-branch',
      title: 'Current branch',
      about: "Not built yet. feature/blame is checked out. Its row in the left pane is tinted with the color of its lane in the graph, with a 3 px bar of that color on its left edge and its branch icon in that color, so it stands out among the other branches. In the graph its badge is filled with that color, its name in the background color, where other badges are only tinted, and the HEAD commit's whole row is faintly tinted, so it reads apart from the selected row. The Uncommitted changes row names the branch the changes would be committed to: on feature/blame.",
      source: 'src/repo/mod.rs',
      render: () => headScreen(),
    },
    {
      id: 'head-scrolled',
      title: 'Current branch scrolled out of view',
      about: 'Not built yet. When the HEAD commit is scrolled out of view, a floating button at the top or bottom edge of the graph says where it is: feature/blame · 2 commits above. A click scrolls back to it and selects it. It goes away once the HEAD row is in view.',
      source: 'src/repo/history_list.rs',
      render: () => headScreen({ shown: onBlame.longer, from: 11, jump: { name: onBlame.name, rows: 2, where: 'above' } }),
    },
    {
      id: 'head-detached',
      title: 'Detached HEAD',
      about: "Not built yet. With no branch checked out there is no branch name to color, so a row reading detached at and the commit's id stands for HEAD at the top of Branches, tinted with the HEAD commit's lane color like a checked-out branch, with a dot for its icon. The Branches count leaves it out. In the graph the HEAD commit gets a badge filled with that color that reads detached. The Uncommitted changes row reads on detached HEAD, and the head pill in the title bar detached at the id.",
      source: 'src/repo/mod.rs',
      render: () => headScreen({ shown: onDetached.history, color: onDetached.color, pill: HeadTexts.detachedAt(onDetached.id), on: HeadTexts.detachedHead }),
    },
    {
      id: 'head-detached-light',
      title: 'Detached HEAD — light theme',
      about: 'Not built yet. The same in Perle: the tint, the bar and the filled badge take the darker lane colors of the light theme.',
      source: 'src/repo/mod.rs',
      render: () => headScreen({ shown: onDetached.history, color: onDetached.color, pill: HeadTexts.detachedAt(onDetached.id), on: HeadTexts.detachedHead, light: true }),
    },
    {
      id: 'head-branch-light',
      title: 'Current branch — light theme',
      about: 'Not built yet. The current branch in Perle.',
      source: 'src/repo/mod.rs',
      render: () => headScreen({ light: true }),
    },
    {
      id: 'ahead-behind',
      title: 'Branches apart from their upstream',
      about: 'A local branch whose upstream is on another commit says how far apart they are, at the right of its row in the left pane: ↓ and the number of upstream commits the branch lacks, which Pull brings in, then ↑ and the number of its own commits the upstream lacks, which Push sends. A side with nothing to count is left out. A branch level with its upstream, without one, or whose upstream is gone shows nothing, and neither do remote branches and tags. Hovering the numbers says it in words, naming the upstream. The upstream is counted as the last fetch left it, so the numbers move with each fetch, pull, push and commit. Here main has two commits that origin/main lacks, and a fetch brought origin/feature/diff-view a commit that feature/diff-view lacks.',
      source: 'src/repo/refs_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({
            left: C.RefsList({ refs: tracked.refs, selectedRow: null, collapsed }),
            middle: C.HistoryList({ history: tracked, selectedRow: null, changes }),
            right: C.Hint({ message: Texts.selectCommit }),
          }),
        }),
    },
    {
      id: 'ahead-behind-rewritten',
      title: 'Branch whose upstream was rewritten',
      about: "When a fetch finds that someone rewrote origin/main and force pushed, main's row shows a yellow warning sign instead of ↓ and ↑: counting would be wrong, because ↑ would count the old versions main got from origin/main as commits to push. Hovering the sign says origin/main was rewritten and force pushed, and what Pull will do: replay the commits only main has on the new version, or move main to it when main has none of its own. SterneGit sees it with git merge-base --fork-point origin/main main: the newest place origin/main's reflog holds that main contains is where main's own commits start, and when origin/main no longer contains it, origin/main was rewritten. The sign goes away once Pull, Push or a rebase puts main on the new origin/main.",
      source: 'src/repo/refs_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({
            left: C.RefsList({ refs: tracked.refs.map((label) => (label.name === 'main' ? { ...label, rewritten: { ours: 2 } } : label)), selectedRow: null, collapsed }),
            middle: C.HistoryList({ history: tracked, selectedRow: null, changes }),
            right: C.Hint({ message: Texts.selectCommit }),
          }),
        }),
    },
    {
      id: 'commit-message-hover',
      title: 'Pointing at a commit message',
      about: "The message of the selected commit can be edited in place. Pointing at its subject or description lights them up, with a text cursor and a tooltip: Click to edit the message. That works for any commit a local branch holds, or a detached HEAD, however old. A commit that only remote branches or tags hold, a stash, and every commit while a rebase, a merge, a cherry-pick or a revert waits or another Git write runs, don't light up and ignore the click.",
      source: 'src/repo/commit_panel.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: commitSelected(undefined, { pointing: true }) }),
    },
    {
      id: 'edit-message',
      title: 'Edit a commit message',
      about: "A click on the subject or the description turns both into fields, the one clicked taking the focus, as in the CommitForm: Enter in the subject moves to the description, Ctrl+Enter saves, Esc, Cancel or selecting another commit drops the edit. Under them a line says what saving rewrites. Git can't change a commit in place, so saving writes a new commit with the same files, author and date and the new message, then writes every commit after it again on top, merges included, on every local branch that holds it. Each keeps its own files, author, date and message, so nothing can conflict, and the working files, the staged changes and the stashes stay as they are. Those branches then move to the new commits, each only if it hasn't moved meanwhile; the new commits name you as committer, now, as git commit --amend does. Save message stays disabled while the subject is empty or nothing changed. Here main holds the commit and one more after it, neither pushed yet, and a description is being added to a commit that had none.",
      source: 'src/repo/commit_panel.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({
            selectedRow: 1,
            left: C.RefsList({ refs: tracked.refs, selectedRow: 1, collapsed }),
            middle: C.HistoryList({ history: tracked, selectedRow: 1, changes }),
            right: C.CommitPanel({
              commit: tracked.commits[1],
              details: { ...commitDetails, body: '' },
              edit: { description: 'parse_patch moves to patch_view.rs, so the FileDiffPanel\ncan read a patch without the commit panel.', focus: 'description', after: 1, branches: ['main'] },
            }),
          }),
        }),
    },
    {
      id: 'edit-pushed-message',
      title: 'Edit the message of a pushed commit',
      about: "When a remote branch already has the commit, a warning says so: the remote keeps the old commit, so the next push of the branch is refused and its question offers Force push, which replaces the old commit there too. Tags on the commit or on the commits after it stay where they are, on the old commits, and a line names them; so do remote branches. The old commits stay in the graph as long as a tag or a remote branch holds them. Here only feature/diff-view holds the commit, which origin/feature/diff-view already has.",
      source: 'src/repo/commit_panel.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(undefined, {
            edit: { subject: 'Render split diffs with syntax colors', focus: 'subject', after: 0, branches: ['feature/diff-view'], remotes: ['origin/feature/diff-view'] },
          }),
        }),
    },
    {
      id: 'message-saved',
      title: 'Commit message saved',
      about: "Once saved, the commit shows again with its new message and its new hash, still selected, and a notification names the old hash and the new one. The commit after it got a new hash too, and main moved to it: it is still two commits ahead of origin/main, since neither was pushed.",
      source: 'src/repo/commit_panel.rs',
      render: () => {
        const renamed = { [tracked.commits[0].id]: '3fa81c2', [tracked.commits[1].id]: '9d02e6b' };
        const saved = { ...tracked, commits: tracked.commits.map((commit) => ({ ...commit, id: renamed[commit.id] || commit.id })) };
        return C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({
            selectedRow: 1,
            left: C.RefsList({ refs: saved.refs, selectedRow: 1, collapsed }),
            middle: C.HistoryList({ history: saved, selectedRow: 1, changes }),
            right: C.CommitPanel({
              commit: saved.commits[1],
              details: { ...commitDetails, body: 'parse_patch moves to patch_view.rs, so the FileDiffPanel\ncan read a patch without the commit panel.' },
            }),
          }),
          overlays: `<div class="toasts">${C.Notification({ kind: 'success', message: Texts.messageSaved(tracked.commits[1].id, '9d02e6b') })}</div>`,
        });
      },
    },
    {
      id: 'commit-menu',
      title: 'Right-click on a commit',
      about: "A right-click on a commit row in the graph opens its menu where the pointer is, without selecting it. Check out this commit checks out the commit itself: HEAD is detached and the head pill reads detached at its id; uncommitted changes in the way are stashed and brought back, as for a branch. Create branch here… and Create tag here… start a branch or a tag at the commit. Revert this commit adds a commit on main that undoes it; a merge is reverted against its first parent. Reset main to here opens a submenu that moves main to the commit: Soft keeps what main leaves behind staged, Mixed keeps it unstaged, and Hard asks first, then throws every uncommitted change away. Copy hash copies the full hash and Copy message the whole message, each with a notification. The HEAD commit has no Check out and no Reset. Every Git write runs like the branch menu's: one at a time, items disabled while one runs, then a notification such as Reverted b47d0a8 or Reset main to b47d0a8; its changes are unstaged. While a rebase, a merge, a cherry-pick or a revert waits, only Create tag here… and the two Copy items stay enabled, since Git won't switch branches then.",
      source: 'src/repo/commit_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.CommitMenu({ commit: history.commits[1], current: history.head, left: 440, top: 186, hot: Texts.resetHere(history.head), reset: 'mixed' }),
        }),
    },
    {
      id: 'commit-menu-other-branch',
      title: 'Right-click on a commit of another branch',
      about: "On a commit that main doesn't hold, Revert gives way to Cherry-pick onto main, which copies the commit onto main as a new commit with the same message and author. A merge has no Cherry-pick. Git refuses to cherry-pick or revert over staged changes or over changes to the files it touches, so SterneGit stashes the uncommitted changes first and brings them back after. When a cherry-pick or a revert conflicts, the OperationBar shows it as for a merge: the conflicted files open in the MergeEditor, then Commit finishes it, or Abort puts main back. Meanwhile the changes wait in a stash named Set aside by SterneGit until the merge, cherry-pick or revert is done, which Commit and Abort bring back. A commit whose changes main already has, or a resolution that leaves main as it was, adds nothing: the notification says main already has the changes. With a detached HEAD the menu says HEAD where it says main here.",
      source: 'src/repo/commit_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.CommitMenu({ commit: history.commits[4], current: history.head, reachable: false, left: 440, top: 268, hot: Texts.cherryPick(history.head) }),
        }),
    },
    {
      id: 'reset-hard',
      title: 'Reset hard',
      about: "Hard: discard changes… always asks first, because Git keeps no copy of uncommitted changes. The question counts the tracked files whose changes are lost, and the commits that no other branch or tag holds, which leave the graph. Reset then runs git reset --hard; untracked files stay. Soft and Mixed don't ask, since every change stays in the files. When main ends up behind its upstream, the next Push is refused and offers Pull and push or Force push, as usual.",
      source: 'src/repo/commit_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.ResetHardDialog({ branch: history.head, commit: history.commits[1], files: [...changes.staged, ...changes.unstaged].filter((change) => change.kind !== '?').length }),
        }),
    },
    {
      id: 'create-tag',
      title: 'Create a tag',
      about: "Create tag here… asks for a name and an optional message. With a message it makes an annotated tag, which keeps its author and date; without one, a lightweight tag. Create tag stays disabled while the name is empty, already a tag, or refused by Git, and the reason shows under the field. Push it to origin pushes the tag right after, since Push sends branches only; it is offered when the repository has a remote and stays as it was last left. Enter creates, Esc cancels. The tag shows at once in the left pane and on the commit's row.",
      source: 'src/repo/tag_dialog.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.TagDialog({ commit: history.commits[1], value: 'v0.3.0', remote: 'origin' }),
        }),
    },
    {
      id: 'commits-picked',
      title: 'Several commits picked',
      about: "A click on a commit selects it alone, as before. Ctrl+click (Cmd+click on macOS) adds a commit to the pick or takes it out; Shift+click picks every commit row from the last one clicked to this one, and Ctrl+Shift+click adds that run to the pick. Shift+Up and Shift+Down (Shift+K, Shift+J) grow or shrink the run from the last commit clicked; a plain click goes back to one commit, Up and Down step from the commit clicked last, and Esc closes an open file, then goes back to the commit clicked first. Stashes and the uncommitted changes rows stay out of a pick: Ctrl or Shift on one selects it alone, and a run skips them. The picked rows are highlighted in the graph, and so are the refs on them in the left pane; the status bar counts them. The right pane lists the picked commits, newest first, with their authors and days; a click on one there selects it alone. When they follow one another on a single line, each one the first parent of the one above it, the pane also shows their changes together: what changed from the parent of the oldest to the newest, its files and line counts, as one commit would show them. The pick is kept on refresh as long as its commits are still in the graph. Here Sam Lee's three commits of feature/diff-view were Ctrl+clicked.",
      source: 'src/repo/history_list.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: commitsPicked(pickedLine) }),
    },
    {
      id: 'commits-picked-apart',
      title: 'Commits picked across lines',
      about: "Shift+click picks the rows as the graph shows them, so a run can mix lines. Here Split the diff parser out of the commit panel was clicked, then Add Split and Unified toggles Shift+clicked: two commits of main and two of feature/diff-view. Their changes can't be added up into one comparison, so the pane lists them and says why. Their menu still copies their hashes and messages.",
      source: 'src/repo/history_list.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: commitsPicked(pickedApart) }),
    },
    {
      id: 'commits-picked-file',
      title: 'A file of picked commits',
      about: "A click on a file in the changes of a pick compares it in the middle pane, as for one commit: Before is the parent of the oldest picked commit, After the newest one, and the bar says in 3 commits. Alt+Left and Alt+Right step through the files of the pick. Esc or × brings the graph back with the pick kept.",
      source: 'src/repo/file_diff_panel.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitsPicked(pickedLine, {
            open: commitFileDiff.change.path,
            middle: C.FileDiffPanel({
              diff: { ...commitFileDiff, parent: pickedLine.from, commit: history.commits[pickedLine.rows[0]].id, picked: pickedLine.rows.length, additions: 87, deletions: 15 },
              mode: 'split',
              filePosition: [5, pickedLine.files.length],
            }),
          }),
        }),
    },
    {
      id: 'commits-menu',
      title: 'Right-click on picked commits',
      about: "A right-click on a picked commit opens a menu that acts on every picked commit; a right-click on a commit outside the pick opens the one-commit menu for it and leaves the pick as it is. Cherry-pick 3 commits onto main copies them onto main, oldest first, when main holds none of them and none is a merge. Revert takes its place when main holds every one of them, and when main holds only some, neither is offered. Squash 3 commits… is offered when they follow one another on a single line, none is a merge and a local branch holds the newest. Copy 3 hashes copies their full hashes and Copy 3 messages their whole messages, in the order the graph shows them, one per line or separated by a blank line. Check out, Create branch, Create tag and Reset need one commit, so they are left out. As for one commit, the changes in the way are stashed and brought back. When one of the commits conflicts, the OperationBar says which: Commit 2 of 3, its id and subject; Commit goes on with the rest and Abort puts main back as it was before the first. Then a notification says Cherry-picked 3 commits onto main.",
      source: 'src/repo/commit_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitsPicked(pickedLine),
          overlays: C.CommitMenu({ picked: rowsOf(history, pickedLine), current: history.head, held: 'none', line: true, left: 440, top: 268, hot: Texts.cherryPickCommits(3, history.head) }),
        }),
    },
    {
      id: 'commits-menu-head',
      title: 'Right-click on picked commits of main',
      about: "When main holds every picked commit, Revert 2 commits takes the place of Cherry-pick: it reverts them newest first, each in a commit of its own, a merge against its first parent. Here the two newest commits of main were picked with a click and a Shift+click; origin/main doesn't have them yet.",
      source: 'src/repo/commit_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: headPicked(),
          overlays: C.CommitMenu({ picked: rowsOf(tracked, pickedHead), current: tracked.head, held: 'all', line: true, left: 440, top: 186, hot: Texts.squashCommits(2) }),
        }),
    },
    {
      id: 'squash-commits',
      title: 'Squash commits',
      about: "Squash 2 commits… asks for the message of the one commit that takes their place: the subject of the oldest, then its description and the messages of the others, oldest first, ready to edit. The new commit has the files of the newest picked commit and the author and date of the oldest; you are its committer. As when a message is edited, it is written in place without git rebase: the commits after them, on every local branch that holds the newest, are written again on top with their own files, so nothing can conflict, and the working files, the staged changes and the stashes stay as they are. A line says what moves. When a remote branch already has the commits, a warning says the next push needs Force push; tags on them stay on the old commits, and so does a branch that holds only some of them. As in the other dialogs, Enter in the subject squashes, and so does Ctrl+Enter in the description; Esc cancels. Then the new commit is selected and a notification says Squashed 2 commits into its id.",
      source: 'src/repo/commit_menu.rs',
      render: () => {
        const [newer, older] = rowsOf(tracked, pickedHead);
        return C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: headPicked(),
          overlays: C.SquashDialog({ commits: [newer, older], subject: older.subject, description: newer.subject, branches: [tracked.head] }),
        });
      },
    },
    {
      id: 'stashes',
      title: 'Stashes',
      about: 'Stashes get a section of their own in the left pane, between Remotes and Tags, newest first, each with its message as Git wrote it; it folds like the others and is left out when there is no stash. In the graph each stash is a row at the time it was made: a hollow square in the lane of the commit it was made on, joined to that commit, with a stash@{n} badge. Git also keeps a commit for the staged part of a stash and one for its untracked files; the graph leaves those out. Clicking a stash in the left pane or in the graph selects it, and the right pane shows what it changes in tracked files against the commit it was made on, as for any commit. The status bar counts the stashes, and says which one is selected; commit positions skip the stash rows.',
      source: 'src/repo/refs_list.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: stashSelected() }),
    },
    {
      id: 'stash-menu',
      title: 'Right-click on a stash',
      about: "A right-click on a stash, in the left pane or on its row in the graph, opens its menu where the pointer is, without selecting it. Apply brings its changes back into the work tree and keeps the stash; Pop brings them back and deletes the stash; both keep what was staged staged. When the changes conflict with the files, the conflicted files are left to resolve and the stash is kept; when they don't apply at all, nothing changes and the stash is kept; an error notification says which. Delete… asks first. Each item runs like the header's Pop: one Git write at a time, disabled while one runs, then a notification such as Popped stash@{1}. The header's Pop still pops the newest stash.",
      source: 'src/repo/stash_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: stashSelected(),
          overlays: C.StashMenu({ stash: stashed.history.stashes[1], left: 120, top: 608, hot: Texts.popStash(stashed.history.stashes[1].name) }),
        }),
    },
    {
      id: 'delete-stash',
      title: 'Delete a stash',
      about: 'Delete… always asks first, because Git keeps no other copy of a stash. Delete then runs git stash drop on that stash, and the stashes after it move up by one; Cancel or Esc keeps it.',
      source: 'src/repo/stash_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: stashSelected(),
          overlays: C.DeleteStashDialog({ stash: stashed.history.stashes[1] }),
        }),
    },
    {
      id: 'commit-file',
      title: 'Commit file comparison',
      about: "A file was clicked in the selected commit's file list. The middle pane swaps the graph for a comparison of that file with the commit's first parent, and the refs pane steps aside; the row above the columns names the parent and the commit by their short ids. The whole file is shown as the commit left it, opened on its first change; with nothing to stage, no row comes between its lines. The file stays highlighted on the right, another click opens another file, and Esc or × goes back to the graph and the refs.",
      source: 'src/repo/file_diff_panel.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: commitFileComparison() }),
    },
    {
      id: 'history-tree',
      title: 'Commit files as a tree',
      about: "The two buttons at the right end of the file counts show the files as a list or as a tree. The tree splits each path at its slashes: folders first, then files, both by name, and a folder whose only child is a folder shares its row with it, as in src/repo. Each file row keeps its status letter and line counts. Click a folder to fold it. The choice applies to every file list in every tab, the changes list included.",
      source: 'src/repo/commit_files.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: commitSelected(undefined, { view: 'tree' }) }),
    },
    {
      id: 'commit-file-menu',
      title: "Right-click on a commit's file",
      about: "A right-click on a file in the selected commit's list opens its menu where the pointer is, without opening the file: File history, then Open file, Show in folder and Copy path, as for a changed file. A file the commit deletes has nothing to open or show, but still has a history. The same menu opens on the files of a commit in a file's history.",
      source: 'src/repo/commit_files.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(undefined, { pointed: { path: fileHistory.path, left: 150, top: 16, hot: Texts.fileHistory } }),
        }),
    },
    {
      id: 'file-history',
      title: 'File history',
      about: "File history puts every commit that changed the file in the left pane, in place of the refs, newest first, and follows the file through renames as git log --follow does. Each row says what the commit did to the file (added, modified, renamed, deleted) and its subject, then its author and day, or the old path for a rename, and the lines it added and removed in that file. The middle pane compares the file as the selected commit changed it with its first parent, as for any file of a commit. Opened from a commit, that commit is selected; opened from the changes list, the newest one. The right pane shows the selected commit with the file highlighted; a click on another of its files compares that file and leaves the history. Up and Down move through the file's commits; Esc or × in the file bar brings back the refs and the graph, with the same commit selected. While Git reads, the header spins and the list waits; opened from a commit, that commit is compared at once. A file no commit changed says so, and the history is read again when the branches move.",
      source: 'src/repo/file_history.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: fileHistoryView() }),
    },
    {
      id: 'nothing-selected',
      title: 'History — nothing selected',
      about: 'History is read but nothing is selected yet, so the right pane asks for a selection.',
      source: 'src/repo/mod.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({ right: C.Hint({ message: Texts.selectCommit }) }),
        }),
    },
    {
      id: 'uncommitted',
      title: 'Uncommitted changes',
      about: 'The Uncommitted changes row is selected. The right pane starts with the commit message, its description and the Commit button, then the files bar: the number of changed files, Stage all, Unstage all and Discard, then the list and tree buttons. The bar sits right under the form, so its buttons stay in the same place whatever the window height or the number of files. Below it come the staged files, only as tall as they need (40 % of the pane at most), then the unstaged files, which take the rest. Each file has a button that moves it to the other list. Commit stays disabled until there is a message and at least one staged file.',
      source: 'src/repo/changes_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({ wipSelected: true, right: C.ChangesList({ changes }) }),
        }),
    },
    {
      id: 'commit-ready',
      title: 'Uncommitted changes — ready to commit',
      about: 'A message and a description are typed and two files are staged, so Commit is enabled and names how many files it commits. Ctrl+Enter commits from either field.',
      source: 'src/repo/changes_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({ wipSelected: true, right: C.ChangesList({ changes, draft: { ...draft, focus: 'description' } }) }),
        }),
    },
    {
      id: 'commit-ready-light',
      title: 'Uncommitted changes — ready to commit, light theme',
      about: 'In the light theme the main button is near-black, like the cap of the tern, and the focused field is ringed in mid grey. In the dark theme the main button is pearl grey, like the back of the tern, with near-black text. The orange of the bill stays in the logo alone.',
      source: 'src/repo/changes_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({ wipSelected: true, right: C.ChangesList({ changes, draft: { ...draft, focus: 'description' } }) }),
          light: true,
        }),
    },
    {
      id: 'amend',
      title: 'Uncommitted changes — amending the last commit',
      about: "Ticking Amend, left of the button, fills the message and the description with the last commit's, here main's newest one, ready to edit; unticking it brings back what was typed before. The button then reads Amend with 2 files: git commit --amend replaces the last commit with one holding its files plus the staged ones, under the message in the fields, keeping its author and date. The new commit gets a new hash and main moves to it. origin/main already has the last commit, so a yellow line says the next push needs Force push, and the push question offers it first. Ctrl+Enter amends from either field; after amending, Amend unticks and both fields empty. Amend is disabled before the first commit, and hidden with the whole form while a rebase or a merge waits.",
      source: 'src/repo/commit_form.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({
            wipSelected: true,
            right: C.ChangesList({ changes, draft: { message: Sample.lastCommit.subject, description: Sample.lastCommit.description, focus: 'description', amend: { last: Sample.lastCommit, remotes: ['origin/main'] } } }),
          }),
        }),
    },
    {
      id: 'amend-message-only',
      title: 'Amending only the message',
      about: 'With nothing staged, Amend still changes the message alone: the button reads Amend last commit and stays disabled until the message or the description differs from the last commit\'s. Here a word is added to the subject; the files of the commit stay as they are.',
      source: 'src/repo/commit_form.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({
            wipSelected: true,
            right: C.ChangesList({
              changes: { unstaged: changes.unstaged, staged: [] },
              draft: { message: 'Show, stage and unstage the uncommitted changes', description: Sample.lastCommit.description, focus: 'message', amend: { last: Sample.lastCommit, remotes: ['origin/main'] } },
            }),
          }),
        }),
    },
    {
      id: 'changes-tree',
      title: 'Uncommitted changes as a tree',
      about: 'The same switch sits between the commit form and the file lists, beside the number of changed files. In a tree, the staged and the unstaged files each get their own folders, and a folder row ends with a + or − that moves every file under it to the other list; hovering an unstaged folder also shows ↶ to discard it. Here patch.rs is open in the middle pane and highlighted in its folder.',
      source: 'src/repo/changes_list.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: fileComparison('split', { view: 'tree' }) }),
    },
    {
      id: 'file-menu',
      title: 'Right-click on a changed file',
      about: 'A right-click on a file in the changes list opens its menu where the pointer is: move it to the other list, discard its unstaged changes (Delete file… when Git does not track it), see its history, open it with its default app, show it in the file manager or copy its full path. A staged file has Discard all changes… instead, which also throws away its staged changes; a conflicted file has no Discard; a file that is new or untracked has no history yet; a deleted one has nothing to open or show.',
      source: 'src/repo/changes_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({
            wipSelected: true,
            right: C.ChangesList({ changes, pointed: { side: 'unstaged', path: firstUnstaged.path, left: 168, top: 16, hot: 'Discard changes…' } }),
          }),
        }),
    },
    {
      id: 'files-picked',
      title: 'Several changed files picked',
      about: 'A click on a file picks it alone and opens it, as before. Ctrl+click (Cmd+click on macOS) adds a file to the pick or takes it out; Shift+click picks every file shown from the last one clicked to this one, and Ctrl+Shift+click adds that run to the pick. Runs follow the order on screen, in a list or a tree, and skip files inside folded folders. A pick stays inside one list: Ctrl or Shift on a file in the other list starts a new pick there, and conflicted files are picked one at a time. Ctrl and Shift only change the pick; the middle pane keeps the file opened last. Here patch.rs was clicked, then notes.md Shift-clicked.',
      source: 'src/repo/changes_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({
            wipSelected: true,
            left: false,
            middle: C.FileDiffPanel({ diff: fileDiff, mode: 'split' }),
            right: C.ChangesList({ changes, open: openFile, picked: pickedFiles }),
          }),
        }),
    },
    {
      id: 'files-menu',
      title: 'Right-click on picked files',
      about: 'A right-click on a picked file opens a menu that acts on every picked file: Stage 3 files (Unstage in the staged list), Discard 3 files…, Open 3 files with their default apps and Copy 3 paths, one per line. File history and Show in folder need a single file, so they are left out. Delete 3 files… replaces Discard when none of them is tracked, and Open is left out when one of them is deleted. A right-click on a file outside the pick picks it alone and opens the one-file menu, without opening the file.',
      source: 'src/repo/changes_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({
            wipSelected: true,
            left: false,
            middle: C.FileDiffPanel({ diff: fileDiff, mode: 'split' }),
            right: C.ChangesList({
              changes,
              open: openFile,
              picked: pickedFiles,
              pointed: { side: 'unstaged', path: changes.unstaged[2].path, left: 168, top: 16, hot: Texts.discardFiles(3) },
            }),
          }),
        }),
    },
    {
      id: 'discard-files',
      title: 'Discard several files',
      about: 'Discard 3 files… asks once for all of them. The question counts the files and says how many untracked ones are deleted; Discard puts each tracked file back as it is staged, or as it was committed, and only then deletes the untracked ones, so a file Git can\'t put back leaves every untracked file where it was. A folder that is a repository of its own, such as sub/, is never deleted: the whole discard is refused before anything changes, with sub/ is a repository of its own: SterneGit won\'t delete it. Cancel or Esc keeps them all.',
      source: 'src/repo/changes_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({
            wipSelected: true,
            left: false,
            middle: C.FileDiffPanel({ diff: fileDiff, mode: 'split' }),
            right: C.ChangesList({ changes, open: openFile, picked: pickedFiles }),
          }),
          overlays: C.DiscardDialog({ changes: changes.unstaged.slice(1) }),
        }),
    },
    {
      id: 'discard-file',
      title: 'Discard a file',
      about: 'Discard changes… asks first, because Git keeps no copy of unstaged changes. Discard puts the file back as it is staged, or as it was committed when nothing of it is staged; Cancel or Esc keeps it.',
      source: 'src/repo/changes_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: repo({ wipSelected: true, right: C.ChangesList({ changes }) }),
          overlays: C.DiscardDialog({ change: firstUnstaged }),
        }),
    },
    ...(() => {
      const withChanges = (right, overlays) => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: repo({ wipSelected: true, right }), overlays });
      const list = (extra = {}) => C.ChangesList({ changes, ...extra });
      return [
        {
          id: 'discard-menu',
          title: 'Discard menu',
          about: 'Discard in the files bar opens three ways to throw changes away, each saying what it keeps: Discard unstaged changes leaves the staged ones as they are; Discard all changes puts every file back as it was in the last commit, staged ones too; Delete untracked files deletes only the files Git does not track yet. Each asks first, and an entry with nothing to act on is disabled. Discard is hidden while a rebase or a merge waits: the OperationBar aborts it.',
          source: 'src/repo/changes_list.rs',
          render: () => withChanges(list({ discard: { hot: DiscardTexts.everything(6) } })),
        },
        {
          id: 'discard-everything',
          title: 'Discard all changes',
          about: 'Discard all changes counts what happens: files that go back to the last commit and new files that are deleted, a staged new file included. Stash instead puts everything in a stash, untracked files included, so the tree is clean and Pop brings it back. Discard unstaged changes and Delete untracked files ask the same question as discarding several picked files.',
          source: 'src/repo/discard_dialog.rs',
          render: () => withChanges(list(), C.DiscardAllDialog({ changes })),
        },
        {
          id: 'discard-row',
          title: 'Discard a file from its row',
          about: 'Hovering an unstaged file shows ↶ beside its +: Discard changes…, or Delete file… when Git does not track it, with the same question as the right-click menu. It is hidden otherwise, so each row keeps one visible button. Staged and conflicted files have none.',
          source: 'src/repo/changes_list.rs',
          render: () => withChanges(list({ hovered: { side: 'unstaged', path: changes.unstaged[1].path } })),
        },
        {
          id: 'discard-folder',
          title: 'Discard a folder',
          about: 'In the tree, hovering an unstaged folder shows ↶ beside its +: Discard folder… throws away the unstaged changes of every file under it, after the question that counts them and the untracked files it deletes.',
          source: 'src/repo/changes_list.rs',
          render: () => withChanges(list({ view: 'tree', hovered: { side: 'unstaged', folder: 'src/git' } })),
        },
        {
          id: 'discard-staged',
          title: 'Discard a staged file',
          about: 'A staged file has Discard all changes… in its menu (Discard all changes to 2 files… for picked ones): the file goes back to how it was in the last commit, its staged and unstaged changes both thrown away, after a question; a staged new file is deleted. Here patch.rs is partly staged, so it leaves both lists.',
          source: 'src/repo/changes_list.rs',
          render: () => withChanges(list({ changes: partlyStaged, pointed: { side: 'staged', path: 'src/git/patch.rs', left: 168, top: 16, hot: DiscardTexts.stagedFile } })),
        },
      ];
    })(),
    {
      id: 'file-split',
      title: 'File comparison — Split',
      about: "A file was clicked in the changes list. The middle pane swaps the graph for a side-by-side comparison, and the refs pane steps aside to give it room; Esc or × brings both back. One bar names the file and holds everything that acts on it: Split or Unified, the change count with ↑ and ↓ (Alt+Up, Alt+Down), the view options, Stage, the button that gives the comparison the whole window, and ×. A row above the columns names the two sides: Before, HEAD (Staged once part of the file is staged), and After, Working copy. A changed line has a red or green bar beside a number of the same color, and its changed words are highlighted; a line that exists on one side only leaves a hatched gap on the other. Long lines run past the edge: each column has a horizontal scrollbar, both columns move together and the line numbers stay in place. The whole file is there, and it opens on its first change rather than at line 1: the view starts four lines above that change's hunk, so the change sits near the top with what comes before it just above. ↑ and ↓ bring the other changes to the same place. A thin grey row above each hunk holds Discard hunk and Stage hunk. The strip at the right edge is the whole file: it marks where the changes sit and what part of the file is in view; a click on a mark goes there.",
      source: 'src/repo/file_diff_panel.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: fileComparison('split') }),
    },
    {
      id: 'file-split-light',
      title: 'File comparison — Split, light theme',
      about: 'The comparison in the light theme. Added and removed lines keep their green and red tints; the syntax colors are deeper versions of the dark ones, so keywords, types, strings, functions and numbers read on white.',
      source: 'src/repo/file_diff_panel.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: fileComparison('split'), light: true }),
    },
    {
      id: 'file-unified',
      title: 'File comparison — Unified',
      about: "The same comparison in one column, after clicking Unified: the whole file again, opened on its first change. Both side names sit above it, each line keeps both of its numbers, and one horizontal scrollbar moves the code. The hunk buttons are the same.",
      source: 'src/repo/file_diff_panel.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: fileComparison('unified') }),
    },
    {
      id: 'file-lines',
      title: 'File comparison — lines selected',
      about: 'Clicking a line number selects that line; dragging over line numbers, or Shift-clicking a second one, selects more. The header of the hunk that holds them then reads Discard 3 lines and Stage 3 lines, which act on the selected changed lines only; the other hunks keep their hunk buttons.',
      source: 'src/repo/file_diff_panel.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: fileComparison('split', { selection: selectedLines }) }),
    },
    {
      id: 'line-menu',
      title: 'Right-click on a change',
      about: 'The line under the pointer is highlighted, and a right-click on it opens a menu where the pointer is. On a changed line it offers its hunk, then the line alone; on an unchanged line or a hunk header only the hunk; inside a selection, the selected lines first. Discarding a hunk or lines happens at once, like staging them, without asking.',
      source: 'src/repo/file_diff_panel.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: fileComparison('split', { pointed: { hunk: 1, line: 2, left: 132, top: 12, hot: 'Stage hunk' } }),
        }),
    },
    {
      id: 'partly-staged',
      title: 'Part of a file staged',
      about: 'After Stage hunk on the first hunk, patch.rs is in both lists: the staged copy holds that hunk, the open unstaged comparison holds the two hunks left. Unstage hunk on the staged side brings it back.',
      source: 'src/repo/changes_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: fileComparison('split', { diff: partlyStagedDiff, changes: partlyStaged }),
        }),
    },
    {
      id: 'view-options',
      title: 'File comparison — view options',
      about: 'The ⋯ in the file bar opens the options of every text comparison, in every tab: changed words highlighted, long lines wrapped instead of scrolled (off by default), the whole file shown instead of only the changed parts (on by default), whitespace changes hidden. While whitespace is hidden the hunk buttons and the line menu go away, because Git could not apply those parts to the file.',
      source: 'src/repo/file_diff_panel.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: fileComparison('split', { menuOpen: true, hot: 'whitespace' }) }),
    },
    {
      id: 'file-changes-only',
      title: 'File comparison — only the changes',
      about: 'With Show the whole file unchecked in ⋯, the comparison keeps only the changed parts and opens at the top. Between two hunks a single grey row folds the unchanged lines, names the function or block the next hunk sits in, and ends with Discard hunk and Stage hunk; a click on the fold shows the lines, or 20 at a time when there are more. A file longer than 100,000 lines always opens this way.',
      source: 'src/repo/file_diff_panel.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: fileComparison('split', { look: { whole: false } }) }),
    },
    {
      id: 'find-in-file',
      title: 'Find in a file',
      about: "Ctrl+F, Find in the toolbar or Edit › Find… while a file is open puts a find bar under the file bar, its field focused and holding the last search, selected. Results show as you type, in the whole file and on both sides: every result is tinted orange, the current one is solid, and the strip at the right edge marks every line that has one, beside the change marks. A line both sides share counts once, so Split and Unified give the same count. Enter or F3 goes to the next result and Shift+Enter or Shift+F3 to the previous one, each brought to the same place as a change, and after the last one it starts over from the first. Aa matches case, the next toggle whole words only, .* reads the search as a regular expression; Alt+C, Alt+W and Alt+R flip them. With Show the whole file off, a result inside folded lines unfolds them when it becomes current. The bar stays open with its search when another file opens, so a name can be followed from file to file. Esc closes the bar; the next Esc closes the file.",
      source: 'src/repo/file_diff_panel.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: fileComparison('split', { find: { query: 'args', current: 'n19', occurrence: 0 } }) }),
    },
    {
      id: 'find-in-file-none',
      title: 'Find in a file — no results',
      about: 'Nothing matches: the field gets a red edge, the count says No results, and the arrows are off. Here Aa is on, so Args does not match args. A regular expression that does not parse says Not a valid pattern instead.',
      source: 'src/repo/file_diff_panel.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: fileComparison('unified', { find: { query: 'Args', options: ['case'] } }) }),
    },
    {
      id: 'find-in-yaml',
      title: 'Find in a Unity file',
      about: "The YAML of a Unity file is a text comparison like any other, so the same find bar searches it, under the view bar. Searching a fileID lists every line that points at that object: here the Slime game object, from its own components and from the others. The names shown after # are not part of the file and are not searched.",
      source: 'src/repo/file_diff_panel.rs',
      render: () => unityComparison(unity.prefabYaml, 'yaml', { find: { query: '3381795302254875041', current: 'n213', occurrence: 0 } }),
    },
    {
      id: 'find-commits',
      title: 'Find commits',
      about: "Ctrl+F, Find or Edit › Find… while the graph shows puts the find bar above it. Results show as you type, in the commits the graph has read: the subject and the description, the author's name and email, the commit id from its first characters, and the names of branches and tags. The graph keeps every row and every line, so the results stay where they are in history; rows that do not match fade, and the matched text is tinted in the rows that do. A commit that matches only where the row does not show it, here in its description, says so after its subject. Enter or F3 selects the next result, Shift+Enter or Shift+F3 the previous one, like clicking it: the commit opens on the right and the list scrolls to it. Ticks by the scrollbar mark where every result is in the whole graph. When history was cut at 10,000 commits, the bar says the search covers only those.",
      source: 'src/repo/history_list.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: commitsFound({ query: 'diff', row: 2, current: 2, total: 14, elsewhere: { 4: 'description' }, ticks: [0.003, 0.005, 0.009, 0.011, 0.024, 0.09, 0.17, 0.31, 0.38, 0.52, 0.56, 0.71, 0.86, 0.93] }) }),
    },
    {
      id: 'find-menu',
      title: 'Edit menu — Find',
      about: 'Edit holds Find… (Ctrl+F), Find Next (F3) and Find Previous (Shift+F3). They search what the middle pane shows: the open file, or the graph when no file is open.',
      source: 'src/app/mod.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar({ openMenu: 'Edit' }),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.Menu({ items: Menus.Edit, left: 76, top: 32, hot: 'Find…' }),
        }),
    },
    ...(() => [
      {
        id: 'review-note-menu',
        title: 'Review notes — add a note',
        about: "Reviewing code an agent wrote ends in remarks to send back. A right-click on a line of any text comparison offers Add a note…; inside a selection on one side it reads Add a note on 3 lines… and the note covers them. It is there for uncommitted changes, staged ones, a commit, several picked commits and a pull request: on the last three the menu holds only the note and Ask the agent. A hunk header offers no note.",
        source: 'src/repo/file_diff_panel/notes.rs',
        render: () => noteScreen({ pointed: { hunk: 1, line: 3, left: 132, top: 12, hot: NoteTexts.add(0), notes: true } }),
      },
      {
        id: 'review-note-writing',
        title: 'Review notes — writing',
        about: "The note opens under the line, in the column of the side it is written on, its field focused. Ctrl+Enter or Save note keeps it; Esc or Cancel drops it and leaves the file open. Enter makes a new line. A note is plain text: say what should change, as you would to the agent.",
        source: 'src/repo/review_note.rs',
        render: () => noteScreen({ shown: [fileNote('caller'), fileNote('binary', { writing: true })], list: [fileNote('caller')] }),
      },
      {
        id: 'review-notes',
        title: 'Review notes — saved',
        about: "Saved notes stay in the comparison, under their lines, with Edit and a bin. A file with notes shows their number in the changes list. Once there is a note, Review notes sits at the bottom of the right panel, whatever it shows: every note of this working folder and every note on a commit, with the text, the file and line, and Uncommitted, Staged or the commit it was written on. A click on an uncommitted note opens its file at the note; a click on a commit note selects that commit. Copy puts the open notes on the clipboard as Markdown, with the file, the lines and the code under each. The notes live in sternegit/review-notes.json inside the repository's git folder, shared by its worktrees and never committed. Typing /review-notes in the agent's session makes it read that file, change the code and answer each note.",
        source: 'src/repo/review_notes.rs',
        render: () => noteScreen({ shown: openNotes, list: [...openNotes, commandNote, panelNote] }),
      },
      {
        id: 'review-notes-light',
        title: 'Review notes — saved, light theme',
        about: "The same notes in the light theme.",
        source: 'src/repo/review_notes.rs',
        render: () => noteScreen({ shown: openNotes, list: [...openNotes, commandNote, panelNote], light: true }),
      },
      {
        id: 'review-note-handled',
        title: 'Review notes — handled by the agent',
        about: "The agent changed the code and marked the note Handled, with a short reply. SterneGit rereads the notes file every few seconds, so the state shows without a refresh; the comparison above the note already shows the new code, and when the noted lines changed the note also shows the code it was written on. The list counts the notes waiting for you. Close note says the change answers it: the note leaves the comparison and the list. Reopen says it does not: the note is open again, the reply kept under it, and the next /review-notes picks it up.",
        source: 'src/repo/review_note.rs',
        render: () => {
          const handled = fileNote('binary', { state: 'handled', reply: noteReply, was: [fileDiff.hunks[1].lines[3][3]] });
          return noteScreen({ diff: lossyDiff, shown: [fileNote('caller'), handled], list: [fileNote('caller'), handled, commandNote, panelNote] });
        },
      },
      {
        id: 'review-note-outdated',
        title: 'Review notes — its lines changed',
        about: "The lines under an open note changed and nobody marked it handled: an edit of yours, or an agent that touched the code for another reason. The note says Lines changed and shows the code it was written on, so the remark still reads. When its lines only moved, the note follows them and says nothing. When they are gone it stays at its old line number, or at the last line of a file that got shorter.",
        source: 'src/repo/review_note.rs',
        render: () => {
          const stale = fileNote('caller', { state: 'outdated', was: fileDiff.hunks[0].lines.slice(3, 6).map((entry) => entry[3]) });
          return noteScreen({ diff: movedDiff, shown: [stale, fileNote('binary')], list: [stale, fileNote('binary'), commandNote, panelNote] });
        },
      },
      {
        id: 'review-notes-commit',
        title: 'Review notes — on a commit',
        about: "A note on a commit's comparison is kept with the full commit id, so the agent knows which version of the line is meant. The commit panel shows the same Review notes list under the files. A commit never changes, so its notes never say Lines changed; after an amend or a rebase the note stays with the old commit id and shows only in the list.",
        source: 'src/repo/file_diff_panel/notes.rs',
        render: () =>
          C.SterneGit({
            topBar: topBar(),
            tabStrip: tabStrip(),
            body: repo({
              selectedRow: selected,
              left: false,
              middle: C.FileDiffPanel({ diff: commitFileDiff, mode: 'split', notes: [panelNote] }),
              right: C.CommitPanel({ commit: history.commits[selected], details: commitDetails, open: commitFileDiff.change.path, notes: { list: [...openNotes, commandNote, panelNote], selected: 3 } }),
            }),
          }),
      },
      {
        id: 'ask-menu',
        title: 'Ask the agent — the menu',
        about: "Code an agent wrote is not always easy to read. Under Add a note…, Ask the agent holds three ready questions about the pointed line, or about the selected lines: Explain says what the code does, step by step; Why this way? gives the reason for the choice and what was set aside; Other ways to write it proposes other versions. Ask a question… opens a field for your own. It is there wherever a note can be written, once the claude program is found and signed in (Settings › Agent); until then the menu ends with the note.",
        source: 'src/repo/file_diff_panel/notes.rs',
        render: () => askScreen(null, { selection: { hunk: 0, from: 3, to: 5 }, pointed: { hunk: 0, line: 4, selected: 3, left: 8, top: 12, notes: true, ask: { hot: AskTexts.kinds.why } } }),
      },
      {
        id: 'ask-waiting',
        title: 'Ask the agent — asking',
        about: "The question opens a card under its lines at once, and the tern nods while the answer is written. SterneGit looks through the agent sessions of this repository for the one that wrote these lines: the latest session that wrote the lines themselves, else the latest that wrote to the file; for a commit, the session that named the commit first among those that wrote to the file. It asks a copy of that session, so the answer comes from what the agent knew when it wrote the code, and the session itself is left as it was, even while it is still open. The copy can read files and nothing else: it cannot change code or run a command. When a session only wrote to the file, and not these very lines, the answer still comes from it, and the card says the lines may not be its own. Cancel stops it and drops the question. The question also shows in Review notes; it is kept in its own file, so /review-notes never reads it.",
        source: 'src/repo/agent_answer.rs',
        render: () => askScreen(asked('caller', 'why', { state: 'asking' })),
      },
      {
        id: 'ask-why',
        title: 'Ask the agent — why this way?',
        about: "The answer names the session it comes from. It gives the reason for the choice and what the agent set aside while writing, and says so when it remembers no reason. A click on Ask a follow-up… opens a field; the follow-up is sent with the questions and answers above it, and is answered in the language it is typed in. Follow-ups and their answers stack under the first answer. The bin removes the card and its question from the list. Answers are kept beside the review notes, in the repository's git folder, never committed.",
        source: 'src/repo/agent_answer.rs',
        render: () => askScreen(asked('caller', 'why', { answer: answers.why, thread: [{ q: 'Does the early return cost anything for stashes and commits?', a: answers.followUp }] })),
      },
      {
        id: 'ask-explain',
        title: 'Ask the agent — explain, with a follow-up being written',
        about: "Explain says what the lines do and what would happen without them. Here a follow-up is being typed: Ctrl+Enter or Ask sends it, Esc leaves the field.",
        source: 'src/repo/agent_answer.rs',
        render: () => askScreen(asked('caller', 'explain', { answer: answers.explain, followUp: 'Where is the combined diff parsed today?' })),
      },
      {
        id: 'ask-other-ways',
        title: 'Ask the agent — other ways to write it',
        about: "Other ways come as tabs: Current, then each proposal by name. A proposal shows what it trades and its code as a change against the current lines. The code is written for the answer only: nothing is compiled or tested, and nothing in the working folder changes. Ask for this one adds a review note on the same lines that asks for that version, so the agent makes the change with the next /review-notes.",
        source: 'src/repo/agent_answer.rs',
        render: () => askScreen(asked('caller', 'ways', { answer: answers.ways, ways: otherWays, shown: 2 })),
      },
      {
        id: 'ask-other-ways-light',
        title: 'Ask the agent — other ways, light theme',
        about: 'The same answer in the light theme.',
        source: 'src/repo/agent_answer.rs',
        render: () => askScreen(asked('caller', 'ways', { answer: answers.ways, ways: otherWays, shown: 2 }), { light: true }),
      },
      {
        id: 'ask-no-session',
        title: 'Ask the agent — no session found',
        about: "No stored session wrote these lines: a person wrote them, the session was deleted, or it ran on another computer. A new session answers from the code and the history, and the card says so, because its reasons are then a reading of the code, not a memory.",
        source: 'src/repo/agent_answer.rs',
        render: () => askScreen(asked('binary', 'question', { question: 'Can this fail on a file that is not UTF-8?', origin: { kind: 'code' }, answer: ['Yes. `read_to_string` returns an error on bytes that are not UTF-8, and `?` passes it up, so the comparison shows Couldn’t compare this file. A conflicted binary file is the usual case.'] })),
      },
      {
        id: 'ask-excerpt',
        title: 'Ask the agent — a session that was summarised since',
        about: "A long session is summarised to make room, and a copy of it then holds only that summary. When the session wrote these lines before its last summary, SterneGit takes an excerpt of the session file instead: what the user asked, what the agent said and what it wrote to this file, in the turns that touched the file. A new session answers from that excerpt, and the card says so. The excerpt holds less than a memory: the agent's own reasoning is not written in a session file, so the answer may say that no reason was recorded. Ask the whole session asks the copy after all. A session of any length that was not summarised since is always copied whole.",
        source: 'src/repo/agent_answer.rs',
        render: () => askScreen(asked('caller', 'why', { origin: longSession, answer: ['The session moved this check from `patch_view` into `file_patch` in a second pass, after the commit panel showed a conflicted file as a plain diff. It gives no reason beyond that, and names no other solution.'] })),
      },
      {
        id: 'ask-failed',
        title: 'Ask the agent — could not ask',
        about: "The menu only shows while the claude program is found and signed in, so this is rare: the sign-in ran out, or the program was removed, between the last look and the question. The card says what to do and keeps the question; Try again asks it again.",
        source: 'src/repo/agent_answer.rs',
        render: () => askScreen(asked('caller', 'explain', { state: 'failed', reason: AskTexts.failures.signedOut })),
      },
    ])(),
    {
      id: 'picture-split',
      title: 'Compare pictures — Split',
      about: 'A picture opens as pictures, not as “binary”: PNG, JPEG, GIF, WebP, BMP, TGA, ICO and QOI. Other formats show their details and the Open buttons. Split puts the version before the change on the left and the file on disk on the right, at the same zoom, on a checkerboard where they are transparent; zooming or dragging one moves the other. The view bar picks the way to compare, steps through the changed areas (each step zooms both sides onto one), zooms (Fit, − and +, Ctrl+wheel) and picks what shows behind transparent pixels. Past 400 % pixels stay square, which suits pixel art. Under the pictures, the details put both versions in one table, what changed in yellow. A new or deleted picture shows its one version and no modes.',
      source: 'src/repo/file_diff_panel.rs',
      render: () => assetComparison(slimeDiff),
    },
    {
      id: 'picture-swipe',
      title: 'Compare pictures — Swipe',
      about: 'Swipe draws one picture: the version before the change left of the line, the file on disk right of it. Drag the handle, or click anywhere on the picture, to sweep the line across a change.',
      source: 'src/repo/file_diff_panel.rs',
      render: () => assetComparison(slimeDiff, { mode: 'swipe', view: { at: 0.47 } }),
    },
    {
      id: 'picture-onion',
      title: 'Compare pictures — Onion skin',
      about: 'Onion skin lays the file on disk over the version before it. The slider sets how much of each shows; Space jumps between its two ends, so a change blinks in place.',
      source: 'src/repo/file_diff_panel.rs',
      render: () => assetComparison(slimeDiff, { mode: 'onion', view: { mix: 0.5 } }),
    },
    {
      id: 'picture-difference',
      title: 'Compare pictures — Difference',
      about: 'Difference greys the picture out and paints only the pixels that changed, with the colors of the file letters: green where a pixel appeared, yellow where its color changed, red where it went transparent. Each changed area gets a numbered frame, and the view bar steps through them. Hovering a pixel reads its color in both versions.',
      source: 'src/repo/file_diff_panel.rs',
      render: () => assetComparison(slimeDiff, { mode: 'difference', view: { probe: { x: 11, y: 17 } } }),
    },
    {
      id: 'video-whole-window',
      title: 'Compare videos — whole window',
      about: 'A video compares frame by frame. Here the comparison has the whole window: the button left of × in the file bar hides the refs and the file list until it is clicked again, and the file bar gains ‹ and › to move through the changed files (Alt+Left, Alt+Right). Both versions play in step from the same time, and the frame buttons step one frame. The timeline draws how long each version is and where their frames differ, numbered like the changes in the view bar. SterneGit uses the ffmpeg and ffprobe found on PATH; without them a video shows its details and the Open buttons, with a note that says so. Hear picks whose sound plays. Split, Swipe, Onion skin and Difference work as for pictures. LFS says Git LFS stores the file: SterneGit compares the videos, not the pointers.',
      source: 'src/repo/file_diff_panel.rs',
      render: () => assetComparison(introDiff, { expanded: true }),
    },
    {
      id: 'music',
      title: 'Compare music and sounds',
      about: 'A sound shows both waveforms on one time scale, the version before the change on top. Yellow bands mark where they sound different, numbered like the changes in the view bar; the hatching is where the old version has already ended. One playhead drives both: Hear switches which version plays at once, without stopping, so the same bar can be heard one way and then the other (Tab switches too). Loop change repeats the current band. Difference shows only what changed. The details add loudness (EBU R128) and peak. SterneGit reads WAV, AIFF, FLAC, Ogg Vorbis, MP3 and M4A (AAC).',
      source: 'src/repo/file_diff_panel.rs',
      render: () => assetComparison(themeDiff),
    },
    {
      id: 'other-file',
      title: 'Compare a file SterneGit can’t draw',
      about: 'A file SterneGit can’t draw, such as a 3D model, still says what changed: its type, its size and when it last changed. Open Before gives a copy of the old version to its default app, Open After the file on disk, and Compare in difftool hands both to the tool set in Git’s diff.tool; it only shows when one is set.',
      source: 'src/repo/file_diff_panel.rs',
      render: () => assetComparison(modelDiff),
    },
    {
      id: 'unity-prefab',
      title: 'Unity — prefab, Inspector',
      about: "A file Unity saved as text (its first lines are %YAML 1.1 and %TAG !u! tag:unity3d.com,2011:) opens like the Inspector instead of as YAML: prefabs, scenes, materials, animation clips, Animator controllers, ScriptableObject assets, project settings and .meta files. On the left, the Hierarchy of both versions merged: A for an object added, D for one removed (struck through), M for one with changed properties; unchanged objects are grey, and Changed only hides them. On the right, every changed object in Hierarchy order, each component as a card, each changed property as a row: the name, the value before on a red tint, the value after on a green tint, the part that changed in a stronger tint, like changed words in code. A property that only one side has leaves a hatched cell, like a missing line. References read as Unity shows them, never as a fileID or a GUID: an object of the same file by its name and type, an asset by its name through the GUID in its .meta file, a script by its class. Lists show the elements that changed. A removed object folds to one line. ↑ and ↓ move through the changes; a click in the Hierarchy scrolls to the object. Stage acts on the whole file: parts of it can be staged in YAML only.",
      source: 'src/repo/compare/unity/inspector.rs',
      render: () => unityComparison(unity.prefabDiff, 'inspector'),
    },
    {
      id: 'unity-prefab-hierarchy-width',
      title: 'Unity — prefab, widening the Hierarchy',
      about: 'The line between the Hierarchy and the Inspector is the divider of the panes: the pointer turns into a resize arrow over it, and a pill grows on it while it is dragged. The Hierarchy goes from 200 px up to 640 px, and the Inspector keeps at least 480 px. Both widths are shared by every Unity file in every tab until SterneGit closes.',
      source: 'src/repo/compare/unity/inspector.rs',
      render: () => unityComparison(unity.prefabDiff, 'inspector', { view: { hierarchy: { width: 340, handle: 'dragging' } } }),
    },
    {
      id: 'unity-prefab-property-width',
      title: 'Unity — prefab, widening the Property column',
      about: 'The line between Property and Before in the header row is a divider too: dragging it sets the width of the property names for every row. It goes from 120 px up to 480 px and leaves each value column at least 120 px.',
      source: 'src/repo/compare/unity/inspector.rs',
      render: () => unityComparison(unity.prefabDiff, 'inspector', { view: { property: { width: 236, handle: 'dragging' } } }),
    },
    {
      id: 'unity-options',
      title: 'Unity — view options',
      about: "The ⋯ of a Unity comparison holds its own options, for every Unity file in every tab. Hide what Unity changes on its own is on by default: Unity rewrites values on save that nobody changed, such as floats that round differently (0.99999994 for 1), prefab overrides in another order, a serializedVersion bump or editor-only fields; the view bar says how many such changes are hidden. Show unchanged properties lists the whole component, not only its changed rows. Show file IDs adds the fileID of each object and component, for when YAML has to be read next to it.",
      source: 'src/repo/compare/unity/options.rs',
      render: () => unityComparison(unity.prefabDiff, 'inspector', { menuOpen: true, hot: 'noise' }),
    },
    {
      id: 'unity-prefab-yaml',
      title: 'Unity — prefab, YAML',
      about: "YAML shows the text Unity saved as a text comparison of the whole file, opened on the first change like any text file; Show the whole file in the ⋯ menu folds the unchanged lines away. The grey row above each change names the object and the component it belongs to (Slime › Slime Controller), and stays when the whole file is shown, since the YAML around a change rarely says whose it is. Every fileID and GUID has its name after the line, as a # comment: the object, the script or the asset it points to. The names are only shown, never written into the file. This is where parts of the file can be staged or discarded with Stage hunk and Discard hunk, as in any text file.",
      source: 'src/unity/hints.rs',
      render: () => unityComparison(unity.prefabYaml, 'yaml'),
    },
    {
      id: 'unity-prefab-scene',
      title: 'Unity — prefab, Scene',
      about: "A prefab has the Scene view too, the way Unity opens it in prefab mode: the prefab alone, zoomed to fit, each child drawn with its own sprite. A child added is outlined in green (the crown), one removed is drawn faded at its place with a dashed red outline and a cross (the particles), and one whose position, rotation or scale changed shows its old shape dashed in red under the new one, outlined in yellow (the shadow, now smaller). Colliders are drawn as Unity draws their gizmos, the old size dashed in red and the new one in green. Changes that have no place, such as Mass or Move Speed, are not drawn here: Inspector lists them, and so does the panel underneath for the picked object. A click picks an object, outlined in blue, and its changes show underneath.",
      source: 'src/repo/compare/unity/scene.rs',
      render: () => unityComparison(unity.prefabDiff, 'scene'),
    },
    {
      id: 'unity-ui-scene',
      title: 'Unity — UI prefab, Scene',
      about: "A canvas is drawn the way Unity's Scene view draws it. A Screen Space canvas is a frame of the size its Canvas Scaler aims for, or 1920 × 1080 without one, one unit per pixel with its bottom-left corner at the origin, since the size Unity saves for it is only the last Game view's. Each object inside sits where its anchors, pivot, position and size put it, and children of a Horizontal, Vertical or Grid Layout Group where the group puts them, because Unity saves those as zero in a prefab. An Image is drawn with its sprite stretched or nine-sliced to its rect and tinted with its color, or as a rectangle of its color when it has no sprite; a Raw Image with its texture; a Text or TextMeshPro text with its words at its size and color. An Image with only a material is drawn faint, since its shader is not run; shaders, masks and effects are not drawn. Objects that are not active, or under a Canvas Group at alpha 0, are not drawn, as in Unity, but their outline still shows when they changed. Changed objects are named under their outline, moved down a row when names would cover each other. Changes are marked as for sprites: Logo is larger, its old size dashed in red; Characters_Button was added, which moved Options and Quit down, and they are not marked because nothing in them changed; Instagram_Button was removed. A text change outlines the text, and the panel underneath says what it was. In a scene with sprites as well, the canvas is just as large next to them, as in Unity: Fit shows both, and zooming in on the sprites works as before.",
      source: 'src/repo/compare/unity/scene.rs',
      render: () => unityComparison(unity.menuDiff, 'scene'),
    },
    {
      id: 'unity-scene',
      title: 'Unity — scene, Inspector',
      about: "A scene compares like a prefab. A prefab instance has a blue cube and says which prefab it comes from; only its overrides are listed, each card marked Override with a blue edge as in Unity. Here the camera size and background, the light and one slime changed, a slime was added and a bat removed. Five changes Unity made on its own are hidden.",
      source: 'src/repo/compare/unity/inspector.rs',
      render: () => unityComparison(unity.levelDiff, 'inspector'),
    },
    {
      id: 'unity-scene-view',
      title: 'Unity — scene, Scene',
      about: "Scene draws where things are, from the front for a 2D scene (X and Y) and from above for a 3D one (X and Z): every object with a sprite is drawn with it, the others with their icon. What is gone or moved away is drawn faded with a dashed red outline at its old place, an object that moved has a yellow arrow to its new place, an added one a green outline. The camera's view is a dashed red frame before and a green frame after, so a new size or position shows at once. A click on an object picks it, outlined in blue, and its changes show underneath. SterneGit draws sprites and positions only: no lighting, meshes or shaders.",
      source: 'src/repo/compare/unity/scene.rs',
      render: () => unityComparison(unity.levelDiff, 'scene'),
    },
    {
      id: 'unity-material',
      title: 'Unity — material',
      about: "A file that holds one thing, such as a material, a ScriptableObject asset or project settings, has no Hierarchy: the Inspector takes the whole width. A material says its shader, then compares its properties grouped as Textures, Numbers, Colors, Keywords and Settings: colors as swatches with their hex value and HDR intensity, textures by name, numbers and keywords as text. The shader is not run, so there is no preview sphere.",
      source: 'src/repo/compare/unity/inspector.rs',
      render: () => unityComparison(unity.materialDiff, 'inspector'),
    },
    {
      id: 'unity-animation',
      title: 'Unity — animation clip',
      about: "An animation clip draws one lane per animated property, both versions on the same time scale: Before as a dashed red curve, After as a solid green one. A diamond is a key, white when both versions have it at the same time and value. Sprite properties show the sprite of each key, events show their flags. The ruler marks where each version ends. A property only one version animates has an A or D badge. Under it, the clip settings in one table.",
      source: 'src/repo/compare/unity/curves.rs',
      render: () => unityComparison(unity.jumpDiff, 'curves'),
    },
    {
      id: 'unity-animator',
      title: 'Unity — Animator controller',
      about: "An Animator controller draws its state machine as Unity lays it out, one layer at a time: states added have a green outline, states removed are faded with a dashed red outline, transitions are green when added, dashed red when removed and yellow when their settings changed. The list on the right counts every change, parameters included; a click on one, or on a state, shows its settings before and after underneath. A large state machine opens on its first change at a readable zoom instead of fitting everything: ↑ and ↓ bring each change to the middle and keep it selected in the list, Fit shows the whole layer, dragging moves the view and Ctrl+wheel zooms.",
      source: 'src/repo/compare/unity/graph.rs',
      render: () => unityComparison(unity.animatorDiff, 'graph'),
    },
    {
      id: 'unity-script-graph',
      title: 'Unity — Script Graph',
      about: "A Visual Scripting Script Graph asset is drawn as its graph, nodes where the graph editor puts them. Nodes added have a green outline, nodes removed are faded with a dashed red outline, nodes with a changed setting a yellow one, with the changed value filled in yellow in the node; the old value is in the settings on the right. Connections are green when added and dashed red when removed; the others keep the color of what they carry: white for flow, then one color per type, as in the graph editor. A value that used to be typed in and is now connected shows in the node's settings on the right: Y was 6, it now comes from Multiply. The list on the right counts every node, connection and graph variable that changed, the graph variables first. The corner at the bottom right lists the graph variables as the Blackboard holds them, each with its type and initial value: a changed value shows the old one struck through, then the new one, so Speed went from 3 to 4; types read as Unity names them, Float, Integer, List of Item, rather than their full .NET names. A graph too large to read whole opens on its first change at a readable zoom: ↑ and ↓ bring each change to the middle, Fit shows everything, dragging moves the view and Ctrl+wheel zooms. Text shrinks with the boxes and hides when too small to read, and a node that went away is drawn under the one that replaced it. The selector at the top left moves into subgraphs; a State Graph asset is drawn like an Animator controller. Unity keeps the whole graph as JSON on a single line, so the second mode is JSON, laid out one value per line, rather than YAML.",
      source: 'src/repo/compare/unity/graph.rs',
      render: () => unityComparison(unity.brainDiff, 'graph'),
    },
    {
      id: 'unity-script-graph-variable',
      title: 'Unity — Script Graph, a graph variable picked',
      about: "A click on a graph variable in the list, or on its row in the Graph variables corner, picks it like a node. Its settings show underneath, before and after: here Value, 3 then 4; a variable added or removed shows its Type and Value on one side only, and a changed type shows Type too. A variable that holds an object of the game's own, such as a stat modifier, lists its fields under Value, so what changed shows field by field, and its row in the corner shows no value. The row in the corner is outlined in blue, and so is every Get Variable and Set Variable node that reads or writes it, and the view brings them into sight, at a readable zoom when they are close together, else zoomed out just enough to show them all: Speed feeds X of Create Vector 2. A variable no node uses leaves the view where it is. ↑ and ↓ step on to the next change as usual. Variables of an object, a scene or the application are not part of the graph asset, so only the graph's own variables are listed.",
      source: 'src/repo/compare/unity/graph.rs',
      render: () => unityComparison(unity.brainVariable, 'graph'),
    },
    {
      id: 'unity-script-graph-before',
      title: 'Unity — Script Graph, only the version before',
      about: "Show in the view bar picks what the graph draws: Both, the default and the view above, lays the two versions over each other; Before draws the graph as it was, After as it is now. With one version, what the other version added or removed is not drawn at all, so nothing overlaps: here the Multiply and CrownBonus nodes and their connections are gone, Debug: Log is back in full, Cooldown reads 0.8 and Create Vector 2 has Y typed in as 6. The Graph variables corner gives the values as they were: Speed reads 3 and CrownBonus is not there. What changed keeps its color, so Cooldown and Create Vector 2 are still outlined in yellow and Debug: Log in red. Changes that can't be seen in this version stay in the list, dimmed; ↑ and ↓ still step through all of them. Each file opens on Both again. An Animator controller has the same choice.",
      source: 'src/repo/compare/unity/graph.rs',
      render: () => unityComparison(unity.brainDiff, 'graph', { view: { shown: 'before' } }),
    },
    {
      id: 'unity-animator-after',
      title: 'Unity — Animator controller, only the version after',
      about: "After draws the state machine as it is now: the Stunned state and the transitions that went away are not drawn, Squish and its transitions are there in full, and the changed transition Idle → Hop keeps its yellow. The changes that only the version before shows stay in the list, dimmed.",
      source: 'src/repo/compare/unity/graph.rs',
      render: () => unityComparison(unity.animatorDiff, 'graph', { view: { shown: 'after' } }),
    },
    {
      id: 'unity-texture-meta',
      title: 'Unity — an asset and its .meta',
      about: "In a Unity project a .meta file moves with its asset: the changes list shows slime.png once, with a meta tag, and staging, unstaging or discarding it does the same to slime.png.meta. A commit's files fold the same way when the commit changes both. The grouping comes from the Unity reader's side_files pattern, {path}.meta: with the reader off, a .meta is an ordinary file. The comparison is the asset's own, here the picture, with the import settings that changed in the .meta under its details: here the sprite was made crisper and smaller. A .meta that changed alone is listed on its own.",
      source: 'src/repo/changes_list.rs',
      render: () => unityComparison(unity.slimeMetaDiff, 'split'),
    },
    {
      id: 'reader-reading',
      title: 'Readers — reading a file',
      about: "Every Unity comparison is now read by the Unity reader, a plugin bundled with SterneGit, on a background task. While it reads, the file shows as text under a bar that says so, and the objects replace it when they are ready; on the largest prefab measured that takes about a fifth of a second, so the bar is rarely seen. Opening another file cancels the read.",
      source: 'src/read/engine.rs',
      render: () => unityComparison(unity.prefabYaml, 'yaml', { banner: C.ReaderBar({ state: 'reading' }) }),
    },
    {
      id: 'reader-stopped',
      title: 'Readers — a reader that stopped',
      about: "When a reader traps, runs out of time or memory, or answers something SterneGit can't read, the comparison stays the text one and the bar says why in a sentence. Show log opens the lines the reader logged before it stopped; Try again reads the file once more, for when the file was being written. Nothing else is affected: other files keep their reader.",
      source: 'src/read/engine.rs',
      render: () => unityComparison(unity.prefabYaml, 'yaml', { banner: C.ReaderBar({ state: 'stopped', problem: 'it ran out of memory' }) }),
    },
    {
      id: 'reader-choice',
      title: 'Readers — two readers for one file',
      about: "When two approved readers both claim an extension, the first file of that kind asks which one to use, with what each says it reads. The choice is remembered for every repository and can be changed in Settings → Readers; Show as text opens the file without a reader this time.",
      source: 'src/repo/reader_choice.rs',
      render: () => unityComparison(unity.prefabYaml, 'yaml', { overlays: C.ReaderChoiceDialog(Sample.readers.readerChoice) }),
    },
    {
      id: 'reader-fix-preview',
      title: 'Readers — a fix shown before it is applied',
      about: "Point the files to the new GUID in the GUID warning no longer writes anything at once: the Unity reader proposes the edits and SterneGit shows them, one file at a time, as an ordinary comparison. Apply writes each file only if it hasn't changed since the reader read it, then the changes list reads them again; Cancel leaves everything as it was. Keep the old GUID works the same way, with one file, the .meta. The reader never writes: SterneGit does, after you click.",
      source: 'src/repo/fix_preview.rs',
      render: () => unityComparison(unity.guidDiff, 'inspector', { overlays: C.FixPreviewDialog({ fix: Sample.readers.guidFix }) }),
    },
    {
      id: 'merge-by-object',
      title: 'Readers — merging a prefab by object',
      about: "A conflicted file a reader can merge opens merged by object instead of by line. The Unity reader merged every change that only one side made, or that both made alike, on its own (here 7), and lists only the fields both sides changed differently, under their object and component, Current next to Incoming. A click takes a side for that field; Take current or Take incoming does it for every field of the object. Move Speed and Color are chosen, Jump Height and Scale are left. Mark resolved becomes primary once nothing is left: the reader writes the merged file in Unity's own format, then SterneGit stages it. Merge as text goes back to the line-by-line editor with its markers; Start over forgets the choices.",
      source: 'src/repo/merge_objects.rs',
      render: () => unityComparison(Sample.readers.prefabMerge, 'objectmerge'),
    },
    {
      id: 'unity-guid',
      title: 'Unity — a GUID that changed',
      about: "A .meta whose GUID changed is the usual way a Unity project loses references: the asset was deleted and imported again, or its .meta was never committed. Its comparison starts with what breaks: SterneGit searches the repository for the old GUID (git grep) and lists every file and property still using it. Keep the old GUID writes it back into the .meta, so nothing breaks; Point the files to the new GUID changes them instead. Either way the changes list reads the files again, and the warning goes once nothing uses the old GUID. The import settings, reset to Unity's defaults by the new import, are compared underneath.",
      source: 'src/repo/compare/unity/guid.rs',
      render: () => unityComparison(unity.guidDiff, 'inspector'),
    },
    {
      id: 'pulling',
      title: 'Header — pulling',
      about: 'Pull was clicked. Its icon turns into the nodding tern and the other header buttons wait, like the stage and commit buttons, because SterneGit runs one Git write at a time. Pull and Push need a checked-out branch, except that Pull in Fetch only mode works anywhere; Stash needs uncommitted changes; Pop needs a stash.',
      source: 'src/repo/toolbar.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: commitSelected(undefined, {}, C.RepoToolbar({ running: 'pull' })) }),
    },
    {
      id: 'pull-modes',
      title: 'Header — pull mode',
      about: "The caret beside Pull opens its modes. The checked one is what a click on Pull does; picking another makes it Pull's default for this repository, without pulling. SterneGit saves it in the repository's Git config as sternegit.pullMode, which Git itself ignores. Until a mode is picked, Pull follows Git's own settings: Rebase when pull.rebase is true, Fast-forward only when pull.ff is only, Fast-forward if possible otherwise.",
      source: 'src/repo/toolbar.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(undefined, {}, C.RepoToolbar({ menuOpen: true })),
          overlays: C.PullModeMenu({ mode: 'merge', left: 607, top: 112, hot: 'rebase' }),
        }),
    },
    {
      id: 'pushed',
      title: 'Header — pushed',
      about: 'A pull, a push, a stash or a pop that worked says so in a notification. The first push of a branch that has no upstream sends it to origin, or to the only remote, and makes that copy its upstream.',
      source: 'src/repo/toolbar.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: `<div class="toasts">${C.Notification({ kind: 'success', message: 'Pushed main to origin/main' })}</div>`,
        }),
    },
    {
      id: 'push-behind',
      title: 'Header — push behind its upstream',
      about: "When the remote refuses a push because origin/main has commits main doesn't have, SterneGit fetches that remote, counts the commits on each side and asks what to do; the graph behind the dialog already shows the fetched commits. Pull and push pulls in Fast-forward if possible mode, whatever the header's mode is, then pushes; a pull that stops on a conflict shows the OperationBar and pushes nothing, so Push is clicked again once the merge is committed. Force push overwrites origin/main with main, but only if origin/main is still where the dialog counted from: if someone pushed again in between, nothing is overwritten and a notification says so. Cancel or Esc pushes nothing. When main has nothing of its own to push, the primary button is just Pull. Push in a branch's menu asks the same way; for a branch that isn't checked out, Pull is only offered when it can fast-forward.",
      source: 'src/repo/behind_dialog.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.BehindDialog({ branch: 'main', upstream: 'origin/main', theirs: 2, ours: 1 }),
        }),
    },
    {
      id: 'push-rewritten',
      title: 'Header — push after rewriting pushed commits',
      about: "When every commit origin/main has and main doesn't makes the same changes as one of main's, those commits are older versions: main rewrote them after they were pushed, with Edit message or a rebase. SterneGit checks it with git rev-list --cherry-pick right after counting. The question then says so and offers only Cancel and Force push, which is the primary button and what Enter picks: pulling would bring the old versions back beside the new ones, so Pull and push is left out. Force push keeps its lease on the counted upstream commit, so it still overwrites nothing someone pushed in between. A rewritten merge has no equivalent by Git's rules, so when the old versions include a merge the usual question shows. Amending a pushed commit with more files leaves no equivalent either; SterneGit then checks that every commit origin/main has and main doesn't was on main before, in main's reflog. If so, the same two buttons show, and the text says the commits were amended, rebased or reset away, without promising that no change is lost.",
      source: 'src/repo/behind_dialog.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.BehindDialog({ branch: 'main', upstream: 'origin/main', theirs: 2, ours: 2, rewritten: true }),
        }),
    },
    {
      id: 'pull-rewritten',
      title: 'Header — pull after someone rewrote the upstream',
      about: "Someone rewrote origin/main and force pushed, so the 3 commits main got from it are no longer on it. In Fast-forward if possible mode Pull would merge the old versions back beside the new ones, and in Fast-forward only mode it would stop on diverged branches, so it asks instead, as soon as the fetch shows the rewrite. Rebase replays the 2 commits only main has on the new origin/main and leaves the old versions out, as git pull --rebase does; uncommitted changes are set aside and come back, as with every pull. Commits whose changes the new origin/main already has are left out too. A rebase that stops on a conflict shows the OperationBar, as Rebase does. Cancel or Esc does nothing, and the left pane keeps its warning sign. When main has no commits of its own the button reads Reset to origin/main and moves main there; nothing is lost. In Rebase mode Pull doesn't ask; in Fetch only mode it only fetches.",
      source: 'src/repo/behind_dialog.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.RewrittenDialog({ branch: 'main', upstream: 'origin/main', old: 3, ours: 2 }),
        }),
    },
    {
      id: 'pulled-rewritten',
      title: 'Header — rebase-mode pull onto a rewritten upstream',
      about: 'In Rebase mode Pull already does the right thing, so it runs without asking and the notification says the upstream was rewritten: Rebased 2 commits of main onto the rewritten origin/main, or Moved main to the rewritten origin/main when main had none of its own.',
      source: 'src/repo/toolbar.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: `<div class="toasts">${C.Notification({ kind: 'success', message: Texts.rebasedOntoRewritten('main', 'origin/main', 2) })}</div>`,
        }),
    },
    {
      id: 'push-upstream-rewritten',
      title: 'Header — push after someone rewrote the upstream',
      about: "The remote refused the push and the fetch that follows shows that origin/main was rewritten since main got it. Pull and push would merge the old versions back, and Force push would throw the rewrite away for everyone, so the question offers only Cancel and Rebase and push, the primary button that Enter picks: it replays the commits only main has on the new origin/main, as the pull does, then pushes. A rebase that stops on a conflict pushes nothing; Push is clicked again once it is finished. After the rebase main is ahead of origin/main, so the push is an ordinary one: if someone pushed again in between, the remote refuses it and Push asks again with fresh counts.",
      source: 'src/repo/behind_dialog.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.RewrittenDialog({ branch: 'main', upstream: 'origin/main', old: 3, ours: 1, push: true }),
        }),
    },
    {
      id: 'pulled-and-pushed',
      title: 'Header — pulled, then pushed',
      about: 'Pull and push says both steps in one notification. Force push says Force pushed main to origin/main. When the upstream moved again before Force push ran, the push fails and the notification stays until it is closed; pushing again asks with fresh counts.',
      source: 'src/repo/toolbar.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: `<div class="toasts">${C.Notification({ kind: 'success', message: Texts.pulledAndPushed('main', 'origin/main') })}</div>`,
        }),
    },
    {
      id: 'branch-dialog',
      title: 'Header — create a branch',
      about: 'Branch asks for a name, then creates the branch where HEAD is and checks it out. Create branch stays disabled while the name is empty, taken or refused by Git; Enter creates, Esc cancels.',
      source: 'src/repo/branch_dialog.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.BranchDialog({ head: `main (${history.commits[0].id})`, value: 'feature/toolbar' }),
        }),
    },
    {
      id: 'branch-menu',
      title: 'Right-click on a branch',
      about: "A right-click on a branch, in the left list or on its badge in the graph, opens its menu where the pointer is, without selecting its commit. Here feature/blame is not checked out, so it offers Check out, Pull, Push, Merge it into main (a submenu that picks how, next screen) or Rebase main onto it, Create branch here…, New worktree for feature/blame… and Delete…. Pull is fast-forward only, because Git can't merge into or rebase a branch that isn't checked out. The checked-out branch offers Pull with the header's pull mode, Push, Create branch here… and New worktree from main…. A remote branch offers Check out, Merge, Rebase, Create branch here…, New worktree for … and Delete from its remote. With a detached HEAD there is no Merge or Rebase. Folders have no menu, and a tag has its own; a badge that holds a branch and its upstream opens the menu of the local branch. Each action runs like the header buttons: one Git write at a time, then a notification; Pull and Push spin the header's button while they run. A double-click on a branch, in the left list or on its badge in the graph, checks it out straight away; it does nothing on the checked-out branch, on a tag, or while Git writes.",
      source: 'src/repo/branch_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.BranchMenu({ label: ref('feature/blame'), current: history.head, left: 92, top: 188, hot: Texts.checkOut('feature/blame') }),
        }),
    },
    {
      id: 'merge-modes',
      title: 'Merge a branch: pick how',
      about: "Merge feature/blame into main opens a submenu that picks how, each time: nothing is remembered. Fast-forward if possible does what Git does on its own: it moves main to feature/blame when main has no commit of its own, and adds a merge commit otherwise. Always a merge commit adds one even when main could fast-forward, so the branch stays visible in the graph. Fast-forward only moves main to feature/blame, or refuses and changes nothing. Squash into one commit makes one new commit on main with every change of feature/blame; its message is Squashed branch 'feature/blame', then the subject of each of its commits, oldest first, and feature/blame's own commits don't join main's history. Rebase, then fast-forward replays feature/blame's commits on top of main, as Rebase does, leaving out merges and commits main already has, then moves main to the last one, so main stays a straight line; feature/blame itself stays where it was. When main has no commit of its own, it simply fast-forwards. Every mode commits straight away with Git's usual message, which Edit message can change afterwards, and stashes the uncommitted changes in the way and brings them back, as Merge always did. A remote branch has the same submenu. While Git writes, Merge is disabled with the rest of the menu.",
      source: 'src/repo/branch_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.BranchMenu({ label: ref('feature/blame'), current: history.head, left: 92, top: 188, hot: Texts.merge('feature/blame', history.head), merge: 'merge-commit' }),
        }),
    },
    {
      id: 'flow-not-set-up',
      title: 'Flow: not set up yet',
      about: "Flow ▾ sits after Branch in the header. In a repository whose git config has no gitflow.branch.develop, it offers only Set up flow…. A repository already set up for git-flow, by SterneGit or by another tool, skips this: its gitflow keys are read as they are.",
      source: 'src/repo/toolbar.rs',
      render: () => flowScreen({ view: { ...history, refs: history.refs }, flow: { open: true }, overlays: C.FlowMenu({ set: false, ...flowMenuAt, hot: FlowTexts.setUp }) }),
    },
    {
      id: 'flow-set-up',
      title: 'Set up flow',
      about: "Set up flow is filled from the git-flow preset: Main is the default branch, Develop is develop, the tag prefix is v, and the kinds are Feature, Release and Hotfix with their usual bases and targets. develop doesn't exist here, so the dialog says it will be made from main and pushed to origin. Each kind row shows its prefix, where it starts and where it finishes; clicking one opens its fields. The git-flow kinds carry a lock: they can be changed, not removed. Set up flow writes gitflow.branch.*, gitflow.prefix.* and only the sternegit-flow.* keys that differ from the preset, makes develop, pushes it when main has an upstream, and says so in a notification.",
      source: 'src/repo/flow_dialog.rs',
      render: () => flowScreen({ view: { ...history, refs: history.refs }, overlays: C.FlowSettingsDialog({ setup: true, developExists: false, kinds: flowed.kinds }) }),
    },
    {
      id: 'flow-settings',
      title: 'Flow settings with a kind opened',
      about: "Flow settings is the same dialog once a flow exists. Here Hotfix is open: it starts from main and finishes into main, then develop, each with its merge mode, the default for this kind's finishes. Its develop target goes into the open release branch instead when there is one. Tag when it finishes uses the tag prefix and the branch suffix. Add kind makes a kind of your own, such as Support, which starts from a tag and has no target, so it has Start and no Finish; Remove only removes kinds you added. Until Start and Finish are built, the Flow menu of a repository with a flow holds only Flow settings….",
      source: 'src/repo/flow_dialog.rs',
      render: () => flowScreen({ overlays: C.FlowSettingsDialog({ kinds: [...flowed.kinds, flowed.support], open: 'hotfix' }) }),
    },
    {
      id: 'flow-menu',
      title: 'Flow menu',
      about: "With a flow, Flow ▾ offers Start…, Finish for the checked-out branch when it is a flow branch with a target, and Flow settings…. Here feature/login-page is checked out, so Finish feature feature/login-page… is offered; on develop, the item says the checked-out branch has no finish and is disabled.",
      source: 'src/repo/toolbar.rs',
      render: () => flowScreen({ view: flowed.onFeature, flow: { open: true }, overlays: C.FlowMenu({ head: 'feature/login-page', kinds: flowed.kinds, ...flowMenuAt, hot: FlowTexts.finish('Feature', 'feature/login-page') }) }),
    },
    {
      id: 'flow-start',
      title: 'Start a feature',
      about: "Start… asks for the kind and the name after the prefix, which shows in the field. From is set by the kind, so it can't be changed here. The dialog fetches origin as it opens and stays usable meanwhile; origin/develop turned out to have two commits develop lacks, so Update develop first is ticked: it fast-forwards develop before branching. The name is checked as the New branch dialog checks it. Start feature creates feature/login-page from develop and checks it out.",
      source: 'src/repo/flow_start_dialog.rs',
      render: () => flowScreen({ overlays: C.FlowStartDialog({ kinds: flowed.kinds, name: 'login-page', behind: flowed.behind }) }),
    },
    {
      id: 'flow-start-fetching',
      title: 'Start a release while fetching',
      about: 'While the fetch runs, the nodding tern sits beside Starts from. The name can be typed meanwhile, and Start release works at once; Update develop first shows up only once the fetch says develop is behind.',
      source: 'src/repo/flow_start_dialog.rs',
      render: () => flowScreen({ overlays: C.FlowStartDialog({ kinds: flowed.kinds, kind: 'release', name: '0.3.0', fetching: true }) }),
    },
    {
      id: 'flow-branch-menu-base',
      title: 'Right-click on develop',
      about: "A branch that some kind starts from offers Start … from it at the top of its BranchMenu, one item per kind. They open the Start dialog with the kind set.",
      source: 'src/repo/branch_menu.rs',
      render: () =>
        flowScreen({
          overlays: C.BranchMenu({ label: flowRef('develop'), current: 'develop', left: 150, top: 158, hot: FlowTexts.startKind('Feature', 'develop'), flow: [FlowTexts.startKind('Feature', 'develop'), FlowTexts.startKind('Release', 'develop')] }),
        }),
    },
    {
      id: 'flow-branch-menu-finish',
      title: 'Right-click on a feature branch',
      about: 'A flow branch with a target offers Finish at the top of its BranchMenu, checked out or not: the finish checks out each target in turn.',
      source: 'src/repo/branch_menu.rs',
      render: () =>
        flowScreen({
          overlays: C.BranchMenu({ label: flowRef('feature/blame'), current: 'develop', left: 150, top: 222, hot: FlowTexts.finish('Feature', 'feature/blame'), flow: [FlowTexts.finish('Feature', 'feature/blame')] }),
        }),
    },
    {
      id: 'flow-finish-feature',
      title: 'Finish a feature',
      about: "Finish lists its steps. A feature has one: merge into develop, with the kind's merge mode, which can be changed for this finish only. Delete feature/blame here and on origin, and Push develop, are ticked as they were last left for features. Uncommitted changes are set aside and brought back afterwards, as Merge does. When it is done, develop is checked out. Delete keeps the branch, and the notification says Kept feature/blame: it has commits that are in neither develop nor on a remote., when commits on it were neither merged by the finish nor pushed, such as commits made after its pull request was opened. No hosting account covers this remote, so there is no pull request choice.",
      source: 'src/repo/flow_finish_dialog.rs',
      render: () => flowScreen({ overlays: C.FlowFinishDialog({ branch: 'feature/blame', kind: 'Feature', targets: flowed.kinds[0].into }) }),
    },
    {
      id: 'flow-finish-release',
      title: 'Finish a release',
      about: "A release merges into main, then tags main's new tip, then merges into develop. The tag is the tag prefix and the branch suffix, v0.3.0, annotated with Release 0.3.0; both can be edited. With a GitHub account for origin, Merge here and Open a pull request into main are offered on top; Merge here is picked.",
      source: 'src/repo/flow_finish_dialog.rs',
      render: () => flowScreen({ overlays: C.FlowFinishDialog({ branch: 'release/0.3.0', kind: 'Release', targets: releaseTargets, tag: 'v0.3.0', message: 'Release 0.3.0', pull: true }) }),
    },
    {
      id: 'flow-finish-release-pull',
      title: 'Finish a release with a pull request',
      about: "Open a pull request into main replaces the first merge with Push and open pull request, which opens the Create pull request form with main as its target; it pushes the branch when it creates the pull request. Once the pull request exists, the rest of the plan, with the tag, the merge into develop, Push and Delete as set here, is kept in the repository's git config under sternegit-flow-pending until the pull request is merged.",
      source: 'src/repo/pulls/create.rs',
      render: () => flowScreen({ overlays: C.FlowFinishDialog({ branch: 'release/0.3.0', kind: 'Release', targets: releaseTargets, tag: 'v0.3.0', message: 'Release 0.3.0', pull: true, via: 'pull' }) }),
    },
    {
      id: 'flow-finish-hotfix',
      title: 'Finish a hotfix while a release is open',
      about: "A hotfix goes into main and is tagged, then into develop, unless one release branch is open: then its second merge goes into that release, which brings it to develop when it finishes. The step says so and Into develop instead switches it back.",
      source: 'src/repo/flow_finish_dialog.rs',
      render: () =>
        flowScreen({
          overlays: C.FlowFinishDialog({ branch: 'hotfix/0.2.1', kind: 'Hotfix', targets: hotfixTargets, tag: 'v0.2.1', message: 'Hotfix 0.2.1', note: FlowTexts.openRelease('release/0.3.0', 'develop') }),
        }),
    },
    {
      id: 'flow-finish-conflict',
      title: 'Finish stopped on a conflict',
      about: "The finish's plan is saved in the git dir before its first step. Here release/0.3.0 went into main and was tagged, then the merge into develop stopped on a conflict. The operation bar says which finish and which step; resolving and pressing Commit merge carries on with the steps left, Delete and Push. A notification says the same and names the steps left. Abort merge stops the finish and keeps the steps already done. Only the finish's own merge does this: another merge, cherry-pick or revert waiting while a plan is saved gets the plain operation bar, and continuing or aborting it leaves the plan as it was. Opening the repository with a saved plan and nothing underway offers to finish the rest or drop it.",
      source: 'src/repo/operation_bar.rs',
      render: () => flowScreen({ operation: flowed.finishing, conflicts: rebaseChanges.conflicted.length }),
    },
    {
      id: 'flow-finish-left',
      title: 'A stopped finish with no merge underway',
      about: "When a finish's plan is saved but no merge waits, because the merge was aborted or committed in a terminal or SterneGit was closed, a bar under the header names the finish and the steps left, the stopped merge first. Finish the rest runs them from that merge: a merge already committed by hand is up to date and passes. Drop it forgets the plan, keeps what was done and brings back the changes set aside.",
      source: 'src/repo/operation_bar.rs',
      render: () =>
        C.SterneGit({
          topBar: C.TopBar({ repository: history.name, head: 'release/0.3.0' }),
          tabStrip: tabStrip(),
          body: C.RepoView({
            toolbar: C.RepoToolbar({ flow: { open: false } }),
            operation: C.FinishLeftBar({ branch: 'hotfix/0.2.1', left: ['merge hotfix/0.2.1 into release/0.3.0', 'push main, release/0.3.0, v0.2.1', 'delete hotfix/0.2.1'] }),
            left: C.RefsList({ refs: flowed.history.refs, selectedRow: null, collapsed: [] }),
            middle: C.HistoryList({ history: flowed.history, selectedRow: null }),
            right: C.Hint({ message: Texts.selectCommit }),
            status: C.RepoStatusBar({ summary: historySummary(flowed.history) }),
          }),
        }),
    },
    {
      id: 'flow-pull-merged',
      title: 'Release pull request merged',
      about: "After each fetch, SterneGit asks the connector about the pull requests a finish waits for, so a squash or rebase merge on the server counts too. Pull request #42 was merged into main, so release/0.3.0's row shows #42 in magenta with the merge icon, and its BranchMenu offers the rest at the top: update main to the server's, tag it v0.3.0, merge into develop, push and delete. A pull request closed without merging drops the saved plan.",
      source: 'src/repo/branch_menu.rs',
      render: () =>
        flowScreen({
          view: flowed.merged,
          overlays: C.BranchMenu({ label: flowRef('release/0.3.0', flowed.merged), current: 'develop', left: 196, top: 446, hot: FlowTexts.finishRest('release/0.3.0', 'tag v0.3.0, merge release/0.3.0 into develop, delete release/0.3.0'), flow: [FlowTexts.finishRest('release/0.3.0', 'tag v0.3.0, merge release/0.3.0 into develop, delete release/0.3.0')] }),
        }),
    },
    {
      id: 'branch-from-ref',
      title: 'Create a branch from another ref',
      about: 'Create branch here… opens the same dialog as the header’s Branch, but the new branch starts at the ref that was right-clicked. It is checked out right away; uncommitted changes come along unless they clash with it, and then Git refuses and says why.',
      source: 'src/repo/branch_dialog.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.BranchDialog({ from: `feature/blame (${history.commits[ref('feature/blame').row].id})`, value: 'fix/blame-tabs' }),
        }),
    },
    {
      id: 'delete-branch',
      title: 'Delete a branch',
      about: 'Delete… always asks first. The question counts the commits that no other branch or tag holds and says they are lost; when there are none it says nothing is lost. Delete then removes the branch, merged or not. A remote branch is deleted on its remote, after a question that says everyone who uses it loses it.',
      source: 'src/repo/branch_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.DeleteBranchDialog({ label: ref('feature/blame'), only: 1 }),
        }),
    },
    {
      id: 'tag-menu',
      title: 'Right-click on a tag',
      about: "A right-click on a tag in the left list opens its menu where the pointer is, without selecting its commit. Check out v0.2.0 checks out the tag's commit with HEAD detached, as Check out this commit does. Push v0.2.0 to origin sends the tag to the push remote, since the header's Push sends branches only. Create branch here… starts a branch at the tag. Copy name copies the tag's name, with a notification. Delete v0.2.0… deletes the tag here, and Delete v0.2.0 from origin… deletes it on origin; both ask first. Without a remote, Push and Delete from origin are left out. Every item but Copy name is disabled while Git writes, and Check out and Create branch here… also while a rebase, a merge, a cherry-pick or a revert waits. A double-click on a tag does nothing.",
      source: 'src/repo/tag_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.TagMenu({ label: ref('v0.2.0'), remote: 'origin', left: 70, top: 612, hot: Texts.pushTagTo('v0.2.0', 'origin') }),
        }),
    },
    {
      id: 'tag-menu-badge',
      title: 'Right-click on a tag badge',
      about: "The same menu opens from the tag's badge in the graph; a right-click elsewhere on the row still opens the commit's menu. A tag hidden behind +n has no badge to right-click; its row in the left list has the menu.",
      source: 'src/repo/history_list.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.TagMenu({ label: ref('v0.2.0'), remote: 'origin', left: 450, top: 335, hot: Texts.pushTagTo('v0.2.0', 'origin') }),
        }),
    },
    {
      id: 'tag-pushed',
      title: 'Tag pushed',
      about: "Push spins the header's Push button while it runs, then says what happened: Pushed v0.2.0 to origin, or origin already has v0.2.0 when it was there already. When origin has a different v0.2.0, Git refuses to replace it and the error says to delete it from origin first.",
      source: 'src/repo/operation.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: `<div class="toasts">${C.Notification({ kind: 'success', message: Texts.tagPushedTo('v0.2.0', 'origin') })}</div>`,
        }),
    },
    {
      id: 'delete-tag',
      title: 'Delete a tag',
      about: "Delete v0.2.0… asks first, like a branch: it counts the commits that no branch or other tag holds and says they are lost, or that nothing is lost. Fetching brings back the tags a remote has, so when the repository has a remote the question says so and points to Delete from origin. Delete then runs git tag --delete and says Deleted tag v0.2.0.",
      source: 'src/repo/tag_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.DeleteTagDialog({ label: ref('v0.2.0'), remote: 'origin' }),
        }),
    },
    {
      id: 'delete-tag-remote',
      title: 'Delete a tag from its remote',
      about: "Delete v0.2.0 from origin… asks first, since everyone who uses origin loses the tag. Delete then runs git push origin --delete refs/tags/v0.2.0 and says Deleted v0.2.0 from origin. The tag stays here, so a later Push v0.2.0 to origin sends it back.",
      source: 'src/repo/tag_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.DeleteTagDialog({ label: ref('v0.2.0'), remote: 'origin', there: true }),
        }),
    },
    {
      id: 'refs-picked',
      title: 'Several branches picked',
      about: "In the left pane, Ctrl+click (Cmd+click on macOS) adds a branch, a remote branch, a tag or a stash to the pick or takes it out, and Shift+click picks every row from the last one clicked to this one, as the rows show, skipping folded folders; Ctrl+Shift+click adds that run. A pick stays inside one section: Ctrl or Shift on a row of another section starts a new pick there with that row alone. Folders and section headers never join a pick. The left pane highlights exactly the picked rows, so a branch that shares its commit with a picked branch stays unlit. The graph picks every picked ref's commit, so the right pane shows the picked commits as when they are Ctrl+clicked in the graph, and the status bar counts the commits; when every picked ref is on one commit, that commit is selected alone. A plain click goes back to one ref. Clicking a commit in the graph drops the ref pick and lights the refs on the picked commits again. Here feature/blame, feature/diff-view and topic/tabs were Ctrl+clicked.",
      source: 'src/repo/refs_list.rs',
      render: () => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: refsPicked(pickedBranches) }),
    },
    {
      id: 'refs-menu',
      title: 'Right-click on picked branches',
      about: "A right-click on a picked row opens a menu that acts on every picked ref; a right-click on a row outside the pick opens that row's own menu and leaves the pick as it is, as for commits. Push 3 branches pushes each branch to its upstream, one after the other; a branch with no upstream goes to the push remote and gets it as its upstream, as Push does for one branch. A branch that is behind its upstream is left out and the notification says so, without the Pull and push question. Delete 3 branches… asks first. The checked-out branch and branches checked out in another worktree can't be deleted: when the pick holds main, the item counts the others, Delete 2 branches…, and is left out when none is left. Check out, Merge, Rebase, pull requests and worktrees need one branch, so they are left out. Like every write, the items are disabled while Git writes; Push spins the header's Push button.",
      source: 'src/repo/branch_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: refsPicked(pickedBranches),
          overlays: C.PickedRefsMenu({ labels: pickedBranches.map(ref), left: 92, top: 196, hot: Texts.pushBranches(3) }),
        }),
    },
    {
      id: 'delete-branches',
      title: 'Delete several branches',
      about: "Delete 3 branches… asks once for all of them. The question counts the commits that no branch or tag outside the pick holds, since deleting them all loses those, or says nothing is lost. When the pick holds the checked-out branch, the question says it stays. Delete then runs one git branch -D for all of them and says Deleted 3 branches. Remote branches are deleted from their remote with one git push --delete per remote, after a question that says everyone who uses it loses them; tags with one git tag --delete, and from their remote with one push; stashes one by one, newest number first, so the numbers of the others don't shift.",
      source: 'src/repo/branch_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: refsPicked(pickedBranches),
          overlays: C.DeleteBranchesDialog({ labels: pickedBranches.map(ref), only: 2 }),
        }),
    },
    {
      id: 'remotes-menu-picked',
      title: 'Right-click on picked remote branches',
      about: "Picked remote branches offer only Delete 2 branches from origin…; when they come from several remotes it says from their remotes…. Each remote gets one git push --delete. Local branches with the same names stay.",
      source: 'src/repo/branch_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: refsPicked(pickedRemotes),
          overlays: C.PickedRefsMenu({ labels: pickedRemotes.map(ref), left: 110, top: 448, hot: Texts.deleteRemoteBranches(2, 'origin') }),
        }),
    },
    {
      id: 'tags-menu-picked',
      title: 'Right-click on picked tags',
      about: "Picked tags offer Push 2 tags to origin, one git push for both, then Delete 2 tags… here and Delete 2 tags from origin…, each after one question. Without a remote only Delete is left. Push says which tags origin already had and refuses, like one tag, when origin has a different tag of the same name.",
      source: 'src/repo/tag_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: refsPicked(pickedTags),
          overlays: C.PickedRefsMenu({ labels: pickedTags.map(ref), remote: 'origin', left: 70, top: 590, hot: Texts.pushTags(2, 'origin') }),
        }),
    },
    {
      id: 'stashes-menu-picked',
      title: 'Right-click on picked stashes',
      about: "Stashes can be picked the same way. Stashes never join a commit pick, so the graph keeps the stash clicked last, with its changes in the right pane. The menu offers only Delete 2 stashes…, which asks once and says their changes are lost.",
      source: 'src/repo/stash_menu.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: stashesPicked(),
          overlays: C.PickedRefsMenu({ labels: stashed.history.stashes.map((stash) => ({ ...stash, kind: 'stash' })), left: 120, top: 590, hot: Texts.deleteStashes(2) }),
        }),
    },
    {
      id: 'merged',
      title: 'Branch merged',
      about: "Check out, Merge, Rebase and Delete say what they did in a notification. A merge says what its mode did: Fast-forwarded main to feature/blame, Merged feature/blame into main, Squashed feature/blame into one commit on main, or Rebased 1 commit of feature/blame onto main; when there was nothing to bring in, whatever the mode, main already has every commit of feature/blame; and when Squash or Rebase, then fast-forward finds that main already has the changes of every commit, main already has the changes of feature/blame, so nothing was added. A merge or a rebase that stops on a conflict shows the OperationBar instead, until it is finished or aborted.",
      source: 'src/repo/operation.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: notice('success', Texts.mergedInto('feature/blame', history.head)),
        }),
    },
    {
      id: 'merge-squashed',
      title: 'Branch squashed',
      about: "Squash into one commit says Squashed feature/blame into one commit on main. The new commit names you as author and committer, now; its message is Squashed branch 'feature/blame', a blank line, then one line per commit of feature/blame that main didn't have, oldest first and merges left out, such as * Parse git diff output into hunks. feature/blame keeps its commits, so Delete… still counts them as lost: Git can't tell that main has their changes.",
      source: 'src/repo/operation.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: notice('success', Texts.squashedInto('feature/blame', history.head)),
        }),
    },
    {
      id: 'merge-ff-refused',
      title: "Fast-forward only can't",
      about: "Fast-forward only refuses when main has commits of its own: Git would need a merge commit or a rebase to bring feature/blame in. Nothing changes, and the error says to pick another mode. The other modes never refuse for this reason.",
      source: 'src/repo/operation.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: notice('error', Texts.cantFastForward(history.head, 'feature/blame'), `Couldn't merge feature/blame into ${history.head}`),
        }),
    },
    {
      id: 'squash-stopped',
      title: 'Squash stopped on a conflict',
      about: "A squash that conflicts stops like a merge: the OperationBar says Squashing feature/blame into main, the conflicted files open in the MergeEditor with feature/blame as the incoming side, and the commit form stays hidden. Commit squash commits the resolved changes as the one squash commit, with the same message as when nothing conflicts. Abort squash puts main and the working files back as they were, and brings back the uncommitted changes that were stashed.",
      source: 'src/repo/operation_bar.rs',
      render: () => mergeStopped(squash, 'feature/blame'),
    },
    {
      id: 'rebase-ff-stopped',
      title: 'Rebase, then fast-forward stopped',
      about: "Rebase, then fast-forward stops on the first commit of feature/blame that conflicts, as Rebase does: the OperationBar says Rebasing feature/blame onto main, which commit stopped and, with more than one, Commit 2 of 3. Continue commits the resolved changes with that commit's message and author, then replays the rest; when the last one is in, main is where the replayed commits end and a notification says Rebased 1 commit of feature/blame onto main. Abort rebase puts main back where it was and brings back the stashed changes. Unlike Rebase in the menu, main stays checked out throughout, so the head pill keeps reading main.",
      source: 'src/repo/operation_bar.rs',
      render: () => mergeStopped(rebaseFastForward, `${rebaseFastForward.commit.id} (${rebaseFastForward.commit.subject})`),
    },
    {
      id: 'checked-out-stash-kept',
      title: 'Checked out, changes left in the stash',
      about: "When uncommitted changes are in the way of a check-out, SterneGit stashes them, switches and pops the stash, so what was staged stays staged. When they conflict with the branch or don't apply on it, the check-out still happens, the stash keeps them and a warning says so until it is closed.",
      source: 'src/git/branch.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: `<div class="toasts">${C.Notification({ kind: 'warning', title: 'Switched to main', message: 'Your uncommitted changes conflict with main: resolve the conflicted files. The stash keeps a copy of them.' })}</div>`,
        }),
    },
    {
      id: 'rebase-stopped',
      title: 'Rebase stopped on a conflict',
      about: "Rebase in a branch's menu and Pull in Rebase mode go through on their own: uncommitted changes in the way are stashed first and brought back at the end, and a commit whose changes are already upstream is left out. SterneGit stops only when a commit conflicts. The OperationBar under the header then says what is being rebased, which commit stopped and how many files conflict. The uncommitted changes get selected, the conflicted files get their own section at the top of the list, and the first one opens with the whole window, because three views of the code need the width; ⤡ shows the panes again and ‹ › step through the conflicted files. The head pill reads rebasing main while Git replays the commits on a detached HEAD. Pull, Push, Stash and Pop wait, and the commit form is hidden, because Continue commits each step with its own message. A conflicted text file opens in the MergeEditor: the current version (what the branch already has: during a rebase, origin/main and the commits replayed so far) and the incoming version (the commit being replayed) side by side on top, each conflict under a row with its two Accept checkboxes, and below them the result, the file as it will be saved, still holding the conflict markers. ↑ and ↓ step through the conflicts and scroll the three together.",
      source: 'src/repo/operation_bar.rs',
      render: () =>
        rebaseView({
          middle: C.FileDiffPanel({ diff: statusConflicts, expanded: true, filePosition: [1, 2] }),
          changes: rebaseChanges,
          open: { side: 'conflicted', path: statusConflicts.change.path },
          conflicts: rebaseChanges.conflicted.length,
          expanded: true,
        }),
    },
    {
      id: 'find-in-conflict',
      title: 'Find in a conflicted file',
      about: 'Ctrl+F in the MergeEditor puts the find bar under the conflict bar. It searches the current and the incoming versions at the top and the result below, in that order, and counts them together. A result in the versions is tinted like in any comparison; in the result, which is an editor, the current one is framed and selected, so typing replaces it. The result is searched again after every edit, so a name being renamed by hand can be followed until none is left.',
      source: 'src/repo/merge_editor.rs',
      render: () =>
        rebaseView({
          middle: C.FileDiffPanel({ diff: statusConflicts, expanded: true, filePosition: [1, 2], find: { query: 'Renamed', total: 2, reached: 2, current: { area: 'result', line: 37 } } }),
          changes: rebaseChanges,
          open: { side: 'conflicted', path: statusConflicts.change.path },
          conflicts: rebaseChanges.conflicted.length,
          expanded: true,
        }),
    },
    {
      id: 'conflict-chosen',
      title: 'Conflicts resolved in the result',
      about: 'The same file, scrolled to its second conflict with ↓. Ticking Accept current, Accept incoming or both puts those lines in the result in place of the markers; unticking takes them out again. The result is an ordinary editor: here the incoming change was ticked for the second conflict, then two of its lines were edited by hand to keep the current String path, so they turn yellow and that conflict’s checkboxes are disabled. The result counts the conflicts left, and Mark resolved becomes primary once no markers are left, ticked or typed away. Mark resolved writes the result, stages it and opens the next conflicted file; until then nothing is written. Start over puts the markers back.',
      source: 'src/repo/merge_editor.rs',
      render: () =>
        rebaseView({
          middle: C.FileDiffPanel({ diff: statusMerged, expanded: true, filePosition: [1, 2] }),
          changes: rebaseChanges,
          open: { side: 'conflicted', path: statusConflicts.change.path },
          conflicts: rebaseChanges.conflicted.length,
          expanded: true,
        }),
    },
    {
      id: 'rebase-ready',
      title: 'Rebase ready to continue',
      about: "After the last Mark resolved the middle pane goes back to the graph. The replayed commit sits on origin/main, main still points at the old commits, and the uncommitted changes hold the resolved commit. The bar says no conflicts are left and Continue is ready: it commits them with the stopped commit's message and replays the rest, leaving out a commit the resolution emptied. The next conflict stops the same way. When every commit is replayed, main moves to the result, the bar goes away and a notification says Rebased main onto origin/main. Abort rebase puts main back where it was without asking, and brings back the stashed changes.",
      source: 'src/repo/operation_bar.rs',
      render: () =>
        rebaseView({
          middle: C.HistoryList({ history: rebasing, selectedRow: null, changes: rebaseResolved, wipSelected: true }),
          changes: rebaseResolved,
          conflicts: 0,
        }),
    },
    {
      id: 'merge-picture-conflict',
      title: 'Merge stopped on a picture',
      about: "The same bar serves a merge that stops, from a branch's menu or from Pull in Fast-forward if possible mode: Abort merge, and Commit merge, which commits with Git's usual message. A conflicted file that isn't text has no markers to choose between, so its comparison shows the current version as Before and the incoming one as After, side by side, with the comparison modes of its kind. Keep current or Keep incoming stages that version as it is.",
      source: 'src/repo/file_diff_panel.rs',
      render: () =>
        C.SterneGit({
          topBar: C.TopBar({ repository: starfall.name, head: starfall.head }),
          tabStrip: C.TabStrip({ tabs: gameTabs, active: gameTabs.length - 1 }),
          body: C.RepoView({
            toolbar: C.RepoToolbar({ unavailable: busyDuringOperation }),
            operation: C.OperationBar({ operation: starfallMerge, conflicts: starfallConflicts.conflicted.length }),
            left: false,
            middle: C.FileDiffPanel({ diff: slimeConflict, mode: 'split' }),
            right: C.ChangesList({ changes: starfallConflicts, open: { side: 'conflicted', path: slimeConflict.change.path }, operation: starfallMerge }),
            status: C.RepoStatusBar({ summary: historySummary(starfall) }),
          }),
        }),
    },
    {
      id: 'menu',
      title: 'View menu open',
      about: 'On Windows and Linux SterneGit draws its own menu bar in the top bar; on macOS the same menus go to the system menu bar. Zoom In, Zoom Out and Reset Zoom step the zoom of the whole window, like Ctrl + mouse wheel.',
      source: 'src/app/mod.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar({ openMenu: 'View' }),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.Menu({ items: Menus.View, left: 114, top: 32, hot: 'Fetch All Remotes' }),
        }),
    },
    {
      id: 'fetching',
      title: 'Copy hash and fetch',
      about: 'Copy hash shows a notification. A fetch runs in the background every five minutes, when the window comes back, when the network comes back (a new address settles, or the computer wakes), when a remote is added or its URL changes, and when an account that serves the remote signs in or is chosen for its owner; the status bar shows it.',
      source: 'src/repo/status_bar.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected({ fetching: true }),
          overlays: `<div class="toasts">${C.Notification({ message: 'Commit hash copied' })}</div>`,
        }),
    },
    {
      id: 'about',
      title: 'About dialog',
      about: 'About → About SterneGit opens an alert dialog with the version.',
      source: 'src/app/window.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.AlertDialog({ title: 'SterneGit 0.1.0', description: Texts.aboutDescription }),
        }),
    },
    {
      id: 'update-ready',
      title: 'An update is ready',
      about: "A copy from a SterneGit release looks for a new release when it starts and every six hours. With Update automatically on, it downloads the setup (installed copies) or the portable zip (portable copies) in the background, checks its SHA-256 and says nothing until it is ready. Then Restart to update appears at the right of the top bar: it installs the new version silently, closes every SterneGit window and reopens this one with its tabs. Quitting installs it too, once the last SterneGit window closes. What's new opens the release page on GitHub.",
      source: 'src/app/top_bar.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar({ update: { state: 'ready', version: '0.2.0' } }),
          tabStrip: tabStrip(),
          body: commitSelected(),
        }),
    },
    {
      id: 'update-available',
      title: 'A release is out, Update automatically off',
      about: 'With Update automatically off in Settings → Updates, SterneGit downloads nothing on its own: the top bar offers Update to 0.2.0 instead. Clicking it downloads the release (the button spins meanwhile), then Restart to update replaces it. A portable copy in a folder it cannot write to shows SterneGit 0.2.0 is out, which opens the release page.',
      source: 'src/app/top_bar.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar({ update: { state: 'available', version: '0.2.0' } }),
          tabStrip: tabStrip(),
          body: commitSelected(),
        }),
    },
    {
      id: 'about-menu',
      title: 'About menu',
      about: 'About → Check for Updates… looks for a new release at once and says what it found in a notification. In a copy built on this computer it says the copy never updates itself.',
      source: 'src/app/mod.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar({ openMenu: 'About' }),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: C.Menu({ items: Menus.About, left: 158, top: 32, hot: 'Check for Updates…' }),
        }),
    },
    {
      id: 'check-up-to-date',
      title: 'Check for Updates: up to date',
      about: 'When the running version is the latest release.',
      source: 'src/app/window.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: `<div class="toasts">${C.Notification({ kind: 'success', message: HostTexts.upToDateToast('0.1.0') })}</div>`,
        }),
    },
    {
      id: 'check-found',
      title: 'Check for Updates: a release is out',
      about: "With Update automatically on, the release starts downloading and the notification says Restart to update will appear. With it off, the notification has an Update button instead. When the check fails, an error notification gives curl's reason.",
      source: 'src/app/window.rs',
      render: () =>
        C.SterneGit({
          topBar: topBar(),
          tabStrip: tabStrip(),
          body: commitSelected(),
          overlays: `<div class="toasts">${C.Notification({ kind: 'info', title: HostTexts.foundTitle('0.2.0'), message: HostTexts.foundDownloading })}${C.Notification({ kind: 'info', title: HostTexts.foundTitle('0.2.0'), message: HostTexts.foundManual, action: C.Button({ label: HostTexts.update, icon: 'download', size: 'sm', variant: 'update' }) })}</div>`,
        }),
    },
    ...(() => {
      const { accounts, serverKeys, connectors, gitlabUpdate, owners, repositories } = Sample.hosting;
      const [personal, work, enterprise] = accounts;
      const settingsTabs = [...tabs, { name: HostTexts.settings, icon: 'settings' }];
      const settings = (page, content, overlays = '', zoom = 100, update, light = false) =>
        C.SterneGit({
          topBar: C.TopBar(update ? { update: { state: 'ready', version: update } } : {}),
          tabStrip: C.TabStrip({ tabs: settingsTabs, active: settingsTabs.length - 1 }),
          body: C.SettingsTab({ page, content, nav: { accounts: accounts.length, waiting: 1, readersWaiting: 1, zoom, update } }),
          overlays,
          zoom,
          light,
        });
      const accountsPage = () => C.AccountsPage({ accounts });
      const personalPage = (account = personal) => C.AccountPage({ account, keys: serverKeys.filter((key) => account.key || !key.sternegit) });
      const overHistory = (overlays) => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: commitSelected(), overlays });
      const withoutRemotes = {
        ...history,
        refs: history.refs.filter((label) => label.kind !== 'remote'),
        commits: history.commits.map((commit) => (commit.refs ? { ...commit, refs: commit.refs.filter(([, kind]) => kind !== 'remote') } : commit)),
      };
      const pair = [personal, work];
      const choiceBar = (open) => C.AccountChoiceBar({ host: 'github.com', owner: 'sternegit-org', accounts: pair, chosen: 'alex-martin', open });
      const azureOffer = {
        choice: 'Azure DevOps — dev.azure.com',
        field: { label: 'Organization address', value: 'https://dev.azure.com/starfall', example: 'https://dev.azure.com/contoso' },
        methods: ['device', 'token'],
        host: 'dev.azure.com',
        page: 'microsoft.com/devicelogin',
        scopes: 'Code (Read, write, & manage) and Project and Team (Read)',
        token: '••••••••••••••••••••••••••••••••••••••••••••••••••••',
      };
      return [
        {
          id: 'app-file-menu',
          title: 'File menu open',
          about: 'File gains Clone Repository… (Ctrl+Shift+O), New Repository… (Ctrl+N) and Settings… (Ctrl+,). Settings… opens the Settings tab, or switches to it when it is already open.',
          source: 'src/app/mod.rs',
          render: () =>
            C.SterneGit({
              topBar: topBar({ openMenu: 'File' }),
              tabStrip: tabStrip(),
              body: commitSelected(),
              overlays: C.Menu({ items: Menus.File, left: 26, top: 32, hot: 'Clone Repository…' }),
            }),
        },
        {
          id: 'settings-accounts',
          title: 'Settings — accounts',
          about: "Settings is a tab after the repository tabs, with a gear; it isn't saved with the open tabs, and Ctrl+W closes it like any tab. Its left column picks a page. Accounts lists every account SterneGit knows, with its service, its server and how it signed in. An account whose token the server refused says so in red and offers Sign in again; nothing is asked until then, so a refused token never interrupts a fetch. Click an account to open its page. The yellow badge on Connectors counts connectors waiting for approval.",
          source: 'src/accounts/book.rs',
          render: () => settings('accounts', accountsPage()),
        },
        {
          id: 'settings-account',
          title: "Settings — an account's page",
          about: "How the account signed in, its scopes and where its token is kept; its SSH key and every key the server lists for it, read when the page opens; and the remote owners SterneGit remembers for it. Sign in again replaces the token after checking who it belongs to: a token of another user is refused. Forget drops a remembered owner, so SterneGit asks again the next time two accounts fit.",
          source: 'src/accounts/account.rs',
          render: () => settings('accounts', personalPage()),
        },
        {
          id: 'add-account',
          title: 'Add an account',
          about: "Add account… asks which service, among every started connector's services, then how to sign in. The connector's manifest lists the methods each service offers: GitHub Enterprise Server asks for its address first and has no browser sign-in. Choosing a method moves to its step in the same dialog; Esc or Cancel closes it.",
          source: 'src/accounts/account.rs',
          render: () => settings('accounts', accountsPage(), C.SignInDialog({ step: 'choose', hot: 'device' })),
        },
        {
          id: 'add-account-azure-devops',
          title: 'Add an Azure DevOps account',
          about: "Azure DevOps accounts belong to one organization: the dialog asks for the organization's address, labelled and filled in as the manifest's field says, and the account claims only the remotes under it, by HTTPS or SSH. A second organization is a second account, even for the same person. Azure DevOps Server asks for a collection address the same way and offers only a pasted token. There is no Credential Manager choice: its Azure DevOps token lasts an hour and SterneGit can't renew it.",
          source: 'src/hosting/sign_in.rs',
          render: () => settings('accounts', accountsPage(), C.SignInDialog({ step: 'choose', service: 'Azure DevOps', hot: 'token', offer: azureOffer })),
        },
        {
          id: 'sign-in-browser-azure-devops',
          title: 'Sign in to Azure DevOps with the browser',
          about: "The device flow of Microsoft Entra ID, run from the manifest like GitHub's: SterneGit opens microsoft.com/devicelogin, and the user signs in with the work account that reaches the organization. Tokens last about an hour and SterneGit renews them as it does GitHub's. Personal Microsoft accounts can't sign in this way; they paste a token.",
          source: 'src/hosting/sign_in.rs',
          render: () => settings('accounts', accountsPage(), C.SignInDialog({ step: 'device', service: 'Azure DevOps', offer: azureOffer })),
        },
        {
          id: 'sign-in-token-azure-devops',
          title: 'Sign in to Azure DevOps with a token',
          about: "Create a token on Azure DevOps opens the organization's Personal access tokens page. Azure DevOps can't tick scopes from a link, so the dialog names them, from the manifest. The token is sent as Basic with an empty user, to the organization's address only.",
          source: 'src/hosting/sign_in.rs',
          render: () => settings('accounts', accountsPage(), C.SignInDialog({ step: 'token', service: 'Azure DevOps', offer: azureOffer })),
        },
        {
          id: 'sign-in-browser',
          title: 'Sign in with the browser',
          about: "GitHub's device flow: SterneGit asks GitHub for a code, opens github.com/login/device in the browser and asks again every few seconds inside the dialog, slower when GitHub says so, until the user approves. The token is checked with account.who_am_i and stored only then; the dialog closes and a notification says Signed in to GitHub as alex-martin. Cancel or Esc stops asking. It needs the client ID of SterneGit's OAuth App in GitHub's manifest.",
          source: 'src/accounts/account.rs',
          render: () => settings('accounts', accountsPage(), C.SignInDialog({ step: 'device' })),
        },
        {
          id: 'sign-in-expired',
          title: 'Sign in with the browser — code expired',
          about: "A code lasts 15 minutes. Get a new code starts over. When the user declines on GitHub, the dialog says GitHub says you declined, with Try again.",
          source: 'src/accounts/account.rs',
          render: () => settings('accounts', accountsPage(), C.SignInDialog({ step: 'expired' })),
        },
        {
          id: 'sign-in-token',
          title: 'Sign in with a pasted token',
          about: "Create a token on GitHub opens the manifest's create_url, with the scopes SterneGit needs already ticked. Sign in checks the token with account.who_am_i before saving it; a refused token says so under the field, and Sign in waits for the field to change. A token missing write:public_key signs in, and the Signed in notification adds that SSH keys won't work with it. The field never shows the token once pasted.",
          source: 'src/accounts/account.rs',
          render: () => settings('accounts', accountsPage(), C.SignInDialog({ step: 'token', problem: HostTexts.tokenRefused('GitHub') })),
        },
        {
          id: 'sign-in-credential-manager',
          title: "Use Git Credential Manager's token",
          about: "SterneGit reads Git Credential Manager's token only after this question, with git credential fill and no prompt. When it has none, the dialog says so and Use this token stays off.",
          source: 'src/accounts/account.rs',
          render: () => settings('accounts', accountsPage(), C.SignInDialog({ step: 'credential' })),
        },
        {
          id: 'ssh-key',
          title: 'Create an SSH key',
          about: "Create SSH key… on an account's page. SterneGit runs ssh-keygen beside git's ssh, adds the public key with ssh_keys.add and fills its own known_hosts from ssh_keys.host_keys, so the first SSH clone checks GitHub's host key. When the token lacks write:public_key, the dialog says so and offers Sign in with the browser instead of Create and add.",
          source: 'src/accounts/account.rs',
          render: () => settings('accounts', personalPage({ ...personal, key: null }), C.SshKeyDialog({ account: personal })),
        },
        {
          id: 'remove-account',
          title: 'Remove an account',
          about: "Remove… on an account's page. The repositories whose core.sshCommand names the account's key are listed, and ticked to have it removed. Remove forgets the account, its token, its key file and its remembered owners.",
          source: 'src/accounts/book.rs',
          render: () => settings('accounts', personalPage(), C.RemoveAccountDialog({ account: personal })),
        },
        {
          id: 'settings-connectors',
          title: 'Settings — connectors',
          about: "Every connector SterneGit found beside its exe (Bundled) or in the user's connectors folder (Installed), with what it reaches and its standing. Ready runs. Updated is a new version within what was approved, until its row is opened. Waiting for approval and Files changed (a bundled connector whose files don't match what this SterneGit ships) wait for Review…. Can't run needs a newer SterneGit or has a broken manifest. Stopped trapped, ran out of time or memory while starting; Show log shows its last log lines.",
          source: 'src/connect/catalog.rs',
          render: () => settings('connectors', C.ConnectorsPage({ connectors })),
        },
        {
          id: 'connector-approval',
          title: 'Approve a connector',
          about: "Exactly what the connector asks for, from its manifest: the servers it can reach and whether they get the token, picture servers, the remotes it recognizes (and any other connector that already does), sign-in pages and features. Approve records the grant and the files' SHA-256 in connectors.json and starts it at once. Not now leaves it waiting, and the next launch asks again. An installed connector with the id of a bundled one says it replaces it; once approved, the bundled one stops being listed.",
          source: 'src/connect/grant.rs',
          render: () => settings('connectors', C.ApprovalPage({ connector: connectors[1] })),
        },
        {
          id: 'connector-update',
          title: 'Approve an update that asks for more',
          about: 'A new version that asks for nothing new starts on its own and shows Updated. One that asks for more waits, and its page lists only the additions; the old version keeps running meanwhile.',
          source: 'src/connect/grant.rs',
          render: () => settings('connectors', C.ApprovalPage({ connector: gitlabUpdate, update: true })),
        },
        {
          id: 'settings-readers',
          title: 'Settings — readers',
          about: "Every reader SterneGit found, bundled beside its exe or installed in the user's readers folder, with the kinds of files it reads, what it may read and its standing, as for connectors. Ready runs; Updated is a new version within what was approved; Waiting for approval waits for Review…; Can't run speaks a newer protocol or has a broken manifest; Stopped failed while starting. Underneath, the extensions more than one reader claims, with the reader chosen for each.",
          source: 'src/hosting/readers_page.rs',
          render: () => settings('readers', C.ReadersPage({ readers: Sample.readers.readers, shared: Sample.readers.sharedExtensions })),
        },
        {
          id: 'reader-approval',
          title: 'Approve a reader',
          about: "Exactly what the reader asks for, from its reader.json: which files it may read (only the file shown and its side files, or any file of the repository being shown), the kinds of files it claims and what it does with them. Underneath, what no reader can do. Approve records the grant and the files' SHA-256 in readers.json and starts it at once; Not now leaves it waiting and the next launch asks again.",
          source: 'src/read/manifest.rs',
          render: () => settings('readers', C.ReaderApprovalPage({ reader: Sample.readers.readers[1] })),
        },
        {
          id: 'reader-update',
          title: 'Approve a reader update that asks for more',
          about: 'A new version that asks for nothing new starts on its own and shows Updated. One that asks for more waits, and its page lists only the additions, here two new jobs; the old version keeps reading meanwhile.',
          source: 'src/read/manifest.rs',
          render: () => settings('readers', C.ReaderApprovalPage({ reader: Sample.readers.readerUpdate, update: true })),
        },
        {
          id: 'settings-interface',
          title: 'Settings — interface',
          about: "Interface is the third page of Settings. Theme picks Dark, the graphite theme every screen of this mockup shows, or Light, the pearl theme; the whole window switches at once, without a restart. Zoom scales the whole window, like a browser's zoom: text, rows, icons, menus, dialogs and the top bar, with crisp text at every size. − and + step through 50, 67, 75, 80, 90, 100, 110, 125, 150, 175 and 200 %; each end turns its button off. Reset goes back to 100 % and is off there. SterneGit saves both in %APPDATA%\\SterneGit\\settings.json and opens with them next time.",
          source: 'src/hosting/interface_page.rs',
          render: () => settings('interface', C.InterfacePage({ zoom: 100 })),
        },
        {
          id: 'settings-interface-light',
          title: 'Settings — interface, light theme picked',
          about: 'Light was just clicked: the window is already in the light theme, and Light is the picked half of the switch.',
          source: 'src/hosting/interface_page.rs',
          render: () => settings('interface', C.InterfacePage({ zoom: 100, theme: 'light' }), '', 100, undefined, true),
        },
        {
          id: 'settings-interface-zoomed',
          title: 'Settings — interface, zoomed to 125 %',
          about: 'The same page at 125 %: everything is a quarter bigger, so less fits in the window. Beside Interface, the nav shows the zoom whenever it is not 100 %.',
          source: 'src/hosting/interface_page.rs',
          render: () => settings('interface', C.InterfacePage({ zoom: 125 }), '', 125),
        },
        {
          id: 'settings-agent',
          title: 'Settings — Agent',
          about: "Ask the agent needs the claude program, signed in to a Claude account on this computer; until both are true, the Ask the agent menu is not shown in comparisons. SterneGit looks for the program on the PATH, then in the folder where the Claude desktop app keeps its own copy, and shows what it found; Choose… points at another one, and Find it for me goes back to looking. Claude account says whether that program is signed in. Model picks which model answers: Sonnet unless you choose another.",
          source: 'src/hosting/agent_page.rs',
          render: () => settings('agent', C.AgentPage({})),
        },
        {
          id: 'settings-agent-missing',
          title: 'Settings — Agent, program not found',
          about: 'No claude program on this computer: the page says so in red, and a question in a comparison fails with the same reason.',
          source: 'src/hosting/agent_page.rs',
          render: () => settings('agent', C.AgentPage({ program: '' })),
        },
        {
          id: 'settings-agent-signed-out',
          title: 'Settings — Agent, not signed in',
          about: "The program is there but has no account. Sign in opens a terminal running claude auth login, which opens the Claude sign-in page in the browser; SterneGit only waits, looking every two seconds for up to five minutes, and the line turns to Signed in once it is done. Check again looks at once, for a sign-in made elsewhere. The desktop app's own sign-in does not count: the program keeps its own.",
          source: 'src/hosting/agent_page.rs',
          render: () => settings('agent', C.AgentPage({ signedIn: false })),
        },
        {
          id: 'settings-updates',
          title: 'Settings — updates',
          about: "Updates is the fourth page of Settings. It names the running version and how this copy was installed: by the setup (for this Windows user, in %LOCALAPPDATA%\\Programs\\SterneGit) or portable, from a zip unpacked anywhere. Check for updates looks at once. Update automatically is saved in %APPDATA%\\SterneGit\\settings.json and is on unless switched off.",
          source: 'src/hosting/updates_page.rs',
          render: () => settings('updates', C.UpdatesPage()),
        },
        {
          id: 'settings-updates-ready',
          title: 'Settings — updates, a release is ready',
          about: 'Once the new release is downloaded and checked, the page and the nav name it, and the top bar shows Restart to update.',
          source: 'src/hosting/updates_page.rs',
          render: () => settings('updates', C.UpdatesPage({ status: 'ready' }), '', 100, '0.2.0'),
        },
        {
          id: 'settings-updates-portable',
          title: 'Settings — updates, portable in a read-only folder',
          about: "A portable copy updates by unpacking the new zip and swapping its own sternegit.exe and connectors folder when it restarts or quits; the files it replaces are deleted at the next launch. When its folder can't be written to, it only points at the release page.",
          source: 'src/hosting/updates_page.rs',
          render: () => settings('updates', C.UpdatesPage({ installation: 'portable', folder: 'D:\\Tools\\SterneGit', status: 'read-only' })),
        },
        {
          id: 'settings-updates-built',
          title: 'Settings — updates, built on this computer',
          about: 'Only exes built by the release workflow know where to look for releases. One built with cargo, like build\\sternegit.exe, never updates itself, wherever it sits.',
          source: 'src/hosting/updates_page.rs',
          render: () => settings('updates', C.UpdatesPage({ installation: 'built' })),
        },
        {
          id: 'wheel-zoom',
          title: 'Ctrl + wheel zooms the window',
          about: "Holding Ctrl and turning the mouse wheel steps one zoom level per notch, anywhere in the window: lists don't scroll meanwhile. A touchpad steps once per 50 px of scrolling. Over a picture or a sound being compared, Ctrl + wheel keeps zooming that instead, as before. View → Zoom In (Ctrl+=), Zoom Out (Ctrl+-) and Reset Zoom (Ctrl+0) do the same from the keyboard. Each key also works where it sits on a US keyboard, so on a French one Ctrl+0 is the key that also reads à.",
          source: 'src/app/zoom.rs',
          render: () =>
            C.SterneGit({
              topBar: topBar(),
              tabStrip: tabStrip(),
              body: commitSelected(),
              zoom: 110,
            }),
        },
        {
          id: 'connector-waiting',
          title: 'A connector waits for approval',
          about: 'At launch, once connectors are found, a notification names each connector waiting for approval (or says how many). Review opens the Settings tab on its approval page. It shows again at every launch until the connector is approved.',
          source: 'src/app/connectors.rs',
          render: () =>
            overHistory(
              `<div class="toasts">${C.Notification({ kind: 'info', title: HostTexts.waitingTitle('GitLab', '1.2.0'), message: HostTexts.waitingMessage, action: C.Button({ label: HostTexts.review, size: 'sm', variant: 'primary' }) })}</div>`,
            ),
        },
        {
          id: 'account-choice',
          title: 'Which account?',
          about: "When a remote fits several accounts and SterneGit hasn't been told which one its owner uses, a bar under the toolbar asks. Use remembers the choice for every repository of that owner and closes the bar. Until then Git uses the user's own credentials, so fetches and pushes work as before; × hides the bar until the next launch.",
          source: 'src/accounts/access.rs',
          render: () =>
            C.SterneGit({
              topBar: topBar(),
              tabStrip: tabStrip(),
              body: C.RepoView({
                operation: choiceBar(true),
                left: C.RefsList({ refs: history.refs, selectedRow: selected, collapsed }),
                middle: C.HistoryList({ history, selectedRow: selected, changes }),
                right: C.CommitPanel({ commit: history.commits[selected], details: commitDetails }),
                status: C.RepoStatusBar({ summary: historySummary(history), position: position(selected) }),
              }),
              overlays: C.AccountMenu({ accounts: pair, chosen: 'alex-martin', hot: 'alex-acme', left: 1137, top: 155 }),
            }),
        },
        {
          id: 'clone-url',
          title: 'Clone — from a URL',
          about: 'File → Clone Repository…, or Clone repository… on the welcome screen. URL clones anything git clone accepts, with no account; Clone into fills in the folder name from the URL and Browse… picks the parent folder. When an account fits the URL, SterneGit lends Git its token.',
          source: 'src/app/window.rs',
          render: () => overHistory(C.CloneDialog({ from: 'url', accounts, url: 'https://github.com/sternegit-org/connectors.git' })),
        },
        {
          id: 'clone-account',
          title: 'Clone — from an account',
          about: "Each account lists the repositories it can reach, newest first, a hundred at a time; Load more reads the next page. The owner filter lists the account's user and organizations, and search asks the server. Clone into ends with the selected repository's name. HTTPS is the default; SSH is offered once the account has a SterneGit key, and the choice is remembered per account.",
          source: 'src/connect/forge.rs',
          render: () => overHistory(C.CloneDialog({ from: 'alex-martin', accounts, repositories, selected: 1 })),
        },
        {
          id: 'clone-signed-out',
          title: 'Clone — account signed out',
          about: "When a connector call fails, the place that asked shows why, with the way out: signed out → Sign in again; a missing scope → Sign in with the browser; rate limited → when it resets; unreachable server → Retry; a stopped connector → its last log lines.",
          source: 'src/plugin/stop.rs',
          render: () => overHistory(C.CloneDialog({ from: 'alex-acme', accounts, failure: Failures.signedOut })),
        },
        {
          id: 'cloning',
          title: 'Cloning',
          about: "Clone opens a tab for the new repository at once and runs git clone in it, showing git's progress; the tab reads history as soon as the clone ends. Cancel stops git and deletes the half-made folder. A failed clone keeps the tab with git's message and Retry. A clone over SSH gets core.sshCommand with the account's key; over HTTPS, SterneGit is Git's credential helper for that remote.",
          source: 'src/app/window.rs',
          render: () =>
            C.SterneGit({
              topBar: C.TopBar({ repository: 'connectors' }),
              tabStrip: C.TabStrip({ tabs: [...tabs, { name: 'connectors', state: 'reading' }], active: tabs.length }),
              body: C.Loading({
                message: HostTexts.cloning('sternegit-org/connectors', 'E:\\Projects\\connectors'),
                detail: HostTexts.receiving(45, 1234, 2741),
                action: C.Button({ label: HostTexts.cancel, size: 'md' }),
              }),
            }),
        },
        {
          id: 'new-repository',
          title: 'New repository',
          about: 'File → New Repository…. Name and folder make a local repository with git init, opened in a new tab. Also create it on, off by default, creates it empty on the chosen account and adds it as origin, so the first push sends main there. Owners that can\'t create repositories are listed but greyed out, and Visibility offers only what the owner allows.',
          source: 'src/app/window.rs',
          render: () => overHistory(C.NewRepositoryDialog({ hosted: true, account: personal, owners })),
        },
        {
          id: 'publish',
          title: 'Publish a repository',
          about: "Push in a repository with no remote opens Publish instead of failing. Publish creates the repository on the account, empty, adds it as origin, pushes the checked-out branch and makes origin's copy its upstream. A name the server refuses is shown under the field. With no account yet, the dialog offers Add account…, which opens Settings.",
          source: 'src/repo/toolbar.rs',
          render: () =>
            C.SterneGit({
              topBar: topBar(),
              tabStrip: tabStrip(),
              body: C.RepoView({
                left: C.RefsList({ refs: withoutRemotes.refs, selectedRow: null, collapsed }),
                middle: C.HistoryList({ history: withoutRemotes, selectedRow: null, changes }),
                right: C.Hint({ message: Texts.selectCommit }),
                status: C.RepoStatusBar({ summary: historySummary(withoutRemotes) }),
              }),
              overlays: C.PublishDialog({ repository: 'sternegit', account: personal, owner: owners[0] }),
            }),
        },
      ];
    })(),
    ...(() => {
      const { list, pulled, shown, details, failing, failingDetails, fork, forkDetails, mergedSha } = Sample.pulls;
      const refsWithPulls = (pulls, refs = pulled.refs, selectedRow = null) => C.RefsList({ refs, selectedRow, collapsed, pulls: { pulls: list.open, ...pulls } });
      const graph = (selectedRow = selected) => C.HistoryList({ history: pulled, selectedRow, changes });
      const pullView = ({ pull = shown, info = details, middle, right, pulls = {}, refs, overlays = '', position, head = history.head, left }) =>
        C.SterneGit({
          topBar: topBar({ head }),
          tabStrip: tabStrip(),
          body: C.RepoView({
            left: left ?? refsWithPulls({ selected: pull.number, ...pulls }, refs),
            middle: middle || C.PullOverview({ pull, details: info }),
            right: right || C.PullFiles({ pull, details: info }),
            status: C.RepoStatusBar({ summary: historySummary(history), position: position || PullTexts.position(pull.number, list.open.length, PullTexts.filters.open) }),
          }),
          overlays,
        });
      const topicTabs = ref('topic/tabs');
      const forkBranch = 'pr/9-patch-1';
      const forkRefs = [...pulled.refs.map((label) => (label.head ? { ...label, head: false } : label)), { name: forkBranch, kind: 'local', row: 0, head: true }];
      const toast = (notification) => `<div class="toasts">${notification}</div>`;
      return [
        {
          id: 'pulls',
          title: 'Pull requests in the left pane',
          about: "When a started connector claims the repository's remote and an account fits it, the left pane ends with Pull requests, below Tags. SterneGit reads them with pulls.list when the tab opens and after each fetch finishes, never on a timer of its own. Each row has its state's icon (open in green, a draft in grey), the title, the overall state of its checks and its number; hovering it names the author and the branches. A local branch that is the head of an open pull request carries its number, in the left pane and on its badge in the graph: here feature/diff-view (#12), feature/stash (#14) and the draft feature/blame (#11). A pull request from a fork has no branch here, so it is only in the list. The section folds like the others and is left out when no connector claims the remote.",
          source: 'src/repo/pulls/section.rs',
          render: () =>
            C.SterneGit({
              topBar: topBar(),
              tabStrip: tabStrip(),
              body: C.RepoView({
                left: refsWithPulls({}, pulled.refs, selected),
                middle: graph(),
                right: C.CommitPanel({ commit: history.commits[selected], details: commitDetails }),
                status: C.RepoStatusBar({ summary: historySummary(history), position: position(selected) }),
              }),
            }),
        },
        {
          id: 'pull-filter',
          title: 'Closed pull requests',
          about: 'The button at the right of the section header picks which pull requests to list: Open, Closed (merged or closed, newest first) or All. Away from Open, the button says which. A hundred are read at a time; Load more, the last row, reads the next hundred. The choice belongs to the tab and isn\'t saved. Branch badges keep showing the open pull requests read last.',
          source: 'src/repo/pulls/section.rs',
          render: () =>
            C.SterneGit({
              topBar: topBar(),
              tabStrip: tabStrip(),
              body: C.RepoView({
                left: refsWithPulls({ pulls: list.closed, filter: 'closed', more: true }, pulled.refs, selected),
                middle: graph(),
                right: C.CommitPanel({ commit: history.commits[selected], details: commitDetails }),
                status: C.RepoStatusBar({ summary: historySummary(history), position: position(selected) }),
              }),
              overlays: C.PullFilterMenu({ filter: 'closed', left: 150, top: 144, hot: 'all' }),
            }),
        },
        {
          id: 'pull-overview',
          title: 'Pull request selected',
          about: "Clicking a pull request selects it. The middle pane swaps the graph for its overview: title and number; its state, review, author and branches; Check out and Open on GitHub. Then its description as plain text, its checks (pulls.checks on the head commit), whether it can merge with Merge…, and the conversation with a box to comment. The right pane fetches the head into refs/sternegit/pull/12 and lists the files it changes since the commit where it branched off, as git diff main...head would; the list or tree choice is the one every file list shares. The overview is read again after each fetch. Esc, or a click on a branch, a tag or a stash, brings the graph back.",
          source: 'src/repo/pulls/overview.rs',
          render: () => pullView({}),
        },
        {
          id: 'pull-reading',
          title: 'Pull request opening',
          about: "The row's facts show at once. The details come from GitHub while Git fetches the head; each part shows when it is ready. A failure stays in its part, with the way out: Retry for a fetch or an unreachable server, Sign in again for a refused token, the connector's last log lines when it stopped.",
          source: 'src/repo/pulls/overview.rs',
          render: () => pullView({ middle: C.PullOverview({ pull: shown, details, state: 'loading' }), right: C.PullFiles({ pull: shown, details, state: 'loading' }) }),
        },
        {
          id: 'pull-file',
          title: "Pull request file comparison",
          about: 'A click on a file compares it in the middle pane: the file where the branch started on the left, at the head on the right, with every view the commit comparison has. Esc or × in the file bar goes back to the overview; another file opens another comparison; Alt+Left and Alt+Right step through the files.',
          source: 'src/repo/file_diff_panel.rs',
          render: () =>
            pullView({
              left: false,
              middle: C.FileDiffPanel({ diff: { ...commitFileDiff, commit: `#${shown.number}` }, mode: 'split', filePosition: [1, details.files.length] }),
              right: C.PullFiles({ pull: shown, details, open: commitFileDiff.change.path }),
            }),
        },
        {
          id: 'pull-checks-failing',
          title: 'Checks failing',
          about: 'One row per check run and commit status on the head commit, each opening its page on GitHub. The summary counts them, worst first: failing, waiting for you, running, waiting, passed, then the rest. Running and waiting checks are read again with the next fetch. A yellow merge box can still merge: GitHub says none of the failing checks is required.',
          source: 'src/repo/pulls/overview.rs',
          render: () => pullView({ pull: failing, info: failingDetails }),
        },
        {
          id: 'pull-merge',
          title: 'Merge a pull request',
          about: "Merge… asks how, offering only the methods the repository allows, with the first one picked. Squash and merge and Create a merge commit take a commit title and message, filled in as GitHub would; Rebase and merge takes none. SterneGit sends the head it showed with pulls.merge: if someone pushed since, GitHub refuses, nothing is merged, and the dialog says so. Enter merges, Esc cancels.",
          source: 'src/repo/pulls/merge.rs',
          render: () => pullView({ overlays: C.MergePullDialog({ pull: shown, details }) }),
        },
        {
          id: 'pull-merged',
          title: 'Pull request merged',
          about: 'Once the server merges it, SterneGit fetches; the overview shows Merged and the pull request leaves the Open list, but stays selected. A notification offers Delete branch for a few seconds, and the merge box keeps offering it while origin still has the branch: git push --delete removes feature/diff-view from origin, then the local branch goes too unless it is checked out or points somewhere else than the merged head.',
          source: 'src/repo/pulls/overview.rs',
          render: () =>
            pullView({
              pull: { ...shown, state: 'merged' },
              info: { ...details, mergedSha },
              pulls: { pulls: list.open.filter((pull) => pull.number !== shown.number) },
              refs: pulled.refs.map((label) => (label.pull && label.pull.number === shown.number ? { ...label, pull: undefined } : label)),
              position: `Pull request #${shown.number} · merged`,
              overlays: toast(C.Notification({ kind: 'success', title: PullTexts.merged(shown.number, shown.base), message: PullTexts.mergedMessage(shown.head), action: C.Button({ label: PullTexts.deleteBranch, icon: 'trash-2', size: 'sm', tooltip: PullTexts.deleteBranchTooltip }) })),
            }),
        },
        {
          id: 'pull-merge-queued',
          title: 'Pull request merge queued',
          about: "Azure DevOps completes a pull request in the background: pulls.merge can answer before the merge exists, with Merged.queued. The notification then says Completing instead of Merged and offers no Delete branch, since deleting the source branch now could stop the merge. SterneGit fetches as after any merge. Until Azure DevOps has finished, the overview shows Checking whether it can merge, with Merge disabled; the overview reads the pull request again after every fetch, and the first one that finds it completed shows Merged.",
          source: 'src/repo/pulls/overview.rs',
          render: () =>
            pullView({
              position: `Pull request #${shown.number}`,
              overlays: toast(C.Notification({ kind: 'info', title: PullTexts.completing(shown.number, shown.base), message: PullTexts.completingMessage('Azure DevOps') })),
            }),
        },
        {
          id: 'pull-checked-out-fork',
          title: 'Check out a pull request from a fork',
          about: 'Check out on a pull request from this repository checks out its branch tracking origin\'s copy, as Check out on a remote branch does. One from a fork has no branch on origin: SterneGit fetches refs/pull/9/head and makes a local pr/9-patch-1 from it, without an upstream; the branch carries the pull request\'s number. Uncommitted changes come along unless they clash, as for any check out. Here the merge is blocked until someone with write access approves.',
          source: 'src/repo/pulls/overview.rs',
          render: () =>
            pullView({
              pull: fork,
              info: forkDetails,
              head: forkBranch,
              refs: forkRefs,
              middle: C.PullOverview({ pull: fork, details: forkDetails, checkedOut: true }),
              overlays: toast(C.Notification({ kind: 'success', message: PullTexts.checkedOutFork(forkBranch, fork.headOwner) })),
            }),
        },
        {
          id: 'create-pull-menu',
          title: 'Right-click on a branch — pull request',
          about: "When the remote has a connector and an account, the branch menu gains Create pull request…, or Show pull request #12 for a branch that already has an open one, which selects it. It is offered on local and remote branches, in the left pane and on badges in the graph, but not on the default branch.",
          source: 'src/repo/branch_menu.rs',
          render: () =>
            C.SterneGit({
              topBar: topBar(),
              tabStrip: tabStrip(),
              body: C.RepoView({
                left: refsWithPulls({}, pulled.refs, selected),
                middle: graph(),
                right: C.CommitPanel({ commit: history.commits[selected], details: commitDetails }),
                status: C.RepoStatusBar({ summary: historySummary(history), position: position(selected) }),
              }),
              overlays: C.BranchMenu({ label: topicTabs, current: history.head, left: 92, top: 470, hot: PullTexts.createItem, pull: 'create' }),
            }),
        },
        {
          id: 'create-pull',
          title: 'Create a pull request',
          about: "From is the branch that was right-clicked, Into lists origin's branches with the default one picked. The title is the newest commit's subject, and the description lists the subjects when there are several. A branch that isn't on origin yet, or has commits origin lacks, is pushed first, and the dialog says so. Create sends pulls.create, selects the new pull request and says Created pull request #15; a refusal, such as one already open for the branch, shows under the title. Ctrl+Enter creates, Esc cancels.",
          source: 'src/repo/pulls/create.rs',
          render: () =>
            C.SterneGit({
              topBar: topBar(),
              tabStrip: tabStrip(),
              body: C.RepoView({
                left: refsWithPulls({}, pulled.refs, selected),
                middle: graph(),
                right: C.CommitPanel({ commit: history.commits[selected], details: commitDetails }),
                status: C.RepoStatusBar({ summary: historySummary(history), position: position(selected) }),
              }),
              overlays: C.CreatePullDialog({
                head: topicTabs.name,
                title: 'Keep one tab per repository',
                body: '- Keep one tab per repository\n- Open each repository in its own tab',
                unpublished: true,
                commits: 2,
                files: 4,
              }),
            }),
        },
        {
          id: 'pulls-no-account',
          title: 'Pull requests without an account',
          about: 'A connector claims the remote but no account fits it: the section\'s one row says so, and Add account… opens the Add an account dialog. A refused token says the account is signed out, with Sign in again; nothing is asked before, and fetches keep using Git\'s own credentials. The first read shows the nodding tern; another failure shows its reason with Retry. When two accounts fit and SterneGit asks which one, the row says to pick one above. Hovering a row shows its whole text.',
          source: 'src/repo/pulls/section.rs',
          render: () =>
            C.SterneGit({
              topBar: topBar(),
              tabStrip: tabStrip(),
              body: C.RepoView({
                left: C.RefsList({ refs: history.refs, selectedRow: selected, collapsed, pulls: { state: 'none' } }),
                middle: C.HistoryList({ history, selectedRow: selected, changes }),
                right: C.CommitPanel({ commit: history.commits[selected], details: commitDetails }),
                status: C.RepoStatusBar({ summary: historySummary(history), position: position(selected) }),
              }),
            }),
        },
      ];
    })(),
    ...(() => {
      const { list, diffViewChanges, inGraph, inGraphFromDiffView } = Sample.worktrees;
      const [, diffView, , dreamy] = list;
      const diffViewRow = inGraph.wipRow('diff-view');
      const graphView = (section = {}) =>
        C.RepoView({
          left: C.RefsList({ refs: inGraph.refs, selectedRow: null, collapsed, worktrees: { list, here: 'sternegit', selected: 'diff-view', ...section } }),
          middle: C.HistoryList({ history: inGraph, selectedRow: diffViewRow, changes }),
          right: C.ChangesList({ changes: diffViewChanges, worktree: diffView }),
          status: C.RepoStatusBar({ summary: historySummary(inGraph) }),
        });
      const overGraph = (overlays = '', section) => C.SterneGit({ topBar: topBar(), tabStrip: tabStrip(), body: graphView(section), overlays });
      const worktreeTabs = [tabs[0], { name: diffView.name, state: 'ready', icon: 'folder-git' }, ...tabs.slice(1)];
      return [
        {
          id: 'worktrees-in-graph',
          title: 'Worktrees — the section and the graph',
          about: "When the repository has more than one worktree, the left pane gets a Worktrees section under Branches. Each row is a worktree folder: its name, then its branch, or detached at and the commit, then a yellow dot with its number of changed files, a lock when it is locked, or a warning when its folder is gone; hovering the lock or the warning says why. This tab's worktree is in bold. A click on a row selects that worktree in the graph: its row of changes when it has some, otherwise the commit its HEAD is on. A double-click opens it in a new tab. A click on the section's header opens the Worktrees panel; its chevron folds the section as for the others. The graph shows the uncommitted changes of every worktree, not only this tab's, which stay pinned on top. Each other worktree with changed files gets its own row right above the commit its HEAD is on: a dashed hollow dot joined to that commit, a badge with the folder name, and what changed. A detached worktree whose lane is taken gets a lane of its own, like dreamy-grothendieck. A clean worktree shows in the graph only through the folder icon on its branch, or a badge of its own when it is detached. Selecting a worktree's changes shows them on the right, under a bar with its name, branch and path, and buttons to show the folder or open it in a new tab; staging, discarding and Commit act in that folder. Pull, Push, Branch and Stash still act on this tab's worktree. SterneGit reads the status of every worktree, side by side, along with its own every few seconds; a worktree that gains or loses changes, or moves its HEAD, rereads the graph.",
          source: 'src/repo/refs_list.rs',
          render: () => overGraph(),
        },
        {
          id: 'worktree-row-menu',
          title: 'Worktrees — right-click on a worktree',
          about: "A right-click on a worktree, in the section, on its row of changes in the graph or on its badge, opens its menu where the pointer is. Open in a new tab opens the folder in a tab right after the repository's, or switches to that tab when it is already open. Show in folder and Copy path work as for a file. Lock… asks for a reason and keeps git worktree prune from forgetting it, for a folder on a drive that isn't always there; Unlock undoes it. Remove worktree… asks first. The main worktree has no Lock and no Remove, a locked one no Remove until it is unlocked, and this tab's worktree no Open and no Remove. A worktree whose folder is gone has only Forget this worktree, which forgets that one worktree and frees its branch, and Copy path.",
          source: 'src/repo/worktree_menu.rs',
          render: () => overGraph(C.WorktreeMenu({ tree: diffView, left: 150, top: 420, hot: WorktreeTexts.openInTab })),
        },
        {
          id: 'worktrees-manage',
          title: 'Worktrees — the Worktrees panel',
          about: "A click on the Worktrees header opens this panel: every worktree of the repository, to add one or clean up the ones tools and old reviews leave behind. Each row has its folder name, branch and path, then what to know before removing it: changed files, merged into the current branch, locked, or folder missing, then a button to open it in a new tab. Select merged ticks every worktree whose branch or detached commit is merged; Forget missing folders runs git worktree prune. Remove deletes the ticked folders, and warns first when some have uncommitted changes. The main worktree, this tab's and locked ones can't be ticked. New worktree… opens the New worktree dialog on a new branch starting from HEAD's branch. Esc or Close goes back.",
          source: 'src/repo/worktrees_panel.rs',
          render: () => overGraph(C.WorktreesDialog({ repository: inGraph.name, list, here: 'sternegit', picked: [dreamy.name, 'stash-ui'] }), { hot: true }),
        },
        {
          id: 'worktree-tab',
          title: 'Worktrees — a worktree in its own tab',
          about: "Open in a new tab opens the worktree as Open Repository… opens a folder, in a tab right after its repository's, with a folder icon and the folder's name. The top bar shows the repository, the worktree and its branch. The tab reads history and refs itself; HEAD, the uncommitted changes pinned on top and the staged files are the worktree's own, so Commit, Pull, Push and Stash act there. Its Worktrees section puts it in bold. The other worktrees, the main one included, show in its graph as everywhere: here main has its own row of changes, and its badge carries the folder icon. Closing the tab leaves the folder alone.",
          source: 'src/app/window.rs',
          render: () =>
            C.SterneGit({
              topBar: C.TopBar({ repository: inGraphFromDiffView.name, worktree: diffView.name, head: inGraphFromDiffView.head }),
              tabStrip: C.TabStrip({ tabs: worktreeTabs, active: 1 }),
              body: C.RepoView({
                left: C.RefsList({ refs: inGraphFromDiffView.refs, selectedRow: null, collapsed, worktrees: { list, here: 'diff-view' } }),
                middle: C.HistoryList({ history: inGraphFromDiffView, selectedRow: null, changes: diffViewChanges, wipSelected: true }),
                right: C.ChangesList({ changes: diffViewChanges }),
                status: C.RepoStatusBar({ summary: historySummary(inGraphFromDiffView) }),
              }),
            }),
        },
        {
          id: 'worktree-branch-menu',
          title: 'Worktrees — new worktree from a branch',
          about: "The BranchMenu of every local or remote branch has a worktree item under Create branch here…. A branch checked out nowhere offers New worktree for …, which opens the New worktree dialog with that branch picked. Git won't check out one branch in two worktrees, so a branch already checked out in a worktree has Open the worktree in place of Check out, and no Delete.",
          source: 'src/repo/branch_menu.rs',
          render: () => overGraph(C.BranchMenu({ label: inGraph.refs.find((label) => label.name === 'topic/tabs'), current: inGraph.head, left: 92, top: 336, hot: WorktreeTexts.newFor('topic/tabs') })),
        },
        {
          id: 'worktree-branch-menu-taken',
          title: 'Worktrees — new worktree from a checked-out branch',
          about: "A branch already checked out, in this tab or in another worktree, can't get a second worktree of its own, so its BranchMenu offers New worktree from … instead. The same goes for a remote branch whose local branch is checked out. It opens the New worktree dialog on New branch, starting from that branch, with the focus in Name.",
          source: 'src/repo/branch_menu.rs',
          render: () => overGraph(C.BranchMenu({ label: inGraph.refs.find((label) => label.name === inGraph.head), current: inGraph.head, left: 352, top: 166, hot: WorktreeTexts.newFrom(inGraph.head) })),
        },
        {
          id: 'create-worktree-from',
          title: 'Worktrees — the New worktree dialog from a checked-out branch',
          about: "New worktree from main… opens the dialog on New branch, Starting from main, with the focus in Name. The folder follows the name as it is typed, as long as it wasn't edited. Existing branch is still there, with main listed as taken.",
          source: 'src/repo/worktree_dialog.rs',
          render: () => overGraph(C.WorktreeDialog({ fresh: true, name: 'fix/tab-order', from: inGraph.head, folder: 'E:\\Projects\\sternegit-worktrees\\tab-order', parent: 'E:\\Projects\\sternegit-worktrees' })),
        },
        {
          id: 'create-worktree',
          title: 'Worktrees — the New worktree dialog',
          about: "Opened by New worktree for … or New worktree from … in a BranchMenu, or New worktree… in the Worktrees panel. Existing branch checks out a branch, local or remote, a remote one through its local branch when it has one; branches already checked out in a worktree are listed but can't be picked, and say where. New branch asks for a name and where it starts, HEAD by default. The folder is suggested next to the repository, in sternegit-worktrees, named after the last part of the branch, so it never shows up as untracked files in the main worktree; Browse… picks another. Create worktree runs git worktree add; the new worktree then shows in the section and in the graph through its branch, and in a new tab too when Open it in a new tab is ticked, which stays as it was last left. Create stays disabled while the branch is taken, the name is refused by Git, or the folder exists and isn't empty; the reason shows under the field. Enter creates, Esc cancels.",
          source: 'src/repo/worktree_dialog.rs',
          render: () => overGraph(C.WorktreeDialog({ branch: 'topic/tabs', folder: 'E:\\Projects\\sternegit-worktrees\\tabs', parent: 'E:\\Projects\\sternegit-worktrees' })),
        },
        {
          id: 'lock-worktree',
          title: 'Worktrees — lock a worktree',
          about: "Lock… asks for an optional reason, then runs git worktree lock. The worktree's row then shows a lock, whose tooltip gives the reason, its menu offers Unlock in place of Lock, and Remove worktree… waits until it is unlocked.",
          source: 'src/repo/worktree_menu.rs',
          render: () => overGraph(C.LockWorktreeDialog({ tree: dreamy, reason: 'on the backup drive' })),
        },
        {
          id: 'remove-worktree',
          title: 'Worktrees — remove a worktree',
          about: "Remove worktree… always asks, because it deletes the folder and Git keeps no copy of its uncommitted changes. The question names the folder, counts the changes that are lost, and says the commits stay on the branch. Also delete the branch is offered when the branch is merged into the current one, and stays off otherwise. Remove runs git worktree remove --force, then deletes the branch if asked; a tab open on the worktree closes.",
          source: 'src/repo/worktree_menu.rs',
          render: () => overGraph(C.RemoveWorktreeDialog({ tree: diffView })),
        },
      ];
    })(),
  ];
})();
