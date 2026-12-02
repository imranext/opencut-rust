use crate::media::video_mf::RgbaFrame;
use crate::model::{TextAlign, TextStyle};
use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use std::collections::HashMap;
use std::path::Path;

pub const FONT_FAMILIES: &[&str] = &[
    "Segoe UI",
    "Arial",
    "Impact",
    "Georgia",
    "Consolas",
    "Times New Roman",
    "Comic Sans MS",
];

pub struct FontBank {
    fonts: HashMap<(String, bool), FontArc>,
    fallback: Option<FontArc>,
}

impl Default for FontBank {
    fn default() -> Self {
        Self::new()
    }
}

impl FontBank {
    pub fn new() -> Self {
        let mut bank = Self {
            fonts: HashMap::new(),
            fallback: None,
        };
        #[cfg(windows)]
        let search_dirs: Vec<std::path::PathBuf> = {
            let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
            vec![Path::new(&windir).join("Fonts")]
        };

        #[cfg(not(windows))]
        let search_dirs: Vec<std::path::PathBuf> = vec![
            Path::new("/usr/share/fonts/truetype/dejavu").to_path_buf(),
            Path::new("/usr/share/fonts/truetype/liberation").to_path_buf(),
            Path::new("/usr/share/fonts/truetype/ubuntu").to_path_buf(),
            Path::new("/usr/share/fonts/truetype/noto").to_path_buf(),
            Path::new("/usr/share/fonts/truetype/freefont").to_path_buf(),
            Path::new("/usr/share/fonts").to_path_buf(),
        ];

        #[cfg(windows)]
        let candidates: &[(&str, bool, &[&str])] = &[
            ("Segoe UI", false, &["segoeui.ttf", "arial.ttf"]),
            ("Segoe UI", true, &["segoeuib.ttf", "arialbd.ttf", "segoeui.ttf"]),
            ("Arial", false, &["arial.ttf"]),
            ("Arial", true, &["arialbd.ttf", "arial.ttf"]),
            ("Impact", false, &["impact.ttf", "arialbd.ttf"]),
            ("Impact", true, &["impact.ttf", "arialbd.ttf"]),
            ("Georgia", false, &["georgia.ttf", "times.ttf"]),
            ("Georgia", true, &["georgiab.ttf", "georgia.ttf"]),
            ("Consolas", false, &["consola.ttf", "cour.ttf"]),
            ("Consolas", true, &["consolab.ttf", "consola.ttf"]),
            ("Times New Roman", false, &["times.ttf"]),
            ("Times New Roman", true, &["timesbd.ttf", "times.ttf"]),
            ("Comic Sans MS", false, &["comic.ttf"]),
            ("Comic Sans MS", true, &["comicbd.ttf", "comic.ttf"]),
        ];

        #[cfg(not(windows))]
        let candidates: &[(&str, bool, &[&str])] = &[
            ("Segoe UI", false, &["Ubuntu-R.ttf", "DejaVuSans.ttf", "LiberationSans-Regular.ttf", "NotoSans-Regular.ttf"]),
            ("Segoe UI", true, &["Ubuntu-B.ttf", "DejaVuSans-Bold.ttf", "LiberationSans-Bold.ttf", "NotoSans-Bold.ttf"]),
            ("Arial", false, &["LiberationSans-Regular.ttf", "DejaVuSans.ttf", "FreeSans.ttf"]),
            ("Arial", true, &["LiberationSans-Bold.ttf", "DejaVuSans-Bold.ttf", "FreeSansBold.ttf"]),
            ("Impact", false, &["DejaVuSans-Bold.ttf", "Ubuntu-B.ttf", "LiberationSans-Bold.ttf"]),
            ("Impact", true, &["DejaVuSans-Bold.ttf", "Ubuntu-B.ttf", "LiberationSans-Bold.ttf"]),
            ("Georgia", false, &["DejaVuSerif.ttf", "LiberationSerif-Regular.ttf", "FreeSerif.ttf"]),
            ("Georgia", true, &["DejaVuSerif-Bold.ttf", "LiberationSerif-Bold.ttf", "FreeSerifBold.ttf"]),
            ("Consolas", false, &["DejaVuSansMono.ttf", "UbuntuMono-R.ttf", "LiberationMono-Regular.ttf"]),
            ("Consolas", true, &["DejaVuSansMono-Bold.ttf", "UbuntuMono-B.ttf", "LiberationMono-Bold.ttf"]),
            ("Times New Roman", false, &["LiberationSerif-Regular.ttf", "DejaVuSerif.ttf"]),
            ("Times New Roman", true, &["LiberationSerif-Bold.ttf", "DejaVuSerif-Bold.ttf"]),
            ("Comic Sans MS", false, &["DejaVuSans.ttf", "Ubuntu-R.ttf"]),
            ("Comic Sans MS", true, &["DejaVuSans-Bold.ttf", "Ubuntu-B.ttf"]),
        ];

        for &(family, bold, files) in candidates {
            'found: for file in files {
                for dir in &search_dirs {
                    let p = dir.join(file);
                    if let Ok(bytes) = std::fs::read(&p) {
                        if let Ok(font) = FontArc::try_from_vec(bytes) {
                            if bank.fallback.is_none() {
                                bank.fallback = Some(font.clone());
                            }
                            bank.fonts.insert((family.to_string(), bold), font);
                            break 'found;
                        }
                    }
                }
            }
        }
        bank
    }

    pub fn get(&self, family: &str, bold: bool) -> Option<&FontArc> {
        self.fonts
            .get(&(family.to_string(), bold))
            .or_else(|| self.fonts.get(&(family.to_string(), false)))
            .or(self.fallback.as_ref())
    }
}

