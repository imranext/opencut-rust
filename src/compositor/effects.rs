use crate::media::video_mf::RgbaFrame;
use crate::model::{Effect, EffectType};
use rayon::prelude::*;

pub fn apply_effects(frame: &mut RgbaFrame, effects: &[Effect], resolution_scale: f32) {
    for effect in effects {
        if !effect.enabled {
            continue;
        }
        apply_effect(frame, effect, resolution_scale);
    }
}

pub fn apply_effect(frame: &mut RgbaFrame, effect: &Effect, resolution_scale: f32) {
    match effect.kind {
        EffectType::GaussianBlur => {
            let sigma = (effect.intensity / 5.0) * resolution_scale.max(0.1);
            if sigma >= 0.4 {
                gaussian_blur_rgba(frame, sigma);
            }
        }
        EffectType::ColorAdjust => {
            apply_color_adjust(
                frame,
                effect.brightness,
                effect.contrast,
                effect.saturation,
                effect.hue,
            );
        }
        EffectType::Vignette => {
            apply_vignette(frame, effect.intensity / 100.0);
        }
        EffectType::Grayscale => {
            let amt = (effect.intensity / 100.0).clamp(0.0, 1.0);
            frame.data.par_chunks_exact_mut(4).for_each(|px| {
                let l = 0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32;
                px[0] = (px[0] as f32 + (l - px[0] as f32) * amt).round().clamp(0.0, 255.0) as u8;
                px[1] = (px[1] as f32 + (l - px[1] as f32) * amt).round().clamp(0.0, 255.0) as u8;
                px[2] = (px[2] as f32 + (l - px[2] as f32) * amt).round().clamp(0.0, 255.0) as u8;
            });
        }
        EffectType::Sepia => {
            let amt = (effect.intensity / 100.0).clamp(0.0, 1.0);
            frame.data.par_chunks_exact_mut(4).for_each(|px| {
                let r = px[0] as f32;
                let g = px[1] as f32;
                let b = px[2] as f32;
                let sr = (0.393 * r + 0.769 * g + 0.189 * b).min(255.0);
                let sg = (0.349 * r + 0.686 * g + 0.168 * b).min(255.0);
                let sb = (0.272 * r + 0.534 * g + 0.131 * b).min(255.0);
                px[0] = (r + (sr - r) * amt).round().clamp(0.0, 255.0) as u8;
                px[1] = (g + (sg - g) * amt).round().clamp(0.0, 255.0) as u8;
                px[2] = (b + (sb - b) * amt).round().clamp(0.0, 255.0) as u8;
            });
        }
        EffectType::Invert => {
            let amt = (effect.intensity / 100.0).clamp(0.0, 1.0);
            frame.data.par_chunks_exact_mut(4).for_each(|px| {
                for c in 0..3 {
                    let v = px[c] as f32;
                    let inv = 255.0 - v;
                    px[c] = (v + (inv - v) * amt).round().clamp(0.0, 255.0) as u8;
                }
            });
        }
        EffectType::Pixelate => {
            let block = ((effect.intensity * 0.6 * resolution_scale).round() as usize).max(2);
            apply_pixelate(frame, block);
        }
        EffectType::Sharpen => {
            let amt = (effect.intensity / 50.0).clamp(0.0, 2.5);
            if amt > 0.01 {
                apply_sharpen(frame, amt);
            }
        }
        EffectType::ChromaticAberration => {
            let shift = ((effect.intensity * 0.35 * resolution_scale).round() as isize).max(1);
            apply_chromatic_aberration(frame, shift);
        }
    }
}

/// Fast 3-pass separable box blur approximating a true Gaussian blur in O(W*H) independent of radius!
pub fn gaussian_blur_rgba(frame: &mut RgbaFrame, sigma: f32) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 2 || h < 2 || sigma < 0.3 {
        return;
    }
    let radius = (sigma * 1.4).round().clamp(1.0, 60.0) as usize;
    let mut tmp = vec![0u8; frame.data.len()];
    for _ in 0..2 {
        box_blur_h(&frame.data, &mut tmp, w, h, radius);
        box_blur_v(&tmp, &mut frame.data, w, h, radius);
    }
}

fn box_blur_h(src: &[u8], dst: &mut [u8], w: usize, _h: usize, r: usize) {
    let inv = 1.0 / (2 * r + 1) as f32;
    dst.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, dst_row)| {
            let row_off = y * w * 4;
            let src_row = &src[row_off..row_off + w * 4];
            let mut acc = [0i32; 4];
            for dx in -(r as isize)..=(r as isize) {
                let x = dx.clamp(0, (w - 1) as isize) as usize;
                let p = x * 4;
                for c in 0..4 {
                    acc[c] += src_row[p + c] as i32;
                }
            }
            for x in 0..w {
                let d = x * 4;
                for c in 0..4 {
                    dst_row[d + c] = (acc[c] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                }
                let out_x = (x as isize - r as isize).clamp(0, (w - 1) as isize) as usize * 4;
                let in_x = (x as isize + r as isize + 1).clamp(0, (w - 1) as isize) as usize * 4;
                for c in 0..4 {
                    acc[c] += src_row[in_x + c] as i32 - src_row[out_x + c] as i32;
                }
            }
        });
}

