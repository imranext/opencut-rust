use crate::compositor::text::{FontBank, render_text_layer};
use crate::media::video_mf::RgbaFrame;
use crate::model::{GraphicShape, GraphicStyle, StickerKind, TextAlign, TextStyle};
use std::f32::consts::PI;

pub fn render_graphic_layer(style: &GraphicStyle, res_scale: f32) -> RgbaFrame {
    let sw = (style.stroke_width * res_scale).max(0.0);
    let pad = sw + 4.0;
    let w = ((style.width * res_scale + pad * 2.0).ceil() as u32).clamp(16, 4096);
    let h = ((style.height * res_scale + pad * 2.0).ceil() as u32).clamp(16, 4096);
    let hw = (style.width * res_scale * 0.5).max(2.0);
    let hh = (style.height * res_scale * 0.5).max(2.0);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;

    let mut data = vec![0u8; (w * h * 4) as usize];

    for y in 0..h {
        let ly = y as f32 + 0.5 - cy;
        for x in 0..w {
            let lx = x as f32 + 0.5 - cx;
            let sdf = match style.shape {
                GraphicShape::Rectangle => {
                    let r = (style.corner_radius * res_scale).clamp(0.0, hw.min(hh));
                    sd_rounded_box(lx, ly, hw, hh, r)
                }
                GraphicShape::Ellipse => {
                    let nx = lx / hw;
                    let ny = ly / hh;
                    ((nx * nx + ny * ny).sqrt() - 1.0) * hw.min(hh)
                }
                GraphicShape::Polygon => {
                    let sides = style.sides.clamp(3, 16) as f32;
                    let r = hw.min(hh);
                    sd_regular_polygon(lx, ly, r, sides)
                }
                GraphicShape::Star => {
                    let points = style.sides.clamp(3, 16) as f32;
                    let r = hw.min(hh);
                    sd_star(lx, ly, r, style.inner_radius_ratio.clamp(0.15, 0.9), points)
                }
            };

            let fill_cov = (0.5 - sdf).clamp(0.0, 1.0);
            let stroke_cov = if sw > 0.25 {
                (0.5 - (sdf.abs() - sw * 0.5)).clamp(0.0, 1.0)
            } else {
                0.0
            };

            let idx = ((y * w + x) * 4) as usize;
            let mut px = [0u8; 4];
            if fill_cov > 0.0 {
                px = [
                    style.fill_color[0],
                    style.fill_color[1],
                    style.fill_color[2],
                    (style.fill_color[3] as f32 * fill_cov).round() as u8,
                ];
            }
            if stroke_cov > 0.0 && style.stroke_color[3] > 0 {
                let sc = [
                    style.stroke_color[0],
                    style.stroke_color[1],
                    style.stroke_color[2],
                    (style.stroke_color[3] as f32 * stroke_cov).round() as u8,
                ];
                px = alpha_over(px, sc);
            }
            data[idx..idx + 4].copy_from_slice(&px);
        }
    }

    RgbaFrame { width: w, height: h, data }
}

