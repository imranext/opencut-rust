use crate::compositor::effects::gaussian_blur_rgba;
use crate::media::video_mf::RgbaFrame;
use crate::model::{ClipTransition, Transform2D, TransitionType};
use rayon::prelude::*;

/// Evaluated transition state for a visual element at a given timestamp.
/// `progress` is always in `[0.0, 1.0]` where `0.0` = completely hidden/outgoing and `1.0` = fully visible.
#[derive(Clone, Copy, Debug)]
pub struct ActiveTransition {
    pub kind: TransitionType,
    pub progress: f32,
    pub is_outro: bool,
}

#[inline]
fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
    }
}

/// Evaluates whether an element is currently inside its Intro or Outro transition.
pub fn evaluate_element_transition(
    local_sec: f64,
    duration_sec: f64,
    transition_in: Option<ClipTransition>,
    transition_out: Option<ClipTransition>,
) -> Option<ActiveTransition> {
    if duration_sec <= 0.001 {
        return None;
    }
    if let Some(tin) = transition_in {
        let d = tin.duration_sec.min(duration_sec * 0.5).max(0.02);
        if local_sec < d {
            let p = ease_in_out_cubic((local_sec / d) as f32);
            return Some(ActiveTransition {
                kind: tin.kind,
                progress: p,
                is_outro: false,
            });
        }
    }
    if let Some(tout) = transition_out {
        let d = tout.duration_sec.min(duration_sec * 0.5).max(0.02);
        let rem = duration_sec - local_sec;
        if rem < d {
            let p = ease_in_out_cubic((rem / d) as f32);
            return Some(ActiveTransition {
                kind: tout.kind,
                progress: p,
                is_outro: true,
            });
        }
    }
    None
}

/// Adjusts an element's transform and opacity for geometric/opacity transitions (Slide, Zoom, Spin, Dissolve).
/// Returns `(adjusted_transform, adjusted_opacity, needs_pixel_pass)`.
pub fn apply_transition_transform(
    mut tr: Transform2D,
    mut opacity: f32,
    canvas_w: f32,
    canvas_h: f32,
    active: ActiveTransition,
) -> (Transform2D, f32, bool) {
    let p = active.progress.clamp(0.0, 1.0);
    let inv = 1.0 - p;
    let dir = if active.is_outro { -1.0 } else { 1.0 };

    match active.kind {
        TransitionType::CrossDissolve => {
            opacity *= p;
            (tr, opacity, false)
        }
        TransitionType::SlideLeft => {
            tr.x += canvas_w * inv * dir;
            (tr, opacity, false)
        }
        TransitionType::SlideRight => {
            tr.x -= canvas_w * inv * dir;
            (tr, opacity, false)
        }
        TransitionType::SlideUp => {
            tr.y += canvas_h * inv * dir;
            (tr, opacity, false)
        }
        TransitionType::SlideDown => {
            tr.y -= canvas_h * inv * dir;
            (tr, opacity, false)
        }
        TransitionType::ZoomIn => {
            let s = 0.25 + 0.75 * p;
            tr.scale_x *= s;
            tr.scale_y *= s;
            opacity *= (p * 1.4).min(1.0);
            (tr, opacity, false)
        }
        TransitionType::ZoomOut => {
            let s = 1.0 + 0.85 * inv;
            tr.scale_x *= s;
            tr.scale_y *= s;
            opacity *= p;
            (tr, opacity, false)
        }
        TransitionType::Spin => {
            tr.rotation += 180.0 * inv * dir;
            let s = 0.2 + 0.8 * p;
            tr.scale_x *= s;
            tr.scale_y *= s;
            opacity *= (p * 1.5).min(1.0);
            (tr, opacity, false)
        }
        TransitionType::BlurDissolve => {
            opacity *= p;
            (tr, opacity, true)
        }
        TransitionType::DipToBlack
        | TransitionType::DipToWhite
        | TransitionType::WipeLeft
        | TransitionType::WipeRight
        | TransitionType::WipeUp
        | TransitionType::WipeDown
        | TransitionType::CircleIris => (tr, opacity, true),
    }
}

/// Applies per-pixel transition masks/dips/blur directly onto a cloned source frame.
pub fn apply_transition_pixel_pass(frame: &mut RgbaFrame, active: ActiveTransition) {
    let p = active.progress.clamp(0.0, 1.0);
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 2 || h < 2 {
        return;
    }

    match active.kind {
        TransitionType::BlurDissolve => {
            let sigma = (1.0 - p) * 24.0 * (w as f32 / 1280.0).max(0.35);
            if sigma >= 0.6 {
                gaussian_blur_rgba(frame, sigma);
            }
        }
        TransitionType::DipToBlack => {
            // Smoothly darkens toward pure black as p -> 0
            let factor = p;
            frame.data.par_chunks_exact_mut(4).for_each(|px| {
                px[0] = (px[0] as f32 * factor).round() as u8;
                px[1] = (px[1] as f32 * factor).round() as u8;
                px[2] = (px[2] as f32 * factor).round() as u8;
            });
        }
        TransitionType::DipToWhite => {
            // Smoothly flashes toward pure white as p -> 0
            let inv = 1.0 - p;
            frame.data.par_chunks_exact_mut(4).for_each(|px| {
                px[0] = (px[0] as f32 * p + 255.0 * inv).round().min(255.0) as u8;
                px[1] = (px[1] as f32 * p + 255.0 * inv).round().min(255.0) as u8;
                px[2] = (px[2] as f32 * p + 255.0 * inv).round().min(255.0) as u8;
            });
        }
        TransitionType::WipeLeft
        | TransitionType::WipeRight
        | TransitionType::WipeUp
        | TransitionType::WipeDown => {
            let feather = 0.06_f32;
            let wf = w as f32;
            let hf = h as f32;
            let edge = p * (1.0 + feather) - feather * 0.5;

            frame.data.par_chunks_exact_mut(w * 4).enumerate().for_each(|(y, row)| {
                let ny = y as f32 / hf;
                for x in 0..w {
                    let nx = x as f32 / wf;
                    let coord = match active.kind {
                        TransitionType::WipeRight => nx,
                        TransitionType::WipeLeft => 1.0 - nx,
                        TransitionType::WipeDown => ny,
                        TransitionType::WipeUp => 1.0 - ny,
                        _ => nx,
                    };
                    let cov = smoothstep(edge + feather * 0.5, edge - feather * 0.5, coord);
                    let idx = x * 4;
                    row[idx + 3] = (row[idx + 3] as f32 * cov).round() as u8;
                }
            });
        }
        TransitionType::CircleIris => {
            let cx = w as f32 * 0.5;
            let cy = h as f32 * 0.5;
            let max_r = (cx * cx + cy * cy).sqrt();
            let cur_r = p * (max_r + 24.0);
            let feather = (max_r * 0.05).max(6.0);

            frame.data.par_chunks_exact_mut(w * 4).enumerate().for_each(|(y, row)| {
                let dy = y as f32 - cy;
                let dy2 = dy * dy;
                for x in 0..w {
                    let dx = x as f32 - cx;
                    let dist = (dx * dx + dy2).sqrt();
                    let cov = smoothstep(cur_r + feather * 0.5, cur_r - feather * 0.5, dist);
                    let idx = x * 4;
                    row[idx + 3] = (row[idx + 3] as f32 * cov).round() as u8;
                }
            });
        }
        _ => {}
    }
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
