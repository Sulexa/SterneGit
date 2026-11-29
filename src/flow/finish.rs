use gix::ObjectId;
use serde::{Deserialize, Serialize};

use super::{read_mode, saved_mode};
use crate::git::{MergeMode, Merging, Underway};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Finish {
    pub(crate) branch: String,
    pub(crate) kind: String,
    pub(crate) merges: Vec<(String, MergeMode)>,
    pub(crate) tag: Option<(String, String)>,
    pub(crate) delete: bool,
    pub(crate) push: bool,
    pub(crate) remote: Option<String>,
    pub(crate) merged_on_server: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FinishPlan {
    pub(crate) finish: Finish,
    pub(crate) next: usize,
    pub(crate) set_aside: Option<ObjectId>,
    pub(crate) merged: Option<ObjectId>,
}

#[derive(Serialize, Deserialize)]
struct SavedPlan {
    branch: String,
    kind: String,
    merges: Vec<(String, String)>,
    tag: Option<(String, String)>,
    delete: bool,
    push: bool,
    remote: Option<String>,
    #[serde(default)]
    merged_on_server: bool,
    next: usize,
    #[serde(default)]
    set_aside_stash: Option<String>,
    #[serde(default)]
    merged: Option<String>,
}

impl FinishPlan {
    pub(crate) fn saved(&self) -> String {
        let finish = &self.finish;
        let saved = SavedPlan {
            branch: finish.branch.clone(),
            kind: finish.kind.clone(),
            merges: finish.merges.iter().map(|(into, mode)| (into.clone(), saved_mode(*mode).to_owned())).collect(),
            tag: finish.tag.clone(),
            delete: finish.delete,
            push: finish.push,
            remote: finish.remote.clone(),
            merged_on_server: finish.merged_on_server,
            next: self.next,
            set_aside_stash: self.set_aside.map(|id| id.to_string()),
            merged: self.merged.map(|id| id.to_string()),
        };
        serde_json::to_string_pretty(&saved).unwrap_or_default()
    }

    pub(crate) fn of(finish: Finish) -> Self {
        Self {
            finish,
            next: 0,
            set_aside: None,
            merged: None,
        }
    }

    pub(crate) fn read(saved: &str) -> Option<Self> {
        let saved: SavedPlan = serde_json::from_str(saved).ok()?;
        let merges = saved
            .merges
            .into_iter()
            .map(|(into, mode)| Some((into, read_mode(&mode)?)))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            finish: Finish {
                branch: saved.branch,
                kind: saved.kind,
                merges,
                tag: saved.tag,
                delete: saved.delete,
                push: saved.push,
                remote: saved.remote,
                merged_on_server: saved.merged_on_server,
            },
            next: saved.next,
            set_aside: saved.set_aside_stash.and_then(|hex| ObjectId::from_hex(hex.as_bytes()).ok()),
            merged: saved.merged.and_then(|hex| ObjectId::from_hex(hex.as_bytes()).ok()),
        })
    }

    pub(crate) fn left(&self) -> Vec<Step> {
        self.finish.steps().into_iter().skip(self.next).collect()
    }

    pub(crate) fn done(&self) -> Vec<Step> {
        self.finish.steps().into_iter().take(self.next).collect()
    }

    pub(crate) fn stopped_on(&self, underway: &Underway) -> bool {
        let Some(Step::Merge { into, mode }) = self.left().into_iter().next() else {
            return false;
        };
        let branch = &self.finish.branch;
        let merges_here = |merging: &Merging| merging.from == *branch && merging.into == into;
        match (mode, underway) {
            (MergeMode::Squash, Underway::Squash(merging)) => merges_here(merging),
            (MergeMode::RebaseThenFastForward, Underway::Replay(replay)) => {
                replay.from == *branch && replay.picking.branch == into
            }
            (MergeMode::FastForwardIfPossible | MergeMode::MergeCommit, Underway::Merge(merging)) => merges_here(merging),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Merge { into: String, mode: MergeMode },
    Update { into: String },
    Tag { name: String, message: String },
    Push { branches: Vec<String>, tag: Option<String>, remote: String },
    Delete { remote: Option<String> },
}

impl Finish {
    pub(crate) fn steps(&self) -> Vec<Step> {
        let mut steps = Vec::new();
        for (ix, (into, mode)) in self.merges.iter().enumerate() {
            steps.push(match ix == 0 && self.merged_on_server {
                true => Step::Update { into: into.clone() },
                false => Step::Merge {
                    into: into.clone(),
                    mode: *mode,
                },
            });
            if ix == 0
                && let Some((name, message)) = &self.tag
            {
                steps.push(Step::Tag {
                    name: name.clone(),
                    message: message.clone(),
                });
            }
        }
        if self.push
            && let Some(remote) = &self.remote
        {
            steps.push(Step::Push {
                branches: self.merges.iter().map(|(into, _)| into.clone()).collect(),
                tag: self.tag.as_ref().map(|(name, _)| name.clone()),
                remote: remote.clone(),
            });
        }
        if self.delete {
            steps.push(Step::Delete {
                remote: self.remote.clone(),
            });
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    use gix::ObjectId;

    use super::{Finish, FinishPlan, Step};
    use crate::git::{MergeMode, Merging, Picking, Replay, Replaying, Underway};

    fn release() -> Finish {
        Finish {
            branch: "release/1.0".to_owned(),
            kind: "release".to_owned(),
            merges: vec![
                ("main".to_owned(), MergeMode::MergeCommit),
                ("develop".to_owned(), MergeMode::MergeCommit),
            ],
            tag: Some(("v1.0".to_owned(), "Release 1.0".to_owned())),
            delete: true,
            push: true,
            remote: Some("origin".to_owned()),
            merged_on_server: false,
        }
    }

    #[test]
    fn a_release_tags_the_first_target_then_merges_on_then_pushes_and_deletes() {
        let names: Vec<String> = release()
            .steps()
            .iter()
            .map(|step| match step {
                Step::Merge { into, .. } => format!("merge into {into}"),
                Step::Update { into } => format!("update {into}"),
                Step::Tag { name, .. } => format!("tag {name}"),
                Step::Push { branches, tag, .. } => format!("push {} {}", branches.join(" "), tag.as_deref().unwrap_or("")),
                Step::Delete { .. } => "delete".to_owned(),
            })
            .collect();
        assert_eq!(names, ["merge into main", "tag v1.0", "merge into develop", "push main develop v1.0", "delete"]);
    }

    #[test]
    fn a_release_merged_by_its_pull_request_updates_main_instead_of_merging() {
        let finish = Finish {
            merged_on_server: true,
            ..release()
        };
        assert_eq!(finish.steps()[0], Step::Update { into: "main".to_owned() });
        assert!(matches!(finish.steps()[2], Step::Merge { .. }));
        assert_eq!(FinishPlan::read(&FinishPlan::of(finish.clone()).saved()).map(|plan| plan.finish), Some(finish));
    }

    #[test]
    fn a_saved_plan_reads_back_the_same() {
        let plan = FinishPlan {
            finish: release(),
            next: 3,
            set_aside: Some(ObjectId::null(gix::hash::Kind::Sha1)),
            merged: Some(ObjectId::null(gix::hash::Kind::Sha1)),
        };
        assert_eq!(FinishPlan::read(&plan.saved()), Some(plan.clone()));
        assert_eq!(plan.left().len(), 2);
        assert_eq!(plan.done().len(), 3);
        assert_eq!(FinishPlan::read("{ not json"), None);
    }

    #[test]
    fn a_plan_stopped_on_its_merge_owns_only_that_merge() {
        let merging = |from: &str, into: &str| Merging {
            from: from.to_owned(),
            into: into.to_owned(),
        };
        let mut plan = FinishPlan::of(release());
        assert!(plan.stopped_on(&Underway::Merge(merging("release/1.0", "main"))));
        assert!(!plan.stopped_on(&Underway::Merge(merging("release/1.0", "develop"))));
        assert!(!plan.stopped_on(&Underway::Merge(merging("hotfix/1.0.1", "main"))));
        assert!(!plan.stopped_on(&Underway::Squash(merging("release/1.0", "main"))));
        plan.next = 1;
        assert!(!plan.stopped_on(&Underway::Merge(merging("release/1.0", "main"))));
        plan.next = 2;
        assert!(plan.stopped_on(&Underway::Merge(merging("release/1.0", "develop"))));
        plan.finish.merges[1].1 = MergeMode::Squash;
        assert!(plan.stopped_on(&Underway::Squash(merging("release/1.0", "develop"))));
        assert!(!plan.stopped_on(&Underway::Merge(merging("release/1.0", "develop"))));
        let replay = Underway::Replay(Replay {
            from: "release/1.0".to_owned(),
            picking: Picking {
                branch: "develop".to_owned(),
                commit: Replaying {
                    id: "abc1234".to_owned(),
                    subject: "bump".to_owned(),
                },
                place: None,
            },
        });
        assert!(!plan.stopped_on(&replay));
        plan.finish.merges[1].1 = MergeMode::RebaseThenFastForward;
        assert!(plan.stopped_on(&replay));
    }

    #[test]
    fn without_a_remote_nothing_is_pushed() {
        let finish = Finish {
            remote: None,
            delete: false,
            ..release()
        };
        assert!(finish.steps().iter().all(|step| matches!(step, Step::Merge { .. } | Step::Tag { .. })));
    }
}
