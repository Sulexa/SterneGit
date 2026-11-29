use anyhow::Result;

use super::{
    ChangeKind, FileChange, Refusal, Repo, Version,
    command::{Exit, run, run_with_input},
};

const NAMES_FROM_STDIN: [&str; 2] = ["--pathspec-from-file=-", "--pathspec-file-nul"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    Everything,
    Files(Vec<FileChange>),
}

impl Scope {
    fn files(&self) -> Option<&[FileChange]> {
        match self {
            Scope::Everything => None,
            Scope::Files(files) => Some(files),
        }
    }
}

impl Repo {
    pub(crate) fn stage(&self, scope: &Scope) -> Result<()> {
        let names = scope
            .files()
            .map(|files| {
                nul_separated(files.iter().flat_map(FileChange::together).map(FileChange::name_as_git_wrote_it))
            });
        self.update_index(&["add", "--all"], names, None)
    }

    pub(crate) fn unstage(&self, scope: &Scope) -> Result<()> {
        let names = scope
            .files()
            .map(|files| {
                nul_separated(files.iter().flat_map(FileChange::together).flat_map(FileChange::names_as_git_wrote_them))
            });
        if self.local().head_id().is_ok() {
            self.update_index(&["reset", "--quiet"], names, None)
        } else {
            self.update_index(&["rm", "--cached", "-r", "--quiet"], names, Some("."))
        }
    }

    pub(crate) fn discard(&self, changes: &[FileChange]) -> Result<()> {
        let (untracked, tracked): (Vec<_>, Vec<_>) = changes
            .iter()
            .flat_map(FileChange::together)
            .partition(|change| change.kind == ChangeKind::Untracked);
        self.refuse_repositories_of_their_own(&untracked)?;
        if !tracked.is_empty() {
            let names = nul_separated(tracked.into_iter().map(FileChange::name_as_git_wrote_it));
            self.update_index(&["checkout", "--quiet"], Some(names), None)?;
        }
        self.delete_untracked(&untracked)
    }

    fn refuse_repositories_of_their_own(&self, untracked: &[&FileChange]) -> Result<()> {
        match untracked.iter().find(|change| self.location.join(change.exact_path()).join(".git").exists()) {
            Some(change) => Err(Refusal::RepositoryOfItsOwn {
                path: change.path.to_string(),
            }
            .into()),
            None => Ok(()),
        }
    }

    fn delete_untracked(&self, untracked: &[&FileChange]) -> Result<()> {
        for change in untracked {
            let on_disk = self.location.join(change.exact_path());
            match on_disk.symlink_metadata()?.is_dir() {
                true => std::fs::remove_dir_all(on_disk)?,
                false => std::fs::remove_file(on_disk)?,
            }
        }
        Ok(())
    }

    pub(crate) fn discard_to_last_commit(&self, changes: &[FileChange]) -> Result<()> {
        let (untracked, tracked): (Vec<_>, Vec<_>) = changes
            .iter()
            .flat_map(FileChange::together)
            .partition(|change| change.kind == ChangeKind::Untracked);
        self.refuse_repositories_of_their_own(&untracked)?;
        if !tracked.is_empty() {
            let names = nul_separated(tracked.into_iter().flat_map(FileChange::names_as_git_wrote_them));
            if self.local().head_id().is_ok() {
                self.update_index(&["restore", "--source=HEAD", "--staged", "--worktree"], Some(names), None)?;
            } else {
                self.update_index(&["rm", "--force", "--quiet"], Some(names), None)?;
            }
        }
        self.delete_untracked(&untracked)
    }

    pub(crate) fn resolve(&self, change: &FileChange, text: &[u8]) -> Result<()> {
        std::fs::write(self.location.join(change.exact_path()), text)?;
        self.stage(&Scope::Files(vec![change.clone()]))
    }

    pub(crate) fn keep(&self, change: &FileChange, version: Version) -> Result<()> {
        let side = match version {
            Version::Current => "--ours",
            Version::Incoming => "--theirs",
        };
        let names = nul_separated([change.name_as_git_wrote_it()]);
        match self.has_conflict_version(version, change.exact_path()) {
            true => self.update_index(&["checkout", side], Some(names), None)?,
            false => {
                let on_disk = self.location.join(change.exact_path());
                if on_disk.exists() {
                    std::fs::remove_file(on_disk)?;
                }
            }
        }
        self.stage(&Scope::Files(vec![change.clone()]))
    }

