use std::fmt;

const CHANGES_IN_THE_WAY: [&str; 3] = [
    "You have unstaged changes",
    "Your index contains uncommitted changes",
    "would be overwritten by",
];
const UNTRACKED_IN_THE_WAY: &str = "untracked working tree files would be ";
const TRACKED_IN_THE_WAY: &str = "local changes to the following files would be ";
const FILES_NAMED: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tracking {
    pub(crate) branch: String,
    pub(crate) upstream: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Detached,
    NoUpstream { branch: String },
    NoRemote,
    NoRemoteToPushTo { branch: String },
    Diverged(Tracking),
    CantFastForward(Tracking),
    MergeCantFastForward(Tracking),
    RemoteAhead(Tracking),
    UpstreamMoved(Tracking),
    ChangesInTheWay,
    UntrackedInTheWay { files: Vec<String> },
    StashKept,
    StashNotApplied,
    StashGone,
    TagTakenThere { tag: String, remote: String },
    RepositoryOfItsOwn { path: String },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Detached => write!(f, "HEAD is detached: check out a branch first."),
            Refusal::NoUpstream { branch } => {
                write!(f, "{branch} has no upstream branch to pull from.")
            }
            Refusal::NoRemote => write!(f, "This repository has no remote yet."),
            Refusal::NoRemoteToPushTo { branch } => write!(
                f,
                "{branch} has no upstream branch, and with no origin among the remotes SterneGit can't tell where to push it."
            ),
            Refusal::Diverged(Tracking { branch, upstream }) => write!(
                f,
                "{branch} and {upstream} have diverged, so {branch} can't fast-forward."
            ),
            Refusal::CantFastForward(Tracking { branch, upstream }) => write!(
                f,
                "{branch} and {upstream} have diverged, so {branch} can't fast-forward. Check it out to merge or rebase."
            ),
            Refusal::MergeCantFastForward(Tracking { branch, upstream }) => write!(
                f,
                "{branch} and {upstream} have diverged, so {branch} can't fast-forward. Choose another way to merge them."
            ),
            Refusal::RemoteAhead(Tracking { branch, upstream }) => write!(
                f,
                "{upstream} has commits that {branch} doesn't have yet. Pull them, then push again."
            ),
            Refusal::UpstreamMoved(Tracking { upstream, .. }) => write!(
                f,
                "{upstream} moved again since SterneGit fetched it, so nothing was overwritten. Push again to see what it has now."
            ),
            Refusal::ChangesInTheWay => write!(
                f,
                "Uncommitted changes are in the way: commit or stash them, then try again."
            ),
            Refusal::UntrackedInTheWay { files } => write!(
                f,
                "Untracked files would be overwritten: {}. Move or delete them, then try again.",
                named(files)
            ),
            Refusal::StashKept => write!(
                f,
                "The stash didn't apply cleanly: resolve the conflicted files. The stash is kept, so nothing is lost."
            ),
            Refusal::StashNotApplied => write!(
                f,
                "The stash doesn't apply on top of the current files, so nothing changed. The stash is kept, so nothing is lost."
            ),
            Refusal::StashGone => write!(
                f,
                "That stash isn't there anymore: it was popped or deleted outside SterneGit."
            ),
            Refusal::TagTakenThere { tag, remote } => write!(
                f,
                "{remote} already has a different {tag}. Delete {tag} from {remote} first, then push it again."
            ),
            Refusal::RepositoryOfItsOwn { path } => {
                write!(f, "{path} is a repository of its own: SterneGit won't delete it.")
            }
        }
    }
}

impl std::error::Error for Refusal {}

pub(super) fn why_git_stopped(error: anyhow::Error) -> anyhow::Error {
    let message = error.to_string();
    let untracked = untracked_in_the_way(&message);
    if !untracked.is_empty() && !message.contains(TRACKED_IN_THE_WAY) {
        Refusal::UntrackedInTheWay { files: untracked }.into()
    } else if CHANGES_IN_THE_WAY.iter().any(|why| message.contains(why)) {
        Refusal::ChangesInTheWay.into()
    } else {
        error
    }
}

impl Refusal {
    pub(super) fn is_changes_in_the_way(&self) -> bool {
        matches!(
            self,
            Refusal::ChangesInTheWay | Refusal::UntrackedInTheWay { .. }
        )
    }
}

fn untracked_in_the_way(message: &str) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    let mut lines = message.lines();
    while lines.any(|line| line.contains(UNTRACKED_IN_THE_WAY)) {
        for file in lines.clone().take_while(|line| line.starts_with('\t')) {
            let file = file.trim().to_owned();
            if !files.contains(&file) {
                files.push(file);
            }
        }
    }
    files
}

fn named(files: &[String]) -> String {
    let shown = files[..files.len().min(FILES_NAMED)].join(", ");
    match files.len().saturating_sub(FILES_NAMED) {
        0 => shown,
        1 => format!("{shown} and 1 more"),
        more => format!("{shown} and {more} more"),
    }
}

#[cfg(test)]
mod tests {
    use super::{Refusal, why_git_stopped};

    const MERGE_SAID: &str = "error: The following untracked working tree files would be overwritten by merge:\n\tAssets/Sounds.cs\n\tAssets/Sounds.cs.meta\nPlease move or remove them before you merge.\nAborting";

    fn refusal(said: &str) -> Option<Refusal> {
        why_git_stopped(anyhow::anyhow!("{said}")).downcast().ok()
    }

    #[test]
    fn untracked_files_in_the_way_are_named() {
        let refused = refusal(MERGE_SAID).expect("a refusal");
        assert_eq!(
            refused,
            Refusal::UntrackedInTheWay {
                files: vec!["Assets/Sounds.cs".into(), "Assets/Sounds.cs.meta".into()]
            }
        );
        assert_eq!(
            refused.to_string(),
            "Untracked files would be overwritten: Assets/Sounds.cs, Assets/Sounds.cs.meta. Move or delete them, then try again."
        );
        assert!(refused.is_changes_in_the_way());
    }

    #[test]
    fn a_long_list_ends_with_how_many_more() {
        let listed: String = (1..=8).map(|n| format!("\tf{n}\n")).collect();
        let said = format!("error: The following untracked working tree files would be overwritten by checkout:\n{listed}Aborting");
        let refused = refusal(&said).expect("a refusal");
        assert!(refused.to_string().contains("f1, f2, f3, f4, f5 and 3 more."));
    }

    #[test]
    fn local_changes_too_stay_uncommitted_changes() {
        let said = format!(
            "error: Your local changes to the following files would be overwritten by merge:\n\ta.txt\n{MERGE_SAID}"
        );
        assert_eq!(refusal(&said), Some(Refusal::ChangesInTheWay));
    }
}
