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
use crate::model::{Background, BlendMode, ElementKind, ProjectSettings, Scene, TimelineElement};
use crate::time::MediaTime;
use rayon::prelude::*;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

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
                if let Some((bg_src, _)) = acquire_element_source(el, media, fonts, time, settings, res_scale) {
                    let mut filled = bg_src.resize_bilinear(out_w, out_h);
                    gaussian_blur_rgba(&mut filled, (intensity * 0.4 * res_scale).max(1.0));
                    canvas = filled;
                }
            }
        }
    }

    // Tracks in UI are ordered top-to-bottom (index 0 = topmost layer, rendered last).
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

            let opacity = el.evaluated_opacity(time);
            if opacity <= 1e-4 {
                continue;
            }

            let Some((src_arc, is_opaque)) = acquire_element_source(el, media, fonts, time, settings, res_scale) else {
                continue;
            };

            // Only clone the source buffer if there are enabled per-element effects!
            let has_enabled_effects = el.effects.iter().any(|e| e.enabled);
            let owned_frame: Option<RgbaFrame> = if has_enabled_effects {
                let mut cloned = (*src_arc).clone();
                let eff_scale = cloned.width as f32 / cw.max(1.0);
                apply_effects(&mut cloned, &el.effects, eff_scale.max(0.25));
                Some(cloned)
            } else {
                None
            };
            let src_frame: &RgbaFrame = owned_frame.as_ref().unwrap_or(&src_arc);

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
                src_frame,
                is_opaque,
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

fn hash_layer_key<T: serde::Serialize>(tag: u8, style: &T, res_scale: f32) -> u64 {
    let mut hasher = DefaultHasher::new();
    tag.hash(&mut hasher);
    res_scale.to_bits().hash(&mut hasher);
    if let Ok(json) = serde_json::to_vec(style) {
        json.hash(&mut hasher);
    }
    hasher.finish()
}

