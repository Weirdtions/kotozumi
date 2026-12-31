//! Check the modifier and its two dictionary shortcuts while a game is active. No keyboard hooks.
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Key {
    #[default]
    Shift,
    Control,
    Alt,
    Off,
}

#[derive(Clone, Debug)]
pub struct Pointer {
    pub lookup: bool,
    pub window: String,
    pub relative: [f64; 2],
    pub bounds: [i32; 4],
    pub actions: [bool; 2],
    pub desktop: [i32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub rect: [i32; 4],
    pub selected: bool,
}

pub struct Card {
    pub marks: Vec<Mark>,
    pub at: [i32; 2],
    pub heading: Vec<(String, String)>,
    pub detail: String,
    pub body: String,
}

#[cfg(target_os = "linux")]
#[path = "overlay_linux.rs"]
mod native;
#[cfg(target_os = "windows")]
#[path = "overlay_windows.rs"]
mod native;
#[cfg(target_os = "linux")]
pub(crate) use native::clean_capture;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub use native::{display, pointer, underlines};

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub async fn pointer(_: Key) -> Option<Pointer> {
    None
}
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn display(_: Option<Card>) {}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn underlines(_: Vec<Mark>) {}
