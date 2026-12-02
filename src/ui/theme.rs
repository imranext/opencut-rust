use crate::model::TrackType;
use egui::{Color32, CornerRadius, Stroke, Style, Visuals};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg_app: Color32,
    pub bg_panel: Color32,
    pub bg_card: Color32,
    pub bg_elevated: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub accent_blue: Color32,
    pub accent_cyan: Color32,
    pub playhead: Color32,
    pub snap_line: Color32,
    pub bookmark: Color32,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            bg_app: Color32::from_rgb(13, 13, 15),
            bg_panel: Color32::from_rgb(20, 20, 23),
            bg_card: Color32::from_rgb(28, 28, 33),
            bg_elevated: Color32::from_rgb(38, 38, 45),
            border: Color32::from_rgb(46, 46, 54),
            text_primary: Color32::from_rgb(242, 242, 246),
            text_muted: Color32::from_rgb(152, 152, 166),
            accent_blue: Color32::from_rgb(37, 103, 236),
            accent_cyan: Color32::from_rgb(56, 189, 248),
            playhead: Color32::from_rgb(255, 255, 255),
            snap_line: Color32::from_rgb(56, 189, 248),
            bookmark: Color32::from_rgb(0, 157, 255),
        }
    }

    pub fn light() -> Self {
        Self {
            bg_app: Color32::from_rgb(242, 243, 247),
            bg_panel: Color32::from_rgb(252, 252, 254),
            bg_card: Color32::from_rgb(238, 240, 245),
            bg_elevated: Color32::from_rgb(228, 231, 239),
            border: Color32::from_rgb(208, 212, 222),
            text_primary: Color32::from_rgb(20, 22, 28),
            text_muted: Color32::from_rgb(100, 106, 122),
            accent_blue: Color32::from_rgb(37, 103, 236),
            accent_cyan: Color32::from_rgb(14, 165, 233),
            playhead: Color32::from_rgb(239, 68, 68),
            snap_line: Color32::from_rgb(14, 165, 233),
            bookmark: Color32::from_rgb(0, 157, 255),
        }
    }
}

/// Exact OpenCut Classic track clip colors from `apps/web/src/timeline/components/theme.ts`
pub fn track_clip_color(track_type: TrackType) -> Color32 {
    match track_type {
        TrackType::Video => Color32::from_rgb(52, 60, 74),
        TrackType::Text => Color32::from_rgb(93, 186, 160),    // #5DBAA0
        TrackType::Audio => Color32::from_rgb(143, 93, 186),   // #8F5DBA
        TrackType::Graphic => Color32::from_rgb(186, 93, 122), // #BA5D7A
        TrackType::Effect => Color32::from_rgb(93, 147, 186),  // #5D93BA
    }
}

pub fn apply_opencut_theme(ctx: &egui::Context, dark_mode: bool) -> Palette {
    let pal = if dark_mode { Palette::dark() } else { Palette::light() };
    let mut style = Style::default();
    let mut visuals = if dark_mode { Visuals::dark() } else { Visuals::light() };

    visuals.window_fill = pal.bg_panel;
    visuals.panel_fill = pal.bg_panel;
    visuals.faint_bg_color = pal.bg_card;
    visuals.extreme_bg_color = pal.bg_app;
    visuals.selection.bg_fill = pal.accent_blue;
    visuals.selection.stroke = Stroke::new(1.0_f32, pal.accent_cyan);

    visuals.widgets.noninteractive.bg_fill = pal.bg_panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = pal.bg_card;
    visuals.widgets.inactive.weak_bg_fill = pal.bg_card;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = pal.bg_elevated;
    visuals.widgets.hovered.weak_bg_fill = pal.bg_elevated;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.accent_cyan);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = pal.accent_blue;
    visuals.widgets.active.weak_bg_fill = pal.accent_blue;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.accent_cyan);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(6.0, 6.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    ctx.set_style(style);
    pal
}
