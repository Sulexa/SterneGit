use anyhow::Result;

use super::{
    Carried, Merged, Pushed, Repo,
    command::{Exit, run, run_text},
    remote::head_commit,
};
use crate::flow::{Finish, Flow, OWN_SECTION, Step, config_lines, own_sections};

const FLOW_KEYS: &str = "^(gitflow|sternegit-flow)\\.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetUp {
    pub(crate) develop_made_from: Option<String>,
    pub(crate) pushed_to: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Finished {
    Done { carried: Carried, unpushed: Vec<String>, kept_there: bool },
    Stopped { into: String, left: Vec<Step>, set_aside: bool },
}

impl Repo {
    pub(crate) fn finish_flow_branch(&self, finish: &Finish) -> Result<Finished> {
        self.remember_finish_choices(finish)?;
        let set_aside = self.set_aside_until_done()?;
        let mut unpushed = Vec::new();
        let mut kept_there = false;
        let steps = finish.steps();
        for (ix, step) in steps.iter().enumerate() {
            match step {
                Step::Merge { into, mode } => {
                    self.check_out(into)?;
                    if self.merge(&finish.branch, *mode)?.0 == Merged::Stopped {
                        return Ok(Finished::Stopped {
                            into: into.clone(),
                            left: steps[ix + 1..].to_vec(),
                            set_aside,
                        });
                    }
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
                Step::Delete { remote } => {
                    let shared = self.has_upstream(&finish.branch)?;
                    self.delete_branch(&finish.branch)?;
                    if shared && let Some(remote) = remote {
                        kept_there = self.delete_remote_branch(remote, &finish.branch).is_err();
                    }
                }
            }
        }
        let carried = match set_aside {
            true => self.bring_back_set_aside()?,
            false => Carried::Along,
        };
        Ok(Finished::Done {
            carried,
            unpushed,
            kept_there,
        })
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
        git::{MergeMode, scratch::ScratchRepo},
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
