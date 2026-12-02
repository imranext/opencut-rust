pub mod blend;
pub mod effects;
pub mod masks;
pub mod shapes;
pub mod text;

use crate::compositor::blend::blend_pixel;
use crate::compositor::effects::{apply_effect, apply_effects, gaussian_blur_rgba};
use crate::compositor::masks::evaluate_masks;
use crate::compositor::shapes::{render_graphic_layer, render_sticker_layer};
use crate::compositor::text::{FontBank, render_text_layer};
use crate::media::MediaStore;
use crate::media::video_mf::RgbaFrame;
use crate::model::{Background, ElementKind, ProjectSettings, Scene, TimelineElement};
use crate::time::MediaTime;
use rayon::prelude::*;

/// Computes the rendered bounding box (center_x, center_y, width, height in canvas pixels)
/// for hit-testing & on-canvas transform gizmos.
pub fn element_canvas_bounds(
    el: &TimelineElement,
    settings: &ProjectSettings,
    media: &MediaStore,
    time: MediaTime,
) -> (f32, f32, f32, f32) {
    let cw = settings.canvas_size.width as f32;
    let ch = settings.canvas_size.height as f32;
    let tr = el.evaluated_transform(time);

    let (base_w, base_h) = match &el.kind {
        ElementKind::Video { media_id, .. } | ElementKind::Image { media_id } => {
            if let Some(img) = media.images.get(media_id) {
                fit_within(img.width as f32, img.height as f32, cw, ch)
            } else if let Some(thumb) = media.thumbnails.get(media_id) {
                fit_within(thumb.width as f32, thumb.height as f32, cw, ch)
            } else {
                (cw, ch)
            }
        }
        ElementKind::Text(ts) => {
            let line_count = ts.content.lines().count().max(1) as f32;
            let max_chars = ts.content.lines().map(|l| l.chars().count()).max().unwrap_or(4) as f32;
            let est_w = (max_chars * ts.font_size * 0.6 + ts.background_padding * 2.0).max(120.0);
            let est_h = (line_count * ts.font_size * ts.line_height + ts.background_padding * 2.0).max(60.0);
            (est_w, est_h)
        }
        ElementKind::Graphic(gs) => (gs.width, gs.height),
        ElementKind::Sticker { .. } => (260.0, 260.0),
        _ => (cw, ch),
    };

    (
        cw * 0.5 + tr.x,
        ch * 0.5 + tr.y,
        (base_w * tr.scale_x).max(12.0),
        (base_h * tr.scale_y).max(12.0),
    )
}

fn fit_within(src_w: f32, src_h: f32, dst_w: f32, dst_h: f32) -> (f32, f32) {
    if src_w <= 0.0 || src_h <= 0.0 {
        return (dst_w, dst_h);
    }
    let scale = (dst_w / src_w).min(dst_h / src_h);
    (src_w * scale, src_h * scale)
}

