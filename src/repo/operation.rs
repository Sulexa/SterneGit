use gpui_kit::SharedString;

use crate::{
    git::{
        Behind, Carried, CaughtUp, CheckedOut, Continued, FolderLeft, Merged, Picked, Picking,
        Pulled, Pushed, Rebased, RefLabel, Refusal, RemoteBranch, Replay, ResetMode, TagPushed,
        Tracking, Underway, UpstreamRewritten,
    },
    ui::{Failure, counted, thousands},
};

const DIVERGED_ADVICE: &str = "Choose Fast-forward if possible or Rebase in the Pull menu.";
pub(crate) const STASHED: &str = "Stashed the uncommitted changes";
pub(crate) const POPPED: &str = "Brought back the latest stash";
pub(crate) const PULL_AND_PUSH_FAILED: &str = "Couldn't pull and push";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operation {
    Pull,
    Push,
    Branch,
    Stash,
    Pop,
}

impl Operation {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Operation::Pull => "Pull",
            Operation::Push => "Push",
            Operation::Branch => "Branch",
            Operation::Stash => "Stash",
            Operation::Pop => "Pop",
        }
    }

    pub(crate) fn reaches_a_remote(self) -> bool {
        matches!(self, Operation::Pull | Operation::Push)
    }

    pub(crate) fn failed(self) -> &'static str {
        match self {
            Operation::Pull => "Pull failed",
            Operation::Push => "Push failed",
            Operation::Branch => "Couldn't create the branch",
            Operation::Stash => "Stash failed",
            Operation::Pop => "Pop failed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Finish {
    Continue,
    Abort,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Done(SharedString),
    WorktreeAdded {
        done: SharedString,
        open: Option<std::path::PathBuf>,
    },
    Warning {
        title: SharedString,
        message: SharedString,
    },
    Stopped,
    Behind(Behind),
    UpstreamRewritten {
        rewritten: UpstreamRewritten,
        then_push: bool,
    },
    Quiet,
}

impl From<SharedString> for Outcome {
    fn from(done: SharedString) -> Self {
        Outcome::Done(done)
    }
}

pub(crate) struct Operated {
    pub(crate) failed: SharedString,
    pub(crate) outcome: Result<Outcome, Failure>,
}

pub(crate) fn pulled(pulled: &Pulled) -> SharedString {
    match pulled {
        Pulled::Fetched => "Fetched every remote".into(),
        Pulled::UpToDate(Tracking { branch, upstream }) => {
            format!("{branch} is already up to date with {upstream}").into()
        }
        Pulled::BroughtIn(Tracking { branch, upstream }) => {
            format!("Pulled {upstream} into {branch}").into()
        }
        Pulled::Rebased(Tracking { branch, upstream }) => {
            format!("Rebased {branch} onto {upstream}").into()
        }
        Pulled::Replayed {
            tracking: Tracking { branch, upstream },
            ours: 0,
        } => format!("Moved {branch} to the rewritten {upstream}").into(),
        Pulled::Replayed {
            tracking: Tracking { branch, upstream },
            ours,
        } => format!(
            "Rebased {} of {branch} onto the rewritten {upstream}",
            counted(*ours, "commit", "commits")
        )
        .into(),
        Pulled::Stopped(Tracking { branch, upstream }) => {
            format!("Pulling {upstream} into {branch} stopped on conflicts").into()
        }
        Pulled::UpstreamRewritten(UpstreamRewritten {
            tracking: Tracking { upstream, .. },
            ..
        }) => format!("{upstream} was rewritten").into(),
    }
}

pub(crate) fn pulled_back((pulled, carried): (Pulled, Carried)) -> Outcome {
    match &pulled {
        Pulled::Stopped(_) => Outcome::Stopped,
        Pulled::Fetched => Outcome::Done(self::pulled(&pulled)),
        Pulled::UpstreamRewritten(rewritten) => Outcome::UpstreamRewritten {
            rewritten: rewritten.clone(),
            then_push: false,
        },
        Pulled::UpToDate(tracking)
        | Pulled::BroughtIn(tracking)
        | Pulled::Rebased(tracking)
        | Pulled::Replayed { tracking, .. } => {
            let place = format!("the updated {}", tracking.branch);
            put_back(self::pulled(&pulled), &place, carried)
        }
    }
}

pub(crate) fn pushed(pushed: Pushed) -> Outcome {
    let done = match pushed {
        Pushed::Behind(behind) => return Outcome::Behind(behind),
        Pushed::UpstreamRewritten(rewritten) => {
            return Outcome::UpstreamRewritten {
                rewritten,
                then_push: true,
            };
        }
        Pushed::Sent(Tracking { branch, upstream }) => format!("Pushed {branch} to {upstream}"),
        Pushed::AlreadyThere(Tracking { branch, upstream }) => {
            format!("{upstream} already has every commit of {branch}")
        }
        Pushed::Forced(Tracking { branch, upstream }) => {
            format!("Force pushed {branch} to {upstream}")
        }
    };
    Outcome::Done(done.into())
}

