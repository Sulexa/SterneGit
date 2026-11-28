use crate::git::MergeMode;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Finish {
    pub(crate) branch: String,
    pub(crate) kind: String,
    pub(crate) merges: Vec<(String, MergeMode)>,
    pub(crate) tag: Option<(String, String)>,
    pub(crate) delete: bool,
    pub(crate) push: bool,
    pub(crate) remote: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Merge { into: String, mode: MergeMode },
    Tag { name: String, message: String },
    Push { branches: Vec<String>, tag: Option<String>, remote: String },
    Delete { remote: Option<String> },
}

impl Finish {
    pub(crate) fn steps(&self) -> Vec<Step> {
        let mut steps = Vec::new();
        for (ix, (into, mode)) in self.merges.iter().enumerate() {
            steps.push(Step::Merge {
                into: into.clone(),
                mode: *mode,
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
    use super::{Finish, Step};
    use crate::git::MergeMode;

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
        }
    }

    #[test]
    fn a_release_tags_the_first_target_then_merges_on_then_pushes_and_deletes() {
        let names: Vec<String> = release()
            .steps()
            .iter()
            .map(|step| match step {
                Step::Merge { into, .. } => format!("merge into {into}"),
                Step::Tag { name, .. } => format!("tag {name}"),
                Step::Push { branches, tag, .. } => format!("push {} {}", branches.join(" "), tag.as_deref().unwrap_or("")),
                Step::Delete { .. } => "delete".to_owned(),
            })
            .collect();
        assert_eq!(names, ["merge into main", "tag v1.0", "merge into develop", "push main develop v1.0", "delete"]);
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