pub fn render_text_layer(style: &TextStyle, fonts: &FontBank, res_scale: f32) -> RgbaFrame {
    let Some(font) = fonts.get(&style.font_family, style.bold) else {
        return RgbaFrame::new_solid(64, 32, [255, 255, 255, 255]);
    };

    let px_size = (style.font_size * res_scale).clamp(8.0, 600.0);
    let scale = PxScale::from(px_size);
    let scaled = font.as_scaled(scale);
    let line_advance = (scaled.ascent() - scaled.descent() + scaled.line_gap()) * style.line_height.max(0.6);
    let letter_sp = style.letter_spacing * res_scale;
    let pad = (style.background_padding * res_scale).max(4.0) + (style.stroke_width * res_scale) + 8.0;
    let shadow_extra_x = if style.shadow_enabled { (style.shadow_offset_x * res_scale).abs() + 4.0 } else { 0.0 };
    let shadow_extra_y = if style.shadow_enabled { (style.shadow_offset_y * res_scale).abs() + 4.0 } else { 0.0 };

    let lines: Vec<&str> = if style.content.is_empty() {
        vec![" "]
    } else {
        style.content.lines().collect()
    };

    let mut line_widths = Vec::with_capacity(lines.len());
    let mut max_line_w = 10.0f32;
    for &line in &lines {
        let mut w = 0.0f32;
        let mut prev_id = None;
        for ch in line.chars() {
            let gid = font.glyph_id(ch);
            if let Some(p) = prev_id {
                w += scaled.kern(p, gid);
            }
            w += scaled.h_advance(gid) + letter_sp;
            prev_id = Some(gid);
        }
        line_widths.push(w);
        max_line_w = max_line_w.max(w);
    }

    let text_h = (lines.len() as f32 * line_advance).max(px_size);
    let img_w = ((max_line_w + pad * 2.0 + shadow_extra_x).ceil() as u32).clamp(16, 4096);
    let img_h = ((text_h + pad * 2.0 + shadow_extra_y).ceil() as u32).clamp(16, 4096);

    let mut frame = RgbaFrame {
        width: img_w,
        height: img_h,
        data: vec![0u8; (img_w * img_h * 4) as usize],
    };

    // Optional rounded background pill
    if style.background_color[3] > 0 {
        let r = (style.background_radius * res_scale).min((img_w.min(img_h) as f32) * 0.5);
        let bw = img_w as f32 * 0.5;
        let bh = img_h as f32 * 0.5;
        for y in 0..img_h {
            for x in 0..img_w {
                let qx = (x as f32 + 0.5 - bw).abs() - (bw - r - 1.0);
                let qy = (y as f32 + 0.5 - bh).abs() - (bh - r - 1.0);
                let sdf = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let idx = ((y * img_w + x) * 4) as usize;
                    frame.data[idx] = style.background_color[0];
                    frame.data[idx + 1] = style.background_color[1];
                    frame.data[idx + 2] = style.background_color[2];
                    frame.data[idx + 3] = (style.background_color[3] as f32 * cov).round() as u8;
                }
            }
        }
    }

    // Collect positioned glyphs
    let mut positioned = Vec::new();
    let ascent = scaled.ascent();
    for (line_idx, &line) in lines.iter().enumerate() {
        let lw = line_widths[line_idx];
        let start_x = match style.align {
            TextAlign::Left => pad,
            TextAlign::Center => pad + (max_line_w - lw) * 0.5,
            TextAlign::Right => pad + (max_line_w - lw),
        };
        let baseline_y = pad + ascent + line_idx as f32 * line_advance;
        let mut cursor_x = start_x;
        let mut prev_id = None;
        for ch in line.chars() {
            let gid = font.glyph_id(ch);
            if let Some(p) = prev_id {
                cursor_x += scaled.kern(p, gid);
            }
            let glyph = gid.with_scale_and_position(scale, ab_glyph::point(cursor_x, baseline_y));
            if let Some(outlined) = font.outline_glyph(glyph) {
                positioned.push(outlined);
            }
            cursor_x += scaled.h_advance(gid) + letter_sp;
            prev_id = Some(gid);
        }
    }

    // Drop shadow pass
    if style.shadow_enabled {
        let sx = (style.shadow_offset_x * res_scale).round() as i32;
        let sy = (style.shadow_offset_y * res_scale).round() as i32;
        let shadow_col = [0u8, 0, 0, 165];
        for g in &positioned {
            let bb = g.px_bounds();
            g.draw(|gx, gy, v| {
                let x = bb.min.x as i32 + gx as i32 + sx;
                let y = bb.min.y as i32 + gy as i32 + sy;
                stamp_pixel(&mut frame, x, y, shadow_col, v);
            });
        }
    }

    // Outline/stroke pass (sampled offsets)
    let stroke_r = (style.stroke_width * res_scale).round() as i32;
    if stroke_r > 0 && style.stroke_color[3] > 0 {
        let r = stroke_r.min(8);
        for oy in -r..=r {
            for ox in -r..=r {
                if ox * ox + oy * oy <= r * r && (ox != 0 || oy != 0) {
                    for g in &positioned {
                        let bb = g.px_bounds();
                        g.draw(|gx, gy, v| {
                            let x = bb.min.x as i32 + gx as i32 + ox;
                            let y = bb.min.y as i32 + gy as i32 + oy;
                            stamp_pixel(&mut frame, x, y, style.stroke_color, v);
                        });
                    }
                }
            }
        }
    }

    // Main text fill pass
    for g in &positioned {
        let bb = g.px_bounds();
        g.draw(|gx, gy, v| {
            let x = bb.min.x as i32 + gx as i32;
            let y = bb.min.y as i32 + gy as i32;
            stamp_pixel(&mut frame, x, y, style.color, v);
        });
    }

    frame
}

#[inline]
fn stamp_pixel(frame: &mut RgbaFrame, x: i32, y: i32, col: [u8; 4], coverage: f32) {
    if x < 0 || y < 0 || x >= frame.width as i32 || y >= frame.height as i32 || coverage <= 0.002 {
        return;
    }
    let idx = ((y as u32 * frame.width + x as u32) * 4) as usize;
    let sa = (col[3] as f32 / 255.0) * coverage.clamp(0.0, 1.0);
    let da = frame.data[idx + 3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        return;
    }
    let inv = 1.0 / out_a;
    for c in 0..3 {
        let s = col[c] as f32;
        let d = frame.data[idx + c] as f32;
        frame.data[idx + c] = ((s * sa + d * da * (1.0 - sa)) * inv).round().clamp(0.0, 255.0) as u8;
    }
    frame.data[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}
