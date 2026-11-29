use anyhow::Result;
use gix::ObjectId;

use super::{
    Carried, Continued, Merged, Pushed, Repo,
    command::{Exit, run, run_text},
    remote::head_commit,
};
use crate::flow::{Finish, FinishPlan, Flow, OWN_SECTION, Step, config_lines, own_sections};

const FLOW_KEYS: &str = "^(gitflow|sternegit-flow)\\.";
const FINISH_PLAN: &str = "sternegit-flow-finish.json";
const PENDING: &str = "sternegit-flow-pending";
const PENDING_KEYS: &str = "^sternegit-flow-pending\\.";
const LOCAL_BRANCHES: &str = "refs/heads/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetUp {
    pub(crate) develop_made_from: Option<String>,
    pub(crate) pushed_to: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingPull {
    pub(crate) number: u64,
    pub(crate) finish: Finish,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Finished {
    Done { carried: Carried, unpushed: Vec<String>, kept_here: bool, kept_there: bool },
    Stopped { into: String, left: Vec<Step>, set_aside: bool },
}

impl Repo {
    pub(crate) fn finish_flow_branch(&self, finish: &Finish) -> Result<Finished> {
        self.remember_finish_choices(finish)?;
        let set_aside = self.set_aside_until_done()?;
        self.run_finish(FinishPlan {
            finish: finish.clone(),
            next: 0,
            set_aside,
            merged: None,
        })
    }

    pub(crate) fn wait_for_pull(&self, number: u64, finish: &Finish) -> Result<()> {
        let rest = Finish {
            merged_on_server: true,
            ..finish.clone()
        };
        let plan = serde_json::to_string(&serde_json::from_str::<serde_json::Value>(&FinishPlan::of(rest).saved())?)?;
        for (key, value) in [("pull", number.to_string()), ("plan", plan)] {
            let key = format!("{PENDING}.{}.{key}", finish.branch);
            run(&self.location, &["config", "--local", &key, &value], Exit::Success)?;
        }
        Ok(())
    }

    pub(crate) fn pending_pulls(&self) -> Vec<PendingPull> {
        let listed = run_text(&self.location, &["config", "--local", "--get-regexp", PENDING_KEYS], Exit::SuccessOrDifference)
            .unwrap_or_default();
        let entries = config_lines(&listed);
        let value = |branch: &str, name: &str| {
            let key = format!("{PENDING}.{branch}.{name}");
            entries.iter().find(|(found, _)| found.eq_ignore_ascii_case(&key)).map(|(_, value)| value.clone())
        };
        let mut branches: Vec<String> = Vec::new();
        for (key, _) in &entries {
            if let Some((branch, _)) = key.get(PENDING.len() + 1..).and_then(|rest| rest.rsplit_once('.'))
                && !branches.iter().any(|known| known == branch)
            {
                branches.push(branch.to_owned());
            }
        }
        branches
            .iter()
            .filter_map(|branch| {
                let number = value(branch, "pull")?.trim().parse().ok()?;
                let plan = FinishPlan::read(&value(branch, "plan")?)?;
                Some(PendingPull {
                    number,
                    finish: plan.finish,
                })
            })
            .collect()
    }

    pub(crate) fn forget_pending_pull(&self, branch: &str) -> Result<()> {
        run(
            &self.location,
            &["config", "--local", "--remove-section", &format!("{PENDING}.{branch}")],
            Exit::Success,
        )
        .map(drop)
    }

    pub(crate) fn finish_merged_pull(&self, branch: &str) -> Result<Option<(Finish, Finished)>> {
        let Some(pending) = self.pending_pulls().into_iter().find(|pending| pending.finish.branch == branch) else {
            return Ok(None);
        };
        self.forget_pending_pull(branch)?;
        let finished = self.finish_flow_branch(&pending.finish)?;
        Ok(Some((pending.finish, finished)))
    }

    pub(crate) fn pending_finish(&self) -> Option<FinishPlan> {
        let saved = std::fs::read_to_string(self.local().git_dir().join(FINISH_PLAN)).ok()?;
        FinishPlan::read(&saved)
    }

    pub(crate) fn finish_the_rest(&self, merge_committed: bool) -> Result<Option<(FinishPlan, Finished)>> {
        let Some(mut plan) = self.pending_finish() else {
            return Ok(None);
        };
        if self.underway().is_some() {
            return Ok(None);
        }
        if merge_committed {
            plan.next += 1;
        }
        Ok(Some((plan.clone(), self.run_finish(plan)?)))
    }

    pub(crate) fn continue_underway_and_finish(&self) -> Result<(Continued, Option<(FinishPlan, Finished)>)> {
        let stopped_the_finish = self.finish_stopped_on_underway();
        let continued = self.continue_underway()?;
        if continued == Continued::StoppedAgain || !stopped_the_finish {
            return Ok((continued, None));
        }
        Ok((continued, self.finish_the_rest(true)?))
    }

    pub(crate) fn abort_underway_and_finish(&self) -> Result<(Carried, Option<(FinishPlan, Carried)>)> {
        let stopped_the_finish = self.finish_stopped_on_underway();
        let carried = self.abort_underway()?;
        match stopped_the_finish {
            true => Ok((carried, self.drop_finish()?)),
            false => Ok((carried, None)),
        }
    }

    fn finish_stopped_on_underway(&self) -> bool {
        self.underway()
            .zip(self.pending_finish())
            .is_some_and(|(underway, plan)| plan.stopped_on(&underway))
    }

    pub(crate) fn drop_finish(&self) -> Result<Option<(FinishPlan, Carried)>> {
        let Some(plan) = self.pending_finish() else {
            return Ok(None);
        };
        std::fs::remove_file(self.local().git_dir().join(FINISH_PLAN))?;
        let carried = self.bring_back_set_aside(plan.set_aside)?;
        Ok(Some((plan, carried)))
    }

    fn save_finish(&self, plan: &FinishPlan) -> Result<()> {
        Ok(std::fs::write(self.local().git_dir().join(FINISH_PLAN), plan.saved())?)
    }

    fn run_finish(&self, mut plan: FinishPlan) -> Result<Finished> {
        let finish = plan.finish.clone();
        let set_aside = plan.set_aside;
        let mut unpushed = Vec::new();
        let mut kept_here = false;
        let mut kept_there = false;
        let steps = finish.steps();
        for (ix, step) in steps.iter().enumerate().skip(plan.next) {
            plan.next = ix;
            if let Step::Merge { .. } = step {
                plan.merged = Some(self.branch_tip(&finish.branch)?);
            }
            self.save_finish(&plan)?;
            match step {
                Step::Merge { into, mode } => {
                    self.check_out(into)?;
                    if self.merge(&finish.branch, *mode)?.0 == Merged::Stopped {
                        return Ok(Finished::Stopped {
                            into: into.clone(),
                            left: steps[ix + 1..].to_vec(),
                            set_aside: set_aside.is_some(),
                        });
                    }
                }
                Step::Update { into } => {
                    self.update_base(into)?;
                    self.check_out(into)?;
                }
                Step::Tag { name, message } => {
                    let tip = head_commit(&self.local()).ok_or_else(|| anyhow::anyhow!("HEAD has no commit to tag"))?;
                    self.create_tag(name, tip, Some(message))?;
                }
                Step::Push { branches, tag, remote } => {
                    for branch in branches {
                        let sent = matches!(
                            self.push_branch(branch),
                            Ok(Pushed::Sent(_) | Pushed::AlreadyThere(_) | Pushed::Forced(_))
                        );
                        if !sent {
                            unpushed.push(branch.clone());
                        }
                    }
                    if let Some(tag) = tag
                        && self.push_tag(remote, tag).is_err()
                    {
                        unpushed.push(tag.clone());
                    }
                }
                Step::Delete { .. } if self.holds_commits_merged_nowhere(&finish, plan.merged)? => kept_here = true,
                Step::Delete { remote } => {
                    let shared = self.has_upstream(&finish.branch)?;
                    self.delete_branch(&finish.branch)?;
                    if shared && let Some(remote) = remote {
                        kept_there = self.delete_remote_branch(remote, &finish.branch).is_err();
                    }
                }
            }
        }
        std::fs::remove_file(self.local().git_dir().join(FINISH_PLAN))?;
        let carried = self.bring_back_set_aside(set_aside)?;
        Ok(Finished::Done {
            carried,
            unpushed,
            kept_here,
            kept_there,
        })
    }

    fn branch_tip(&self, branch: &str) -> Result<ObjectId> {
        let tip = run_text(
            &self.location,
            &["rev-parse", "--verify", "--quiet", &format!("{LOCAL_BRANCHES}{branch}")],
            Exit::Success,
        )?;
        Ok(ObjectId::from_hex(tip.trim().as_bytes())?)
    }

    fn holds_commits_merged_nowhere(&self, finish: &Finish, merged: Option<ObjectId>) -> Result<bool> {
        let tip = format!("{LOCAL_BRANCHES}{}", finish.branch);
        let targets: Vec<String> = finish.merges.iter().map(|(into, _)| format!("{LOCAL_BRANCHES}{into}")).collect();
        let merged = merged.map(|id| id.to_string());
        let mut args = vec!["rev-list", "--count", tip.as_str(), "--not", "--remotes"];
        args.extend(targets.iter().map(String::as_str));
        args.extend(merged.as_deref());
        args.push("--");
        let count = run_text(&self.location, &args, Exit::Success)?;
        Ok(count.trim() != "0")
    }

    fn remember_finish_choices(&self, finish: &Finish) -> Result<()> {
        for (key, value) in [("delete", finish.delete), ("push", finish.push)] {
            let key = format!("{OWN_SECTION}.{}.{key}", finish.kind);
            run(&self.location, &["config", "--local", &key, &value.to_string()], Exit::Success)?;
        }
        Ok(())
    }

    pub(crate) fn flow(&self) -> Result<Option<Flow>> {
        Ok(Flow::from_config(&self.flow_entries(&[])?))
    }

    fn flow_entries(&self, scope: &[&str]) -> Result<Vec<(String, String)>> {
        let mut args = vec!["config"];
        args.extend(scope);
        args.extend(["--get-regexp", FLOW_KEYS]);
        Ok(config_lines(&run_text(&self.location, &args, Exit::SuccessOrDifference)?))
    }

    pub(crate) fn save_flow(&self, flow: &Flow) -> Result<()> {
        for id in own_sections(&self.flow_entries(&["--local"])?) {
            run(
                &self.location,
                &["config", "--local", "--remove-section", &format!("{OWN_SECTION}.{id}")],
                Exit::Success,
            )?;
        }
        for (key, value) in flow.entries() {
            let adds = key.starts_with(OWN_SECTION);
            let mut args = vec!["config", "--local"];
            if adds {
                args.push("--add");
            }
            args.extend([key.as_str(), value.as_str()]);
            run(&self.location, &args, Exit::Success)?;
        }
        Ok(())
    }

    pub(crate) fn start_flow_branch(&self, name: &str, base: &str, update_base: bool) -> Result<Carried> {
        if update_base {
            self.update_base(base)?;
        }
        self.create_branch(name, Some(base))
    }

    fn update_base(&self, base: &str) -> Result<()> {
        let checked_out = run_text(&self.location, &["branch", "--show-current"], Exit::Success)?;
        match checked_out.trim() == base {
            true => run(
                &self.location,
                &["merge", "--ff-only", "--quiet", &format!("{base}@{{upstream}}")],
                Exit::Success,
            )
            .map(drop),
            false => self.pull_branch(base).map(drop),
        }
    }

    pub(crate) fn set_up_flow(&self, flow: &Flow) -> Result<SetUp> {
        let develop_made_from = match self.has_branch(&flow.develop) {
            true => None,
            false => {
                run(
                    &self.location,
                    &["branch", "--no-track", &flow.develop, &flow.main],
                    Exit::Success,
                )?;
                Some(flow.main.clone())
            }
        };
        self.save_flow(flow)?;
        let main_is_shared = self.has_upstream(&flow.main)?;
        let pushed_to = match develop_made_from.is_some() && main_is_shared {
            true => match self.push_branch(&flow.develop)? {
                Pushed::Sent(tracking) | Pushed::AlreadyThere(tracking) | Pushed::Forced(tracking) => Some(tracking.upstream),
                Pushed::Behind(_) | Pushed::UpstreamRewritten(_) => None,
            },
            false => None,
        };
        Ok(SetUp {
            develop_made_from,
            pushed_to,
        })
    }
}

#[cfg(test)]
mod tests {
    use anyhow::Result;

    use super::Finished;
    use crate::{
        flow::{Finish, Flow, Kind, Place},
        git::{Carried, Continued, MergeMode, scratch::ScratchRepo},
    };

    fn with_develop(label: &str) -> Result<ScratchRepo> {
        let scratch = ScratchRepo::new(label)?;
        scratch.write("a.txt", "a\n")?;
        scratch.git(&["add", "a.txt"])?;
        scratch.commit("first")?;
        scratch.git(&["branch", "develop"])?;
        Ok(scratch)
    }

    fn finish(branch: &str, kind: &str, into: &[&str], tag: Option<&str>) -> Finish {
        Finish {
            branch: branch.to_owned(),
            kind: kind.to_owned(),
            merges: into.iter().map(|target| ((*target).to_owned(), MergeMode::MergeCommit)).collect(),
            tag: tag.map(|name| (name.to_owned(), format!("Release {name}"))),
            delete: true,
            push: true,
            remote: None,
            merged_on_server: false,
        }
    }

    #[test]
    fn finishing_a_feature_merges_it_into_develop_and_deletes_it() -> Result<()> {
        let scratch = with_develop("flow-finish-feature")?;
        scratch.git(&["switch", "--quiet", "--create=feature/x", "develop"])?;
        scratch.commit("x")?;
        scratch.write("loose.txt", "kept\n")?;
        let finished = scratch.open()?.0.finish_flow_branch(&finish("feature/x", "feature", &["develop"], None))?;
        assert!(matches!(finished, Finished::Done { .. }), "{finished:?}");
        assert_eq!(scratch.git(&["branch", "--show-current"])?.trim(), "develop");
        assert_eq!(scratch.git(&["log", "-1", "--format=%P", "develop"])?.split_whitespace().count(), 2);
        assert!(scratch.git(&["rev-parse", "--verify", "--quiet", "feature/x"]).is_err());
        assert_eq!(std::fs::read_to_string(scratch.dir.join("loose.txt"))?, "kept\n");
        assert_eq!(scratch.git(&["config", "sternegit-flow.feature.delete"])?.trim(), "true");
        Ok(())
    }

    #[test]
    fn finishing_a_release_tags_main_and_merges_into_develop_too() -> Result<()> {
        let scratch = with_develop("flow-finish-release")?;
        scratch.git(&["switch", "--quiet", "--create=release/1.0", "develop"])?;
        scratch.commit("bump")?;
        let mut release = finish("release/1.0", "release", &["main", "develop"], Some("v1.0"));
        release.delete = false;
        scratch.open()?.0.finish_flow_branch(&release)?;
        let main_merge = scratch.git(&["rev-parse", "main"])?;
        assert_eq!(scratch.git(&["rev-parse", "v1.0^{commit}"])?, main_merge);
        assert_eq!(scratch.git(&["cat-file", "-t", "v1.0"])?.trim(), "tag");
        assert_eq!(scratch.git(&["branch", "--show-current"])?.trim(), "develop");
        scratch.git(&["merge-base", "--is-ancestor", "release/1.0", "develop"])?;
        assert_eq!(scratch.git(&["config", "sternegit-flow.release.delete"])?.trim(), "false");
        Ok(())
    }

    #[test]
    fn a_conflict_stops_the_finish_and_says_what_is_left() -> Result<()> {
        let scratch = with_develop("flow-finish-conflict")?;
        scratch.git(&["switch", "--quiet", "--create=hotfix/1.0.1", "main"])?;
        scratch.write("a.txt", "fix\n")?;
        scratch.git(&["commit", "--quiet", "--all", "-m", "fix"])?;
        scratch.git(&["switch", "--quiet", "develop"])?;
        scratch.write("a.txt", "other\n")?;
        scratch.git(&["commit", "--quiet", "--all", "-m", "other"])?;
        let finished = scratch
            .open()?
            .0
            .finish_flow_branch(&finish("hotfix/1.0.1", "hotfix", &["main", "develop"], Some("v1.0.1")))?;
        let Finished::Stopped { into, left, .. } = finished else {
            panic!("{finished:?}");
        };
        assert_eq!(into, "develop");
        assert_eq!(left.len(), 1);
        assert_eq!(scratch.git(&["rev-parse", "v1.0.1^{commit}"])?, scratch.git(&["rev-parse", "main"])?);
        assert!(scratch.git(&["rev-parse", "--verify", "--quiet", "hotfix/1.0.1"]).is_ok());
        Ok(())
    }

    fn stopped_hotfix(label: &str) -> Result<ScratchRepo> {
        let scratch = with_develop(label)?;
        scratch.git(&["switch", "--quiet", "--create=hotfix/1.0.1", "main"])?;
        scratch.write("a.txt", "fix\n")?;
        scratch.git(&["commit", "--quiet", "--all", "-m", "fix"])?;
        scratch.git(&["switch", "--quiet", "develop"])?;
        scratch.write("a.txt", "other\n")?;
        scratch.git(&["commit", "--quiet", "--all", "-m", "other"])?;
        scratch.write("loose.txt", "mine\n")?;
        let finished = scratch
            .open()?
            .0
            .finish_flow_branch(&finish("hotfix/1.0.1", "hotfix", &["main", "develop"], Some("v1.0.1")))?;
        assert!(matches!(finished, Finished::Stopped { set_aside: true, .. }), "{finished:?}");
        Ok(scratch)
    }

    #[test]
    fn a_stopped_finish_is_saved_and_runs_the_rest_once_the_merge_is_committed() -> Result<()> {
        let scratch = stopped_hotfix("flow-finish-resume")?;
        let repo = scratch.open()?.0;
        let plan = repo.pending_finish().expect("a saved plan");
        assert_eq!((plan.next, plan.done().len(), plan.left().len()), (2, 2, 2));
        assert_eq!(repo.finish_the_rest(true)?, None);
        scratch.write("a.txt", "fix and other\n")?;
        scratch.git(&["add", "a.txt"])?;
        scratch.git(&["commit", "--quiet", "--no-edit"])?;
        let (_, finished) = scratch.open()?.0.finish_the_rest(true)?.expect("the rest ran");
        assert!(matches!(finished, Finished::Done { .. }), "{finished:?}");
        assert!(scratch.git(&["rev-parse", "--verify", "--quiet", "hotfix/1.0.1"]).is_err());
        assert_eq!(scratch.open()?.0.pending_finish(), None);
        assert_eq!(std::fs::read_to_string(scratch.dir.join("loose.txt"))?, "mine\n");
        Ok(())
    }

    #[test]
    fn continuing_a_stopped_squash_keeps_the_finishs_changes_set_aside_until_the_end() -> Result<()> {
        let scratch = with_develop("flow-finish-squash-set-aside")?;
        scratch.git(&["switch", "--quiet", "--create=feature/x", "develop"])?;
        scratch.write("a.txt", "feature\n")?;
        scratch.git(&["commit", "--quiet", "--all", "-m", "feature"])?;
        scratch.git(&["switch", "--quiet", "develop"])?;
        scratch.write("a.txt", "other\n")?;
        scratch.git(&["commit", "--quiet", "--all", "-m", "other"])?;
        scratch.write("loose.txt", "mine\n")?;
        let mut feature = finish("feature/x", "feature", &["develop"], None);
        feature.merges[0].1 = MergeMode::Squash;
        let finished = scratch.open()?.0.finish_flow_branch(&feature)?;
        assert!(matches!(finished, Finished::Stopped { set_aside: true, .. }), "{finished:?}");
        scratch.write("a.txt", "feature and other\n")?;
        scratch.git(&["add", "a.txt"])?;
        let repo = scratch.open()?.0;
        repo.continue_underway()?;
        assert!(!scratch.dir.join("loose.txt").exists());
        assert_eq!(scratch.git(&["stash", "list"])?.lines().count(), 1);
        let (_, finished) = repo.finish_the_rest(true)?.expect("the rest ran");
        assert!(matches!(finished, Finished::Done { .. }), "{finished:?}");
        assert_eq!(std::fs::read_to_string(scratch.dir.join("loose.txt"))?, "mine\n");
        assert_eq!(scratch.git(&["stash", "list"])?, "");
        Ok(())
    }

    fn failed_release_then_conflicting_pick(label: &str) -> Result<ScratchRepo> {
        let scratch = with_develop(label)?;
        scratch.git(&["switch", "--quiet", "--create=release/1.0", "develop"])?;
        scratch.commit("bump")?;
        let release = finish("release/1.0", "release", &["missing", "develop"], Some("v1.0"));
        assert!(scratch.open()?.0.finish_flow_branch(&release).is_err());
        assert_eq!(scratch.open()?.0.pending_finish().map(|plan| plan.next), Some(0));
        scratch.git(&["switch", "--quiet", "--create=side", "develop"])?;
        scratch.write("a.txt", "side\n")?;
        scratch.git(&["commit", "--quiet", "--all", "-m", "side"])?;
        scratch.git(&["switch", "--quiet", "develop"])?;
        scratch.write("a.txt", "develop\n")?;
        scratch.git(&["commit", "--quiet", "--all", "-m", "develop"])?;
        assert!(scratch.git(&["cherry-pick", "side"]).is_err());
        Ok(scratch)
    }

    #[test]
    fn continuing_another_operation_leaves_a_stopped_finish_where_it_was() -> Result<()> {
        let scratch = failed_release_then_conflicting_pick("flow-finish-other-continue")?;
        scratch.write("a.txt", "both\n")?;
        scratch.git(&["add", "a.txt"])?;
        let (continued, finished) = scratch.open()?.0.continue_underway_and_finish()?;
        assert_eq!(continued, Continued::Finished(Carried::Along));
        assert_eq!(finished, None);
        assert_eq!(scratch.open()?.0.pending_finish().map(|plan| plan.next), Some(0));
        assert!(scratch.git(&["rev-parse", "--verify", "--quiet", "release/1.0"]).is_ok());
        assert!(scratch.git(&["rev-parse", "--verify", "--quiet", "v1.0"]).is_err());
        Ok(())
    }

    #[test]
    fn aborting_another_operation_keeps_a_stopped_finish() -> Result<()> {
        let scratch = failed_release_then_conflicting_pick("flow-finish-other-abort")?;
        let (_, dropped) = scratch.open()?.0.abort_underway_and_finish()?;
        assert_eq!(dropped, None);
        assert_eq!(scratch.open()?.0.pending_finish().map(|plan| plan.next), Some(0));
        Ok(())
    }

    #[test]
    fn continuing_the_finishs_own_merge_runs_the_rest() -> Result<()> {
        let scratch = stopped_hotfix("flow-finish-own-continue")?;
        scratch.write("a.txt", "fix and other\n")?;
        scratch.git(&["add", "a.txt"])?;
        let (_, finished) = scratch.open()?.0.continue_underway_and_finish()?;
        assert!(matches!(finished, Some((_, Finished::Done { .. }))), "{finished:?}");
        assert!(scratch.git(&["rev-parse", "--verify", "--quiet", "hotfix/1.0.1"]).is_err());
        Ok(())
    }

    #[test]
    fn aborting_the_finishs_own_merge_drops_the_finish() -> Result<()> {
        let scratch = stopped_hotfix("flow-finish-own-abort")?;
        let (_, dropped) = scratch.open()?.0.abort_underway_and_finish()?;
        assert!(dropped.is_some());
        assert_eq!(scratch.open()?.0.pending_finish(), None);
        assert_eq!(std::fs::read_to_string(scratch.dir.join("loose.txt"))?, "mine\n");
        Ok(())
    }

    #[test]
    fn a_merge_aborted_outside_runs_again_when_the_rest_is_finished() -> Result<()> {
        let scratch = stopped_hotfix("flow-finish-aborted-outside")?;
        scratch.git(&["merge", "--abort"])?;
        let finished = scratch.open()?.0.finish_the_rest(false)?.expect("the rest ran").1;
        assert!(matches!(finished, Finished::Stopped { .. }), "{finished:?}");
        assert!(scratch.git(&["rev-parse", "--verify", "--quiet", "hotfix/1.0.1"]).is_ok());
        Ok(())
    }

    #[test]
    fn a_merge_committed_outside_counts_as_done_when_the_rest_is_finished() -> Result<()> {
        let scratch = stopped_hotfix("flow-finish-committed-outside")?;
        let fix = scratch.git(&["rev-parse", "hotfix/1.0.1"])?;
        scratch.write("a.txt", "fix and other\n")?;
        scratch.git(&["add", "a.txt"])?;
        scratch.git(&["commit", "--quiet", "--no-edit"])?;
        let finished = scratch.open()?.0.finish_the_rest(false)?.expect("the rest ran").1;
        assert!(matches!(finished, Finished::Done { .. }), "{finished:?}");
        scratch.git(&["merge-base", "--is-ancestor", fix.trim(), "develop"])?;
        assert_eq!(scratch.git(&["log", "-1", "--format=%P", "develop"])?.split_whitespace().count(), 2);
        Ok(())
    }

    #[test]
    fn a_release_merged_by_its_pull_request_is_tagged_on_the_updated_main_and_merged_on() -> Result<()> {
        let (_origin, scratch, other) = behind_origin("flow-finish-pull")?;
        scratch.git(&["switch", "--quiet", "--create=release/1.0", "develop"])?;
        scratch.commit("bump")?;
        let tip = scratch.head()?;
        scratch.git(&["push", "--quiet", "--set-upstream", "origin", "release/1.0"])?;
        let mut release = finish("release/1.0", "release", &["main", "develop"], Some("v1.0"));
        release.remote = Some("origin".to_owned());
        release.push = false;
        let repo = scratch.open()?.0;
        repo.wait_for_pull(42, &release)?;
        let pending = repo.pending_pulls();
        assert_eq!(pending.len(), 1);
        assert_eq!((pending[0].number, pending[0].finish.merged_on_server), (42, true));
        other.git(&["fetch", "--quiet", "origin"])?;
        other.git(&["switch", "--quiet", "main"])?;
        other.git(&["merge", "--quiet", "--no-ff", "--no-edit", "origin/release/1.0"])?;
        other.git(&["push", "--quiet", "origin", "main"])?;
        scratch.git(&["fetch", "--quiet", "origin"])?;
        let (_, finished) = scratch.open()?.0.finish_merged_pull("release/1.0")?.expect("a pending pull");
        assert!(matches!(finished, Finished::Done { .. }), "{finished:?}");
        let server_main = other.head()?;
        assert_eq!(scratch.git(&["rev-parse", "main"])?.trim(), server_main);
        assert_eq!(scratch.git(&["rev-parse", "v1.0^{commit}"])?.trim(), server_main);
        scratch.git(&["merge-base", "--is-ancestor", &tip, "develop"])?;
        assert!(scratch.open()?.0.pending_pulls().is_empty());
        Ok(())
    }

    #[test]
    fn a_feature_merged_by_its_pull_request_keeps_the_commits_it_never_pushed() -> Result<()> {
        let (_origin, scratch, other) = behind_origin("flow-finish-pull-unpushed")?;
        scratch.git(&["switch", "--quiet", "--create=feature/x", "origin/develop"])?;
        scratch.commit("x")?;
        scratch.git(&["push", "--quiet", "--set-upstream", "origin", "feature/x"])?;
        let mut feature = finish("feature/x", "feature", &["develop"], None);
        feature.remote = Some("origin".to_owned());
        feature.push = false;
        scratch.open()?.0.wait_for_pull(7, &feature)?;
        scratch.commit("after the pull request")?;
        let unpushed = scratch.head()?;
        other.git(&["fetch", "--quiet", "origin"])?;
        other.git(&["merge", "--quiet", "--no-ff", "--no-edit", "origin/feature/x"])?;
        other.git(&["push", "--quiet", "origin", "develop"])?;
        scratch.git(&["fetch", "--quiet", "origin"])?;
        let (_, finished) = scratch.open()?.0.finish_merged_pull("feature/x")?.expect("a pending pull");
        assert!(matches!(finished, Finished::Done { kept_here: true, .. }), "{finished:?}");
        assert_eq!(scratch.git(&["rev-parse", "feature/x"])?.trim(), unpushed);
        assert!(scratch.git(&["rev-parse", "--verify", "--quiet", "origin/feature/x"]).is_ok());
        Ok(())
    }

    #[test]
    fn a_squashed_feature_is_deleted_once_its_squash_is_committed() -> Result<()> {
        let scratch = with_develop("flow-finish-squash-delete")?;
        scratch.git(&["switch", "--quiet", "--create=feature/x", "develop"])?;
        scratch.commit("x")?;
        scratch.commit("y")?;
        let mut feature = finish("feature/x", "feature", &["develop"], None);
        feature.merges[0].1 = MergeMode::Squash;
        let finished = scratch.open()?.0.finish_flow_branch(&feature)?;
        assert!(matches!(finished, Finished::Done { kept_here: false, .. }), "{finished:?}");
        assert!(scratch.git(&["rev-parse", "--verify", "--quiet", "feature/x"]).is_err());
        Ok(())
    }

    #[test]
    fn a_closed_pull_request_is_forgotten() -> Result<()> {
        let scratch = with_develop("flow-pending-forget")?;
        let repo = scratch.open()?.0;
        repo.wait_for_pull(7, &finish("feature/x", "feature", &["develop"], None))?;
        repo.forget_pending_pull("feature/x")?;
        assert!(scratch.open()?.0.pending_pulls().is_empty());
        Ok(())
    }

    #[test]
    fn dropping_a_stopped_finish_brings_the_changes_back_and_forgets_it() -> Result<()> {
        let scratch = stopped_hotfix("flow-finish-drop")?;
        scratch.git(&["merge", "--abort"])?;
        let (plan, _) = scratch.open()?.0.drop_finish()?.expect("a plan to drop");
        assert_eq!(plan.finish.branch, "hotfix/1.0.1");
        assert_eq!(scratch.open()?.0.pending_finish(), None);
        assert_eq!(std::fs::read_to_string(scratch.dir.join("loose.txt"))?, "mine\n");
        assert!(scratch.git(&["rev-parse", "--verify", "--quiet", "hotfix/1.0.1"]).is_ok());
        Ok(())
    }

    fn behind_origin(label: &str) -> Result<(ScratchRepo, ScratchRepo, ScratchRepo)> {
        let origin = ScratchRepo::bare(&format!("{label}-origin"))?;
        let scratch = ScratchRepo::new(label)?;
        scratch.commit("first")?;
        scratch.git(&["remote", "add", "origin", &origin.location()])?;
        scratch.git(&["branch", "develop"])?;
        scratch.git(&["push", "--quiet", "--set-upstream", "origin", "main", "develop"])?;
        let other = ScratchRepo::tracking(&format!("{label}-other"), &origin)?;
        other.git(&["switch", "--quiet", "--create", "develop", "origin/develop"])?;
        other.commit("second")?;
        other.git(&["push", "--quiet", "origin", "develop"])?;
        scratch.git(&["fetch", "--quiet", "origin"])?;
        Ok((origin, scratch, other))
    }

    #[test]
    fn starting_with_an_update_brings_the_base_up_to_its_upstream_first() -> Result<()> {
        let (_origin, scratch, other) = behind_origin("flow-start-update")?;
        scratch.open()?.0.start_flow_branch("feature/x", "develop", true)?;
        let tip = other.head()?;
        assert_eq!(scratch.git(&["rev-parse", "develop"])?.trim(), tip);
        assert_eq!(scratch.head()?, tip);
        assert_eq!(scratch.git(&["branch", "--show-current"])?.trim(), "feature/x");
        Ok(())
    }

    #[test]
    fn starting_from_the_checked_out_base_updates_it_too() -> Result<()> {
        let (_origin, scratch, other) = behind_origin("flow-start-checked-out")?;
        scratch.git(&["switch", "--quiet", "develop"])?;
        scratch.open()?.0.start_flow_branch("release/1.0", "develop", true)?;
        assert_eq!(scratch.git(&["rev-parse", "develop"])?.trim(), other.head()?);
        assert_eq!(scratch.git(&["branch", "--show-current"])?.trim(), "release/1.0");
        Ok(())
    }

    #[test]
    fn starting_without_the_update_leaves_the_base_where_it_was() -> Result<()> {
        let (_origin, scratch, _other) = behind_origin("flow-start-stay")?;
        let before = scratch.git(&["rev-parse", "develop"])?;
        scratch.open()?.0.start_flow_branch("feature/y", "develop", false)?;
        assert_eq!(scratch.git(&["rev-parse", "develop"])?, before);
        assert_eq!(scratch.head()?, before.trim());
        Ok(())
    }

    #[test]
    fn a_repository_without_gitflow_keys_has_no_flow() -> Result<()> {
        let scratch = ScratchRepo::new("flow-none")?;
        scratch.commit("first")?;
        assert_eq!(scratch.open()?.0.flow()?, None);
        Ok(())
    }

    #[test]
    fn setting_up_makes_develop_from_main_and_saves_the_flow() -> Result<()> {
        let scratch = ScratchRepo::new("flow-set-up")?;
        scratch.commit("first")?;
        let main = scratch.git(&["branch", "--show-current"])?.trim().to_owned();
        let flow = Flow::preset(Some(&main));
        let set_up = scratch.open()?.0.set_up_flow(&flow)?;
        assert_eq!(set_up.develop_made_from.as_deref(), Some(main.as_str()));
        assert_eq!(set_up.pushed_to, None);
        assert_eq!(scratch.git(&["rev-parse", "develop"])?, scratch.git(&["rev-parse", &main])?);
        assert_eq!(scratch.git(&["config", "gitflow.prefix.feature"])?.trim(), "feature/");
        assert_eq!(scratch.open()?.0.flow()?, Some(flow));
        Ok(())
    }

    #[test]
    fn saving_again_replaces_the_own_sections_instead_of_adding_to_them() -> Result<()> {
        let scratch = ScratchRepo::new("flow-save-twice")?;
        scratch.commit("first")?;
        let repo = scratch.open()?.0;
        let mut flow = Flow::preset(None);
        let mut support = Kind::custom("support".to_owned(), "Support".to_owned(), "support/".to_owned());
        support.from = Place::Tag;
        flow.kinds.push(support);
        flow.kinds[0].tag = true;
        repo.save_flow(&flow)?;
        repo.save_flow(&flow)?;
        assert_eq!(scratch.open()?.0.flow()?, Some(flow.clone()));
        flow.kinds.pop();
        flow.kinds[0].tag = false;
        repo.save_flow(&flow)?;
        assert_eq!(scratch.open()?.0.flow()?, Some(flow));
        assert_eq!(scratch.git(&["config", "--get-regexp", "^sternegit-flow"]).unwrap_or_default(), "");
        Ok(())
    }
}