pub(crate) fn caught_up(caught_up: CaughtUp) -> Outcome {
    let CaughtUp {
        pulled,
        carried,
        pushed,
    } = caught_up;
    match (pushed, pulled) {
        (Some(Pushed::Behind(behind)), _) => Outcome::Behind(behind),
        (Some(Pushed::UpstreamRewritten(rewritten)), _)
        | (None, Pulled::UpstreamRewritten(rewritten)) => Outcome::UpstreamRewritten {
            rewritten,
            then_push: true,
        },
        (Some(Pushed::Sent(Tracking { branch, upstream })), pulled) => {
            let brought_in = match pulled {
                Pulled::Replayed { .. } => self::pulled(&pulled).to_string(),
                _ => format!("Pulled {upstream} into {branch}"),
            };
            put_back(
                format!("{brought_in}, then pushed {branch} to {upstream}").into(),
                &format!("the updated {branch}"),
                carried,
            )
        }
        (_, pulled) => pulled_back((pulled, carried)),
    }
}

pub(crate) fn branch_created(name: &str) -> SharedString {
    format!("Switched to the new branch {name}").into()
}

pub(crate) fn checked_out(checked_out: &CheckedOut) -> SharedString {
    match checked_out {
        CheckedOut::Existing(branch) => format!("Switched to {branch}").into(),
        CheckedOut::Tracking(Tracking { branch, upstream }) => {
            format!("Switched to the new branch {branch}, tracking {upstream}").into()
        }
    }
}

pub(crate) fn checked_out_fork(branch: &str, owner: &str) -> SharedString {
    format!("Checked out {branch} from {owner} fork, without an upstream").into()
}

pub(crate) fn pull_branch_deleted(branch: &str, remote: &str, local: Option<&str>) -> SharedString {
    match local {
        Some(local) if local == branch => format!("Deleted {branch} from {remote} and here").into(),
        Some(local) => format!("Deleted {branch} from {remote}, and {local} here").into(),
        None => format!("Deleted {branch} from {remote}").into(),
    }
}

pub(crate) fn switched(done: SharedString, branch: &str, carried: Carried) -> Outcome {
    put_back(done, branch, carried)
}

fn put_back(done: SharedString, place: &str, carried: Carried) -> Outcome {
    let message = match carried {
        Carried::Along => return Outcome::Done(done),
        Carried::WithConflicts => format!(
            "Your uncommitted changes conflict with {place}: resolve the conflicted files. The stash keeps a copy of them."
        ),
        Carried::OnlyInStash => {
            format!("Your uncommitted changes don't apply on {place}, so they stay in the stash.")
        }
    };
    Outcome::Warning {
        title: done,
        message: message.into(),
    }
}

pub(crate) fn merged(from: &str, into: &str, (merged, carried): (Merged, Carried)) -> Outcome {
    let done = match merged {
        Merged::Stopped => return Outcome::Stopped,
        Merged::UpToDate => format!("{into} already has every commit of {from}"),
        Merged::NothingNew => format!("{into} already has the changes of {from}, so nothing was added"),
        Merged::FastForwarded => format!("Fast-forwarded {into} to {from}"),
        Merged::WithMergeCommit => format!("Merged {from} into {into}"),
        Merged::Squashed => format!("Squashed {from} into one commit on {into}"),
        Merged::Replayed(count) => {
            format!("Rebased {} of {from} onto {into}", counted(count, "commit", "commits"))
        }
    };
    put_back(done.into(), &format!("the merged {into}"), carried)
}

pub(crate) fn rebased(branch: &str, onto: &str, (rebased, carried): (Rebased, Carried)) -> Outcome {
    let done = match rebased {
        Rebased::Stopped => return Outcome::Stopped,
        Rebased::UpToDate => format!("{branch} is already on top of {onto}"),
        Rebased::Replayed => format!("Rebased {branch} onto {onto}"),
    };
    put_back(done.into(), &format!("the rebased {branch}"), carried)
}

pub(crate) fn cherry_picked(id: &str, branch: &str, (picked, carried): (Picked, Carried)) -> Outcome {
    let done = match picked {
        Picked::Stopped => return Outcome::Stopped,
        Picked::Committed => format!("Cherry-picked {id} onto {branch}"),
        Picked::AlreadyThere => format!("{branch} already has the changes of {id}, so nothing was added"),
    };
    put_back(done.into(), &format!("the updated {branch}"), carried)
}

pub(crate) fn reverted(id: &str, branch: &str, (picked, carried): (Picked, Carried)) -> Outcome {
    let done = match picked {
        Picked::Stopped => return Outcome::Stopped,
        Picked::Committed => format!("Reverted {id}"),
        Picked::AlreadyThere => format!("The changes of {id} are already undone on {branch}"),
    };
    put_back(done.into(), &format!("the updated {branch}"), carried)
}

pub(crate) fn cherry_picked_several(count: usize, branch: &str, (picked, carried): (Picked, Carried)) -> Outcome {
    let done = match picked {
        Picked::Stopped => return Outcome::Stopped,
        Picked::Committed => format!("Cherry-picked {count} commits onto {branch}"),
        Picked::AlreadyThere => format!("{branch} already has the changes of these {count} commits, so nothing was added"),
    };
    put_back(done.into(), &format!("the updated {branch}"), carried)
}