    fn update_index(
        &self,
        command: &[&str],
        names: Option<Vec<u8>>,
        everything: Option<&str>,
    ) -> Result<()> {
        let mut args = vec!["--literal-pathspecs"];
        args.extend(command);
        match names {
            Some(names) => {
                args.extend(NAMES_FROM_STDIN);
                run_with_input(&self.location, &args, &names).map(drop)
            }
            None => {
                args.push("--");
                args.extend(everything);
                run(&self.location, &args, Exit::Success).map(drop)
            }
        }
    }
}

fn nul_separated<'a>(names: impl IntoIterator<Item = &'a [u8]>) -> Vec<u8> {
    let mut joined = Vec::new();
    for name in names {
        joined.extend_from_slice(name);
        joined.push(0);
    }
    joined
}

#[cfg(test)]
mod tests {
    use anyhow::Result;

    use super::Scope;
    use crate::git::{ChangeKind, FilePatch, Side, Version, scratch::ScratchRepo};

    fn added_and_removed(patch: &FilePatch) -> (usize, usize) {
        let FilePatch::Diff { text, .. } = patch else {
            panic!("expected a diff");
        };
        let lines = text
            .lines()
            .filter(|line| !line.starts_with("+++") && !line.starts_with("---"));
        lines.fold((0, 0), |(added, removed), line| {
            match line.as_bytes().first() {
                Some(b'+') => (added + 1, removed),
                Some(b'-') => (added, removed + 1),
                _ => (added, removed),
            }
        })
    }

    fn round_trip(scratch: &ScratchRepo, shown: &str) -> Result<()> {
        let (repo, _) = scratch.open()?;
        let untracked = repo.status()?.unstaged[0].clone();
        assert_eq!(&*untracked.path, shown);
        assert_eq!(
            added_and_removed(&repo.file_patch(&untracked, Side::Unstaged)?),
            (1, 0)
        );
        repo.stage(&Scope::Files(vec![untracked]))?;
        let staged = repo.status()?.staged[0].clone();
        assert_eq!((&*staged.path, staged.kind), (shown, ChangeKind::Added));
        assert_eq!(
            added_and_removed(&repo.file_patch(&staged, Side::Staged)?),
            (1, 0)
        );
        repo.unstage(&Scope::Files(vec![staged]))?;
        assert!(repo.status()?.staged.is_empty());
        Ok(())
    }

    #[test]
    fn an_accented_file_name_stages_unstages_and_compares() -> Result<()> {
        let scratch = ScratchRepo::new("accented-name")?;
        scratch.write("café crème.txt", "un\n")?;
        round_trip(&scratch, "café crème.txt")
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_named_in_latin_1_stages_unstages_and_compares() -> Result<()> {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt as _};
        let scratch = ScratchRepo::new("latin-1-name")?;
        std::fs::write(scratch.dir.join(OsStr::from_bytes(b"caf\xE9.txt")), "un\n")?;
        round_trip(&scratch, "café.txt")
    }

    #[test]
    fn a_deleted_file_named_in_latin_1_stages_and_unstages() -> Result<()> {
        let scratch = ScratchRepo::new("latin-1-deleted")?;
        scratch.commit_file_named(b"caf\xE9.txt", "un\n")?;
        let (repo, _) = scratch.open()?;
        let deleted = repo.status()?.unstaged[0].clone();
        assert_eq!(
            (&*deleted.path, deleted.kind),
            ("café.txt", ChangeKind::Deleted)
        );
        repo.stage(&Scope::Files(vec![deleted]))?;
        let staged = repo.status()?.staged[0].clone();
        assert_eq!(
            (&*staged.path, staged.kind),
            ("café.txt", ChangeKind::Deleted)
        );
        repo.unstage(&Scope::Files(vec![staged]))?;
        let unstaged_again = repo.status()?;
        assert!(unstaged_again.staged.is_empty());
        assert_eq!(unstaged_again.unstaged[0].kind, ChangeKind::Deleted);
        Ok(())
    }

    #[test]
    fn files_stage_unstage_and_diff() -> Result<()> {
        let scratch = ScratchRepo::new("stage")?;
        scratch.write("a.txt", "one\n")?;
        let (repo, _) = scratch.open()?;
        let untracked = repo.status()?.unstaged[0].clone();
        assert_eq!(untracked.kind, ChangeKind::Untracked);
        assert_eq!(
            added_and_removed(&repo.file_patch(&untracked, Side::Unstaged)?),
            (1, 0)
        );
        repo.stage(&Scope::Files(vec![untracked.clone()]))?;
        assert_eq!(repo.status()?.staged[0].kind, ChangeKind::Added);
        repo.unstage(&Scope::Everything)?;
        assert!(repo.status()?.staged.is_empty(), "before the first commit");

        repo.stage(&Scope::Everything)?;
        scratch.commit("first")?;
        scratch.write("a.txt", "one\ntwo\n")?;
        let before = repo.status()?;
        let modified = before.unstaged[0].clone();
        assert_eq!(modified.kind, ChangeKind::Modified);
        repo.stage(&Scope::Files(vec![modified.clone()]))?;
        let staged = repo.status()?;
        assert_ne!(staged.digest, before.digest);
        assert_eq!(
            added_and_removed(&repo.file_patch(&staged.staged[0], Side::Staged)?),
            (1, 0)
        );
        repo.unstage(&Scope::Files(vec![modified]))?;
        assert!(repo.status()?.staged.is_empty(), "after the first commit");
        Ok(())
    }

