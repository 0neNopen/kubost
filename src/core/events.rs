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
    Live(super::agents::Message),
    Hardware(super::live::Hardware),
    CapsLockChanged(bool),
    TextReceived(String),
    ShareReady {
        end: std::time::Instant,
        url: Result<String, &'static str>,
        files: usize,
    },
    Transfer {
        end: std::time::Instant,
        path: Option<PathBuf>,
    },
    Sky {
        generation: u64,
        offset: Option<i32>,
        city: Option<super::weather::City>,
        weather: Option<super::weather::Weather>,
    },
    Cities(String, Vec<super::weather::City>),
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