pub(crate) fn reverted_several(count: usize, branch: &str, (picked, carried): (Picked, Carried)) -> Outcome {
    let done = match picked {
        Picked::Stopped => return Outcome::Stopped,
        Picked::Committed => format!("Reverted {count} commits"),
        Picked::AlreadyThere => format!("The changes of these {count} commits are already undone on {branch}"),
    };
    put_back(done.into(), &format!("the updated {branch}"), carried)
}

pub(crate) fn cherry_pick_several_failed(count: usize, branch: &str) -> SharedString {
    format!("Couldn't cherry-pick {count} commits onto {branch}").into()
}

pub(crate) fn revert_several_failed(count: usize) -> SharedString {
    format!("Couldn't revert {count} commits").into()
}

pub(crate) fn checked_out_commit(id: &str) -> SharedString {
    format!("Checked out {id}: HEAD is detached").into()
}

pub(crate) fn reset_done(branch: &str, id: &str, mode: ResetMode) -> SharedString {
    match mode {
        ResetMode::Soft => format!("Reset {branch} to {id}; its changes are staged"),
        ResetMode::Mixed => format!("Reset {branch} to {id}; its changes are unstaged"),
        ResetMode::Hard => format!("Reset {branch} to {id}"),
    }
    .into()
}

pub(crate) fn tag_created(name: &str, id: &str, pushed: Option<(&str, anyhow::Result<()>)>) -> Outcome {
    let created = format!("Created tag {name} at {id}");
    match pushed {
        None => Outcome::Done(created.into()),
        Some((remote, Ok(()))) => {
            Outcome::Done(format!("Created tag {name} and pushed it to {remote}").into())
        }
        Some((remote, Err(error))) => Outcome::Warning {
            title: created.into(),
            message: format!("Couldn't push it to {remote}: {}", Failure::git_reason(&error).message()).into(),
        },
    }
}

pub(crate) fn continued(underway: &Underway, continued: Continued) -> Outcome {
    let (picked, carried) = match continued {
        Continued::StoppedAgain => return Outcome::Stopped,
        Continued::Finished(carried) => (Picked::Committed, carried),
        Continued::Emptied(carried) => (Picked::AlreadyThere, carried),
    };
    match underway {
        Underway::Rebase(rebasing) => rebased(
            &rebasing.branch,
            &rebasing.onto,
            (Rebased::Replayed, carried),
        ),
        Underway::Merge(merging) => merged(
            &merging.from,
            &merging.into,
            (Merged::WithMergeCommit, carried),
        ),
        Underway::Squash(merging) if merging.from.is_empty() => put_back(
            format!("Committed the squash on {}", merging.into).into(),
            &format!("the updated {}", merging.into),
            carried,
        ),
        Underway::Squash(merging) => {
            let squashed = match picked {
                Picked::Committed => Merged::Squashed,
                _ => Merged::NothingNew,
            };
            merged(&merging.from, &merging.into, (squashed, carried))
        }
        Underway::Replay(Replay { from, picking }) => {
            let replayed = match picked {
                Picked::Committed => Merged::Replayed(picking.place.map_or(1, |place| place.of)),
                _ => Merged::NothingNew,
            };
            merged(from, &picking.branch, (replayed, carried))
        }
        Underway::CherryPick(Picking { place: Some(place), branch, .. }) => {
            cherry_picked_several(place.of, branch, (picked, carried))
        }
        Underway::Revert(Picking { place: Some(place), branch, .. }) => {
            reverted_several(place.of, branch, (picked, carried))
        }
        Underway::CherryPick(picking) => {
            cherry_picked(&picking.commit.id, &picking.branch, (picked, carried))
        }
        Underway::Revert(picking) => reverted(&picking.commit.id, &picking.branch, (picked, carried)),
    }
}

pub(crate) fn aborted(underway: &Underway, carried: Carried) -> Outcome {
    let (what, branch) = what_is_underway(underway);
    put_back(
        format!("Aborted the {what}: {branch} is back where it was").into(),
        branch,
        carried,
    )
}

pub(crate) fn finish_failed(underway: &Underway, finish: Finish) -> SharedString {
    let (what, _) = what_is_underway(underway);
    match (underway, finish) {
        (Underway::Merge(_), Finish::Continue) => "Couldn't commit the merge".into(),
        (Underway::Squash(_) | Underway::CherryPick(_) | Underway::Revert(_), Finish::Continue) => {
            format!("Couldn't commit the {what}").into()
        }
        (_, Finish::Continue) => format!("Couldn't continue the {what}").into(),
        (_, Finish::Abort) => format!("Couldn't abort the {what}").into(),
    }
}

pub(crate) fn resolve_failed(path: &str) -> SharedString {
    format!("Couldn't mark {path} resolved").into()
}

fn what_is_underway(underway: &Underway) -> (&'static str, &str) {
    match underway {
        Underway::Rebase(rebasing) => ("rebase", &rebasing.branch),
        Underway::Merge(merging) => ("merge", &merging.into),
        Underway::Squash(merging) => ("squash", &merging.into),
        Underway::Replay(replay) => ("rebase", &replay.picking.branch),
        Underway::CherryPick(picking) => ("cherry-pick", &picking.branch),
        Underway::Revert(picking) => ("revert", &picking.branch),
    }
}

