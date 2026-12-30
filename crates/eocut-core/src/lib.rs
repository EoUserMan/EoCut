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
    #[error("O clipe solicitado não existe.")]
    UnknownClip,
    #[error("O ponto de corte precisa ficar dentro do clipe.")]
    InvalidSplit,
    #[error("O corte não pode remover todo o clipe.")]
    InvalidTrim,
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
        let clip_id = self.tracks.first()
            .and_then(|track| track.clips.last())
            .map(|clip| clip.id.get())
            .ok_or(ProjectError::NoClip)?;
        self.add_effect_to_clip(clip_id, kind, intensity)
    }

    pub fn add_effect_to_clip(
        &mut self,
        clip_id: u64,
        kind: EffectKind,
        intensity: f32,
    ) -> Result<(), ProjectError> {
        let (track_index, clip_index) = self.find_clip_location(clip_id).ok_or(ProjectError::UnknownClip)?;
        let clip = self.tracks.get_mut(track_index)
            .and_then(|track| track.clips.get_mut(clip_index))
            .ok_or(ProjectError::UnknownClip)?;
        clip.effects.push(VideoEffect {
            kind,
            intensity: intensity.clamp(0.0, 1.0),
            enabled: true,
        });
        Ok(())
    }

    /// Adds an animation preset to the last video/image clip.
    pub fn add_animation_preset(&mut self, label: &str) -> Result<(), ProjectError> {
        let clip_id = self.tracks.first()
            .and_then(|track| track.clips.last())
            .map(|clip| clip.id.get())
            .ok_or(ProjectError::NoClip)?;
        self.add_animation_to_clip(clip_id, label)
    }

    pub fn add_animation_to_clip(&mut self, clip_id: u64, label: &str) -> Result<(), ProjectError> {
        let (track_index, clip_index) = self.find_clip_location(clip_id).ok_or(ProjectError::UnknownClip)?;
        let clip = self.tracks.get_mut(track_index)
            .and_then(|track| track.clips.get_mut(clip_index))
            .ok_or(ProjectError::UnknownClip)?;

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

    fn find_clip_location(&self, clip_id: u64) -> Option<(usize, usize)> {
        self.tracks.iter().enumerate().find_map(|(track_index, track)| {
            track.clips.iter().position(|clip| clip.id.get() == clip_id)
                .map(|clip_index| (track_index, clip_index))
        })
    }

    /// Cuts a specific clip at a local time measured from its source start.
    pub fn split_clip_at(&mut self, clip_id: u64, local_time_ms: u64) -> Result<(), ProjectError> {
        let (track_index, clip_index) = self.find_clip_location(clip_id).ok_or(ProjectError::UnknownClip)?;
        let next_id = self.next_id;
        let track = self.tracks.get_mut(track_index).ok_or(ProjectError::MissingTrack)?;
        let original = track.clips.get(clip_index).cloned().ok_or(ProjectError::UnknownClip)?;
        if local_time_ms == 0 || local_time_ms >= original.duration_ms {
            return Err(ProjectError::InvalidSplit);
        }

        track.clips[clip_index].duration_ms = local_time_ms;
        let mut right = original;
        right.id = ItemId::new(next_id);
        right.timeline_start_ms = right.timeline_start_ms.saturating_add(local_time_ms);
        right.source_start_ms = right.source_start_ms.saturating_add(local_time_ms);
        right.duration_ms = right.duration_ms.saturating_sub(local_time_ms);
        track.clips.insert(clip_index + 1, right);
        self.next_id = self.next_id.saturating_add(1);
        Ok(())
    }

    /// Removes media from the beginning while keeping its remaining content.
    pub fn trim_clip_start(&mut self, clip_id: u64, amount_ms: u64) -> Result<(), ProjectError> {
        let (track_index, clip_index) = self.find_clip_location(clip_id).ok_or(ProjectError::UnknownClip)?;
        let clip = self.tracks.get_mut(track_index)
            .and_then(|track| track.clips.get_mut(clip_index))
            .ok_or(ProjectError::UnknownClip)?;
        if amount_ms == 0 || amount_ms >= clip.duration_ms {
            return Err(ProjectError::InvalidTrim);
        }
        clip.source_start_ms = clip.source_start_ms.saturating_add(amount_ms);
        clip.timeline_start_ms = clip.timeline_start_ms.saturating_add(amount_ms);
        clip.duration_ms -= amount_ms;
        Ok(())
    }

    /// Removes media from the end of a clip.
    pub fn trim_clip_end(&mut self, clip_id: u64, amount_ms: u64) -> Result<(), ProjectError> {
        let (track_index, clip_index) = self.find_clip_location(clip_id).ok_or(ProjectError::UnknownClip)?;
        let clip = self.tracks.get_mut(track_index)
            .and_then(|track| track.clips.get_mut(clip_index))
            .ok_or(ProjectError::UnknownClip)?;
        if amount_ms == 0 || amount_ms >= clip.duration_ms {
            return Err(ProjectError::InvalidTrim);
        }
        clip.duration_ms -= amount_ms;
        Ok(())
    }

    /// Deletes a clip and closes the gap on its track.
    pub fn delete_clip(&mut self, clip_id: u64) -> Result<(), ProjectError> {
        let (track_index, clip_index) = self.find_clip_location(clip_id).ok_or(ProjectError::UnknownClip)?;
        let track = self.tracks.get_mut(track_index).ok_or(ProjectError::MissingTrack)?;
        let removed = track.clips.remove(clip_index);
        let removed_end = removed.timeline_end_ms();
        for clip in &mut track.clips {
            if clip.timeline_start_ms >= removed_end {
                clip.timeline_start_ms = clip.timeline_start_ms.saturating_sub(removed.duration_ms);
            }
        }
        Ok(())
    }

    /// Duplicates a clip directly after itself and moves later clips to make room.
    pub fn duplicate_clip(&mut self, clip_id: u64) -> Result<(), ProjectError> {
        let (track_index, clip_index) = self.find_clip_location(clip_id).ok_or(ProjectError::UnknownClip)?;
        let next_id = self.next_id;
        let track = self.tracks.get_mut(track_index).ok_or(ProjectError::MissingTrack)?;
        let original = track.clips.get(clip_index).cloned().ok_or(ProjectError::UnknownClip)?;
        let insert_at = original.timeline_end_ms();
        for clip in track.clips.iter_mut().skip(clip_index + 1) {
            if clip.timeline_start_ms >= insert_at {
                clip.timeline_start_ms = clip.timeline_start_ms.saturating_add(original.duration_ms);
            }
        }
        let mut duplicate = original.clone();
        duplicate.id = ItemId::new(next_id);
        duplicate.timeline_start_ms = insert_at;
        track.clips.insert(clip_index + 1, duplicate);
        self.next_id = self.next_id.saturating_add(1);
        Ok(())
    }

    /// Moves a clip to an absolute position on its current track.
    pub fn move_clip(&mut self, clip_id: u64, new_start_ms: u64) -> Result<(), ProjectError> {
        let (track_index, clip_index) = self.find_clip_location(clip_id).ok_or(ProjectError::UnknownClip)?;
        let track = self.tracks.get_mut(track_index).ok_or(ProjectError::MissingTrack)?;
        track.clips.get_mut(clip_index).ok_or(ProjectError::UnknownClip)?.timeline_start_ms = new_start_ms;
        track.clips.sort_by_key(|clip| clip.timeline_start_ms);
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
    fn targeted_editing_operations_change_real_timeline_data() {
        let mut project = Project::new("Teste");
        project.add_media("one.mp4", "one.mp4", MediaKind::Video, 4_000).unwrap();
        project.add_media("two.mp4", "two.mp4", MediaKind::Video, 2_000).unwrap();
        let first_id = project.tracks[0].clips[0].id.get();
        let second_id = project.tracks[0].clips[1].id.get();

        project.trim_clip_start(first_id, 500).unwrap();
        assert_eq!(project.tracks[0].clips[0].source_start_ms, 500);
        assert_eq!(project.tracks[0].clips[0].duration_ms, 3_500);

        project.trim_clip_end(first_id, 500).unwrap();
        assert_eq!(project.tracks[0].clips[0].duration_ms, 3_000);

        project.duplicate_clip(first_id).unwrap();
        assert_eq!(project.tracks[0].clips.len(), 3);
        assert_eq!(project.tracks[0].clips[1].timeline_start_ms, 3_500);

        project.move_clip(second_id, 9_000).unwrap();
        assert_eq!(project.tracks[0].clips.last().unwrap().timeline_start_ms, 9_000);

        let duplicate_id = project.tracks[0].clips[1].id.get();
        project.delete_clip(duplicate_id).unwrap();
        assert_eq!(project.tracks[0].clips.len(), 2);
    }

    #[test]
    fn split_specific_clip_uses_requested_local_time() {
        let mut project = Project::new("Teste");
        project.add_media("one.mp4", "one.mp4", MediaKind::Video, 4_000).unwrap();
        let id = project.tracks[0].clips[0].id.get();
        project.split_clip_at(id, 1_250).unwrap();
        let clips = &project.tracks[0].clips;
        assert_eq!(clips[0].duration_ms, 1_250);
        assert_eq!(clips[1].source_start_ms, 1_250);
        assert_eq!(clips[1].duration_ms, 2_750);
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
