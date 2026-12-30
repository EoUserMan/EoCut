//! EoCut's editable project model.
//!
//! This crate contains non-destructive timeline data. Rendering and codec
//! integration are deliberately kept in the app/media layer.

use serde::{Deserialize, Serialize};
use thiserror::Error;

mod assistant;
mod render;
pub use assistant::{PromptAction, PromptPlan, interpret_prompt};
pub use render::{DecodedImage, RenderedFrame, decode_image, evaluate_animation, render_decoded_image_frame, render_image_frame};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(pub u64);

impl ItemId {
    pub const fn new(value: u64) -> Self { Self(value) }
    pub const fn get(self) -> u64 { self.0 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Video,
    Audio,
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    Brightness,
    Contrast,
    Saturation,
    Grayscale,
    Sepia,
    Blur,
    Vignette,
}

impl EffectKind {
    pub fn from_label(label: &str) -> Option<Self> {
        match label {
            "Brilho" => Some(Self::Brightness),
            "Contraste" => Some(Self::Contrast),
            "Saturação" => Some(Self::Saturation),
            "Preto e branco" => Some(Self::Grayscale),
            "Sépia" => Some(Self::Sepia),
            "Desfoque" => Some(Self::Blur),
            "Vinheta" => Some(Self::Vignette),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoEffect {
    pub kind: EffectKind,
    /// Normalized amount in the range 0.0..=1.0.
    pub intensity: f32,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimatedProperty {
    Opacity,
    Scale,
    PositionX,
    PositionY,
    RotationDegrees,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    Linear,
    EaseInOut,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    pub time_ms: u64,
    pub value: f32,
    pub interpolation: Interpolation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationTrack {
    pub property: AnimatedProperty,
    pub keyframes: Vec<Keyframe>,
    /// Repeats the keyframe sequence while the clip is playing.
    #[serde(default)]
    pub looped: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: ItemId,
    pub source: String,
    pub title: String,
    pub kind: MediaKind,
    pub timeline_start_ms: u64,
    pub source_start_ms: u64,
    pub duration_ms: u64,
    pub effects: Vec<VideoEffect>,
    pub animations: Vec<AnimationTrack>,
}

impl Clip {
    pub fn timeline_end_ms(&self) -> u64 {
        self.timeline_start_ms.saturating_add(self.duration_ms)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: ItemId,
    pub name: String,
    pub clips: Vec<Clip>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub format_version: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate_num: u32,
    pub frame_rate_den: u32,
    pub tracks: Vec<Track>,
    next_id: u64,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProjectError {
    #[error("A trilha principal não existe.")]
    MissingTrack,
    #[error("Não há clipe na timeline.")]
    NoClip,
    #[error("O clipe é curto demais para ser dividido.")]
    ClipTooShort,
    #[error("O nome do efeito ou da animação não é reconhecido.")]
    UnknownPreset,
}

impl Project {
    /// Creates a project with a default video track and Full HD / 30 fps profile.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            format_version: 1,
            name: name.into(),
            width: 1920,
            height: 1080,
            frame_rate_num: 30,
            frame_rate_den: 1,
            tracks: vec![
                Track {
                    id: ItemId::new(1),
                    name: "Vídeo 1".into(),
                    clips: Vec::new(),
                },
                Track {
                    id: ItemId::new(2),
                    name: "Áudio 1".into(),
                    clips: Vec::new(),
                },
            ],
            next_id: 3,
        }
    }

    pub fn frame_rate(&self) -> f64 {
        if self.frame_rate_den == 0 {
            return 0.0;
        }
        self.frame_rate_num as f64 / self.frame_rate_den as f64
    }

    pub fn clip_count(&self) -> usize {
        self.tracks.iter().map(|track| track.clips.len()).sum()
    }

    pub fn timeline_duration_ms(&self) -> u64 {
        self.tracks
            .iter()
            .flat_map(|track| track.clips.iter())
            .map(Clip::timeline_end_ms)
            .max()
            .unwrap_or(0)
    }

    /// Adds an imported source to the primary track.
    /// Duration is provisional until a media probe supplies the real duration.
    pub fn add_media(
        &mut self,
        source: impl Into<String>,
        title: impl Into<String>,
        kind: MediaKind,
        provisional_duration_ms: u64,
    ) -> Result<ItemId, ProjectError> {
        let id = ItemId::new(self.next_id);
        self.next_id = self.next_id.saturating_add(1);

        let desired_track = if kind == MediaKind::Audio {
            "Áudio 1"
        } else {
            "Vídeo 1"
        };
        let track_index = self
            .tracks
            .iter()
            .position(|track| track.name == desired_track)
            .unwrap_or(0);
        let track = self
            .tracks
            .get_mut(track_index)
            .ok_or(ProjectError::MissingTrack)?;
        let timeline_start_ms = track
            .clips
            .last()
            .map(Clip::timeline_end_ms)
            .unwrap_or(0);

        track.clips.push(Clip {
            id,
            source: source.into(),
            title: title.into(),
            kind,
            timeline_start_ms,
            source_start_ms: 0,
            duration_ms: provisional_duration_ms.max(1_000),
            effects: Vec::new(),
            animations: Vec::new(),
        });

        Ok(id)
    }

    pub fn add_effect_to_last_clip(
        &mut self,
        kind: EffectKind,
        intensity: f32,
    ) -> Result<(), ProjectError> {
        let clip = self
            .tracks
            .first_mut()
            .and_then(|track| track.clips.last_mut())
            .ok_or(ProjectError::NoClip)?;

        clip.effects.push(VideoEffect {
            kind,
            intensity: intensity.clamp(0.0, 1.0),
            enabled: true,
        });
        Ok(())
    }

    /// Adds a non-destructive animation preset to the last video/image clip.
    pub fn add_animation_preset(&mut self, label: &str) -> Result<(), ProjectError> {
        let clip = self
            .tracks
            .first_mut()
            .and_then(|track| track.clips.last_mut())
            .ok_or(ProjectError::NoClip)?;

        let (property, from, to) = match label {
            "Fade In" => (Some(AnimatedProperty::Opacity), 0.0, 1.0),
            "Fade Out" => (Some(AnimatedProperty::Opacity), 1.0, 0.0),
            "Zoom In" => (Some(AnimatedProperty::Scale), 1.0, 1.2),
            "Zoom Out" => (Some(AnimatedProperty::Scale), 1.2, 1.0),
            "Deslizar" => (Some(AnimatedProperty::PositionX), 80.0, 0.0),
            "Girar" => (Some(AnimatedProperty::RotationDegrees), 0.0, 360.0),
            _ => (None, 0.0, 0.0),
        };

        if let Some(property) = property {
            clip.animations.push(AnimationTrack {
                property,
                keyframes: vec![
                    Keyframe {
                        time_ms: 0,
                        value: from,
                        interpolation: Interpolation::EaseInOut,
                    },
                    Keyframe {
                        time_ms: clip.duration_ms.min(700),
                        value: to,
                        interpolation: Interpolation::EaseInOut,
                    },
                ],
                looped: false,
            });
            return Ok(());
        }

        let period_ms = clip.duration_ms.min(700).max(120);
        let mut add_looping_track = |property: AnimatedProperty, values: &[f32]| {
            let last_index = values.len().saturating_sub(1).max(1) as u64;
            let keyframes = values
                .iter()
                .enumerate()
                .map(|(index, value)| Keyframe {
                    time_ms: period_ms.saturating_mul(index as u64) / last_index,
                    value: *value,
                    interpolation: Interpolation::EaseInOut,
                })
                .collect();
            clip.animations.push(AnimationTrack {
                property,
                keyframes,
                looped: true,
            });
        };

        match label {
            "Corrida (Tween)" | "Corrida Tween" | "Corrida Baldi" => {
                // A still image gets a looping whole-layer run tween (bob, sway,
                // tiny horizontal movement and scale pulse). Articulated legs
                // require multiple source poses or a connected generative model.
                add_looping_track(
                    AnimatedProperty::PositionY,
                    &[0.0, -10.0, 0.0, -8.0, 0.0, -10.0, 0.0],
                );
                add_looping_track(
                    AnimatedProperty::PositionX,
                    &[0.0, 2.0, 0.0, -2.0, 0.0, 2.0, 0.0],
                );
                add_looping_track(
                    AnimatedProperty::RotationDegrees,
                    &[-3.0, 4.0, -3.0, 4.0, -3.0, 4.0, -3.0],
                );
                add_looping_track(
                    AnimatedProperty::Scale,
                    &[1.0, 1.025, 1.0, 1.02, 1.0, 1.025, 1.0],
                );
            }
            "Tremor" => {
                add_looping_track(
                    AnimatedProperty::RotationDegrees,
                    &[-5.0, 5.0, -4.0, 4.0, 0.0],
                );
                add_looping_track(
                    AnimatedProperty::PositionX,
                    &[-3.0, 3.0, -2.0, 2.0, 0.0],
                );
            }
            "Quicar" => {
                add_looping_track(
                    AnimatedProperty::PositionY,
                    &[0.0, -24.0, 0.0, -12.0, 0.0],
                );
                add_looping_track(
                    AnimatedProperty::Scale,
                    &[1.0, 0.94, 1.0, 0.97, 1.0],
                );
            }
            _ => return Err(ProjectError::UnknownPreset),
        }

        Ok(())
    }

    /// Splits the last clip into two timeline clips at its midpoint.
    pub fn split_last_clip(&mut self) -> Result<(), ProjectError> {
        let next_id = self.next_id;
        let track = self.tracks.first_mut().ok_or(ProjectError::MissingTrack)?;
        let clip = track.clips.last().ok_or(ProjectError::NoClip)?;
        let midpoint = clip.duration_ms / 2;
        if midpoint == 0 {
            return Err(ProjectError::ClipTooShort);
        }

        let mut right = clip.clone();
        let left_index = track.clips.len() - 1;
        track.clips[left_index].duration_ms = midpoint;

        right.id = ItemId::new(next_id);
        right.timeline_start_ms = right.timeline_start_ms.saturating_add(midpoint);
        right.source_start_ms = right.source_start_ms.saturating_add(midpoint);
        right.duration_ms = right.duration_ms.saturating_sub(midpoint);

        track.clips.push(right);
        self.next_id = self.next_id.saturating_add(1);
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_project_has_a_default_track() {
        let project = Project::new("Teste");
        assert_eq!(project.frame_rate(), 30.0);
        assert_eq!(project.tracks.len(), 2);
        assert_eq!(project.clip_count(), 0);
    }

    #[test]
    fn imported_items_are_appended_to_the_timeline() {
        let mut project = Project::new("Teste");
        project.add_media("one.mp4", "one.mp4", MediaKind::Video, 4_000).unwrap();
        project.add_media("two.jpg", "two.jpg", MediaKind::Image, 3_000).unwrap();
        assert_eq!(project.clip_count(), 2);
        assert_eq!(project.timeline_duration_ms(), 7_000);
    }

    #[test]
    fn audio_is_routed_to_its_own_track() {
        let mut project = Project::new("Teste");
        project
            .add_media("voice.mp3", "voice.mp3", MediaKind::Audio, 8_000)
            .unwrap();
        assert!(project.tracks[0].clips.is_empty());
        assert_eq!(project.tracks[1].clips.len(), 1);
        assert_eq!(project.tracks[1].clips[0].kind, MediaKind::Audio);
    }

    #[test]
    fn effects_and_animations_are_saved_in_project_data() {
        let mut project = Project::new("Teste");
        project.add_media("one.mp4", "one.mp4", MediaKind::Video, 4_000).unwrap();
        project.add_effect_to_last_clip(EffectKind::Contrast, 0.5).unwrap();
        project.add_animation_preset("Fade In").unwrap();
        let clip = &project.tracks[0].clips[0];
        assert_eq!(clip.effects.len(), 1);
        assert_eq!(clip.animations.len(), 1);
        assert_eq!(clip.animations[0].keyframes.len(), 2);
    }

    #[test]
    fn run_tween_adds_looping_position_rotation_and_scale_tracks() {
        let mut project = Project::new("Teste");
        project.add_media("baldi.png", "Baldi", MediaKind::Image, 3_000).unwrap();
        project.add_animation_preset("Corrida (Tween)").unwrap();

        let clip = &project.tracks[0].clips[0];
        assert_eq!(clip.animations.len(), 4);
        assert!(clip.animations.iter().all(|track| track.looped));
        assert!(clip.animations.iter().any(|track| track.property == AnimatedProperty::PositionY));
        assert!(clip.animations.iter().any(|track| track.property == AnimatedProperty::RotationDegrees));
        assert!(clip.animations.iter().all(|track| track.keyframes.len() >= 2));
    }

    #[test]
    fn split_creates_two_adjacent_clips() {
        let mut project = Project::new("Teste");
        project.add_media("one.mp4", "one.mp4", MediaKind::Video, 4_000).unwrap();
        project.split_last_clip().unwrap();
        let clips = &project.tracks[0].clips;
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[0].timeline_end_ms(), clips[1].timeline_start_ms);
        assert_eq!(clips[0].duration_ms + clips[1].duration_ms, 4_000);
    }
}