pub(crate) fn deleted(label: &RefLabel) -> SharedString {
    match label.on_remote() {
        Some(RemoteBranch { remote, branch }) => format!("Deleted {branch} from {remote}").into(),
        None => format!("Deleted {}", label.name).into(),
    }
}

pub(crate) fn check_out_failed(branch: &str) -> SharedString {
    format!("Couldn't check out {branch}").into()
}

pub(crate) fn merge_failed(from: &str, into: &str) -> SharedString {
    format!("Couldn't merge {from} into {into}").into()
}

pub(crate) fn cherry_pick_failed(id: &str, branch: &str) -> SharedString {
    format!("Couldn't cherry-pick {id} onto {branch}").into()
}

pub(crate) fn revert_failed(id: &str) -> SharedString {
    format!("Couldn't revert {id}").into()
}

pub(crate) fn reset_failed(branch: &str, id: &str) -> SharedString {
    format!("Couldn't reset {branch} to {id}").into()
}

pub(crate) fn worktree_added(name: &str, checked_out: &str) -> SharedString {
    format!("Created the worktree {name} on {checked_out}").into()
}

pub(crate) fn worktree_add_failed(name: &str) -> SharedString {
    format!("Couldn't create the worktree {name}").into()
}

pub(crate) fn worktrees_removed(
    names: &[SharedString],
    folders_left: &[FolderLeft],
    branch: Option<(String, anyhow::Result<()>)>,
) -> Outcome {
    let deleted_branch = branch
        .as_ref()
        .filter(|(_, deleted)| deleted.is_ok())
        .map(|(branch, _)| branch);
    let title: SharedString = match (names, deleted_branch) {
        ([name], None) => format!("Removed the worktree {name}"),
        ([name], Some(branch)) => format!("Removed the worktree {name} and the branch {branch}"),
        _ => format!("Removed {} worktrees", thousands(names.len())),
    }
    .into();
    let left = folders_left
        .iter()
        .map(|left| format!("Couldn't delete {}: {}", left.folder.display(), left.error));
    let kept = branch.iter().filter_map(|(branch, deleted)| {
        let error = deleted.as_ref().err()?;
        Some(format!("Couldn't delete the branch {branch}: {}", Failure::git_reason(error).message()))
    });
    let problems: Vec<String> = left.chain(kept).collect();
    match problems.is_empty() {
        true => Outcome::Done(title),
        false => Outcome::Warning {
            title,
            message: problems.join("\n").into(),
        },
    }
}

pub(crate) fn worktree_remove_failed(names: &[SharedString]) -> SharedString {
    match names {
        [name] => format!("Couldn't remove the worktree {name}"),
        _ => "Couldn't remove every worktree".to_owned(),
    }
    .into()
}

pub(crate) fn worktree_locked(name: &str, locked: bool) -> SharedString {
    match locked {
        true => format!("Locked the worktree {name}"),
        false => format!("Unlocked the worktree {name}"),
    }
    .into()
}

pub(crate) fn worktree_lock_failed(name: &str, locked: bool) -> SharedString {
    match locked {
        true => format!("Couldn't lock the worktree {name}"),
        false => format!("Couldn't unlock the worktree {name}"),
    }
    .into()
}

pub(crate) const FLOW_NOT_SET_UP: &str = "Couldn't set up the flow";
pub(crate) const FLOW_NOT_SAVED: &str = "Couldn't save the flow settings";

pub(crate) fn flow_set_up(flow: &crate::flow::Flow, set_up: &crate::git::SetUp) -> SharedString {
    let made = set_up.develop_made_from.as_ref().map(|main| match &set_up.pushed_to {
        Some(upstream) => format!(" {} was made from {main} and pushed to {upstream}.", flow.develop),
        None => format!(" {} was made from {main}.", flow.develop),
    });
    format!("The flow is set up.{}", made.unwrap_or_default()).into()
}

pub(crate) fn flow_started(name: &str, base: &str, updated: bool) -> SharedString {
    match updated {
        true => format!("Updated {base}, then switched to the new branch {name}").into(),
        false => format!("Switched to the new branch {name}, started from {base}").into(),
    }
}

pub(crate) fn flow_not_finished(branch: &str) -> SharedString {
    format!("Couldn't finish {branch}").into()
}

pub(crate) fn flow_step(step: &crate::flow::Step, branch: &str) -> String {
    use crate::flow::Step;
    match step {
        Step::Merge { into, .. } => format!("merge {branch} into {into}"),
        Step::Update { into } => format!("update {into}"),
        Step::Tag { name, .. } => format!("tag {name}"),
        Step::Push { branches, tag, .. } => {
            let mut sent = branches.clone();
            sent.extend(tag.clone());
            format!("push {}", sent.join(", "))
        }
        Step::Delete { .. } => format!("delete {branch}"),
    }
}

