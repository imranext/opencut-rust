use crate::model::BlendMode;

/// Blends `src` (straight RGBA u8) over `dst` (straight RGBA u8) with `src_opacity` and `mode`.
#[inline]
pub fn blend_pixel(dst: [u8; 4], src: [u8; 4], src_opacity: f32, mode: BlendMode) -> [u8; 4] {
    let sa = (src[3] as f32 / 255.0) * src_opacity;
    if sa <= 1e-5 {
        return dst;
    }
    let da = dst[3] as f32 / 255.0;
    let sr = src[0] as f32 / 255.0;
    let sg = src[1] as f32 / 255.0;
    let sb = src[2] as f32 / 255.0;

    if da <= 1e-5 {
        return [
            (sr * 255.0).round().clamp(0.0, 255.0) as u8,
            (sg * 255.0).round().clamp(0.0, 255.0) as u8,
            (sb * 255.0).round().clamp(0.0, 255.0) as u8,
            (sa * 255.0).round().clamp(0.0, 255.0) as u8,
        ];
    }

    let dr = dst[0] as f32 / 255.0;
    let dg = dst[1] as f32 / 255.0;
    let db = dst[2] as f32 / 255.0;

    if mode == BlendMode::PlusLighter {
        let out_a = (da + sa).min(1.0);
        let r = (dr * da + sr * sa).min(1.0);
        let g = (dg * da + sg * sa).min(1.0);
        let b = (db * da + sb * sa).min(1.0);
        let inv = if out_a > 1e-5 { 1.0 / out_a } else { 0.0 };
        return [
            (r * inv * 255.0).round().clamp(0.0, 255.0) as u8,
            (g * inv * 255.0).round().clamp(0.0, 255.0) as u8,
            (b * inv * 255.0).round().clamp(0.0, 255.0) as u8,
            (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
        ];
    }

    let (br, bg, bb) = apply_blend_rgb((dr, dg, db), (sr, sg, sb), mode);

    // W3C Porter-Duff source-over with non-separable blend function B(Cb, Cs):
    // Co = (1 - as)*ab*Cb + (1 - ab)*as*Cs + as*ab*B(Cb, Cs)
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        return [0, 0, 0, 0];
    }
    let w_dst = (1.0 - sa) * da;
    let w_src = (1.0 - da) * sa;
    let w_blend = sa * da;
    let inv = 1.0 / out_a;

    let r = (w_dst * dr + w_src * sr + w_blend * br) * inv;
    let g = (w_dst * dg + w_src * sg + w_blend * bg) * inv;
    let b = (w_dst * db + w_src * sb + w_blend * bb) * inv;

    [
        (r * 255.0).round().clamp(0.0, 255.0) as u8,
        (g * 255.0).round().clamp(0.0, 255.0) as u8,
        (b * 255.0).round().clamp(0.0, 255.0) as u8,
        (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

#[inline]
fn apply_blend_rgb(b: (f32, f32, f32), s: (f32, f32, f32), mode: BlendMode) -> (f32, f32, f32) {
    match mode {
        BlendMode::Normal | BlendMode::PlusLighter => s,
        BlendMode::Darken => (b.0.min(s.0), b.1.min(s.1), b.2.min(s.2)),
        BlendMode::Multiply => (b.0 * s.0, b.1 * s.1, b.2 * s.2),
        BlendMode::ColorBurn => (color_burn(b.0, s.0), color_burn(b.1, s.1), color_burn(b.2, s.2)),
        BlendMode::Lighten => (b.0.max(s.0), b.1.max(s.1), b.2.max(s.2)),
        BlendMode::Screen => (
            1.0 - (1.0 - b.0) * (1.0 - s.0),
            1.0 - (1.0 - b.1) * (1.0 - s.1),
            1.0 - (1.0 - b.2) * (1.0 - s.2),
        ),
        BlendMode::ColorDodge => (color_dodge(b.0, s.0), color_dodge(b.1, s.1), color_dodge(b.2, s.2)),
        BlendMode::Overlay => (hard_light(s.0, b.0), hard_light(s.1, b.1), hard_light(s.2, b.2)),
        BlendMode::SoftLight => (soft_light(b.0, s.0), soft_light(b.1, s.1), soft_light(b.2, s.2)),
        BlendMode::HardLight => (hard_light(b.0, s.0), hard_light(b.1, s.1), hard_light(b.2, s.2)),
        BlendMode::Difference => ((b.0 - s.0).abs(), (b.1 - s.1).abs(), (b.2 - s.2).abs()),
        BlendMode::Exclusion => (
            b.0 + s.0 - 2.0 * b.0 * s.0,
            b.1 + s.1 - 2.0 * b.1 * s.1,
            b.2 + s.2 - 2.0 * b.2 * s.2,
        ),
        BlendMode::Hue => set_lum(set_sat(s, sat(b)), lum(b)),
        BlendMode::Saturation => set_lum(set_sat(b, sat(s)), lum(b)),
        BlendMode::Color => set_lum(s, lum(b)),
        BlendMode::Luminosity => set_lum(b, lum(s)),
    }
}

#[inline]
fn color_burn(b: f32, s: f32) -> f32 {
    if b >= 1.0 {
        1.0
    } else if s <= 0.0 {
        0.0
    } else {
        1.0 - ((1.0 - b) / s).min(1.0)
    }
}

#[inline]
fn color_dodge(b: f32, s: f32) -> f32 {
    if b <= 0.0 {
        0.0
    } else if s >= 1.0 {
        1.0
    } else {
        (b / (1.0 - s)).min(1.0)
    }
}

#[inline]
fn hard_light(b: f32, s: f32) -> f32 {
    if s <= 0.5 {
        b * (2.0 * s)
    } else {
        1.0 - (1.0 - b) * (2.0 - 2.0 * s)
    }
}

#[inline]
fn soft_light(b: f32, s: f32) -> f32 {
    if s <= 0.5 {
        b - (1.0 - 2.0 * s) * b * (1.0 - b)
    } else {
        let d = if b <= 0.25 {
            ((16.0 * b - 12.0) * b + 4.0) * b
        } else {
            b.sqrt()
        };
        b + (2.0 * s - 1.0) * (d - b)
    }
}

#[inline]
fn lum(c: (f32, f32, f32)) -> f32 {
    0.3 * c.0 + 0.59 * c.1 + 0.11 * c.2
}

#[inline]
fn sat(c: (f32, f32, f32)) -> f32 {
    c.0.max(c.1).max(c.2) - c.0.min(c.1).min(c.2)
}

#[inline]
fn clip_color(c: (f32, f32, f32)) -> (f32, f32, f32) {
    let l = lum(c);
    let n = c.0.min(c.1).min(c.2);
    let x = c.0.max(c.1).max(c.2);
    let mut r = c.0;
    let mut g = c.1;
    let mut b = c.2;
    if n < 0.0 {
        let f = l / (l - n).max(1e-5);
        r = l + (r - l) * f;
        g = l + (g - l) * f;
        b = l + (b - l) * f;
    }
    if x > 1.0 {
        let f = (1.0 - l) / (x - l).max(1e-5);
        r = l + (r - l) * f;
        g = l + (g - l) * f;
        b = l + (b - l) * f;
    }
    (r, g, b)
}

#[inline]
fn set_lum(c: (f32, f32, f32), l: f32) -> (f32, f32, f32) {
    let d = l - lum(c);
    clip_color((c.0 + d, c.1 + d, c.2 + d))
}

#[inline]
fn set_sat(c: (f32, f32, f32), s: f32) -> (f32, f32, f32) {
    let mut arr = [(0, c.0), (1, c.1), (2, c.2)];
    arr.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut out = [0.0f32; 3];
    let diff = arr[2].1 - arr[0].1;
    if diff > 1e-5 {
        out[arr[1].0] = ((arr[1].1 - arr[0].1) * s) / diff;
        out[arr[2].0] = s;
        out[arr[0].0] = 0.0;
    }
    (out[0], out[1], out[2])
}
