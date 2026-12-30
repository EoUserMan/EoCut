use image::{GenericImageView, Rgba, RgbaImage};

use crate::{AnimatedProperty, AnimationTrack, Clip, EffectKind, Interpolation};

/// Decoded source image reused between preview frames.
#[derive(Debug)]
pub struct DecodedImage {
    pixels: RgbaImage,
}

/// Decodes a still-image source once so playback does not reopen it per frame.
pub fn decode_image(source: &str) -> Result<DecodedImage, String> {
    let pixels = image::open(source)
        .map_err(|error| format!("Não foi possível abrir a imagem {source}: {error}"))?
        .into_rgba8();
    if pixels.width() == 0 || pixels.height() == 0 {
        return Err("A imagem importada está vazia.".into());
    }
    Ok(DecodedImage { pixels })
}

/// A CPU-rendered RGBA frame ready to be handed to Slint.
#[derive(Debug, Clone)]
pub struct RenderedFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Evaluates one keyframe track at a clip-local timestamp.
pub fn evaluate_animation(track: &AnimationTrack, time_ms: u64) -> Option<f32> {
    let first = track.keyframes.first()?;
    let last = track.keyframes.last()?;
    if track.keyframes.len() == 1 {
        return Some(first.value);
    }

    let span = last.time_ms.saturating_sub(first.time_ms);
    let time = if track.looped && span > 0 {
        first.time_ms + time_ms.saturating_sub(first.time_ms) % span
    } else {
        time_ms.clamp(first.time_ms, last.time_ms)
    };

    if time <= first.time_ms {
        return Some(first.value);
    }
    if time >= last.time_ms {
        return Some(last.value);
    }

    for pair in track.keyframes.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if time >= a.time_ms && time <= b.time_ms {
            let segment = b.time_ms.saturating_sub(a.time_ms);
            if segment == 0 {
                return Some(b.value);
            }
            let mut t = (time - a.time_ms) as f32 / segment as f32;
            if a.interpolation == Interpolation::EaseInOut {
                t = t * t * (3.0 - 2.0 * t);
            }
            return Some(a.value + (b.value - a.value) * t);
        }
    }

    Some(last.value)
}

#[derive(Debug, Clone, Copy)]
struct Transform {
    x: f32,
    y: f32,
    scale: f32,
    rotation_degrees: f32,
    opacity: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation_degrees: 0.0,
            opacity: 1.0,
        }
    }
}

fn clip_transform(clip: &Clip, time_ms: u64) -> Transform {
    let mut transform = Transform::default();
    for track in &clip.animations {
        let Some(value) = evaluate_animation(track, time_ms) else {
            continue;
        };
        match track.property {
            AnimatedProperty::Opacity => transform.opacity = value.clamp(0.0, 1.0),
            AnimatedProperty::Scale => transform.scale = value.clamp(0.05, 8.0),
            AnimatedProperty::PositionX => transform.x = value,
            AnimatedProperty::PositionY => transform.y = value,
            AnimatedProperty::RotationDegrees => transform.rotation_degrees = value,
        }
    }
    transform
}

/// Renders an image clip at the requested local time, applying its keyframes
/// and supported effects to actual pixels. Output is intentionally capped by
/// the caller to keep mobile preview memory and CPU use predictable.
pub fn render_image_frame(
    clip: &Clip,
    time_ms: u64,
    project_width: u32,
    project_height: u32,
    output_width: u32,
    output_height: u32,
) -> Result<RenderedFrame, String> {
    if output_width == 0 || output_height == 0 || project_width == 0 || project_height == 0 {
        return Err("Dimensão de prévia inválida.".into());
    }

    let decoded = decode_image(&clip.source)?;
    render_decoded_image_frame(
        &decoded,
        clip,
        time_ms,
        project_width,
        project_height,
        output_width,
        output_height,
    )
}

/// Renders a frame from an already-decoded still image.
pub fn render_decoded_image_frame(
    decoded: &DecodedImage,
    clip: &Clip,
    time_ms: u64,
    project_width: u32,
    project_height: u32,
    output_width: u32,
    output_height: u32,
) -> Result<RenderedFrame, String> {
    if output_width == 0 || output_height == 0 || project_width == 0 || project_height == 0 {
        return Err("Dimensão de prévia inválida.".into());
    }
    let source = &decoded.pixels;
    let (source_width, source_height) = source.dimensions();
    if source_width == 0 || source_height == 0 {
        return Err("A imagem importada está vazia.".into());
    }

    let transform = clip_transform(clip, time_ms);
    let fit_scale = (output_width as f32 / source_width as f32)
        .min(output_height as f32 / source_height as f32);
    let scale = (fit_scale * transform.scale).max(0.0001);
    let center_x = output_width as f32 * 0.5
        + transform.x * output_width as f32 / project_width as f32;
    let center_y = output_height as f32 * 0.5
        + transform.y * output_height as f32 / project_height as f32;
    let angle = transform.rotation_degrees.to_radians();
    let (sin_angle, cos_angle) = angle.sin_cos();

    let mut output = RgbaImage::new(output_width, output_height);
    let source_center_x = (source_width as f32 - 1.0) * 0.5;
    let source_center_y = (source_height as f32 - 1.0) * 0.5;

    for y in 0..output_height {
        for x in 0..output_width {
            let dx = x as f32 + 0.5 - center_x;
            let dy = y as f32 + 0.5 - center_y;

            // Inverse transform: output coordinates back into source coordinates.
            let unrotated_x = (dx * cos_angle + dy * sin_angle) / scale;
            let unrotated_y = (-dx * sin_angle + dy * cos_angle) / scale;
            let sx = (source_center_x + unrotated_x).round() as i32;
            let sy = (source_center_y + unrotated_y).round() as i32;

            if sx < 0 || sy < 0 || sx >= source_width as i32 || sy >= source_height as i32 {
                continue;
            }

            let mut pixel = sample_pixel(source, sx, sy, clip);
            apply_effects(&mut pixel, clip, x, y, output_width, output_height);
            pixel.0[3] = (pixel.0[3] as f32 * transform.opacity).round().clamp(0.0, 255.0) as u8;
            output.put_pixel(x, y, pixel);
        }
    }

    Ok(RenderedFrame {
        width: output_width,
        height: output_height,
        pixels: output.into_raw(),
    })
}