    fn read(scratch: &ScratchRepo, name: &str) -> Result<String> {
        Ok(std::fs::read_to_string(scratch.dir.join(name))?)
    }

    #[test]
    fn a_staged_file_goes_back_to_the_last_commit_with_its_unstaged_changes() -> Result<()> {
        let scratch = ScratchRepo::new("discard-staged")?;
        scratch.write("kept.txt", "one\n")?;
        scratch.write("other.txt", "one\n")?;
        scratch.git(&["add", "kept.txt", "other.txt"])?;
        scratch.commit("first")?;
        scratch.write("kept.txt", "one\ntwo\n")?;
        scratch.write("other.txt", "one\ntwo\n")?;
        scratch.git(&["add", "kept.txt", "other.txt"])?;
        scratch.write("kept.txt", "one\ntwo\nthree\n")?;
        let (repo, _) = scratch.open()?;
        let kept = repo.status()?.staged.into_iter().find(|change| &*change.path == "kept.txt");
        repo.discard_to_last_commit(&[kept.expect("kept.txt is staged")])?;
        let status = repo.status()?;
        assert_eq!(read(&scratch, "kept.txt")?, "one\n");
        assert!(status.unstaged.is_empty());
        assert_eq!(status.staged.iter().map(|change| &*change.path).collect::<Vec<_>>(), ["other.txt"]);
        Ok(())
    }

    #[test]
    fn a_staged_new_file_and_a_rename_are_undone() -> Result<()> {
        let scratch = ScratchRepo::new("discard-new-and-renamed")?;
        scratch.write("old.txt", "one\ntwo\nthree\nfour\n")?;
        scratch.git(&["add", "old.txt"])?;
        scratch.commit("first")?;
        scratch.git(&["mv", "old.txt", "new.txt"])?;
        scratch.write("fresh.txt", "new\n")?;
        scratch.git(&["add", "fresh.txt"])?;
        let (repo, _) = scratch.open()?;
        let staged = repo.status()?.staged;
        assert!(staged.iter().any(|change| change.kind == ChangeKind::Renamed));
        repo.discard_to_last_commit(&staged)?;
        assert!(repo.status()?.is_empty());
        assert_eq!(read(&scratch, "old.txt")?, "one\ntwo\nthree\nfour\n");
        assert!(!scratch.dir.join("new.txt").exists());
        assert!(!scratch.dir.join("fresh.txt").exists());
        Ok(())
    }

    #[test]
    fn every_change_goes_back_to_the_last_commit_and_untracked_files_are_deleted() -> Result<()> {
        let scratch = ScratchRepo::new("discard-everything")?;
        scratch.write("a.txt", "one\n")?;
        scratch.write("b.txt", "one\n")?;
        scratch.git(&["add", "a.txt", "b.txt"])?;
        scratch.commit("first")?;
        scratch.write("a.txt", "one\nstaged\n")?;
        scratch.git(&["add", "a.txt"])?;
        scratch.write("a.txt", "one\nstaged\nunstaged\n")?;
        std::fs::remove_file(scratch.dir.join("b.txt"))?;
        scratch.write("loose.txt", "new\n")?;
        let (repo, _) = scratch.open()?;
        let status = repo.status()?;
        let everything: Vec<_> = status.staged.iter().chain(&status.unstaged).cloned().collect();
        repo.discard_to_last_commit(&everything)?;
        assert!(repo.status()?.is_empty());
        assert_eq!(read(&scratch, "a.txt")?, "one\n");
        assert_eq!(read(&scratch, "b.txt")?, "one\n");
        assert!(!scratch.dir.join("loose.txt").exists());
        Ok(())
    }

    fn changed_and_loose(label: &str) -> Result<(ScratchRepo, Vec<crate::git::FileChange>)> {
        let scratch = ScratchRepo::new(label)?;
        scratch.write("a.txt", "one\n")?;
        scratch.git(&["add", "a.txt"])?;
        scratch.commit("first")?;
        scratch.write("a.txt", "two\n")?;
        scratch.write("loose.txt", "new\n")?;
        let unstaged = scratch.open()?.0.status()?.unstaged;
        Ok((scratch, unstaged))
    }

