use std::{
    io,
    path::{Path, PathBuf},
};

use serde::{Serialize, de::DeserializeOwned};

const FOLDER: &str = "sternegit";
const UNFINISHED: &str = "unfinished";
const READS_WHILE_SOMEONE_ELSE_WRITES: usize = 4;
const BETWEEN_READS: std::time::Duration = std::time::Duration::from_millis(150);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unreadable(pub(crate) String);

impl Unreadable {
    fn describe(path: &Path, reason: impl std::fmt::Display) -> Self {
        Self(format!("{}: {reason}", path.display()))
    }
}

pub(crate) struct StoredFile<Kept> {
    path: PathBuf,
    kept: std::marker::PhantomData<Kept>,
}

impl<Kept: Default + Serialize + DeserializeOwned> StoredFile<Kept> {
    pub(crate) fn in_git_folder(git_folder: &Path, name: &str) -> Self {
        Self {
            path: git_folder.join(FOLDER).join(name),
            kept: std::marker::PhantomData,
        }
    }

    pub(crate) fn read(&self) -> Result<Kept, Unreadable> {
        match std::fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| Unreadable::describe(&self.path, error)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Kept::default()),
            Err(error) => Err(Unreadable::describe(&self.path, error)),
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    fn read_once_written(&self) -> Result<Kept, Unreadable> {
        let mut read = self.read();
        for _ in 1..READS_WHILE_SOMEONE_ELSE_WRITES {
            if read.is_ok() {
                break;
            }
            std::thread::sleep(BETWEEN_READS);
            read = self.read();
        }
        read
    }

    pub(crate) fn change(&self, change: impl FnOnce(&mut Kept)) -> Result<Kept, Unreadable> {
        let mut kept = self.read_once_written()?;
        change(&mut kept);
        self.write(&kept).map_err(|error| Unreadable::describe(&self.path, error))?;
        Ok(kept)
    }

    fn write(&self, kept: &Kept) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let text = serde_json::to_vec_pretty(kept).map_err(io::Error::other)?;
        let unfinished = self.path.with_extension(UNFINISHED);
        std::fs::write(&unfinished, text)?;
        std::fs::rename(&unfinished, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::StoredFile;
    use crate::review::note::{Draft, NoteSide, NotedOn, Notes};

    const FILE_NAME: &str = "review-notes.json";

    struct NotesFile;

    impl NotesFile {
        fn in_git_folder(folder: &std::path::Path) -> StoredFile<Notes> {
            StoredFile::in_git_folder(folder, FILE_NAME)
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("sternegit-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    fn draft() -> Draft {
        Draft {
            file: "a.rs".to_owned(),
            side: NoteSide::New,
            from: 3,
            to: 3,
            on: NotedOn::Commit("9c1e4a7".to_owned()),
            text: "Rename this.".to_owned(),
        }
    }

    #[test]
    fn a_repository_without_a_notes_file_has_no_notes() {
        let folder = scratch("missing");
        assert_eq!(NotesFile::in_git_folder(&folder).read(), Ok(Notes::default()));
    }

    #[test]
    fn a_change_is_written_into_the_git_folder_and_reads_back() {
        let folder = scratch("round-trip");
        let file = NotesFile::in_git_folder(&folder);
        let written = file.change(|notes| drop(notes.add(draft(), vec!["let a = 1;".to_owned()]))).unwrap();
        let read = file.read();
        let on_disk = folder.join("sternegit").join("review-notes.json").is_file();
        let _ = std::fs::remove_dir_all(&folder);
        assert!(on_disk);
        assert_eq!(read, Ok(written));
    }

    #[test]
    fn a_notes_file_that_does_not_parse_is_reported_and_left_untouched() {
        let folder = scratch("broken");
        let file = NotesFile::in_git_folder(&folder);
        file.change(|notes| drop(notes.add(draft(), Vec::new()))).unwrap();
        let path = folder.join("sternegit").join("review-notes.json");
        std::fs::write(&path, "{ \"notes\": [ { \"id\": ").unwrap();
        let read = file.read();
        let changed = file.change(|notes| drop(notes.add(draft(), Vec::new())));
        let kept = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_dir_all(&folder);
        assert!(read.is_err());
        assert!(changed.is_err());
        assert_eq!(kept, "{ \"notes\": [ { \"id\": ");
    }
}
