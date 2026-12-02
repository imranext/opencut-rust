use crate::model::{Mask, MaskShape};
use std::f32::consts::PI;

/// Evaluates combined mask alpha (0.0..1.0) at canvas pixel `(px, py)` for a slice of masks.
#[inline]
pub fn evaluate_masks(masks: &[Mask], px: f32, py: f32, canvas_w: f32, canvas_h: f32) -> f32 {
    let mut alpha = 1.0f32;
    for mask in masks {
        if !mask.enabled {
            continue;
        }
        alpha *= evaluate_single_mask(mask, px, py, canvas_w, canvas_h);
        if alpha <= 1e-4 {
            return 0.0;
        }
    }
    alpha
}

#[inline]
fn evaluate_single_mask(mask: &Mask, px: f32, py: f32, cw: f32, ch: f32) -> f32 {
    let cx = cw * (0.5 + mask.center_x);
    let cy = ch * (0.5 + mask.center_y);
    let dx = px - cx;
    let dy = py - cy;

    let rad = -mask.rotation.to_radians();
    let (sin_r, cos_r) = rad.sin_cos();
    let lx = dx * cos_r - dy * sin_r;
    let ly = dx * sin_r + dy * cos_r;

    let hw = (mask.width * cw * 0.5).max(1.0);
    let hh = (mask.height * ch * 0.5).max(1.0);
    let feather = (mask.feather * (cw / 1920.0)).max(1.0);

    // Signed distance in pixels (negative = inside mask, positive = outside)
    let sdf = match mask.shape {
        MaskShape::Rectangle => {
            let r = (mask.corner_radius * (cw / 1920.0)).clamp(0.0, hw.min(hh));
            sd_rounded_box(lx, ly, hw, hh, r)
        }
        MaskShape::Ellipse => {
            let nx = lx / hw;
            let ny = ly / hh;
            let d = (nx * nx + ny * ny).sqrt() - 1.0;
            d * hw.min(hh)
        }
        MaskShape::Split => {
            // Half-plane split (inside is left/top side of split line)
            lx
        }
        MaskShape::CinematicBars => {
            // Horizontal letterbox strip
            ly.abs() - hh
        }
        MaskShape::Diamond => {
            let nx = lx.abs() / hw;
            let ny = ly.abs() / hh;
            (nx + ny - 1.0) * (hw.min(hh) * 0.707)
        }
        MaskShape::Star => {
            let scale = hw.min(hh).max(1.0);
            sd_star5(lx / scale, -ly / scale, 0.95, 0.42) * scale
        }
        MaskShape::Heart => {
            let scale = hw.min(hh).max(1.0);
            let nx = lx / scale;
            let ny = -ly / scale + 0.15;
            // Smooth implicit heart equation
            let x2 = nx * nx;
            let y2 = ny * ny;
            let a = x2 + y2 - 0.55;
            let f = a * a * a - x2 * y2 * ny * 1.1;
            f * scale * 0.9
        }
    };

    let mut coverage = smoothstep(feather * 0.5, -feather * 0.5, sdf);
    if mask.inverted {
        coverage = 1.0 - coverage;
    }
    coverage
}

#[inline]
fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - (bx - r);
    let qy = py.abs() - (by - r);
    let out_d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let in_d = qx.max(qy).min(0.0);
    out_d + in_d - r
}

#[inline]
fn sd_star5(px: f32, py: f32, r: f32, rf: f32) -> f32 {
    let angle = py.atan2(px);
    let sector = 2.0 * PI / 5.0;
    let a = ((angle + PI / 2.0).rem_euclid(sector) - sector * 0.5).abs();
    let dist = (px * px + py * py).sqrt();
    let t = (a / (sector * 0.5)).clamp(0.0, 1.0);
    let edge_r = r * (1.0 - t) + (r * rf) * t;
    dist - edge_r
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