fn box_blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let inv = 1.0 / (2 * r + 1) as f32;
    let stride = w * 4;
    // Process columns in parallel chunks
    let mut cols: Vec<Vec<u8>> = (0..w)
        .into_par_iter()
        .map(|x| {
            let mut col = vec![0u8; h * 4];
            let mut acc = [0i32; 4];
            for dy in -(r as isize)..=(r as isize) {
                let y = dy.clamp(0, (h - 1) as isize) as usize;
                let p = y * stride + x * 4;
                for c in 0..4 {
                    acc[c] += src[p + c] as i32;
                }
            }
            for y in 0..h {
                for c in 0..4 {
                    col[y * 4 + c] = (acc[c] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                }
                let out_y = (y as isize - r as isize).clamp(0, (h - 1) as isize) as usize;
                let in_y = (y as isize + r as isize + 1).clamp(0, (h - 1) as isize) as usize;
                let p_out = out_y * stride + x * 4;
                let p_in = in_y * stride + x * 4;
                for c in 0..4 {
                    acc[c] += src[p_in + c] as i32 - src[p_out + c] as i32;
                }
            }
            col
        })
        .collect();

    for (x, col) in cols.drain(..).enumerate() {
        for y in 0..h {
            let d = y * stride + x * 4;
            dst[d..d + 4].copy_from_slice(&col[y * 4..y * 4 + 4]);
        }
    }
}

fn apply_color_adjust(frame: &mut RgbaFrame, brightness: f32, contrast: f32, saturation: f32, hue: f32) {
    let bright = brightness / 100.0;
    let cont = ((contrast + 100.0) / 100.0).max(0.0).powi(2);
    let sat = ((saturation + 100.0) / 100.0).max(0.0);
    let hue_rad = hue.to_radians();
    let cos_h = hue_rad.cos();
    let sin_h = hue_rad.sin();
    let do_hue = hue.abs() > 0.1;

    frame.data.par_chunks_exact_mut(4).for_each(|px| {
        let mut r = px[0] as f32 / 255.0 + bright;
        let mut g = px[1] as f32 / 255.0 + bright;
        let mut b = px[2] as f32 / 255.0 + bright;

        // Contrast around mid-gray
        r = (r - 0.5) * cont + 0.5;
        g = (g - 0.5) * cont + 0.5;
        b = (b - 0.5) * cont + 0.5;

        // Saturation
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        r = luma + (r - luma) * sat;
        g = luma + (g - luma) * sat;
        b = luma + (b - luma) * sat;

        // Hue rotation in YIQ space
        if do_hue {
            let y = 0.299 * r + 0.587 * g + 0.114 * b;
            let i = 0.596 * r - 0.274 * g - 0.322 * b;
            let q = 0.211 * r - 0.523 * g + 0.312 * b;
            let i2 = i * cos_h - q * sin_h;
            let q2 = i * sin_h + q * cos_h;
            r = y + 0.956 * i2 + 0.621 * q2;
            g = y - 0.272 * i2 - 0.647 * q2;
            b = y - 1.106 * i2 + 1.703 * q2;
        }

        px[0] = (r * 255.0).round().clamp(0.0, 255.0) as u8;
        px[1] = (g * 255.0).round().clamp(0.0, 255.0) as u8;
        px[2] = (b * 255.0).round().clamp(0.0, 255.0) as u8;
    });
}

fn apply_vignette(frame: &mut RgbaFrame, strength: f32) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let inv_rx = 1.0 / cx.max(1.0);
    let inv_ry = 1.0 / cy.max(1.0);

    frame.data.par_chunks_exact_mut(w * 4).enumerate().for_each(|(y, row)| {
        let dy = (y as f32 - cy) * inv_ry;
        let dy2 = dy * dy;
        for x in 0..w {
            let dx = (x as f32 - cx) * inv_rx;
            let dist2 = (dx * dx + dy2) * 0.5;
            let factor = (1.0 - dist2 * strength * 1.15).clamp(0.0, 1.0);
            let p = x * 4;
            row[p] = (row[p] as f32 * factor).round() as u8;
            row[p + 1] = (row[p + 1] as f32 * factor).round() as u8;
            row[p + 2] = (row[p + 2] as f32 * factor).round() as u8;
        }
    });
}

fn apply_pixelate(frame: &mut RgbaFrame, block: usize) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let src = frame.data.clone();
    frame.data.par_chunks_exact_mut(w * 4).enumerate().for_each(|(y, row)| {
        let sy = ((y / block) * block + block / 2).min(h - 1);
        for x in 0..w {
            let sx = ((x / block) * block + block / 2).min(w - 1);
            let s = (sy * w + sx) * 4;
            let d = x * 4;
            row[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    });
}

fn apply_sharpen(frame: &mut RgbaFrame, amount: f32) {
    let mut blurred = frame.clone();
    gaussian_blur_rgba(&mut blurred, 1.5);
    frame.data.par_iter_mut().zip(blurred.data.par_iter()).enumerate().for_each(|(idx, (orig, &b))| {
        if idx % 4 != 3 {
            let v = *orig as f32 + (*orig as f32 - b as f32) * amount;
            *orig = v.round().clamp(0.0, 255.0) as u8;
        }
    });
}

fn apply_chromatic_aberration(frame: &mut RgbaFrame, shift: isize) {
    let w = frame.width as usize;
    let src = frame.data.clone();
    frame.data.par_chunks_exact_mut(w * 4).enumerate().for_each(|(y, row)| {
        let row_off = y * w * 4;
        for x in 0..w {
            let rx = (x as isize + shift).clamp(0, (w - 1) as isize) as usize;
            let bx = (x as isize - shift).clamp(0, (w - 1) as isize) as usize;
            let d = x * 4;
            row[d] = src[row_off + rx * 4];
            row[d + 1] = src[row_off + d + 1];
            row[d + 2] = src[row_off + bx * 4 + 2];
        }
    });
}
