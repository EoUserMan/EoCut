//! Shared project model and editing primitives for EoCut.

use std::time::{SystemTime, UNIX_EPOCH};

/// A stable identifier for an item in an EoCut project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemId(u64);

impl ItemId {
    /// Creates an identifier from a caller-provided value.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the underlying identifier.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// The media type represented by a timeline clip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Audio,
    Image,
}

/// A media clip placed on a timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub id: ItemId,
    pub source: String,
    pub kind: MediaKind,
    /// Start position on the timeline, in milliseconds.
    pub timeline_start_ms: u64,
    /// In-point in the source media, in milliseconds.
    pub source_start_ms: u64,
    /// Clip duration, in milliseconds.
    pub duration_ms: u64,
}

impl Clip {
    /// Returns the exclusive end position on the timeline.
    pub fn timeline_end_ms(&self) -> u64 {
        self.timeline_start_ms.saturating_add(self.duration_ms)
    }
}

/// A single ordered track in a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub id: ItemId,
    pub name: String,
    pub clips: Vec<Clip>,
}

/// An editable EoCut project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate_num: u32,
    pub frame_rate_den: u32,
    pub tracks: Vec<Track>,
    pub created_at_unix_ms: u128,
}

impl Project {
    /// Creates a new empty project with a 1080p, 30 fps default profile.
    pub fn new(name: impl Into<String>) -> Self {
        let created_at_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();

        Self {
            name: name.into(),
            width: 1920,
            height: 1080,
            frame_rate_num: 30,
            frame_rate_den: 1,
            tracks: Vec::new(),
            created_at_unix_ms,
        }
    }

    /// Returns the frame rate as a floating-point value.
    pub fn frame_rate(&self) -> f64 {
        if self.frame_rate_den == 0 {
            return 0.0;
        }
        self.frame_rate_num as f64 / self.frame_rate_den as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_project_uses_full_hd_30_fps_defaults() {
        let project = Project::new("My first edit");
        assert_eq!((project.width, project.height), (1920, 1080));
        assert_eq!(project.frame_rate(), 30.0);
        assert!(project.tracks.is_empty());
    }

    #[test]
    fn clip_end_uses_milliseconds() {
        let clip = Clip {
            id: ItemId::new(1),
            source: "video.mp4".into(),
            kind: MediaKind::Video,
            timeline_start_ms: 2_000,
            source_start_ms: 500,
            duration_ms: 4_000,
        };
        assert_eq!(clip.timeline_end_ms(), 6_000);
    }
}
