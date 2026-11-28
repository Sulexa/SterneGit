# Flow: the design

Chosen on 2026-11-28. A draft for review: nothing here is built yet. A **flow** is a branching model: kinds of branches, where each one starts and where it goes when it is done. git-flow is the preset; any other model is built from the same parts.

## Decisions

| Topic | Decision |
| --- | --- |
| Model | A configurable list of branch kinds. Each kind has a name, a prefix, the branch it starts from, the ordered branches it finishes into with a merge mode each, and an optional tag prefix. |
| Preset | git-flow only: main and develop, with feature, release and hotfix. support/ is left out; anyone can add it as a kind that starts from a tag and has no finish. |
| Engine | SterneGit runs the steps itself with git and gix: branch, merge, tag, push, delete. No outside tool to install. Merges reuse today's merge modes, conflict editor, Continue and Abort. |
| Config | In the repository's git config. The git-flow kinds read and write the standard `gitflow.*` keys, so a repository already set up for git-flow works at once and other tools reading those keys keep working. Everything else goes in `sternegit-flow.*` sections. |
| Turning it on | A repository whose config has `gitflow.branch.develop` has a flow. Without it, Flow ▾ offers only Set up flow…. |
| Where | A Flow ▾ button in the toolbar: Start…, Finish the checked-out branch, Flow settings…. In the branch menu, Finish X on a flow branch and Start … from X on a base branch. The left pane is unchanged: prefix folders already group flow branches. |
| Settings | One per-repository dialog, Flow settings…, which is also Set up flow…. |
| Start | Kind and a name suffix. The base is shown, not editable. SterneGit fetches first; when the local base is behind its upstream, Update develop first is offered, ticked. The new branch is checked out. |
| Merge mode | Each target has a default mode from the kind (merge commit for every git-flow target); the Finish dialog shows it and can change it for this finish only. |
| Tags | Tag prefix + branch suffix: release/1.4.0 with prefix v makes v1.4.0, annotated, message Release 1.4.0. Both are editable in the Finish dialog. |
| Release into develop | The release branch itself is merged into develop, as into every other target. |
| Hotfix during a release | When one release branch is open, the hotfix's second merge goes into it instead of develop. The Finish dialog says so and can switch back to develop. |
| After a finish | Delete the branch (local and remote) and Push the targets and tags: two boxes, ticked by default, remembered per kind. |
| Conflicts | A finish is a plan saved under the git dir. A conflict stops it; Continue in the operation bar carries on with the next step. Abort stops the plan and keeps the steps already done. |
| Uncommitted changes | Set aside and brought back, as Merge does today. |
| Pull request | With a hosting account for the remote, Finish offers Merge here or Open a pull request into the first target. When a fetch sees that pull request merged, the branch's row says so and its menu offers the rest locally: tag, the other targets, delete. |
| Work | Design doc and mockup first, then five milestones on `develop` in a separate git worktree (section 9). |

## Words

- **Flow:** a repository's branching model, made of a main branch, a develop branch and kinds.
- **Kind:** one sort of flow branch, such as Feature. Each has a prefix, such as `feature/`.
- **Flow branch:** a local branch whose name starts with a kind's prefix.
- **Base:** the branch a kind starts from.
- **Target:** a branch a kind finishes into. A kind has zero or more, in order.
- **Finish:** merging a flow branch into its targets, tagging, pushing and deleting it, as one plan.
- **Step:** one part of a finish: one merge, the tag, the push, the deletion.

## 1. Pieces and where they live

```text
src/flow/            the model: Flow, Kind, Target, reading and writing config, the preset
src/flow/finish.rs   the finish plan, its steps, saving and resuming it
src/git/flow.rs      the git calls that a finish needs and today's code lacks
src/repo/flow/       Flow ▾, Set up and Flow settings, Start, Finish, the merged pull request row
```

`src/flow/` knows nothing about the UI; it turns config into a `Flow` and a finish into a list of steps, so both are tested without a window. Merges go through `Repo::merge` and its `MergeMode`, tags through `create_tag` and `push_tags`, pull requests through `open_create_pull`.

## 2. Config

The git-flow keys, as other tools write them:

```ini
[gitflow "branch"]
	master = main
	develop = develop
[gitflow "prefix"]
	feature = feature/
	release = release/
	hotfix = hotfix/
	versiontag = v
```

SterneGit's own keys, only where they differ from the preset or for added kinds:

```ini
[sternegit-flow "release"]
	into = main:merge-commit
	into = develop:merge-commit
	delete = true
	push = true
[sternegit-flow "support"]
	name = Support
	prefix = support/
	from = tag
```

- **Kinds:** the three git-flow kinds always exist once `gitflow.branch.develop` is set; their prefixes and tag prefix come from `gitflow.prefix.*`. Every `sternegit-flow "<id>"` section with a `prefix` adds a kind.
- **`from`:** `main`, `develop`, `tag`, or a branch name. `main` and `develop` mean the branches named in `gitflow.branch.*`.
- **`into`:** repeated, in order. `<branch>:<mode>`, the mode one of `ff`, `merge-commit`, `ff-only`, `squash`, `rebase-ff`.
- **`openFirst`:** a kind id. The hotfix preset has `openFirst = release`: its develop target becomes the open release branch when exactly one exists.
- **`tag`:** `true` to tag on finish. The preset tags release and hotfix.
- **`delete`, `push`:** the last state of the Finish dialog's boxes.
- Writing goes through `git config --local`, as `sternegit.pullMode` does; reading through `config_snapshot()`.

