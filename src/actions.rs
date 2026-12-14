gpui_kit::actions!(
    sternegit,
    [
        OlderCommit,
        NewerCommit,
        PickOlderCommit,
        PickNewerCommit,
        Refresh,
        Fetch,
        OpenRepository,
        CloneRepository,
        NewRepository,
        OpenSettings,
        CopyHash,
        Find,
        FindNext,
        FindPrevious,
        ToggleMatchCase,
        ToggleWholeWords,
        TogglePattern,
        CloseDiff,
        PreviousChange,
        NextChange,
        PreviousFile,
        NextFile,
        FileAbove,
        FileBelow,
        DiscardPicked,
        WholeWindow,
        PlayPause,
        SwitchVersion,
        LoopChange,
        CloseTab,
        NextTab,
        PreviousTab,
        ZoomIn,
        ZoomOut,
        ResetZoom,
        About,
        CheckForUpdates,
        Quit
    ]
);

pub(crate) const WINDOW_CONTEXT: &str = "SterneGit";
pub(crate) const HISTORY_CONTEXT: &str = "History";
pub(crate) const FILES_CONTEXT: &str = "Files";
pub(crate) const MEDIA_CONTEXT: &str = "Media";
pub(crate) const FIND_CONTEXT: &str = "FindBar";
