use crate::time::{FrameRate, MediaTime};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasSize {
    pub width: u32,
    pub height: u32,
}

impl CanvasSize {
    pub const HD_16_9: Self = Self { width: 1920, height: 1080 };
    pub const VERTICAL_9_16: Self = Self { width: 1080, height: 1920 };
    pub const SQUARE_1_1: Self = Self { width: 1080, height: 1080 };
    pub const CLASSIC_4_3: Self = Self { width: 1440, height: 1080 };

    pub const PRESETS: &'static [(Self, &'static str)] = &[
        (Self::HD_16_9, "16:9 (1920x1080)"),
        (Self::VERTICAL_9_16, "9:16 (1080x1920)"),
        (Self::SQUARE_1_1, "1:1 (1080x1080)"),
        (Self::CLASSIC_4_3, "4:3 (1440x1080)"),
    ];
}

impl Default for CanvasSize {
    fn default() -> Self {
        Self::HD_16_9
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Background {
    Color([u8; 4]),
    Blur { intensity: f32 },
}

impl Default for Background {
    fn default() -> Self {
        Self::Color([0, 0, 0, 255])
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ProjectSettings {
    pub fps: FrameRate,
    pub canvas_size: CanvasSize,
    pub background: Background,
}

impl Default for ProjectSettings {
    fn default() -> Self {
        Self {
            fps: FrameRate::FPS_30,
            canvas_size: CanvasSize::HD_16_9,
            background: Background::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProjectMetadata {
    pub id: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Image,
    Audio,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MediaAsset {
    pub id: String,
    pub name: String,
    pub path: String,
    pub kind: MediaKind,
    pub duration: MediaTime,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub has_audio: bool,
    pub file_size: u64,
    /// If set, this asset is a built-in procedural SFX (key name) rather than an external disk file.
    #[serde(default)]
    pub builtin_sfx: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlendMode {
    Normal,
    Darken,
    Multiply,
    ColorBurn,
    Lighten,
    Screen,
    PlusLighter,
    ColorDodge,
    Overlay,
    SoftLight,
    HardLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl BlendMode {
    pub const ALL: &'static [Self] = &[
        Self::Normal,
        Self::Darken,
        Self::Multiply,
        Self::ColorBurn,
        Self::Lighten,
        Self::Screen,
        Self::PlusLighter,
        Self::ColorDodge,
        Self::Overlay,
        Self::SoftLight,
        Self::HardLight,
        Self::Difference,
        Self::Exclusion,
        Self::Hue,
        Self::Saturation,
        Self::Color,
        Self::Luminosity,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Darken => "Darken",
            Self::Multiply => "Multiply",
            Self::ColorBurn => "Color Burn",
            Self::Lighten => "Lighten",
            Self::Screen => "Screen",
            Self::PlusLighter => "Add (Plus Lighter)",
            Self::ColorDodge => "Color Dodge",
            Self::Overlay => "Overlay",
            Self::SoftLight => "Soft Light",
            Self::HardLight => "Hard Light",
            Self::Difference => "Difference",
            Self::Exclusion => "Exclusion",
            Self::Hue => "Hue",
            Self::Saturation => "Saturation",
            Self::Color => "Color",
            Self::Luminosity => "Luminosity",
        }
    }
}

impl Default for BlendMode {
    fn default() -> Self {
        Self::Normal
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Transform2D {
    /// Offset from canvas center in canvas pixels
    pub x: f32,
    pub y: f32,
    /// Scale factor (1.0 = fit/100%)
    pub scale_x: f32,
    pub scale_y: f32,
    pub uniform_scale: bool,
    /// Rotation in degrees
    pub rotation: f32,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Default for Transform2D {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            uniform_scale: true,
            rotation: 0.0,
            flip_x: false,
            flip_y: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EffectType {
    GaussianBlur,
    ColorAdjust,
    Vignette,
    Grayscale,
    Sepia,
    Invert,
    Pixelate,
    Sharpen,
    ChromaticAberration,
}

impl EffectType {
    pub const ALL: &'static [Self] = &[
        Self::GaussianBlur,
        Self::ColorAdjust,
        Self::Vignette,
        Self::Grayscale,
        Self::Sepia,
        Self::Invert,
        Self::Pixelate,
        Self::Sharpen,
        Self::ChromaticAberration,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::GaussianBlur => "Gaussian Blur",
            Self::ColorAdjust => "Color Adjustment",
            Self::Vignette => "Vignette",
            Self::Grayscale => "Grayscale",
            Self::Sepia => "Sepia",
            Self::Invert => "Invert",
            Self::Pixelate => "Pixelate",
            Self::Sharpen => "Sharpen",
            Self::ChromaticAberration => "Chromatic Aberration",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::GaussianBlur => "Smooth gaussian defocus blur",
            Self::ColorAdjust => "Brightness, contrast, saturation & hue",
            Self::Vignette => "Darken or lighten edges",
            Self::Grayscale => "Desaturate to monochrome",
            Self::Sepia => "Warm vintage film tone",
            Self::Invert => "Invert RGB color channels",
            Self::Pixelate => "Retro mosaic pixelation",
            Self::Sharpen => "Enhance edge clarity",
            Self::ChromaticAberration => "RGB lens color fringing",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Effect {
    pub id: String,
    pub kind: EffectType,
    pub enabled: bool,
    /// Primary intensity (0..100 for blur/vignette/etc.)
    pub intensity: f32,
    /// For ColorAdjust: brightness (-100..100)
    pub brightness: f32,
    /// For ColorAdjust: contrast (-100..100)
    pub contrast: f32,
    /// For ColorAdjust: saturation (-100..100)
    pub saturation: f32,
    /// For ColorAdjust: hue shift (-180..180)
    pub hue: f32,
}

impl Effect {
    pub fn new(kind: EffectType) -> Self {
        let intensity = match kind {
            EffectType::GaussianBlur => 15.0,
            EffectType::ColorAdjust => 100.0,
            EffectType::Vignette => 45.0,
            EffectType::Grayscale => 100.0,
            EffectType::Sepia => 80.0,
            EffectType::Invert => 100.0,
            EffectType::Pixelate => 20.0,
            EffectType::Sharpen => 35.0,
            EffectType::ChromaticAberration => 15.0,
        };
        Self {
            id: new_id(),
            kind,
            enabled: true,
            intensity,
            brightness: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            hue: 0.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskShape {
    Rectangle,
    Ellipse,
    Split,
    CinematicBars,
    Diamond,
    Star,
    Heart,
}

impl MaskShape {
    pub const ALL: &'static [Self] = &[
        Self::Rectangle,
        Self::Ellipse,
        Self::Split,
        Self::CinematicBars,
        Self::Diamond,
        Self::Star,
        Self::Heart,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rectangle => "Rectangle",
            Self::Ellipse => "Circle / Ellipse",
            Self::Split => "Split",
            Self::CinematicBars => "Cinematic Bars",
            Self::Diamond => "Diamond",
            Self::Star => "Star",
            Self::Heart => "Heart",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Mask {
    pub id: String,
    pub shape: MaskShape,
    pub enabled: bool,
    pub inverted: bool,
    /// Normalized center (-0.5..0.5 relative to layer center)
    pub center_x: f32,
    pub center_y: f32,
    /// Normalized size (0.05..2.0 relative to canvas)
    pub width: f32,
    pub height: f32,
    pub rotation: f32,
    pub corner_radius: f32,
    /// Softness feathering in pixels (0..150)
    pub feather: f32,
}

impl Mask {
    pub fn new(shape: MaskShape) -> Self {
        let (width, height) = match shape {
            MaskShape::CinematicBars => (1.0, 0.72),
            MaskShape::Split => (0.5, 1.0),
            _ => (0.6, 0.6),
        };
        Self {
            id: new_id(),
            shape,
            enabled: true,
            inverted: false,
            center_x: 0.0,
            center_y: 0.0,
            width,
            height,
            rotation: 0.0,
            corner_radius: 0.0,
            feather: 8.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub content: String,
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub color: [u8; 4],
    pub background_color: [u8; 4],
    pub background_padding: f32,
    pub background_radius: f32,
    pub stroke_color: [u8; 4],
    pub stroke_width: f32,
    pub shadow_enabled: bool,
    pub shadow_offset_x: f32,
    pub shadow_offset_y: f32,
    pub align: TextAlign,
    pub line_height: f32,
    pub letter_spacing: f32,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            content: "Default text".to_string(),
            font_family: "Segoe UI".to_string(),
            font_size: 72.0,
            bold: true,
            color: [255, 255, 255, 255],
            background_color: [0, 0, 0, 0],
            background_padding: 16.0,
            background_radius: 12.0,
            stroke_color: [0, 0, 0, 255],
            stroke_width: 0.0,
            shadow_enabled: true,
            shadow_offset_x: 3.0,
            shadow_offset_y: 3.0,
            align: TextAlign::Center,
            line_height: 1.2,
            letter_spacing: 0.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphicShape {
    Rectangle,
    Ellipse,
    Polygon,
    Star,
}

impl GraphicShape {
    pub const ALL: &'static [Self] = &[
        Self::Rectangle,
        Self::Ellipse,
        Self::Polygon,
        Self::Star,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rectangle => "Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Polygon => "Polygon",
            Self::Star => "Star",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GraphicStyle {
    pub shape: GraphicShape,
    pub width: f32,
    pub height: f32,
    pub fill_color: [u8; 4],
    pub stroke_color: [u8; 4],
    pub stroke_width: f32,
    pub corner_radius: f32,
    pub sides: u32,
    pub inner_radius_ratio: f32,
}

impl GraphicStyle {
    pub fn new(shape: GraphicShape) -> Self {
        let fill_color = match shape {
            GraphicShape::Rectangle => [56, 189, 248, 255],
            GraphicShape::Ellipse => [186, 93, 122, 255],
            GraphicShape::Polygon => [93, 186, 160, 255],
            GraphicShape::Star => [250, 204, 21, 255],
        };
        Self {
            shape,
            width: 360.0,
            height: 360.0,
            fill_color,
            stroke_color: [255, 255, 255, 255],
            stroke_width: 0.0,
            corner_radius: 16.0,
            sides: 6,
            inner_radius_ratio: 0.45,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum StickerKind {
    ArrowRight,
    PlayBadge,
    HeartBadge,
    StarBadge,
    CheckBadge,
    LivePill,
    SubscribePill,
    Sparkle,
    WarningTriangle,
    SpeechBubble,
}

impl StickerKind {
    pub const ALL: &'static [Self] = &[
        Self::ArrowRight,
        Self::PlayBadge,
        Self::HeartBadge,
        Self::StarBadge,
        Self::CheckBadge,
        Self::LivePill,
        Self::SubscribePill,
        Self::Sparkle,
        Self::WarningTriangle,
        Self::SpeechBubble,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ArrowRight => "Arrow",
            Self::PlayBadge => "Play Button",
            Self::HeartBadge => "Heart",
            Self::StarBadge => "Gold Star",
            Self::CheckBadge => "Verified Check",
            Self::LivePill => "LIVE Badge",
            Self::SubscribePill => "Subscribe",
            Self::Sparkle => "Sparkle",
            Self::WarningTriangle => "Alert",
            Self::SpeechBubble => "Speech Bubble",
        }
    }

    pub fn primary_color(self) -> [u8; 4] {
        match self {
            Self::ArrowRight => [56, 189, 248, 255],
            Self::PlayBadge => [239, 68, 68, 255],
            Self::HeartBadge => [244, 63, 94, 255],
            Self::StarBadge => [250, 204, 21, 255],
            Self::CheckBadge => [34, 197, 94, 255],
            Self::LivePill => [220, 38, 38, 255],
            Self::SubscribePill => [239, 68, 68, 255],
            Self::Sparkle => [253, 224, 71, 255],
            Self::WarningTriangle => [245, 158, 11, 255],
            Self::SpeechBubble => [255, 255, 255, 255],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    pub const LINEAR: Self = Self { x1: 0.0, y1: 0.0, x2: 1.0, y2: 1.0 };
    pub const EASE_IN: Self = Self { x1: 0.42, y1: 0.0, x2: 1.0, y2: 1.0 };
    pub const EASE_OUT: Self = Self { x1: 0.0, y1: 0.0, x2: 0.58, y2: 1.0 };
    pub const EASE_IN_OUT: Self = Self { x1: 0.42, y1: 0.0, x2: 0.58, y2: 1.0 };
    pub const OVERSHOOT: Self = Self { x1: 0.34, y1: 1.56, x2: 0.64, y2: 1.0 };

    pub const PRESETS: &'static [(Self, &'static str)] = &[
        (Self::LINEAR, "Linear"),
        (Self::EASE_IN, "Ease In"),
        (Self::EASE_OUT, "Ease Out"),
        (Self::EASE_IN_OUT, "Ease In-Out"),
        (Self::OVERSHOOT, "Overshoot"),
    ];

    pub fn evaluate(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        if (self.x1 - self.y1).abs() < 1e-4 && (self.x2 - self.y2).abs() < 1e-4 {
            return t;
        }
        // Solve x(u) = t using Newton-Raphson with bisection fallback
        let mut u = t;
        for _ in 0..8 {
            let x = sample_bezier(u, self.x1, self.x2) - t;
            if x.abs() < 1e-5 {
                break;
            }
            let dx = sample_bezier_derivative(u, self.x1, self.x2);
            if dx.abs() < 1e-5 {
                break;
            }
            u = (u - x / dx).clamp(0.0, 1.0);
        }
        sample_bezier(u, self.y1, self.y2)
    }
}

fn sample_bezier(u: f32, p1: f32, p2: f32) -> f32 {
    let inv = 1.0 - u;
    3.0 * inv * inv * u * p1 + 3.0 * inv * u * u * p2 + u * u * u
}

fn sample_bezier_derivative(u: f32, p1: f32, p2: f32) -> f32 {
    let inv = 1.0 - u;
    3.0 * inv * inv * p1 + 6.0 * inv * u * (p2 - p1) + 3.0 * u * u * (1.0 - p2)
}

impl Default for CubicBezier {
    fn default() -> Self {
        Self::EASE_IN_OUT
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AnimProperty {
    PositionX,
    PositionY,
    ScaleX,
    ScaleY,
    Rotation,
    Opacity,
    Volume,
}

impl AnimProperty {
    pub const ALL: &'static [Self] = &[
        Self::PositionX,
        Self::PositionY,
        Self::ScaleX,
        Self::ScaleY,
        Self::Rotation,
        Self::Opacity,
        Self::Volume,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::PositionX => "Position X",
            Self::PositionY => "Position Y",
            Self::ScaleX => "Scale X",
            Self::ScaleY => "Scale Y",
            Self::Rotation => "Rotation",
            Self::Opacity => "Opacity",
            Self::Volume => "Volume",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Keyframe {
    /// Time offset relative to element's start_time (in seconds)
    pub local_time_sec: f64,
    pub value: f32,
    pub easing: CubicBezier,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ElementAnimations {
    pub channels: BTreeMap<AnimProperty, Vec<Keyframe>>,
}

impl ElementAnimations {
    pub fn evaluate(&self, prop: AnimProperty, local_time_sec: f64, fallback: f32) -> f32 {
        let Some(kfs) = self.channels.get(&prop) else {
            return fallback;
        };
        if kfs.is_empty() {
            return fallback;
        }
        if kfs.len() == 1 || local_time_sec <= kfs[0].local_time_sec {
            return kfs[0].value;
        }
        let last = &kfs[kfs.len() - 1];
        if local_time_sec >= last.local_time_sec {
            return last.value;
        }
        for pair in kfs.windows(2) {
            let a = &pair[0];
            let b = &pair[1];
            if local_time_sec >= a.local_time_sec && local_time_sec <= b.local_time_sec {
                let span = (b.local_time_sec - a.local_time_sec).max(1e-6);
                let t = ((local_time_sec - a.local_time_sec) / span) as f32;
                let eased = a.easing.evaluate(t);
                return a.value + (b.value - a.value) * eased;
            }
        }
        fallback
    }

    pub fn has_keyframe_near(&self, prop: AnimProperty, local_time_sec: f64) -> bool {
        self.channels.get(&prop).is_some_and(|kfs| {
            kfs.iter().any(|k| (k.local_time_sec - local_time_sec).abs() < 0.025)
        })
    }

    pub fn toggle_keyframe(&mut self, prop: AnimProperty, local_time_sec: f64, value: f32) {
        let kfs = self.channels.entry(prop).or_default();
        if let Some(idx) = kfs.iter().position(|k| (k.local_time_sec - local_time_sec).abs() < 0.025) {
            kfs.remove(idx);
            if kfs.is_empty() {
                self.channels.remove(&prop);
            }
        } else {
            kfs.push(Keyframe {
                local_time_sec: local_time_sec.max(0.0),
                value,
                easing: CubicBezier::EASE_IN_OUT,
            });
            kfs.sort_by(|a, b| a.local_time_sec.total_cmp(&b.local_time_sec));
        }
    }

    pub fn set_keyframe(&mut self, prop: AnimProperty, local_time_sec: f64, value: f32, easing: CubicBezier) {
        let kfs = self.channels.entry(prop).or_default();
        if let Some(existing) = kfs.iter_mut().find(|k| (k.local_time_sec - local_time_sec).abs() < 0.025) {
            existing.value = value;
            existing.easing = easing;
        } else {
            kfs.push(Keyframe {
                local_time_sec: local_time_sec.max(0.0),
                value,
                easing,
            });
            kfs.sort_by(|a, b| a.local_time_sec.total_cmp(&b.local_time_sec));
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum ElementKind {
    Video {
        media_id: String,
        source_audio_enabled: bool,
        volume: f32,
        speed: f32,
    },
    Image {
        media_id: String,
    },
    Audio {
        media_id: String,
        volume: f32,
        speed: f32,
        muted: bool,
        fade_in_sec: f32,
        fade_out_sec: f32,
    },
    Text(TextStyle),
    Graphic(GraphicStyle),
    Sticker {
        kind: StickerKind,
        tint: [u8; 4],
    },
    EffectLayer(Effect),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransitionType {
    CrossDissolve,
    DipToBlack,
    DipToWhite,
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    ZoomIn,
    ZoomOut,
    CircleIris,
    Spin,
    BlurDissolve,
}

impl TransitionType {
    pub const ALL: &'static [Self] = &[
        Self::CrossDissolve,
        Self::DipToBlack,
        Self::DipToWhite,
        Self::WipeLeft,
        Self::WipeRight,
        Self::WipeUp,
        Self::WipeDown,
        Self::SlideLeft,
        Self::SlideRight,
        Self::SlideUp,
        Self::SlideDown,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::CircleIris,
        Self::Spin,
        Self::BlurDissolve,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CrossDissolve => "Cross Dissolve",
            Self::DipToBlack => "Dip to Black",
            Self::DipToWhite => "Dip to White",
            Self::WipeLeft => "Wipe Left",
            Self::WipeRight => "Wipe Right",
            Self::WipeUp => "Wipe Up",
            Self::WipeDown => "Wipe Down",
            Self::SlideLeft => "Slide Left",
            Self::SlideRight => "Slide Right",
            Self::SlideUp => "Slide Up",
            Self::SlideDown => "Slide Down",
            Self::ZoomIn => "Zoom In",
            Self::ZoomOut => "Zoom Out",
            Self::CircleIris => "Circle Iris",
            Self::Spin => "Spin",
            Self::BlurDissolve => "Blur Dissolve",
        }
    }

    pub fn category(self) -> &'static str {
        match self {
            Self::CrossDissolve | Self::DipToBlack | Self::DipToWhite | Self::BlurDissolve => "Dissolve",
            Self::WipeLeft | Self::WipeRight | Self::WipeUp | Self::WipeDown | Self::CircleIris => "Wipe & Iris",
            Self::SlideLeft | Self::SlideRight | Self::SlideUp | Self::SlideDown => "Slide",
            Self::ZoomIn | Self::ZoomOut | Self::Spin => "Zoom & Spin",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct ClipTransition {
    pub kind: TransitionType,
    pub duration_sec: f64,
}

impl ClipTransition {
    pub fn new(kind: TransitionType, duration_sec: f64) -> Self {
        Self {
            kind,
            duration_sec: duration_sec.clamp(0.05, 5.0),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TimelineElement {
    pub id: String,
    pub name: String,
    pub start_time: MediaTime,
    pub duration: MediaTime,
    pub trim_start: MediaTime,
    pub trim_end: MediaTime,
    pub source_duration: Option<MediaTime>,
    pub hidden: bool,
    pub transform: Transform2D,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub effects: Vec<Effect>,
    pub masks: Vec<Mask>,
    pub animations: ElementAnimations,
    #[serde(default)]
    pub transition_in: Option<ClipTransition>,
    #[serde(default)]
    pub transition_out: Option<ClipTransition>,
    pub kind: ElementKind,
}

impl TimelineElement {
    pub fn end_time(&self) -> MediaTime {
        self.start_time + self.duration
    }

    pub fn contains_time(&self, time: MediaTime) -> bool {
        time >= self.start_time && time < self.end_time()
    }

    pub fn track_type(&self) -> TrackType {
        match &self.kind {
            ElementKind::Video { .. } | ElementKind::Image { .. } => TrackType::Video,
            ElementKind::Audio { .. } => TrackType::Audio,
            ElementKind::Text(_) => TrackType::Text,
            ElementKind::Graphic(_) | ElementKind::Sticker { .. } => TrackType::Graphic,
            ElementKind::EffectLayer(_) => TrackType::Effect,
        }
    }

    pub fn is_visual(&self) -> bool {
        !matches!(self.kind, ElementKind::Audio { .. } | ElementKind::EffectLayer(_))
    }

    pub fn is_maskable(&self) -> bool {
        matches!(
            self.kind,
            ElementKind::Video { .. } | ElementKind::Image { .. } | ElementKind::Graphic(_)
        )
    }

    pub fn can_be_hidden(&self) -> bool {
        !matches!(self.kind, ElementKind::Audio { .. } | ElementKind::EffectLayer(_))
    }

    pub fn media_id(&self) -> Option<&str> {
        match &self.kind {
            ElementKind::Video { media_id, .. }
            | ElementKind::Image { media_id }
            | ElementKind::Audio { media_id, .. } => Some(media_id.as_str()),
            _ => None,
        }
    }

    pub fn has_audio_capability(&self) -> bool {
        matches!(self.kind, ElementKind::Audio { .. } | ElementKind::Video { .. })
    }

    pub fn is_muted(&self) -> bool {
        match &self.kind {
            ElementKind::Audio { muted, .. } => *muted,
            ElementKind::Video { source_audio_enabled, volume, .. } => {
                !*source_audio_enabled || *volume <= 1e-4
            }
            _ => false,
        }
    }

    pub fn toggle_muted(&mut self) {
        match &mut self.kind {
            ElementKind::Audio { muted, .. } => *muted = !*muted,
            ElementKind::Video { source_audio_enabled, .. } => {
                *source_audio_enabled = !*source_audio_enabled;
            }
            _ => {}
        }
    }

    pub fn playback_speed(&self) -> f64 {
        match &self.kind {
            ElementKind::Video { speed, .. } | ElementKind::Audio { speed, .. } => {
                (*speed).clamp(0.1, 8.0) as f64
            }
            _ => 1.0,
        }
    }

    /// Sets the base property AND if that channel is already keyframed, inserts/updates the keyframe at `local_t`!
    pub fn set_animated_or_base(&mut self, prop: AnimProperty, local_t: f64, val: f32) {
        match prop {
            AnimProperty::PositionX => self.transform.x = val,
            AnimProperty::PositionY => self.transform.y = val,
            AnimProperty::ScaleX => self.transform.scale_x = val.max(0.01),
            AnimProperty::ScaleY => self.transform.scale_y = val.max(0.01),
            AnimProperty::Rotation => self.transform.rotation = val,
            AnimProperty::Opacity => self.opacity = val.clamp(0.0, 1.0),
            AnimProperty::Volume => match &mut self.kind {
                ElementKind::Audio { volume, .. } | ElementKind::Video { volume, .. } => {
                    *volume = val.clamp(0.0, 2.0);
                }
                _ => {}
            },
        }
        if self.animations.channels.contains_key(&prop) {
            self.animations
                .set_keyframe(prop, local_t.max(0.0), val, CubicBezier::EASE_IN_OUT);
        }
    }

    pub fn evaluated_transform(&self, timeline_time: MediaTime) -> Transform2D {
        let local = (timeline_time - self.start_time).to_seconds().max(0.0);
        Transform2D {
            x: self.animations.evaluate(AnimProperty::PositionX, local, self.transform.x),
            y: self.animations.evaluate(AnimProperty::PositionY, local, self.transform.y),
            scale_x: self.animations.evaluate(AnimProperty::ScaleX, local, self.transform.scale_x).max(0.01),
            scale_y: self.animations.evaluate(AnimProperty::ScaleY, local, self.transform.scale_y).max(0.01),
            uniform_scale: self.transform.uniform_scale,
            rotation: self.animations.evaluate(AnimProperty::Rotation, local, self.transform.rotation),
            flip_x: self.transform.flip_x,
            flip_y: self.transform.flip_y,
        }
    }

    pub fn evaluated_opacity(&self, timeline_time: MediaTime) -> f32 {
        let local = (timeline_time - self.start_time).to_seconds().max(0.0);
        self.animations
            .evaluate(AnimProperty::Opacity, local, self.opacity)
            .clamp(0.0, 1.0)
    }

    pub fn evaluated_volume(&self, timeline_time: MediaTime) -> f32 {
        let base = match &self.kind {
            ElementKind::Audio { volume, muted, fade_in_sec, fade_out_sec, .. } => {
                if *muted {
                    return 0.0;
                }
                let local = (timeline_time - self.start_time).to_seconds().max(0.0) as f32;
                let dur = self.duration.to_seconds().max(0.001) as f32;
                let mut env = 1.0f32;
                if *fade_in_sec > 0.001 && local < *fade_in_sec {
                    env *= (local / *fade_in_sec).clamp(0.0, 1.0);
                }
                if *fade_out_sec > 0.001 && (dur - local) < *fade_out_sec {
                    env *= ((dur - local) / *fade_out_sec).clamp(0.0, 1.0);
                }
                *volume * env
            }
            ElementKind::Video { source_audio_enabled, volume, .. } => {
                if *source_audio_enabled { *volume } else { 0.0 }
            }
            _ => 0.0,
        };
        let local = (timeline_time - self.start_time).to_seconds().max(0.0);
        self.animations
            .evaluate(AnimProperty::Volume, local, base)
            .clamp(0.0, 2.0)
    }

    pub fn new_default(name: impl Into<String>, start_time: MediaTime, duration: MediaTime, kind: ElementKind) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            start_time,
            duration,
            trim_start: MediaTime::ZERO,
            trim_end: MediaTime::ZERO,
            source_duration: None,
            hidden: false,
            transform: Transform2D::default(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            effects: Vec::new(),
            masks: Vec::new(),
            animations: ElementAnimations::default(),
            transition_in: None,
            transition_out: None,
            kind,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrackType {
    Video,
    Text,
    Graphic,
    Effect,
    Audio,
}

impl TrackType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Video => "Video",
            Self::Text => "Text",
            Self::Graphic => "Graphic",
            Self::Effect => "Effect",
            Self::Audio => "Audio",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub track_type: TrackType,
    pub is_main: bool,
    pub muted: bool,
    pub hidden: bool,
    pub elements: Vec<TimelineElement>,
}

impl Track {
    pub fn new(name: impl Into<String>, track_type: TrackType, is_main: bool) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            track_type,
            is_main,
            muted: false,
            hidden: false,
            elements: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub time: MediaTime,
    pub note: String,
    pub color: [u8; 4],
    #[serde(default)]
    pub duration: MediaTime,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Scene {
    pub id: String,
    pub name: String,
    pub is_main: bool,
    /// Visual overlay tracks (rendered from bottom to top; index 0 is topmost in UI, rendered last)
    pub tracks: Vec<Track>,
    pub bookmarks: Vec<Bookmark>,
}

impl Scene {
    pub fn new(name: impl Into<String>, is_main: bool) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            is_main,
            tracks: vec![
                Track::new("Text 1", TrackType::Text, false),
                Track::new("Main Video", TrackType::Video, true),
                Track::new("Audio 1", TrackType::Audio, false),
            ],
            bookmarks: Vec::new(),
        }
    }

    pub fn total_duration(&self) -> MediaTime {
        self.tracks
            .iter()
            .flat_map(|t| t.elements.iter())
            .map(|e| e.end_time())
            .max()
            .unwrap_or(MediaTime::ZERO)
    }

    pub fn find_element(&self, element_id: &str) -> Option<(&Track, &TimelineElement)> {
        for track in &self.tracks {
            if let Some(el) = track.elements.iter().find(|e| e.id == element_id) {
                return Some((track, el));
            }
        }
        None
    }

    pub fn find_element_mut(&mut self, element_id: &str) -> Option<&mut TimelineElement> {
        for track in &mut self.tracks {
            if let Some(el) = track.elements.iter_mut().find(|e| e.id == element_id) {
                return Some(el);
            }
        }
        None
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Project {
    pub version: u32,
    pub metadata: ProjectMetadata,
    pub settings: ProjectSettings,
    pub scenes: Vec<Scene>,
    pub current_scene_id: String,
    pub media_assets: Vec<MediaAsset>,
}

impl Project {
    pub fn new(name: impl Into<String>) -> Self {
        let main_scene = Scene::new("Main Scene", true);
        let current_scene_id = main_scene.id.clone();
        let now = Utc::now();
        Self {
            version: 1,
            metadata: ProjectMetadata {
                id: new_id(),
                name: name.into(),
                created_at: now,
                updated_at: now,
            },
            settings: ProjectSettings::default(),
            scenes: vec![main_scene],
            current_scene_id,
            media_assets: Vec::new(),
        }
    }

    pub fn active_scene(&self) -> &Scene {
        self.scenes
            .iter()
            .find(|s| s.id == self.current_scene_id)
            .unwrap_or(&self.scenes[0])
    }

    pub fn active_scene_mut(&mut self) -> &mut Scene {
        let id = self.current_scene_id.clone();
        if let Some(idx) = self.scenes.iter().position(|s| s.id == id) {
            &mut self.scenes[idx]
        } else {
            &mut self.scenes[0]
        }
    }

    pub fn save_to_path(&self, path: &std::path::Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn load_from_path(path: &std::path::Path) -> Result<Self, String> {
        let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&json).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframe_interpolation_works() {
        let mut anim = ElementAnimations::default();
        anim.set_keyframe(AnimProperty::Opacity, 0.0, 0.0, CubicBezier::LINEAR);
        anim.set_keyframe(AnimProperty::Opacity, 2.0, 1.0, CubicBezier::LINEAR);

        assert!((anim.evaluate(AnimProperty::Opacity, 0.0, 1.0) - 0.0).abs() < 1e-4);
        assert!((anim.evaluate(AnimProperty::Opacity, 1.0, 1.0) - 0.5).abs() < 1e-4);
        assert!((anim.evaluate(AnimProperty::Opacity, 2.0, 1.0) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn auto_keyframing_updates_animated_property() {
        let mut el = TimelineElement::new_default(
            "Clip",
            MediaTime::ZERO,
            MediaTime::from_seconds(4.0),
            ElementKind::Text(TextStyle::default()),
        );
        el.animations.set_keyframe(AnimProperty::Opacity, 0.0, 0.0, CubicBezier::LINEAR);
        el.animations.set_keyframe(AnimProperty::Opacity, 4.0, 1.0, CubicBezier::LINEAR);

        // Editing opacity at t=2.0s should update/insert a keyframe so evaluation returns 0.85!
        el.set_animated_or_base(AnimProperty::Opacity, 2.0, 0.85);
        assert!((el.evaluated_opacity(MediaTime::from_seconds(2.0)) - 0.85).abs() < 1e-4);
    }
}