## 3. Set up and Flow settings

One dialog. On a repository without a flow it is titled Set up flow and filled from the preset:

- **Main** and **Develop:** branch pickers. Main defaults to the default branch (`main` or `master`). When the develop branch doesn't exist, the dialog says it will be created from main and pushed when main has an upstream.
- **Kinds:** a list. Each row shows name, prefix, starts from and finishes into; clicking one opens its fields below. Add kind and Remove are under the list. The git-flow kinds can be edited but not removed.
- **Tag prefix:** one field, `v` by default.
- Save writes only the keys that changed.

## 4. Start

Flow ▾ → Start… asks for:

- **Kind:** feature by default; release and hotfix next.
- **Name:** the suffix only. The prefix shows inside the field. The full name is checked as the New branch dialog checks it.
- **From:** the base, read-only. When the last fetch shows the local base behind its upstream, **Update develop first** is ticked: it fast-forwards the base before branching.

Start fetches the base's remote first; the dialog shows the nodding tern on the From row while it fetches and is usable meanwhile. Start branch creates the branch and checks it out. Start feature from develop… in the branch menu opens the same dialog with the kind set.

## 5. Finish

Finish feature/login-page… opens a dialog listing the plan:

1. **Merge into** each target, each line with its merge mode as a small picker.
2. **Tag** (kinds that tag): name and message fields.
3. **Delete feature/login-page** here and on origin: one box.
4. **Push** the targets and the tag: one box.

With a hosting account for the remote, two choices sit on top: **Merge here** (the plan above) and **Open a pull request into main** (section 7).

Running the plan:

- Uncommitted changes are set aside first and brought back at the end, on the branch that was checked out last.
- Each merge checks out the target and merges the flow branch with its mode, through `Repo::merge`.
- The tag goes on the first target's new tip.
- After the last merge, the last target stays checked out, so a finished feature leaves develop checked out.
- Push sends every target and the tag to their upstreams in one `git push`. A rejected push stops there and asks as Push does today.
- Delete runs last, local then remote, only when every merge is done.

## 6. Resuming after a conflict

Before the first step, the plan is written to `sternegit-flow-finish.json` in the worktree's git dir: the branch, the steps left, the tag's name and message, the two boxes, and the changes set aside.

- A conflict stops the merge as today. The operation bar shows Finishing release/1.4.0, step 2 of 4 beside the merge's own state.
- Continue commits the merge, then runs the steps left.
- Abort aborts the merge, removes the plan and brings back the changes set aside. Merges already done stay; the result says which ones.
- Opening a repository with a plan and no merge underway offers Finish the rest or Drop it.

## 7. Finishing with a pull request

Open a pull request into main pushes the branch and opens today's Create pull request form with the target set. The rest of the plan is saved in config:

```ini
[sternegit-flow-pending "release/1.4.0"]
	pull = 42
	tag = v1.4.0
	message = Release 1.4.0
	delete = true
	push = true
```

- After each fetch, SterneGit asks the connector for the pull request's state, so a squash or rebase merge on the server counts too.
- Merged: the branch's left-pane row shows the pull request's number in magenta with the merge icon, and its menu offers Finish the rest of release/1.4.0 (tag v1.4.0, merge release/1.4.0 into develop, delete release/1.4.0) at the top. That updates main to the server's, then runs the plan from the tag onwards.
- Closed without merging: the pending section is removed and the row goes back to normal.
- A pull request only goes into the first target. Kinds with one target, such as feature, are done once it merges, apart from Delete.

## 8. Screens to draw, mockup first

| Screen | Shows |
| --- | --- |
| Flow ▾, no flow | Toolbar menu with only Set up flow… |
| Set up flow | The dialog filled from the preset, develop to be created |
| Flow settings | The same dialog with a kind opened |
| Flow ▾ | Start…, Finish feature/login-page…, Flow settings… |
| Start | Kind, name with prefix, From develop with Update develop first |
| Branch menu, flow branch | Finish feature/blame… at the top |
| Branch menu, base | Start feature from develop… |
| Finish feature | One target, delete and push boxes |
| Finish release | Two targets, tag, Merge here / Open a pull request |
| Finish hotfix during a release | Second target is the open release, with Into develop instead |
| Finish stopped on a conflict | Operation bar with Finishing …, step 2 of 4 |
| Pull request merged | The branch row's note and its menu's Finish the rest |

## 9. Milestones

1. **Config and set up:** `src/flow/` model, reading and writing both key sets, the preset, Set up flow and Flow settings, Flow ▾.
2. **Start:** the Start dialog, fetch and Update first, the branch menu's Start item.
3. **Finish here:** the plan, merges, tag, push, delete, the Finish dialog and the branch menu's Finish item.
4. **Resume:** the saved plan, Continue and Abort through the operation bar, picking up on open.
5. **Pull request:** Open a pull request, the pending section, the state check after fetch, the merged row and Finish the rest.

## 10. Open items

- Whether Start should offer the next version for a release (read the latest tag, suggest the next minor).
- Whether two open release branches should block hotfix finishes or ask which one.