pub(crate) fn flow_finished(finish: &crate::flow::Finish, finished: crate::git::Finished) -> Outcome {
    use crate::git::Finished;
    let branch = &finish.branch;
    match finished {
        Finished::Stopped { into, left, set_aside } => {
            let left: Vec<String> = left.iter().map(|step| flow_step(step, branch)).collect();
            let mut message = format!("Merging {branch} into {into} stopped on a conflict. Resolve the conflicted files, then Commit merge");
            match left.is_empty() {
                true => message.push('.'),
                false => message.push_str(&format!(" carries on with: {}.", left.join(", "))),
            }
            if set_aside {
                message.push_str(" Your uncommitted changes wait in the stash.");
            }
            Outcome::Warning {
                title: format!("Finishing {branch} stopped").into(),
                message: message.into(),
            }
        }
        Finished::Done { carried, unpushed, kept_here, kept_there } => {
            let done: Vec<String> = finish.steps().iter().map(|step| flow_step(step, branch)).collect();
            let summary = format!("Finished {branch}: {}", done.join(", "));
            let mut problems = Vec::new();
            if !unpushed.is_empty() {
                problems.push(format!("Couldn't push {}: push them when you can.", unpushed.join(", ")));
            }
            if kept_here {
                let targets: Vec<&str> = finish.merges.iter().map(|(into, _)| into.as_str()).collect();
                problems.push(format!(
                    "Kept {branch}: it has commits that are in neither {} nor on a remote.",
                    targets.join(" or ")
                ));
            }
            if kept_there {
                problems.push(format!("Couldn't delete {branch} on its remote."));
            }
            if !problems.is_empty() {
                return Outcome::Warning {
                    title: summary.into(),
                    message: problems.join(" ").into(),
                };
            }
            let last = finish.merges.last().map_or(branch.as_str(), |(into, _)| into.as_str());
            switched(summary.into(), last, carried)
        }
    }
}

pub(crate) fn flow_not_dropped(branch: &str) -> SharedString {
    format!("Couldn't drop the finish of {branch}").into()
}

fn flow_kept(steps: &[crate::flow::Step], branch: &str) -> String {
    let kept: Vec<String> = steps.iter().map(|step| flow_step(step, branch)).collect();
    match kept.is_empty() {
        true => String::new(),
        false => format!(" Done before it stopped, and kept: {}.", kept.join(", ")),
    }
}

pub(crate) fn flow_dropped(plan: &crate::flow::FinishPlan, carried: Carried) -> Outcome {
    let branch = &plan.finish.branch;
    let kept = flow_kept(&plan.done(), branch);
    put_back(format!("Dropped the rest of the finish of {branch}.{kept}").into(), branch, carried)
}

pub(crate) fn flow_aborted(plan: &crate::flow::FinishPlan, aborted: Carried, set_aside: Carried) -> Outcome {
    let branch = &plan.finish.branch;
    let stopped = match plan.left().into_iter().next() {
        Some(crate::flow::Step::Merge { into, .. }) => into,
        _ => String::new(),
    };
    let kept = flow_kept(&plan.done(), branch);
    let message = format!("Aborted the merge into {stopped} and stopped the finish of {branch}.{kept}");
    let carried = match aborted {
        Carried::Along => set_aside,
        other => other,
    };
    put_back(message.into(), branch, carried)
}

pub(crate) fn flow_saved() -> SharedString {
    "Saved the flow settings".into()
}

pub(crate) const FORGOT_MISSING_WORKTREES: &str = "Forgot the worktrees whose folder is gone";
pub(crate) const FORGET_MISSING_FAILED: &str = "Couldn't forget the missing worktrees";

pub(crate) fn tag_failed(name: &str) -> SharedString {
    format!("Couldn't create the tag {name}").into()
}

pub(crate) fn rebase_failed(branch: &str, onto: &str) -> SharedString {
    format!("Couldn't rebase {branch} onto {onto}").into()
}

pub(crate) fn delete_failed(label: &RefLabel) -> SharedString {
    format!("Couldn't delete {}", label.name).into()
}

pub(crate) fn tag_pushed(name: &str, remote: &str, pushed: TagPushed) -> SharedString {
    match pushed {
        TagPushed::Sent => format!("Pushed {name} to {remote}"),
        TagPushed::AlreadyThere => format!("{remote} already has {name}"),
    }
    .into()
}

pub(crate) fn tag_push_failed(name: &str) -> SharedString {
    format!("Couldn't push {name}").into()
}

pub(crate) fn tag_deleted(name: &str) -> SharedString {
    format!("Deleted tag {name}").into()
}

pub(crate) fn tag_deleted_there(name: &str, remote: &str) -> SharedString {
    format!("Deleted {name} from {remote}").into()
}

pub(crate) fn tag_delete_there_failed(name: &str, remote: &str) -> SharedString {
    format!("Couldn't delete {name} from {remote}").into()
}