pub fn render_sticker_layer(kind: StickerKind, tint: [u8; 4], fonts: &FontBank, res_scale: f32) -> RgbaFrame {
    let base_size = (260.0 * res_scale).clamp(32.0, 1024.0);
    match kind {
        StickerKind::LivePill => {
            let mut ts = TextStyle::default();
            ts.content = "  LIVE  ".to_string();
            ts.font_size = 54.0;
            ts.bold = true;
            ts.color = [255, 255, 255, 255];
            ts.background_color = tint;
            ts.background_padding = 18.0;
            ts.background_radius = 24.0;
            ts.shadow_enabled = false;
            render_text_layer(&ts, fonts, res_scale)
        }
        StickerKind::SubscribePill => {
            let mut ts = TextStyle::default();
            ts.content = "  SUBSCRIBE  ".to_string();
            ts.font_size = 50.0;
            ts.bold = true;
            ts.color = [255, 255, 255, 255];
            ts.background_color = tint;
            ts.background_padding = 20.0;
            ts.background_radius = 28.0;
            ts.shadow_enabled = true;
            render_text_layer(&ts, fonts, res_scale)
        }
        StickerKind::SpeechBubble => {
            let mut ts = TextStyle::default();
            ts.content = "  Hello!  ".to_string();
            ts.font_size = 48.0;
            ts.bold = true;
            ts.color = [20, 20, 24, 255];
            ts.background_color = tint;
            ts.background_padding = 24.0;
            ts.background_radius = 32.0;
            ts.align = TextAlign::Center;
            ts.shadow_enabled = false;
            render_text_layer(&ts, fonts, res_scale)
        }
        _ => {
            let size = base_size.ceil() as u32;
            let mut data = vec![0u8; (size * size * 4) as usize];
            let half = size as f32 * 0.5;
            let r = half * 0.85;

            for y in 0..size {
                let ly = (y as f32 + 0.5 - half) / r;
                for x in 0..size {
                    let lx = (x as f32 + 0.5 - half) / r;
                    let col = match kind {
                        StickerKind::ArrowRight => {
                            let shaft = sd_rounded_box(lx + 0.25, ly, 0.55, 0.22, 0.08);
                            let head = sd_triangle(lx - 0.15, ly, 0.72, 0.58);
                            let d = shaft.min(head) * r;
                            if d < 0.5 {
                                [tint[0], tint[1], tint[2], ((0.5 - d).clamp(0.0, 1.0) * tint[3] as f32) as u8]
                            } else {
                                [0, 0, 0, 0]
                            }
                        }
                        StickerKind::PlayBadge => {
                            let circle_d = ((lx * lx + ly * ly).sqrt() - 0.92) * r;
                            let tri_d = sd_triangle(lx - 0.08, ly, 0.42, 0.42) * r;
                            let bg_cov = (0.5 - circle_d).clamp(0.0, 1.0);
                            let fg_cov = (0.5 - tri_d).clamp(0.0, 1.0);
                            let bg = [tint[0], tint[1], tint[2], (bg_cov * tint[3] as f32) as u8];
                            let fg = [255, 255, 255, (fg_cov * 255.0) as u8];
                            alpha_over(bg, fg)
                        }
                        StickerKind::HeartBadge => {
                            let ny = -ly + 0.15;
                            let a = lx * lx + ny * ny - 0.52;
                            let d = (a * a * a - lx * lx * ny * ny * ny * 1.1) * r;
                            let cov = (0.5 - d).clamp(0.0, 1.0);
                            [tint[0], tint[1], tint[2], (cov * tint[3] as f32) as u8]
                        }
                        StickerKind::StarBadge => {
                            let d = sd_star(lx * r, ly * r, r * 0.95, 0.44, 5.0);
                            let cov = (0.5 - d).clamp(0.0, 1.0);
                            [tint[0], tint[1], tint[2], (cov * tint[3] as f32) as u8]
                        }
                        StickerKind::Sparkle => {
                            let d = sd_star(lx * r, ly * r, r * 0.95, 0.22, 4.0);
                            let cov = (0.5 - d).clamp(0.0, 1.0);
                            [tint[0], tint[1], tint[2], (cov * tint[3] as f32) as u8]
                        }
                        StickerKind::CheckBadge => {
                            let circle_d = ((lx * lx + ly * ly).sqrt() - 0.92) * r;
                            let seg1 = sd_segment(lx, ly, -0.38, 0.02, -0.08, 0.34) - 0.11;
                            let seg2 = sd_segment(lx, ly, -0.08, 0.34, 0.44, -0.28) - 0.11;
                            let check_d = seg1.min(seg2) * r;
                            let bg = [tint[0], tint[1], tint[2], ((0.5 - circle_d).clamp(0.0, 1.0) * tint[3] as f32) as u8];
                            let fg = [255, 255, 255, ((0.5 - check_d).clamp(0.0, 1.0) * 255.0) as u8];
                            alpha_over(bg, fg)
                        }
                        StickerKind::WarningTriangle => {
                            let tri = sd_regular_polygon(lx * r, -ly * r + r * 0.12, r * 0.88, 3.0);
                            let bar = sd_rounded_box(lx, ly + 0.08, 0.09, 0.28, 0.04) * r;
                            let dot = ((lx * lx + (ly - 0.36).powi(2)).sqrt() - 0.095) * r;
                            let bg = [tint[0], tint[1], tint[2], ((0.5 - tri).clamp(0.0, 1.0) * tint[3] as f32) as u8];
                            let fg_cov = (0.5 - bar.min(dot)).clamp(0.0, 1.0);
                            let fg = [20, 20, 24, (fg_cov * 255.0) as u8];
                            alpha_over(bg, fg)
                        }
                        _ => [0, 0, 0, 0],
                    };
                    let idx = ((y * size + x) * 4) as usize;
                    data[idx..idx + 4].copy_from_slice(&col);
                }
            }
            RgbaFrame { width: size, height: size, data }
        }
    }
}

#[inline]
fn alpha_over(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    let sa = src[3] as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        return [0, 0, 0, 0];
    }
    let inv = 1.0 / out_a;
    [
        ((src[0] as f32 * sa + dst[0] as f32 * da * (1.0 - sa)) * inv).round().clamp(0.0, 255.0) as u8,
        ((src[1] as f32 * sa + dst[1] as f32 * da * (1.0 - sa)) * inv).round().clamp(0.0, 255.0) as u8,
        ((src[2] as f32 * sa + dst[2] as f32 * da * (1.0 - sa)) * inv).round().clamp(0.0, 255.0) as u8,
        (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

#[inline]
fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - (bx - r);
    let qy = py.abs() - (by - r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn sd_regular_polygon(px: f32, py: f32, r: f32, sides: f32) -> f32 {
    let angle = (-py).atan2(px);
    let sector = 2.0 * PI / sides;
    let a = ((angle + PI / 2.0).rem_euclid(sector) - sector * 0.5).abs();
    let dist = (px * px + py * py).sqrt();
    let apothem = r * (sector * 0.5).cos();
    dist * a.cos() - apothem
}

#[inline]
fn sd_star(px: f32, py: f32, r: f32, inner_ratio: f32, points: f32) -> f32 {
    let angle = (-py).atan2(px);
    let sector = 2.0 * PI / points;
    let a = ((angle + PI / 2.0).rem_euclid(sector) - sector * 0.5).abs();
    let dist = (px * px + py * py).sqrt();
    let t = (a / (sector * 0.5)).clamp(0.0, 1.0);
    let edge_r = r * (1.0 - t) + (r * inner_ratio) * t;
    dist - edge_r
}

#[inline]
fn sd_triangle(px: f32, py: f32, tip_x: f32, half_h: f32) -> f32 {
    // Right-pointing isosceles triangle from x = -tip_x*0.5 to tip_x
    let left_x = -tip_x * 0.5;
    if px < left_x {
        return left_x - px;
    }
    let frac = ((px - left_x) / (tip_x - left_x).max(1e-4)).clamp(0.0, 1.0);
    let max_y = half_h * (1.0 - frac);
    let dy = py.abs() - max_y;
    let dx = px - tip_x;
    dy.max(dx)
}

#[inline]
fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-5)).clamp(0.0, 1.0);
    ((pax - bax * h).powi(2) + (pay - bay * h).powi(2)).sqrt()
}