/// Renders the entire `Scene` at `time` into an RGBA8 frame of dimensions `out_w x out_h`.
pub fn render_scene_frame(
    scene: &Scene,
    settings: &ProjectSettings,
    media: &mut MediaStore,
    fonts: &FontBank,
    time: MediaTime,
    out_w: u32,
    out_h: u32,
) -> RgbaFrame {
    let out_w = out_w.max(2);
    let out_h = out_h.max(2);
    let cw = settings.canvas_size.width.max(2) as f32;
    let ch = settings.canvas_size.height.max(2) as f32;
    let res_scale = out_w as f32 / cw;

    let bg_color = match settings.background {
        Background::Color(c) => c,
        Background::Blur { .. } => [0, 0, 0, 255],
    };
    let mut canvas = RgbaFrame::new_solid(out_w, out_h, bg_color);

    // Optional blurred background from the main video track
    if let Background::Blur { intensity } = settings.background {
        if let Some(main_track) = scene.tracks.iter().find(|t| t.is_main && !t.hidden) {
            if let Some(el) = main_track.elements.iter().find(|e| !e.hidden && e.contains_time(time)) {
                if let Some(mut bg_src) = acquire_element_source(el, media, fonts, time, settings, res_scale) {
                    // Cover-fill the canvas and blur
                    let mut filled = bg_src.resize_bilinear(out_w, out_h);
                    gaussian_blur_rgba(&mut filled, (intensity * 0.4 * res_scale).max(1.0));
                    canvas = filled;
                    let _ = &mut bg_src;
                }
            }
        }
    }

    // Tracks in UI are ordered top-to-bottom (index 0 = topmost layer, rendered last).
    // Iterate in reverse so bottom tracks render first and top tracks overlay above them.
    for track in scene.tracks.iter().rev() {
        if track.hidden {
            continue;
        }
        for el in &track.elements {
            if el.hidden || !el.contains_time(time) {
                continue;
            }

            if let ElementKind::EffectLayer(ref effect) = el.kind {
                if effect.enabled {
                    apply_effect(&mut canvas, effect, res_scale);
                }
                continue;
            }

            if !el.is_visual() {
                continue;
            }

            let Some(mut src_frame) = acquire_element_source(el, media, fonts, time, settings, res_scale) else {
                continue;
            };

            // Apply per-element effects on the source texture
            if !el.effects.is_empty() {
                let eff_scale = src_frame.width as f32 / cw.max(1.0);
                apply_effects(&mut src_frame, &el.effects, eff_scale.max(0.25));
            }

            let opacity = el.evaluated_opacity(time);
            if opacity <= 1e-4 {
                continue;
            }

            let tr = el.evaluated_transform(time);
            let (fit_w, fit_h) = match &el.kind {
                ElementKind::Video { .. } | ElementKind::Image { .. } => {
                    fit_within(src_frame.width as f32, src_frame.height as f32, out_w as f32, out_h as f32)
                }
                _ => (src_frame.width as f32, src_frame.height as f32),
            };

            let dst_w = (fit_w * tr.scale_x).max(1.0);
            let dst_h = (fit_h * tr.scale_y).max(1.0);
            let center_x = out_w as f32 * 0.5 + tr.x * res_scale;
            let center_y = out_h as f32 * 0.5 + tr.y * (out_h as f32 / ch);

            composite_transformed(
                &mut canvas,
                &src_frame,
                center_x,
                center_y,
                dst_w,
                dst_h,
                tr.rotation.to_radians(),
                tr.flip_x,
                tr.flip_y,
                opacity,
                el.blend_mode,
                &el.masks,
            );
        }
    }

    canvas
}