    #[test]
    fn untracked_files_stay_when_the_tracked_ones_cannot_be_put_back() -> Result<()> {
        let (scratch, unstaged) = changed_and_loose("discard-failed-restore")?;
        let (repo, _) = scratch.open()?;
        let lock = scratch.dir.join(".git").join("index.lock");
        std::fs::write(&lock, "")?;
        assert!(repo.discard(&unstaged).is_err());
        assert!(repo.discard_to_last_commit(&unstaged).is_err());
        std::fs::remove_file(&lock)?;
        assert_eq!(read(&scratch, "loose.txt")?, "new\n");
        Ok(())
    }

    #[test]
    fn a_repository_of_its_own_is_never_deleted_and_nothing_else_is_discarded() -> Result<()> {
        let (scratch, _) = changed_and_loose("discard-nested")?;
        let nested = ScratchRepo::new("discard-nested-inside")?;
        nested.commit("inside")?;
        let inside = scratch.dir.join("sub");
        std::fs::rename(&nested.dir, &inside)?;
        let (repo, _) = scratch.open()?;
        let unstaged = repo.status()?.unstaged;
        assert!(unstaged.iter().any(|change| change.path.starts_with("sub")), "{unstaged:?}");
        assert!(repo.discard(&unstaged).is_err());
        assert!(repo.discard_to_last_commit(&unstaged).is_err());
        assert_eq!(read(&scratch, "a.txt")?, "two\n");
        assert_eq!(read(&scratch, "loose.txt")?, "new\n");
        assert!(inside.join(".git").exists());
        std::fs::rename(&inside, &nested.dir)?;
        Ok(())
    }

    fn deleted_here_changed_there(label: &str) -> Result<ScratchRepo> {
        let scratch = ScratchRepo::new(label)?;
        scratch.write("a.txt", "base\n")?;
        scratch.git(&["add", "a.txt"])?;
        scratch.commit("base")?;
        scratch.git(&["switch", "--quiet", "--create", "theirs"])?;
        scratch.write("a.txt", "theirs\n")?;
        scratch.git(&["commit", "--quiet", "-am", "theirs"])?;
        scratch.git(&["switch", "--quiet", "-"])?;
        scratch.git(&["rm", "--quiet", "a.txt"])?;
        scratch.commit("ours")?;
        let _ = scratch.git(&["merge", "--quiet", "theirs"]);
        Ok(scratch)
    }

    #[test]
    fn keeping_the_side_that_deleted_the_file_deletes_it() -> Result<()> {
        let scratch = deleted_here_changed_there("keep-deleted-side")?;
        let (repo, _) = scratch.open()?;
        let conflicted = repo.status()?.conflicted[0].clone();
        repo.keep(&conflicted, Version::Current)?;
        assert!(!scratch.dir.join("a.txt").exists());
        assert!(repo.status()?.conflicted.is_empty());
        Ok(())
    }

    #[test]
    fn keeping_a_side_that_has_the_file_never_deletes_it_when_the_checkout_fails() -> Result<()> {
        let scratch = deleted_here_changed_there("keep-failed-checkout")?;
        let (repo, _) = scratch.open()?;
        let conflicted = repo.status()?.conflicted[0].clone();
        let lock = scratch.dir.join(".git").join("index.lock");
        std::fs::write(&lock, "")?;
        assert!(repo.keep(&conflicted, Version::Incoming).is_err());
        std::fs::remove_file(&lock)?;
        assert_eq!(read(&scratch, "a.txt")?, "theirs\n");
        repo.keep(&conflicted, Version::Incoming)?;
        assert_eq!(read(&scratch, "a.txt")?, "theirs\n");
        assert!(repo.status()?.conflicted.is_empty());
        Ok(())
    }

    #[test]
    fn before_the_first_commit_staged_files_are_deleted() -> Result<()> {
        let scratch = ScratchRepo::new("discard-unborn")?;
        scratch.write("a.txt", "one\n")?;
        scratch.git(&["add", "a.txt"])?;
        scratch.write("a.txt", "one\ntwo\n")?;
        let (repo, _) = scratch.open()?;
        let status = repo.status()?;
        let everything: Vec<_> = status.staged.iter().chain(&status.unstaged).cloned().collect();
        repo.discard_to_last_commit(&everything)?;
        assert!(repo.status()?.is_empty());
        assert!(!scratch.dir.join("a.txt").exists());
        Ok(())
    }
}
