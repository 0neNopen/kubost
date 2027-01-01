use super::state::MediaState;
use std::path::PathBuf;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    Previous,
    TogglePlayPause,
    Next,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ToggleVisible,
    OpenShelf,
    Settings,
    ToggleAutostart,
    Fullscreen,
    Reload,
    Exit,
}
#[derive(Debug, Clone, PartialEq)]
pub enum AppEvent {
    DragEnter,
    DragLeave,
    FilesDropped(Vec<PathBuf>),
    IconLoaded {
        path: PathBuf,
        width: u32,
        height: u32,
        bgra: Vec<u8>,
    },
    MediaUpdated(MediaState),
    LyricsLoaded {
        id: u64,
        lines: super::lyrics::Lyrics,
    },
}