pub(crate) fn failure(error: &anyhow::Error) -> Failure {
    let failure = Failure::git_reason(error);
    match error.downcast_ref::<Refusal>() {
        Some(Refusal::Diverged(_)) => failure.followed_by(DIVERGED_ADVICE),
        _ => failure,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Finish, Outcome, aborted, caught_up, checked_out, cherry_picked, cherry_picked_several,
        continued, deleted,
        failure, finish_failed, merged, pulled, pulled_back, pushed, rebased, reverted, reverted_several,
        switched, tag_created, worktrees_removed,
    };
    use crate::git::{
        Behind, Carried, CaughtUp, CheckedOut, Continued, FolderLeft, Merged, Merging, Picked,
        Picking, Pulled, Pushed, Rebased, Rebasing, RefKind, RefLabel, Refusal, Replaying,
        Rewrite, Rewritten, Tracking, Underway, UpstreamRewritten, fixtures::id,
    };

    #[test]
    fn a_worktree_folder_left_behind_still_reports_the_deleted_branch() {
        let names = ["topic".into()];
        assert_eq!(
            worktrees_removed(&names, &[], Some(("topic".into(), Ok(())))),
            Outcome::Done("Removed the worktree topic and the branch topic".into())
        );
        let left = FolderLeft {
            folder: "/projects/app-worktrees/topic".into(),
            error: std::io::Error::other("in use"),
        };
        assert_eq!(
            worktrees_removed(&names, &[left], Some(("topic".into(), Ok(())))),
            Outcome::Warning {
                title: "Removed the worktree topic and the branch topic".into(),
                message: "Couldn't delete /projects/app-worktrees/topic: in use".into(),
            }
        );
        let kept = anyhow::anyhow!("error: branch 'topic' not found.");
        assert_eq!(
            worktrees_removed(&names, &[], Some(("topic".into(), Err(kept)))),
            Outcome::Warning {
                title: "Removed the worktree topic".into(),
                message: "Couldn't delete the branch topic: error: branch 'topic' not found.".into(),
            }
        );
    }

    #[test]
    fn picking_and_reverting_say_what_happened_to_the_branch() {
        assert_eq!(
            cherry_picked("8ff3473", "main", (Picked::Committed, Carried::Along)),
            Outcome::Done("Cherry-picked 8ff3473 onto main".into())
        );
        assert_eq!(
            cherry_picked("8ff3473", "main", (Picked::AlreadyThere, Carried::Along)),
            Outcome::Done("main already has the changes of 8ff3473, so nothing was added".into())
        );
        assert_eq!(
            reverted("f1bbcd8", "main", (Picked::Stopped, Carried::Along)),
            Outcome::Stopped
        );
        let picking = Underway::Revert(Picking {
            branch: "main".into(),
            commit: Replaying {
                id: "f1bbcd8".into(),
                subject: "Split the diff parser".into(),
            },
            place: None,
        });
        assert_eq!(
            continued(&picking, Continued::Finished(Carried::Along)),
            Outcome::Done("Reverted f1bbcd8".into())
        );
        assert_eq!(
            continued(&picking, Continued::Emptied(Carried::Along)),
            Outcome::Done("The changes of f1bbcd8 are already undone on main".into())
        );
        assert_eq!(finish_failed(&picking, Finish::Continue), "Couldn't commit the revert");
        assert_eq!(
            aborted(&picking, Carried::Along),
            Outcome::Done("Aborted the revert: main is back where it was".into())
        );
    }

    #[test]
    fn several_commits_are_counted_once_their_sequence_is_done() {
        assert_eq!(
            cherry_picked_several(3, "main", (Picked::Committed, Carried::Along)),
            Outcome::Done("Cherry-picked 3 commits onto main".into())
        );
        assert_eq!(
            reverted_several(2, "main", (Picked::AlreadyThere, Carried::Along)),
            Outcome::Done("The changes of these 2 commits are already undone on main".into())
        );
        let picking = Underway::CherryPick(Picking {
            branch: "main".into(),
            commit: Replaying {
                id: "8ff3473".into(),
                subject: "Add Split and Unified toggles".into(),
            },
            place: Some(crate::git::Place { at: 2, of: 3 }),
        });
        assert_eq!(
            continued(&picking, Continued::Finished(Carried::Along)),
            Outcome::Done("Cherry-picked 3 commits onto main".into())
        );
    }

    #[test]
    fn a_tag_that_could_not_be_pushed_is_still_created() {
        assert_eq!(
            tag_created("v0.3.0", "f1bbcd8", Some(("origin", Ok(())))),
            Outcome::Done("Created tag v0.3.0 and pushed it to origin".into())
        );
        let Outcome::Warning { title, .. } =
            tag_created("v0.3.0", "f1bbcd8", Some(("origin", Err(anyhow::anyhow!("offline")))))
        else {
            panic!("a failed push should warn");
        };
        assert_eq!(title, "Created tag v0.3.0 at f1bbcd8");
    }

    fn main_tracking() -> Tracking {
        Tracking {
            branch: "main".into(),
            upstream: "origin/main".into(),
        }
    }

    #[test]
    fn each_outcome_names_the_branch_and_its_upstream() {
        assert_eq!(
            pulled(&Pulled::BroughtIn(main_tracking())),
            "Pulled origin/main into main"
        );
        assert_eq!(
            pulled(&Pulled::Rebased(main_tracking())),
            "Rebased main onto origin/main"
        );
        assert_eq!(
            pulled(&Pulled::UpToDate(main_tracking())),
            "main is already up to date with origin/main"
        );
        assert_eq!(
            pushed(Pushed::Sent(main_tracking())),
            Outcome::Done("Pushed main to origin/main".into())
        );
        assert_eq!(
            pushed(Pushed::Forced(main_tracking())),
            Outcome::Done("Force pushed main to origin/main".into())
        );
    }

    fn behind_main() -> Behind {
        Behind {
            tracking: main_tracking(),
            theirs: 2,
            ours: 1,
            checked_out: true,
            upstream_at: id(1),
            rewritten: Rewritten::No,
        }
    }

    #[test]
    fn a_push_the_upstream_is_ahead_of_asks_instead_of_failing() {
        assert_eq!(
            pushed(Pushed::Behind(behind_main())),
            Outcome::Behind(behind_main())
        );
    }

    #[test]
    fn pull_and_push_says_both_steps_or_only_the_one_that_happened() {
        let caught = |pulled, carried, pushed| {
            caught_up(CaughtUp {
                pulled,
                carried,
                pushed,
            })
        };
        let brought_in = Pulled::BroughtIn(main_tracking());
        assert_eq!(
            caught(
                brought_in.clone(),
                Carried::Along,
                Some(Pushed::Sent(main_tracking()))
            ),
            Outcome::Done("Pulled origin/main into main, then pushed main to origin/main".into())
        );
        assert_eq!(
            caught(
                brought_in.clone(),
                Carried::Along,
                Some(Pushed::AlreadyThere(main_tracking()))
            ),
            Outcome::Done("Pulled origin/main into main".into())
        );
        assert_eq!(
            caught(Pulled::Stopped(main_tracking()), Carried::Along, None),
            Outcome::Stopped
        );
        assert_eq!(
            caught(
                brought_in.clone(),
                Carried::Along,
                Some(Pushed::Behind(behind_main()))
            ),
            Outcome::Behind(behind_main())
        );
        assert_eq!(
            caught(
                brought_in,
                Carried::OnlyInStash,
                Some(Pushed::Sent(main_tracking()))
            ),
            Outcome::Warning {
                title: "Pulled origin/main into main, then pushed main to origin/main".into(),
                message: "Your uncommitted changes don't apply on the updated main, so they stay in the stash."
                    .into()
            }
        );
    }

    #[test]
    fn replaying_on_a_rewritten_upstream_says_so_and_asks_first() {
        let replayed = |ours| Pulled::Replayed {
            tracking: main_tracking(),
            ours,
        };
        assert_eq!(
            pulled(&replayed(2)),
            "Rebased 2 commits of main onto the rewritten origin/main"
        );
        assert_eq!(pulled(&replayed(0)), "Moved main to the rewritten origin/main");
        assert_eq!(
            caught_up(CaughtUp {
                pulled: replayed(1),
                carried: Carried::Along,
                pushed: Some(Pushed::Sent(main_tracking())),
            }),
            Outcome::Done(
                "Rebased 1 commit of main onto the rewritten origin/main, then pushed main to origin/main"
                    .into()
            )
        );
        let rewritten = UpstreamRewritten {
            tracking: main_tracking(),
            rewrite: Rewrite {
                since: id(2),
                lost: 1,
                ours: 1,
            },
            checked_out: true,
        };
        let asked = |then_push| Outcome::UpstreamRewritten {
            rewritten: rewritten.clone(),
            then_push,
        };
        assert_eq!(
            pulled_back((Pulled::UpstreamRewritten(rewritten.clone()), Carried::Along)),
            asked(false)
        );
        assert_eq!(pushed(Pushed::UpstreamRewritten(rewritten.clone())), asked(true));
        assert_eq!(
            caught_up(CaughtUp {
                pulled: Pulled::UpstreamRewritten(rewritten.clone()),
                carried: Carried::Along,
                pushed: None,
            }),
            asked(true)
        );
    }

    #[test]
    fn a_refused_fast_forward_points_to_the_other_pull_modes() {
        let diverged = anyhow::Error::from(Refusal::Diverged(main_tracking()));
        assert_eq!(
            failure(&diverged).message(),
            "main and origin/main have diverged, so main can't fast-forward. \
             Choose Fast-forward if possible or Rebase in the Pull menu."
        );
        let git = anyhow::anyhow!("hint: see git help\nfatal: could not read from remote");
        assert_eq!(failure(&git).message(), "fatal: could not read from remote");
    }

    #[test]
    fn branch_actions_name_both_branches_in_the_order_git_moves_them() {
        let done = |text: &str| Outcome::Done(text.into());
        let merged_along = |how| merged("feature/blame", "main", (how, Carried::Along));
        assert_eq!(
            merged_along(Merged::WithMergeCommit),
            done("Merged feature/blame into main")
        );
        assert_eq!(
            merged_along(Merged::FastForwarded),
            done("Fast-forwarded main to feature/blame")
        );
        assert_eq!(
            merged_along(Merged::UpToDate),
            done("main already has every commit of feature/blame")
        );
        assert_eq!(merged_along(Merged::Stopped), Outcome::Stopped);
        assert_eq!(
            merged_along(Merged::Squashed),
            done("Squashed feature/blame into one commit on main")
        );
        assert_eq!(
            merged_along(Merged::Replayed(1)),
            done("Rebased 1 commit of feature/blame onto main")
        );
        assert_eq!(
            merged_along(Merged::Replayed(3)),
            done("Rebased 3 commits of feature/blame onto main")
        );
        assert_eq!(
            merged_along(Merged::NothingNew),
            done("main already has the changes of feature/blame, so nothing was added")
        );
        let refused = anyhow::Error::from(Refusal::MergeCantFastForward(Tracking {
            branch: "main".into(),
            upstream: "feature/blame".into(),
        }));
        assert_eq!(
            failure(&refused).message(),
            "main and feature/blame have diverged, so main can't fast-forward. \
             Choose another way to merge them."
        );
        assert_eq!(
            rebased("main", "feature/blame", (Rebased::Replayed, Carried::Along)),
            done("Rebased main onto feature/blame")
        );
        assert_eq!(
            checked_out(&CheckedOut::Tracking(Tracking {
                branch: "feature/diff-view".into(),
                upstream: "origin/feature/diff-view".into()
            })),
            "Switched to the new branch feature/diff-view, tracking origin/feature/diff-view"
        );
        assert_eq!(
            checked_out(&CheckedOut::Existing("feature/blame".into())),
            "Switched to feature/blame"
        );
    }

    #[test]
    fn a_check_out_that_left_changes_in_the_stash_warns_under_where_it_switched() {
        let switched_to = |carried| switched("Switched to topic".into(), "topic", carried);
        assert_eq!(
            switched_to(Carried::Along),
            Outcome::Done("Switched to topic".into())
        );
        assert_eq!(
            switched_to(Carried::WithConflicts),
            Outcome::Warning {
                title: "Switched to topic".into(),
                message:
                    "Your uncommitted changes conflict with topic: resolve the conflicted files. \
                          The stash keeps a copy of them."
                        .into()
            }
        );
        assert_eq!(
            switched_to(Carried::OnlyInStash),
            Outcome::Warning {
                title: "Switched to topic".into(),
                message:
                    "Your uncommitted changes don't apply on topic, so they stay in the stash."
                        .into()
            }
        );
    }

    #[test]
    fn changes_put_aside_for_a_rebase_or_a_pull_are_reported_when_they_dont_come_back() {
        assert_eq!(
            rebased("main", "origin/main", (Rebased::Replayed, Carried::WithConflicts)),
            Outcome::Warning {
                title: "Rebased main onto origin/main".into(),
                message: "Your uncommitted changes conflict with the rebased main: resolve the conflicted files. \
                          The stash keeps a copy of them."
                    .into()
            }
        );
        assert_eq!(
            pulled_back((Pulled::Stopped(main_tracking()), Carried::Along)),
            Outcome::Stopped
        );
        assert_eq!(
            pulled_back((Pulled::BroughtIn(main_tracking()), Carried::OnlyInStash)),
            Outcome::Warning {
                title: "Pulled origin/main into main".into(),
                message: "Your uncommitted changes don't apply on the updated main, so they stay in the stash."
                    .into()
            }
        );
    }

    #[test]
    fn finishing_a_stopped_rebase_or_merge_names_its_branches() {
        let rebase = Underway::Rebase(Rebasing {
            branch: "main".into(),
            onto: "origin/main".into(),
            step: 2,
            total: 3,
            replaying: None,
        });
        let merge = Underway::Merge(Merging {
            from: "feature/blame".into(),
            into: "main".into(),
        });
        assert_eq!(
            continued(&rebase, Continued::Finished(Carried::Along)),
            Outcome::Done("Rebased main onto origin/main".into())
        );
        assert_eq!(continued(&rebase, Continued::StoppedAgain), Outcome::Stopped);
        assert_eq!(
            continued(&merge, Continued::Finished(Carried::Along)),
            Outcome::Done("Merged feature/blame into main".into())
        );
        assert_eq!(
            aborted(&rebase, Carried::Along),
            Outcome::Done("Aborted the rebase: main is back where it was".into())
        );
        assert_eq!(finish_failed(&merge, Finish::Continue), "Couldn't commit the merge");
        assert_eq!(finish_failed(&merge, Finish::Abort), "Couldn't abort the merge");
        assert_eq!(finish_failed(&rebase, Finish::Continue), "Couldn't continue the rebase");
    }

    #[test]
    fn deleting_a_remote_branch_names_its_remote() {
        let label = |name: &str, kind| RefLabel {
            name: name.to_owned().into(),
            kind,
            target: id(1),
            is_head: false,
            upstream: None,
            from_upstream: None,
            worktree: None,
        };
        assert_eq!(
            deleted(&label("origin/feature/x", RefKind::RemoteBranch)),
            "Deleted feature/x from origin"
        );
        assert_eq!(
            deleted(&label("feature/x", RefKind::LocalBranch)),
            "Deleted feature/x"
        );
    }
}