fn acquire_element_source(
    el: &TimelineElement,
    media: &mut MediaStore,
    fonts: &FontBank,
    time: MediaTime,
    settings: &ProjectSettings,
    res_scale: f32,
) -> Option<RgbaFrame> {
    match &el.kind {
        ElementKind::Video { media_id, speed, .. } => {
            let local_sec = (time - el.start_time).to_seconds().max(0.0);
            let src_sec = el.trim_start.to_seconds() + local_sec * (*speed).max(0.1) as f64;
            media
                .get_video_frame(media_id, src_sec, settings.fps.as_f64())
                .map(|arc| (*arc).clone())
        }
        ElementKind::Image { media_id } => media.get_image(media_id).map(|arc| (*arc).clone()),
        ElementKind::Text(style) => Some(render_text_layer(style, fonts, res_scale)),
        ElementKind::Graphic(style) => Some(render_graphic_layer(style, res_scale)),
        ElementKind::Sticker { kind, tint } => Some(render_sticker_layer(*kind, *tint, fonts, res_scale)),
        ElementKind::Audio { .. } | ElementKind::EffectLayer(_) => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn composite_transformed(
    canvas: &mut RgbaFrame,
    src: &RgbaFrame,
    center_x: f32,
    center_y: f32,
    dst_w: f32,
    dst_h: f32,
    rotation_rad: f32,
    flip_x: bool,
    flip_y: bool,
    opacity: f32,
    blend_mode: crate::model::BlendMode,
    masks: &[crate::model::Mask],
) {
    let cw = canvas.width as usize;
    let ch = canvas.height as usize;
    let sw = src.width as f32;
    let sh = src.height as f32;
    if sw < 1.0 || sh < 1.0 {
        return;
    }

    let (sin_r, cos_r) = (-rotation_rad).sin_cos();
    let half_w = dst_w * 0.5;
    let half_h = dst_h * 0.5;

    // Tight AABB around the rotated quad so we only touch affected pixels!
    let ext_x = (half_w * cos_r.abs() + half_h * sin_r.abs()).ceil();
    let ext_y = (half_w * sin_r.abs() + half_h * cos_r.abs()).ceil();
    let min_x = ((center_x - ext_x).floor() as isize).clamp(0, cw as isize) as usize;
    let max_x = ((center_x + ext_x).ceil() as isize).clamp(0, cw as isize) as usize;
    let min_y = ((center_y - ext_y).floor() as isize).clamp(0, ch as isize) as usize;
    let max_y = ((center_y + ext_y).ceil() as isize).clamp(0, ch as isize) as usize;

    if min_x >= max_x || min_y >= max_y {
        return;
    }

    let has_masks = masks.iter().any(|m| m.enabled);
    let inv_dst_w = 1.0 / dst_w;
    let inv_dst_h = 1.0 / dst_h;
    let canvas_wf = cw as f32;
    let canvas_hf = ch as f32;

    let row_stride = cw * 4;
    let slice_start = min_y * row_stride;
    let slice_end = max_y * row_stride;

    canvas.data[slice_start..slice_end]
        .par_chunks_exact_mut(row_stride)
        .enumerate()
        .for_each(|(row_offset, row)| {
            let y = min_y + row_offset;
            let py = y as f32 + 0.5;
            let dy = py - center_y;
            for x in min_x..max_x {
                let px = x as f32 + 0.5;
                let dx = px - center_x;

                let lx = dx * cos_r - dy * sin_r;
                let ly = dx * sin_r + dy * cos_r;

                let mut u = lx * inv_dst_w + 0.5;
                let mut v = ly * inv_dst_h + 0.5;
                if u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0 {
                    continue;
                }
                if flip_x {
                    u = 1.0 - u;
                }
                if flip_y {
                    v = 1.0 - v;
                }

                let mut eff_opacity = opacity;
                if has_masks {
                    eff_opacity *= evaluate_masks(masks, px, py, canvas_wf, canvas_hf);
                    if eff_opacity <= 1e-4 {
                        continue;
                    }
                }

                let sample = sample_bilinear(src, u * (sw - 1.0), v * (sh - 1.0));
                if sample[3] == 0 {
                    continue;
                }

                let idx = x * 4;
                let dst = [row[idx], row[idx + 1], row[idx + 2], row[idx + 3]];
                let blended = blend_pixel(dst, sample, eff_opacity, blend_mode);
                row[idx..idx + 4].copy_from_slice(&blended);
            }
        });
}

#[inline]
fn sample_bilinear(src: &RgbaFrame, fx: f32, fy: f32) -> [u8; 4] {
    let w = src.width as usize;
    let h = src.height as usize;
    let x0 = (fx.floor() as isize).clamp(0, (w - 1) as isize) as usize;
    let y0 = (fy.floor() as isize).clamp(0, (h - 1) as isize) as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = (fx - x0 as f32).clamp(0.0, 1.0);
    let ty = (fy - y0 as f32).clamp(0.0, 1.0);

    let i00 = (y0 * w + x0) * 4;
    let i10 = (y0 * w + x1) * 4;
    let i01 = (y1 * w + x0) * 4;
    let i11 = (y1 * w + x1) * 4;

    let mut out = [0u8; 4];
    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;
    for c in 0..4 {
        let v = src.data[i00 + c] as f32 * w00
            + src.data[i10 + c] as f32 * w10
            + src.data[i01 + c] as f32 * w01
            + src.data[i11 + c] as f32 * w11;
        out[c] = v.round().clamp(0.0, 255.0) as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    #[test]
    fn renders_scene_with_shapes_and_text() {
        let mut project = Project::new("RenderTest");
        let scene = project.active_scene_mut();
        crate::timeline_ops::insert_element_smart(
            scene,
            TimelineElement::new_default(
                "Box",
                MediaTime::ZERO,
                MediaTime::from_seconds(3.0),
                ElementKind::Graphic(GraphicStyle::new(GraphicShape::Rectangle)),
            ),
        );
        let mut media = MediaStore::new();
        let fonts = FontBank::new();
        let frame = render_scene_frame(
            project.active_scene(),
            &project.settings,
            &mut media,
            &fonts,
            MediaTime::from_seconds(1.0),
            320,
            180,
        );
        assert_eq!(frame.width, 320);
        assert_eq!(frame.height, 180);
        // Center pixel should be colored by the rectangle (#38BDF8)
        let center = ((90 * 320 + 160) * 4) as usize;
        assert!(frame.data[center + 2] > 200);
    }
}