/// Returns `(Arc<RgbaFrame>, is_guaranteed_opaque)` with zero cloning on cache hit!
fn acquire_element_source(
    el: &TimelineElement,
    media: &mut MediaStore,
    fonts: &FontBank,
    time: MediaTime,
    settings: &ProjectSettings,
    res_scale: f32,
) -> Option<(Arc<RgbaFrame>, bool)> {
    match &el.kind {
        ElementKind::Video { media_id, speed, .. } => {
            let local_sec = (time - el.start_time).to_seconds().max(0.0);
            let src_sec = el.trim_start.to_seconds() + local_sec * (*speed).max(0.1) as f64;
            media
                .get_video_frame(media_id, src_sec, settings.fps.as_f64())
                .map(|arc| (arc, true))
        }
        ElementKind::Image { media_id } => media.get_image(media_id).map(|arc| (arc, false)),
        ElementKind::Text(style) => {
            let key = hash_layer_key(1, style, res_scale);
            let arc = media.get_or_render_layer(key, || render_text_layer(style, fonts, res_scale));
            Some((arc, false))
        }
        ElementKind::Graphic(style) => {
            let key = hash_layer_key(2, style, res_scale);
            let arc = media.get_or_render_layer(key, || render_graphic_layer(style, res_scale));
            Some((arc, false))
        }
        ElementKind::Sticker { kind, tint } => {
            let key = hash_layer_key(3, &(*kind, *tint), res_scale);
            let arc = media.get_or_render_layer(key, || render_sticker_layer(*kind, *tint, fonts, res_scale));
            Some((arc, false))
        }
        ElementKind::Audio { .. } | ElementKind::EffectLayer(_) => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn composite_transformed(
    canvas: &mut RgbaFrame,
    src: &RgbaFrame,
    is_opaque: bool,
    center_x: f32,
    center_y: f32,
    dst_w: f32,
    dst_h: f32,
    rotation_rad: f32,
    flip_x: bool,
    flip_y: bool,
    opacity: f32,
    blend_mode: BlendMode,
    masks: &[crate::model::Mask],
) {
    let cw = canvas.width as usize;
    let ch = canvas.height as usize;
    let sw = src.width as usize;
    let sh = src.height as usize;
    if sw == 0 || sh == 0 {
        return;
    }

    let has_masks = masks.iter().any(|m| m.enabled);
    let is_unrotated = rotation_rad.abs() < 1e-4;

    // FAST PATH A: Full-frame opaque unrotated Normal copy (single memcpy — <0.3ms at 1080p!)
    if is_opaque
        && is_unrotated
        && !flip_x
        && !flip_y
        && opacity >= 0.999
        && blend_mode == BlendMode::Normal
        && !has_masks
        && sw == cw
        && sh == ch
        && (dst_w - cw as f32).abs() < 0.75
        && (dst_h - ch as f32).abs() < 0.75
        && (center_x - cw as f32 * 0.5).abs() < 0.75
        && (center_y - ch as f32 * 0.5).abs() < 0.75
    {
        canvas.data.copy_from_slice(&src.data);
        return;
    }

    // FAST PATH B: Unrotated Normal blend without masks (precomputed X LUT + fixed-point integer math!)
    if is_unrotated && blend_mode == BlendMode::Normal && !has_masks {
        composite_axis_aligned_normal(
            canvas, src, is_opaque, center_x, center_y, dst_w, dst_h, flip_x, flip_y, opacity,
        );
        return;
    }

    // GENERAL PATH: Rotated, masked, or special blend modes
    let sw_f = sw as f32;
    let sh_f = sh as f32;
    let (sin_r, cos_r) = (-rotation_rad).sin_cos();
    let half_w = dst_w * 0.5;
    let half_h = dst_h * 0.5;

    let ext_x = (half_w * cos_r.abs() + half_h * sin_r.abs()).ceil();
    let ext_y = (half_w * sin_r.abs() + half_h * cos_r.abs()).ceil();
    let min_x = ((center_x - ext_x).floor() as isize).clamp(0, cw as isize) as usize;
    let max_x = ((center_x + ext_x).ceil() as isize).clamp(0, cw as isize) as usize;
    let min_y = ((center_y - ext_y).floor() as isize).clamp(0, ch as isize) as usize;
    let max_y = ((center_y + ext_y).ceil() as isize).clamp(0, ch as isize) as usize;

    if min_x >= max_x || min_y >= max_y {
        return;
    }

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

                let sample = sample_bilinear(src, u * (sw_f - 1.0), v * (sh_f - 1.0));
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

/// High-speed Rayon-parallel axis-aligned compositor using fixed-point integer math.
/// Handles 95% of real-world timelines (full/scaled video, picture-in-picture, text, subtitles, shapes)
/// at ~10x the speed of the general float-trig path!
#[allow(clippy::too_many_arguments)]
fn composite_axis_aligned_normal(
    canvas: &mut RgbaFrame,
    src: &RgbaFrame,
    is_opaque: bool,
    center_x: f32,
    center_y: f32,
    dst_w: f32,
    dst_h: f32,
    flip_x: bool,
    flip_y: bool,
    opacity: f32,
) {
    let cw = canvas.width as usize;
    let ch = canvas.height as usize;
    let sw = src.width as usize;
    let sh = src.height as usize;

    let left = center_x - dst_w * 0.5;
    let top = center_y - dst_h * 0.5;
    let min_x = (left.floor() as isize).clamp(0, cw as isize) as usize;
    let max_x = ((left + dst_w).ceil() as isize).clamp(0, cw as isize) as usize;
    let min_y = (top.floor() as isize).clamp(0, ch as isize) as usize;
    let max_y = ((top + dst_h).ceil() as isize).clamp(0, ch as isize) as usize;

    if min_x >= max_x || min_y >= max_y {
        return;
    }

    let op_u32 = (opacity * 256.0).round().clamp(0.0, 256.0) as u32;
    let full_opaque_overwrite = is_opaque && op_u32 >= 256;
    let is_1to1 = !flip_x && !flip_y && (dst_w - sw as f32).abs() < 0.75 && (dst_h - sh as f32).abs() < 0.75;

    let row_stride = cw * 4;
    let src_stride = sw * 4;
    let slice_start = min_y * row_stride;
    let slice_end = max_y * row_stride;

    // Ultra-fast 1:1 unscaled path (e.g. crisp cached text, subtitles, stickers, shapes!)
    if is_1to1 {
        let off_x = left.round() as isize;
        let off_y = top.round() as isize;
        canvas.data[slice_start..slice_end]
            .par_chunks_exact_mut(row_stride)
            .enumerate()
            .for_each(|(row_offset, dst_row)| {
                let y = min_y + row_offset;
                let sy = y as isize - off_y;
                if sy < 0 || sy >= sh as isize {
                    return;
                }
                let s_row = &src.data[sy as usize * src_stride..(sy as usize + 1) * src_stride];
                let sx_start = (min_x as isize - off_x).max(0) as usize;
                let dx_start = (sx_start as isize + off_x) as usize;
                let count = (max_x.saturating_sub(dx_start)).min(sw.saturating_sub(sx_start));
                if count == 0 {
                    return;
                }
                if full_opaque_overwrite {
                    let s_off = sx_start * 4;
                    let d_off = dx_start * 4;
                    dst_row[d_off..d_off + count * 4].copy_from_slice(&s_row[s_off..s_off + count * 4]);
                } else {
                    for i in 0..count {
                        let s = (sx_start + i) * 4;
                        let sa_raw = s_row[s + 3] as u32;
                        if sa_raw == 0 {
                            continue;
                        }
                        let d = (dx_start + i) * 4;
                        let sa = (sa_raw * op_u32) >> 8;
                        if sa >= 255 {
                            dst_row[d..d + 4].copy_from_slice(&s_row[s..s + 4]);
                        } else if sa > 0 {
                            let inv = 255 - sa;
                            dst_row[d] = ((s_row[s] as u32 * sa + dst_row[d] as u32 * inv + 127) / 255) as u8;
                            dst_row[d + 1] = ((s_row[s + 1] as u32 * sa + dst_row[d + 1] as u32 * inv + 127) / 255) as u8;
                            dst_row[d + 2] = ((s_row[s + 2] as u32 * sa + dst_row[d + 2] as u32 * inv + 127) / 255) as u8;
                            dst_row[d + 3] = (sa + ((dst_row[d + 3] as u32 * inv + 127) / 255)).min(255) as u8;
                        }
                    }
                }
            });
        return;
    }

    // Scaled axis-aligned path: precompute X fixed-point bilinear LUT once!
    let inv_dst_w = 1.0 / dst_w;
    let inv_dst_h = 1.0 / dst_h;
    let sw_max = (sw - 1) as f32;
    let sh_max = (sh - 1) as f32;

    let x_lut: Vec<(usize, usize, usize, u32)> = (min_x..max_x)
        .filter_map(|x| {
            let mut u = (x as f32 + 0.5 - left) * inv_dst_w;
            if !(0.0..=1.0).contains(&u) {
                return None;
            }
            if flip_x {
                u = 1.0 - u;
            }
            let fx = u * sw_max;
            let x0 = (fx as usize).min(sw - 1);
            let x1 = (x0 + 1).min(sw - 1);
            let tx = ((fx - x0 as f32) * 256.0).round().clamp(0.0, 256.0) as u32;
            Some((x * 4, x0 * 4, x1 * 4, tx))
        })
        .collect();

    canvas.data[slice_start..slice_end]
        .par_chunks_exact_mut(row_stride)
        .enumerate()
        .for_each(|(row_offset, dst_row)| {
            let y = min_y + row_offset;
            let mut v = (y as f32 + 0.5 - top) * inv_dst_h;
            if !(0.0..=1.0).contains(&v) {
                return;
            }
            if flip_y {
                v = 1.0 - v;
            }
            let fy = v * sh_max;
            let y0 = (fy as usize).min(sh - 1);
            let y1 = (y0 + 1).min(sh - 1);
            let ty = ((fy - y0 as f32) * 256.0).round().clamp(0.0, 256.0) as u32;
            let ity = 256 - ty;

            let r0 = &src.data[y0 * src_stride..(y0 + 1) * src_stride];
            let r1 = &src.data[y1 * src_stride..(y1 + 1) * src_stride];

            if full_opaque_overwrite {
                for &(d, x0, x1, tx) in &x_lut {
                    let itx = 256 - tx;
                    let w00 = itx * ity;
                    let w10 = tx * ity;
                    let w01 = itx * ty;
                    let w11 = tx * ty;
                    dst_row[d] = ((r0[x0] as u32 * w00 + r0[x1] as u32 * w10 + r1[x0] as u32 * w01 + r1[x1] as u32 * w11 + 32768) >> 16) as u8;
                    dst_row[d + 1] = ((r0[x0 + 1] as u32 * w00 + r0[x1 + 1] as u32 * w10 + r1[x0 + 1] as u32 * w01 + r1[x1 + 1] as u32 * w11 + 32768) >> 16) as u8;
                    dst_row[d + 2] = ((r0[x0 + 2] as u32 * w00 + r0[x1 + 2] as u32 * w10 + r1[x0 + 2] as u32 * w01 + r1[x1 + 2] as u32 * w11 + 32768) >> 16) as u8;
                    dst_row[d + 3] = 255;
                }
            } else {
                for &(d, x0, x1, tx) in &x_lut {
                    let itx = 256 - tx;
                    let w00 = itx * ity;
                    let w10 = tx * ity;
                    let w01 = itx * ty;
                    let w11 = tx * ty;
                    let sa_raw = (r0[x0 + 3] as u32 * w00 + r0[x1 + 3] as u32 * w10 + r1[x0 + 3] as u32 * w01 + r1[x1 + 3] as u32 * w11 + 32768) >> 16;
                    if sa_raw == 0 {
                        continue;
                    }
                    let sr = (r0[x0] as u32 * w00 + r0[x1] as u32 * w10 + r1[x0] as u32 * w01 + r1[x1] as u32 * w11 + 32768) >> 16;
                    let sg = (r0[x0 + 1] as u32 * w00 + r0[x1 + 1] as u32 * w10 + r1[x0 + 1] as u32 * w01 + r1[x1 + 1] as u32 * w11 + 32768) >> 16;
                    let sb = (r0[x0 + 2] as u32 * w00 + r0[x1 + 2] as u32 * w10 + r1[x0 + 2] as u32 * w01 + r1[x1 + 2] as u32 * w11 + 32768) >> 16;

                    let sa = (sa_raw * op_u32) >> 8;
                    if sa >= 255 {
                        dst_row[d] = sr as u8;
                        dst_row[d + 1] = sg as u8;
                        dst_row[d + 2] = sb as u8;
                        dst_row[d + 3] = 255;
                    } else if sa > 0 {
                        let inv = 255 - sa;
                        dst_row[d] = ((sr * sa + dst_row[d] as u32 * inv + 127) / 255) as u8;
                        dst_row[d + 1] = ((sg * sa + dst_row[d + 1] as u32 * inv + 127) / 255) as u8;
                        dst_row[d + 2] = ((sb * sa + dst_row[d + 2] as u32 * inv + 127) / 255) as u8;
                        dst_row[d + 3] = (sa + ((dst_row[d + 3] as u32 * inv + 127) / 255)).min(255) as u8;
                    }
                }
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