fn sample_pixel(source: &RgbaImage, x: i32, y: i32, clip: &Clip) -> Rgba<u8> {
    let blur = clip.effects.iter().any(|effect| effect.enabled && effect.kind == EffectKind::Blur);
    if !blur {
        return *source.get_pixel(x as u32, y as u32);
    }

    let mut sums = [0u32; 4];
    let mut count = 0u32;
    for oy in -1..=1 {
        for ox in -1..=1 {
            let px = x + ox;
            let py = y + oy;
            if px >= 0 && py >= 0 && px < source.width() as i32 && py < source.height() as i32 {
                let p = source.get_pixel(px as u32, py as u32);
                for channel in 0..4 {
                    sums[channel] += p.0[channel] as u32;
                }
                count += 1;
            }
        }
    }
    Rgba([
        (sums[0] / count) as u8,
        (sums[1] / count) as u8,
        (sums[2] / count) as u8,
        (sums[3] / count) as u8,
    ])
}

fn apply_effects(
    pixel: &mut Rgba<u8>,
    clip: &Clip,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) {
    let mut rgb = [
        pixel.0[0] as f32,
        pixel.0[1] as f32,
        pixel.0[2] as f32,
    ];

    for effect in clip.effects.iter().filter(|effect| effect.enabled) {
        let amount = effect.intensity.clamp(0.0, 1.0);
        match effect.kind {
            EffectKind::Brightness => {
                let offset = (amount - 0.5) * 180.0;
                for channel in &mut rgb {
                    *channel += offset;
                }
            }
            EffectKind::Contrast => {
                let factor = 0.25 + amount * 1.5;
                for channel in &mut rgb {
                    *channel = (*channel - 128.0) * factor + 128.0;
                }
            }
            EffectKind::Saturation => {
                let gray = rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722;
                let factor = 0.25 + amount * 1.5;
                for channel in &mut rgb {
                    *channel = gray + (*channel - gray) * factor;
                }
            }
            EffectKind::Grayscale => {
                let gray = rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722;
                rgb = [gray, gray, gray];
            }
            EffectKind::Sepia => {
                let [r, g, b] = rgb;
                rgb = [
                    0.393 * r + 0.769 * g + 0.189 * b,
                    0.349 * r + 0.686 * g + 0.168 * b,
                    0.272 * r + 0.534 * g + 0.131 * b,
                ];
            }
            EffectKind::Blur => {}
            EffectKind::Vignette => {
                let nx = (x as f32 / width as f32 - 0.5) * 2.0;
                let ny = (y as f32 / height as f32 - 0.5) * 2.0;
                let distance = (nx * nx + ny * ny).sqrt().min(1.0);
                let factor = 1.0 - distance * amount * 0.75;
                for channel in &mut rgb {
                    *channel *= factor;
                }
            }
        }
    }

    for (index, channel) in rgb.into_iter().enumerate() {
        pixel.0[index] = channel.round().clamp(0.0, 255.0) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AnimationTrack, Keyframe};

    #[test]
    fn keyframes_interpolate_linearly() {
        let track = AnimationTrack {
            property: AnimatedProperty::PositionX,
            keyframes: vec![
                Keyframe { time_ms: 0, value: 0.0, interpolation: Interpolation::Linear },
                Keyframe { time_ms: 1_000, value: 100.0, interpolation: Interpolation::Linear },
            ],
            looped: false,
        };
        assert_eq!(evaluate_animation(&track, 500), Some(50.0));
    }

    #[test]
    fn ease_in_out_uses_smoothstep() {
        let track = AnimationTrack {
            property: AnimatedProperty::PositionX,
            keyframes: vec![
                Keyframe { time_ms: 0, value: 0.0, interpolation: Interpolation::EaseInOut },
                Keyframe { time_ms: 1_000, value: 100.0, interpolation: Interpolation::EaseInOut },
            ],
            looped: false,
        };
        assert_eq!(evaluate_animation(&track, 500), Some(50.0));
        assert!(evaluate_animation(&track, 250).unwrap() < 25.0);
    }

    #[test]
    fn looping_animation_restarts_after_last_keyframe() {
        let track = AnimationTrack {
            property: AnimatedProperty::PositionX,
            keyframes: vec![
                Keyframe { time_ms: 0, value: 0.0, interpolation: Interpolation::Linear },
                Keyframe { time_ms: 100, value: 10.0, interpolation: Interpolation::Linear },
            ],
            looped: true,
        };
        assert_eq!(evaluate_animation(&track, 150), Some(5.0));
    }
}
