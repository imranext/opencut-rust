use crate::compositor::render_scene_frame;
use crate::compositor::text::FontBank;
use crate::export::{ExportFormat, ExportJob, ExportQuality};
use crate::media::MediaStore;
use crate::media::audio::{AudioPlaybackEngine, mix_scene_audio};
use crate::media::video_mf::RgbaFrame;
use crate::model::*;
use crate::time::MediaTime;
use crate::timeline_ops::*;
use egui::{ColorImage, Pos2, TextureHandle, TextureOptions};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetsTab {
    Media,
    Sounds,
    Text,
    Stickers,
    Effects,
    Transitions,
    Captions,
    Settings,
}

impl AssetsTab {
    pub const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Media, "Media", "Media"),
        (Self::Sounds, "Audio", "Sounds"),
        (Self::Text, "Text", "Text"),
        (Self::Stickers, "Shapes", "Stickers & Shapes"),
        (Self::Effects, "FX", "Effects"),
        (Self::Transitions, "Trans", "Transitions"),
        (Self::Captions, "CC", "Captions"),
        (Self::Settings, "Canvas", "Settings"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaSortKey {
    Name,
    Type,
    Duration,
    Size,
}

impl MediaSortKey {
    pub const ALL: &'static [(Self, &'static str)] = &[
        (Self::Name, "Name"),
        (Self::Type, "Type"),
        (Self::Duration, "Duration"),
        (Self::Size, "File size"),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Type => "Type",
            Self::Duration => "Duration",
            Self::Size => "File size",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionApplyMode {
    Intro,
    Outro,
    Both,
    BetweenClips,
}

impl TransitionApplyMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Intro => "In",
            Self::Outro => "Out",
            Self::Both => "Both",
            Self::BetweenClips => "Cut A->B",
        }
    }

    pub fn tooltip(self) -> &'static str {
        match self {
            Self::Intro => "Apply transition to the start (Intro) of selected clip(s)",
            Self::Outro => "Apply transition to the end (Outro) of selected clip(s)",
            Self::Both => "Apply transition to both Intro and Outro of selected clip(s)",
            Self::BetweenClips => "Apply cross-clip transition across two adjacent clips on the same track",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertiesTab {
    Basic,
    Effects,
    Masks,
    Animation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewQuality {
    Fast,     // max 480p
    Balanced, // max 720p
    Full,     // full project resolution
}

impl PreviewQuality {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fast => "Draft (480p)",
            Self::Balanced => "Balanced (720p)",
            Self::Full => "Full Res",
        }
    }

    pub fn max_height(self) -> u32 {
        match self {
            Self::Fast => 480,
            Self::Balanced => 720,
            Self::Full => 2160,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineDragKind {
    Move,
    TrimLeft,
    TrimRight,
}

#[derive(Clone, Debug)]
pub struct TimelineDragState {
    pub element_id: String,
    pub track_idx: usize,
    pub kind: TimelineDragKind,
    pub initial_start: MediaTime,
    pub initial_duration: MediaTime,
    pub initial_trim_start: MediaTime,
    pub initial_animations: ElementAnimations,
    /// Offsets of all other selected elements when group-dragging
    pub group_initial_starts: Vec<(String, MediaTime)>,
    pub pointer_start_x: f32,
    pub snap_guide: Option<MediaTime>,
    pub pushed_history: bool,
}

#[derive(Clone, Debug)]
pub struct KeyframeDragState {
    pub element_id: String,
    pub prop: AnimProperty,
    pub kf_index: usize,
    pub initial_local_sec: f64,
    pub pointer_start_x: f32,
    pub pushed_history: bool,
}

#[derive(Clone, Debug)]
pub struct BookmarkDragState {
    pub bookmark_idx: usize,
    pub initial_time: MediaTime,
    pub pointer_start_x: f32,
    pub pushed_history: bool,
}

#[derive(Clone, Debug)]
pub enum TimelineContextTarget {
    Clip { element_id: String },
    Track { track_idx: usize },
    Bookmark { bookmark_idx: usize },
}

#[derive(Clone, Debug)]
pub struct PreviewDragState {
    pub element_id: String,
    pub mode: PreviewDragMode,
    pub start_x: f32,
    pub start_y: f32,
    pub center_screen: Pos2,
    pub orig_transform: Transform2D,
    pub pushed_history: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewDragMode {
    Move,
    ScaleCorner(i8, i8),
    Rotate,
}

pub struct OpenCutApp {
    pub project: Project,
    pub project_path: Option<PathBuf>,
    pub media: MediaStore,
    pub fonts: FontBank,
    pub audio_engine: AudioPlaybackEngine,
    pub history: HistoryManager,

    // Playback state
    pub playhead: MediaTime,
    pub is_playing: bool,
    pub last_tick: Instant,

    // Selection & clipboard
    pub selected_ids: HashSet<String>,
    pub clipboard: Vec<TimelineElement>,

    // UI State
    pub dark_mode: bool,
    pub assets_tab: AssetsTab,
    pub properties_tab: PropertiesTab,
    pub media_grid_view: bool,
    pub media_search: String,
    pub media_sort_by: MediaSortKey,
    pub media_sort_asc: bool,
    pub highlight_media_id: Option<(String, Instant)>,
    pub transition_duration_sec: f64,
    pub transition_apply_mode: TransitionApplyMode,
    pub selected_anim_prop: AnimProperty,

    // Timeline State
    pub pixels_per_second: f32,
    pub snapping_enabled: bool,
    pub ripple_editing: bool,
    pub timeline_drag: Option<TimelineDragState>,
    pub keyframe_drag: Option<KeyframeDragState>,
    pub bookmark_drag: Option<BookmarkDragState>,
    pub marquee_select: Option<(Pos2, Pos2)>,
    pub scrubbing_playhead: bool,
    pub expanded_element_ids: HashSet<String>,
    pub timeline_context: Option<TimelineContextTarget>,
    pub editing_bookmark_idx: Option<usize>,

    // Preview State
    pub preview_zoom: f32, // 0.0 = Fit
    pub preview_quality: PreviewQuality,
    pub preview_texture: Option<TextureHandle>,
    pub preview_dirty: bool,
    pub last_rendered_frame_idx: Option<i64>,
    pub preview_drag: Option<PreviewDragState>,
    pub show_bookmark_notes: bool,
    pub is_fullscreen: bool,
    pub editing_timecode: bool,
    pub timecode_just_opened: bool,
    pub timecode_draft: String,
    pub thumb_textures: HashMap<String, TextureHandle>,

    // Dialogs & Export
    pub show_export_dialog: bool,
    pub show_shortcuts_dialog: bool,
    pub export_format: ExportFormat,
    pub export_quality: ExportQuality,
    pub export_include_audio: bool,
    pub export_job: Option<ExportJob>,

    // Status toast
    pub toast_message: Option<(String, Instant)>,
}

impl OpenCutApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let mut project = Project::new("Untitled Project");
        let mut welcome = TextStyle::default();
        welcome.content = "OpenCut".to_string();
        welcome.font_size = 92.0;
        welcome.bold = true;
        welcome.color = [255, 255, 255, 255];
        welcome.shadow_enabled = true;
        let mut el = TimelineElement::new_default(
            "Title: OpenCut",
            MediaTime::ZERO,
            MediaTime::from_seconds(5.0),
            ElementKind::Text(welcome),
        );
        apply_transition_preset(&mut el, TransitionPreset::FadeInOut, 0.8);
        insert_element_smart(project.active_scene_mut(), el);

        let mut sub = TextStyle::default();
        sub.content = "Drop video, images, or audio files here to start editing".to_string();
        sub.font_size = 38.0;
        sub.bold = false;
        sub.color = [180, 215, 255, 255];
        sub.background_color = [15, 23, 42, 180];
        sub.background_padding = 16.0;
        sub.background_radius = 12.0;
        let mut el2 = TimelineElement::new_default(
            "Subtitle",
            MediaTime::from_seconds(0.4),
            MediaTime::from_seconds(4.2),
            ElementKind::Text(sub),
        );
        el2.transform.y = 130.0;
        insert_element_smart(project.active_scene_mut(), el2);

        Self {
            project,
            project_path: None,
            media: MediaStore::new(),
            fonts: FontBank::new(),
            audio_engine: AudioPlaybackEngine::new(),
            history: HistoryManager::default(),
            playhead: MediaTime::from_seconds(1.5),
            is_playing: false,
            last_tick: Instant::now(),
            selected_ids: HashSet::new(),
            clipboard: Vec::new(),
            dark_mode: true,
            assets_tab: AssetsTab::Media,
            properties_tab: PropertiesTab::Basic,
            media_grid_view: true,
            media_search: String::new(),
            media_sort_by: MediaSortKey::Name,
            media_sort_asc: true,
            highlight_media_id: None,
            transition_duration_sec: 0.6,
            transition_apply_mode: TransitionApplyMode::Intro,
            selected_anim_prop: AnimProperty::Opacity,
            pixels_per_second: 80.0,
            snapping_enabled: true,
            ripple_editing: false,
            timeline_drag: None,
            keyframe_drag: None,
            bookmark_drag: None,
            marquee_select: None,
            scrubbing_playhead: false,
            expanded_element_ids: HashSet::new(),
            timeline_context: None,
            editing_bookmark_idx: None,
            preview_zoom: 0.0,
            preview_quality: PreviewQuality::Balanced,
            preview_texture: None,
            preview_dirty: true,
            last_rendered_frame_idx: None,
            preview_drag: None,
            show_bookmark_notes: true,
            is_fullscreen: false,
            editing_timecode: false,
            timecode_just_opened: false,
            timecode_draft: String::new(),
            thumb_textures: HashMap::new(),
            show_export_dialog: false,
            show_shortcuts_dialog: false,
            export_format: ExportFormat::Mp4,
            export_quality: ExportQuality::High,
            export_include_audio: true,
            export_job: None,
            toast_message: Some(("Welcome to OpenCut".to_string(), Instant::now())),
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast_message = Some((msg.into(), Instant::now()));
    }

    pub fn push_undo(&mut self) {
        self.history.push_snapshot(&self.project.scenes);
    }

    pub fn undo(&mut self) {
        if self.history.undo(&mut self.project.scenes) {
            self.preview_dirty = true;
            self.toast("Undo");
        }
    }

    pub fn redo(&mut self) {
        if self.history.redo(&mut self.project.scenes) {
            self.preview_dirty = true;
            self.toast("Redo");
        }
    }

    pub fn toggle_play(&mut self) {
        if self.is_playing {
            self.stop_playback();
        } else {
            let total = self.project.active_scene().total_duration();
            if total <= MediaTime::ZERO {
                self.toast("Add clips to the timeline to play");
                return;
            }
            if self.playhead >= total {
                self.playhead = MediaTime::ZERO;
            }
            self.is_playing = true;
            self.last_tick = Instant::now();

            let start_sec = self.playhead.to_seconds();
            let end_sec = (total.to_seconds().max(start_sec + 1.0)).min(start_sec + 180.0);
            let samples = mix_scene_audio(
                self.project.active_scene(),
                &self.media.audio,
                start_sec,
                end_sec,
                1.0,
            );
            self.audio_engine.start_playback(samples);
        }
    }

    pub fn stop_playback(&mut self) {
        self.is_playing = false;
        self.audio_engine.stop();
    }

    pub fn seek_to(&mut self, time: MediaTime) {
        let clamped = time.max(MediaTime::ZERO);
        if clamped != self.playhead {
            self.playhead = clamped;
            self.preview_dirty = true;
            if self.is_playing {
                self.stop_playback();
            }
        }
    }

    pub fn step_frames(&mut self, delta_frames: i64) {
        let fps = self.project.settings.fps;
        let cur = self.playhead.to_frame_round(fps);
        let next = MediaTime::from_frame((cur + delta_frames).max(0), fps);
        self.seek_to(next);
    }

    pub fn single_selected_id(&self) -> Option<String> {
        if self.selected_ids.len() == 1 {
            self.selected_ids.iter().next().cloned()
        } else {
            None
        }
    }

    pub fn render_full_res_snapshot(&mut self) -> RgbaFrame {
        let cw = self.project.settings.canvas_size.width.max(2);
        let ch = self.project.settings.canvas_size.height.max(2);
        render_scene_frame(
            self.project.active_scene(),
            &self.project.settings,
            &mut self.media,
            &self.fonts,
            self.playhead,
            cw,
            ch,
        )
    }

    pub fn save_snapshot_dialog(&mut self) {
        let frame = self.render_full_res_snapshot();
        let default_name = format!(
            "{}_snapshot.png",
            self.project.metadata.name.replace(' ', "_")
        );
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PNG Image", &["png"])
            .save_file()
        {
            if let Some(img) = image::RgbaImage::from_raw(frame.width, frame.height, frame.data) {
                match img.save(&path) {
                    Ok(()) => self.toast(format!("Saved snapshot to {}", path.display())),
                    Err(e) => self.toast(format!("Failed to save snapshot: {e}")),
                }
            }
        }
    }

    pub fn copy_snapshot_to_clipboard(&mut self) {
        let frame = self.render_full_res_snapshot();
        match arboard::Clipboard::new() {
            Ok(mut cb) => {
                let img_data = arboard::ImageData {
                    width: frame.width as usize,
                    height: frame.height as usize,
                    bytes: Cow::Owned(frame.data),
                };
                match cb.set_image(img_data) {
                    Ok(()) => self.toast("Copied snapshot to clipboard"),
                    Err(e) => self.toast(format!("Failed to copy snapshot: {e}")),
                }
            }
            Err(e) => self.toast(format!("Clipboard unavailable: {e}")),
        }
    }

    pub fn reveal_media(&mut self, media_id: &str) {
        self.assets_tab = AssetsTab::Media;
        self.media_search.clear();
        self.highlight_media_id = Some((media_id.to_string(), Instant::now()));
        self.toast("Revealed media in Assets panel");
    }

    pub fn replace_element_media(&mut self, element_id: &str) {
        let Some((_, el_kind)) = self
            .project
            .active_scene()
            .find_element(element_id)
            .map(|(t, e)| (t.track_type, e.kind.clone()))
        else {
            return;
        };

        let (filter_name, exts): (&str, &[&str]) = match el_kind {
            ElementKind::Video { .. } => ("Video", &["mp4", "mov", "wmv", "avi", "m4v", "mkv", "webm"]),
            ElementKind::Image { .. } => ("Image", &["png", "jpg", "jpeg", "webp", "bmp", "gif"]),
            ElementKind::Audio { .. } => ("Audio", &["mp3", "wav", "ogg", "flac", "m4a", "aac"]),
            _ => return,
        };

        let Some(path) = rfd::FileDialog::new()
            .add_filter(filter_name, exts)
            .pick_file()
        else {
            return;
        };

        match self.media.import_file(&path) {
            Ok(asset) => {
                let new_media_id = asset.id.clone();
                let new_name = asset.name.clone();
                let new_dur = asset.duration;
                let has_audio = asset.has_audio;
                self.project.media_assets.push(asset);
                self.push_undo();

                if let Some(el) = self.project.active_scene_mut().find_element_mut(element_id) {
                    el.name = new_name.clone();
                    el.source_duration = Some(new_dur);
                    el.trim_start = MediaTime::ZERO;
                    match &mut el.kind {
                        ElementKind::Video { media_id, source_audio_enabled, .. } => {
                            *media_id = new_media_id;
                            *source_audio_enabled = has_audio;
                        }
                        ElementKind::Image { media_id } => {
                            *media_id = new_media_id;
                        }
                        ElementKind::Audio { media_id, .. } => {
                            *media_id = new_media_id;
                        }
                        _ => {}
                    }
                }
                self.preview_dirty = true;
                self.toast(format!("Replaced media with '{new_name}'"));
            }
            Err(e) => self.toast(format!("Replace media failed: {e}")),
        }
    }

    pub fn export_single_media_asset(&mut self, asset_id: &str) {
        let Some(asset) = self.project.media_assets.iter().find(|a| a.id == asset_id).cloned() else {
            return;
        };
        if !asset.path.is_empty() && std::path::Path::new(&asset.path).exists() {
            if let Some(dst) = rfd::FileDialog::new()
                .set_file_name(&asset.name)
                .save_file()
            {
                match std::fs::copy(&asset.path, &dst) {
                    Ok(_) => self.toast(format!("Exported clip to {}", dst.display())),
                    Err(e) => self.toast(format!("Export clip failed: {e}")),
                }
            }
            return;
        }
        // In-memory freeze frame image or built-in SFX
        if let Some(frame) = self.media.images.get(asset_id).cloned() {
            if let Some(dst) = rfd::FileDialog::new()
                .set_file_name(format!("{}.png", asset.name.replace(' ', "_")))
                .add_filter("PNG Image", &["png"])
                .save_file()
            {
                if let Some(img) = image::RgbaImage::from_raw(frame.width, frame.height, frame.data.clone()) {
                    let _ = img.save(&dst);
                    self.toast(format!("Exported image to {}", dst.display()));
                }
            }
        } else if let Some(ad) = self.media.audio.get(asset_id).cloned() {
            if let Some(dst) = rfd::FileDialog::new()
                .set_file_name(format!("{}.wav", asset.name.replace(' ', "_")))
                .add_filter("WAV Audio", &["wav"])
                .save_file()
            {
                let spec = hound::WavSpec {
                    channels: 2,
                    sample_rate: ad.sample_rate,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                };
                if let Ok(mut w) = hound::WavWriter::create(&dst, spec) {
                    for &s in ad.samples.iter() {
                        let _ = w.write_sample((s.clamp(-1.0, 1.0) * 32767.0) as i16);
                    }
                    let _ = w.finalize();
                    self.toast(format!("Exported audio to {}", dst.display()));
                }
            }
        }
    }

    pub fn toggle_selected_hidden(&mut self) {
        if self.selected_ids.is_empty() {
            return;
        }
        self.push_undo();
        let ids = self.selected_ids.clone();
        // Match OpenCut: if any selected hideable element is visible, hide all; else show all
        let any_visible = self
            .project
            .active_scene()
            .tracks
            .iter()
            .flat_map(|t| t.elements.iter())
            .any(|e| ids.contains(&e.id) && e.can_be_hidden() && !e.hidden);
        for tr in &mut self.project.active_scene_mut().tracks {
            for el in &mut tr.elements {
                if ids.contains(&el.id) && el.can_be_hidden() {
                    el.hidden = any_visible;
                }
            }
        }
        self.preview_dirty = true;
    }

    pub fn toggle_selected_muted(&mut self) {
        if self.selected_ids.is_empty() {
            return;
        }
        self.push_undo();
        let ids = self.selected_ids.clone();
        for tr in &mut self.project.active_scene_mut().tracks {
            for el in &mut tr.elements {
                if ids.contains(&el.id) && el.has_audio_capability() {
                    el.toggle_muted();
                }
            }
        }
        if self.is_playing {
            self.stop_playback();
            self.toggle_play();
        }
    }

    pub fn remove_media_asset(&mut self, asset_id: &str) {
        self.push_undo();
        self.project.media_assets.retain(|a| a.id != asset_id);
        self.media.remove_asset(asset_id);
        self.thumb_textures.remove(asset_id);
        // Clean up any timeline elements referencing the removed asset across scenes
        let mut removed_el_ids = Vec::new();
        for scene in &mut self.project.scenes {
            for tr in &mut scene.tracks {
                tr.elements.retain(|el| {
                    if el.media_id() == Some(asset_id) {
                        removed_el_ids.push(el.id.clone());
                        false
                    } else {
                        true
                    }
                });
            }
        }
        for id in removed_el_ids {
            self.selected_ids.remove(&id);
            self.expanded_element_ids.remove(&id);
        }
        self.preview_dirty = true;
    }

    pub fn import_files(&mut self, paths: Vec<PathBuf>) {
        let mut count = 0usize;
        let mut last_err = None;
        for path in paths {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if ext.eq_ignore_ascii_case("srt") {
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        let cues = parse_srt(&text);
                        if !cues.is_empty() {
                            self.push_undo();
                            let h = self.project.settings.canvas_size.height;
                            let n = insert_subtitles(self.project.active_scene_mut(), &cues, h);
                            self.preview_dirty = true;
                            self.toast(format!("Imported {n} subtitle captions"));
                            continue;
                        }
                    }
                }
                if ext.eq_ignore_ascii_case("opencut") {
                    self.open_project_path(path);
                    return;
                }
            }

            match self.media.import_file(&path) {
                Ok(asset) => {
                    self.project.media_assets.push(asset);
                    count += 1;
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }
        if count > 0 {
            self.toast(format!("Imported {count} media file(s)"));
        } else if let Some(err) = last_err {
            self.toast(format!("Import error: {err}"));
        }
    }

    pub fn add_media_asset_to_timeline(&mut self, asset_id: &str) {
        let Some(asset) = self.project.media_assets.iter().find(|a| a.id == asset_id).cloned() else {
            return;
        };
        self.push_undo();
        let kind = match asset.kind {
            MediaKind::Video => ElementKind::Video {
                media_id: asset.id.clone(),
                source_audio_enabled: asset.has_audio,
                volume: 1.0,
                speed: 1.0,
            },
            MediaKind::Image => ElementKind::Image {
                media_id: asset.id.clone(),
            },
            MediaKind::Audio => ElementKind::Audio {
                media_id: asset.id.clone(),
                volume: 1.0,
                speed: 1.0,
                muted: false,
                fade_in_sec: 0.0,
                fade_out_sec: 0.0,
            },
        };
        let mut el = TimelineElement::new_default(&asset.name, self.playhead, asset.duration, kind);
        el.source_duration = Some(asset.duration);
        let id = insert_element_smart(self.project.active_scene_mut(), el);
        self.selected_ids.clear();
        self.selected_ids.insert(id);
        self.preview_dirty = true;
        self.toast(format!("Added '{}' to timeline", asset.name));
    }

    pub fn create_freeze_frame(&mut self) {
        let frame = self.render_full_res_snapshot();
        let label = format!("Freeze @ {:.2}s", self.playhead.to_seconds());
        let asset = self.media.register_freeze_frame(label.clone(), frame);
        let asset_id = asset.id.clone();
        self.project.media_assets.push(asset);
        self.push_undo();
        let el = TimelineElement::new_default(
            label,
            self.playhead,
            MediaTime::from_seconds(3.0),
            ElementKind::Image { media_id: asset_id },
        );
        let id = insert_element_smart(self.project.active_scene_mut(), el);
        self.selected_ids.clear();
        self.selected_ids.insert(id);
        self.preview_dirty = true;
        self.toast("Created 3.0s freeze frame");
    }

    pub fn copy_selected(&mut self) {
        self.clipboard.clear();
        for track in &self.project.active_scene().tracks {
            for el in &track.elements {
                if self.selected_ids.contains(&el.id) {
                    self.clipboard.push(el.clone());
                }
            }
        }
        if !self.clipboard.is_empty() {
            self.toast(format!("Copied {} element(s)", self.clipboard.len()));
        }
    }

    pub fn paste_clipboard(&mut self) {
        if self.clipboard.is_empty() {
            return;
        }
        let min_start = self
            .clipboard
            .iter()
            .map(|e| e.start_time)
            .min()
            .unwrap_or(MediaTime::ZERO);
        self.push_undo();
        self.selected_ids.clear();
        let items = self.clipboard.clone();
        for mut el in items {
            let offset = el.start_time - min_start;
            el.id = new_id();
            el.start_time = self.playhead + offset;
            let id = insert_element_smart(self.project.active_scene_mut(), el);
            self.selected_ids.insert(id);
        }
        self.preview_dirty = true;
        self.toast("Pasted at playhead");
    }

    pub fn save_project(&mut self, save_as: bool) {
        let target = if save_as || self.project_path.is_none() {
            rfd::FileDialog::new()
                .set_file_name(format!("{}.opencut", self.project.metadata.name))
                .add_filter("OpenCut Project", &["opencut"])
                .save_file()
        } else {
            self.project_path.clone()
        };

        if let Some(path) = target {
            self.project.metadata.updated_at = chrono::Utc::now();
            match self.project.save_to_path(&path) {
                Ok(()) => {
                    self.project_path = Some(path.clone());
                    self.toast(format!("Saved project to {}", path.display()));
                }
                Err(e) => self.toast(format!("Save failed: {e}")),
            }
        }
    }

    pub fn open_project_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("OpenCut Project", &["opencut"])
            .pick_file()
        {
            self.open_project_path(path);
        }
    }

    pub fn open_project_path(&mut self, path: PathBuf) {
        match Project::load_from_path(&path) {
            Ok(proj) => {
                self.stop_playback();
                self.media = MediaStore::new();
                self.media.hydrate_assets(&proj.media_assets);
                self.thumb_textures.clear();
                self.project = proj;
                self.project_path = Some(path.clone());
                self.selected_ids.clear();
                self.expanded_element_ids.clear();
                self.history.clear();
                self.playhead = MediaTime::ZERO;
                self.preview_dirty = true;
                self.toast(format!("Opened {}", path.display()));
            }
            Err(e) => self.toast(format!("Failed to open project: {e}")),
        }
    }

    pub fn new_project(&mut self) {
        self.stop_playback();
        self.project = Project::new("Untitled Project");
        self.project_path = None;
        self.media = MediaStore::new();
        self.thumb_textures.clear();
        self.selected_ids.clear();
        self.expanded_element_ids.clear();
        self.history.clear();
        self.playhead = MediaTime::ZERO;
        self.preview_dirty = true;
        self.toast("Created new project");
    }

    pub fn ensure_preview_texture(&mut self, ctx: &egui::Context) {
        if !self.preview_dirty && self.preview_texture.is_some() {
            return;
        }
        let cw = self.project.settings.canvas_size.width.max(2);
        let ch = self.project.settings.canvas_size.height.max(2);
        let max_h = self.preview_quality.max_height();
        let scale = (max_h as f32 / ch as f32).min(1.0);
        let out_w = ((cw as f32 * scale).round() as u32).max(2);
        let out_h = ((ch as f32 * scale).round() as u32).max(2);

        let frame = render_scene_frame(
            self.project.active_scene(),
            &self.project.settings,
            &mut self.media,
            &self.fonts,
            self.playhead,
            out_w,
            out_h,
        );

        let color_img = ColorImage::from_rgba_unmultiplied(
            [frame.width as usize, frame.height as usize],
            &frame.data,
        );
        match &mut self.preview_texture {
            Some(tex) => tex.set(color_img, TextureOptions::LINEAR),
            None => {
                self.preview_texture = Some(ctx.load_texture(
                    "opencut-preview",
                    color_img,
                    TextureOptions::LINEAR,
                ));
            }
        }
        self.preview_dirty = false;
        self.last_rendered_frame_idx = Some(self.playhead.to_frame_floor(self.project.settings.fps));
    }

    pub fn get_thumb_texture(&mut self, ctx: &egui::Context, media_id: &str) -> Option<TextureHandle> {
        if let Some(tex) = self.thumb_textures.get(media_id) {
            return Some(tex.clone());
        }
        let thumb = self.media.thumbnails.get(media_id)?.clone();
        let img = ColorImage::from_rgba_unmultiplied(
            [thumb.width as usize, thumb.height as usize],
            &thumb.data,
        );
        let tex = ctx.load_texture(format!("thumb-{media_id}"), img, TextureOptions::LINEAR);
        self.thumb_textures.insert(media_id.to_string(), tex.clone());
        Some(tex)
    }

    pub fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }

        let input = ctx.input(|i| i.clone());
        let ctrl = input.modifiers.ctrl || input.modifiers.command;
        let shift = input.modifiers.shift;

        if ctrl && input.key_pressed(egui::Key::Z) {
            if shift { self.redo(); } else { self.undo(); }
            return;
        }
        if ctrl && input.key_pressed(egui::Key::Y) {
            self.redo();
            return;
        }
        if ctrl && input.key_pressed(egui::Key::S) {
            self.save_project(shift);
            return;
        }
        if ctrl && input.key_pressed(egui::Key::C) {
            self.copy_selected();
            return;
        }
        if ctrl && input.key_pressed(egui::Key::V) {
            self.paste_clipboard();
            return;
        }
        if ctrl && input.key_pressed(egui::Key::D) {
            if !self.selected_ids.is_empty() {
                self.push_undo();
                let ids = duplicate_selected(self.project.active_scene_mut(), &self.selected_ids);
                if !ids.is_empty() {
                    self.selected_ids = ids.into_iter().collect();
                    self.preview_dirty = true;
                }
            }
            return;
        }
        if ctrl && input.key_pressed(egui::Key::A) {
            self.selected_ids = self
                .project
                .active_scene()
                .tracks
                .iter()
                .flat_map(|t| t.elements.iter().map(|e| e.id.clone()))
                .collect();
            return;
        }
        if ctrl && input.key_pressed(egui::Key::M) {
            self.toggle_selected_muted();
            return;
        }
        if shift && input.key_pressed(egui::Key::H) {
            self.toggle_selected_hidden();
            return;
        }

        if input.key_pressed(egui::Key::Space) || input.key_pressed(egui::Key::K) {
            self.toggle_play();
        } else if input.key_pressed(egui::Key::L) {
            self.seek_to(self.playhead + MediaTime::from_seconds(1.0));
        } else if input.key_pressed(egui::Key::J) {
            self.seek_to(self.playhead - MediaTime::from_seconds(1.0));
        } else if input.key_pressed(egui::Key::ArrowRight) {
            if shift {
                self.seek_to(self.playhead + MediaTime::from_seconds(5.0));
            } else {
                self.step_frames(1);
            }
        } else if input.key_pressed(egui::Key::ArrowLeft) {
            if shift {
                self.seek_to(self.playhead - MediaTime::from_seconds(5.0));
            } else {
                self.step_frames(-1);
            }
        } else if input.key_pressed(egui::Key::Home) || input.key_pressed(egui::Key::Enter) {
            self.seek_to(MediaTime::ZERO);
        } else if input.key_pressed(egui::Key::End) {
            let end = self.project.active_scene().total_duration();
            self.seek_to(end);
        } else if input.key_pressed(egui::Key::S) {
            self.push_undo();
            let min_d = MediaTime::from_ticks(self.project.settings.fps.ticks_per_frame());
            let created = split_at_playhead(
                self.project.active_scene_mut(),
                self.playhead,
                &self.selected_ids,
                min_d,
            );
            if !created.is_empty() {
                self.preview_dirty = true;
                self.toast("Split element at playhead");
            }
        } else if input.key_pressed(egui::Key::Q) {
            self.push_undo();
            let min_d = MediaTime::from_ticks(self.project.settings.fps.ticks_per_frame());
            if split_left(
                self.project.active_scene_mut(),
                self.playhead,
                &self.selected_ids,
                self.ripple_editing,
                min_d,
            ) {
                self.preview_dirty = true;
                self.toast("Trimmed left of playhead");
            }
        } else if input.key_pressed(egui::Key::W) {
            self.push_undo();
            let min_d = MediaTime::from_ticks(self.project.settings.fps.ticks_per_frame());
            if split_right(
                self.project.active_scene_mut(),
                self.playhead,
                &self.selected_ids,
                self.ripple_editing,
                min_d,
            ) {
                self.preview_dirty = true;
                self.toast("Trimmed right of playhead");
            }
        } else if input.key_pressed(egui::Key::Delete) || input.key_pressed(egui::Key::Backspace) {
            if !self.selected_ids.is_empty() {
                self.push_undo();
                if delete_selected(
                    self.project.active_scene_mut(),
                    &self.selected_ids,
                    self.ripple_editing,
                ) {
                    self.selected_ids.clear();
                    self.preview_dirty = true;
                    self.toast("Deleted selected");
                }
            }
        } else if input.key_pressed(egui::Key::N) {
            self.snapping_enabled = !self.snapping_enabled;
            self.toast(if self.snapping_enabled { "Snapping ON" } else { "Snapping OFF" });
        } else if input.key_pressed(egui::Key::B) {
            self.push_undo();
            let fps = self.project.settings.fps;
            toggle_bookmark(self.project.active_scene_mut(), self.playhead, fps);
            self.toast("Toggled bookmark");
        } else if input.key_pressed(egui::Key::Escape) {
            if self.is_fullscreen {
                self.is_fullscreen = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            self.selected_ids.clear();
            self.timeline_drag = None;
            self.keyframe_drag = None;
            self.bookmark_drag = None;
            self.marquee_select = None;
            self.preview_drag = None;
            self.editing_bookmark_idx = None;
        }
    }

    pub fn apply_clip_transition(&mut self, kind: TransitionType) {
        let dur = self.transition_duration_sec.clamp(0.1, 3.0);
        let tr = ClipTransition::new(kind, dur);

        if self.transition_apply_mode == TransitionApplyMode::BetweenClips {
            let tol = MediaTime::from_seconds(0.08).0;
            let mut target_id: Option<(String, MediaTime)> = None;

            // 1) Prefer an adjacent seam touching a selected clip
            {
                let scene = self.project.active_scene();
                'outer: for track in &scene.tracks {
                    for el in &track.elements {
                        if !el.is_visual() || !self.selected_ids.contains(&el.id) {
                            continue;
                        }
                        let has_prev = track.elements.iter().any(|o| {
                            o.id != el.id && o.is_visual() && (el.start_time.0 - o.end_time().0).abs() <= tol
                        });
                        if has_prev {
                            target_id = Some((el.id.clone(), el.start_time));
                            break 'outer;
                        }
                        if let Some(next_el) = track.elements.iter().find(|o| {
                            o.id != el.id && o.is_visual() && (o.start_time.0 - el.end_time().0).abs() <= tol
                        }) {
                            target_id = Some((next_el.id.clone(), next_el.start_time));
                            break 'outer;
                        }
                    }
                }

                // 2) Fallback: closest cut seam to the playhead on any track
                if target_id.is_none() {
                    let mut best: Option<(i64, String, MediaTime)> = None;
                    for track in &scene.tracks {
                        for el in &track.elements {
                            if !el.is_visual() {
                                continue;
                            }
                            let has_prev = track.elements.iter().any(|o| {
                                o.id != el.id && o.is_visual() && (el.start_time.0 - o.end_time().0).abs() <= tol
                            });
                            if has_prev {
                                let dist = (el.start_time.0 - self.playhead.0).abs();
                                if best.as_ref().is_none_or(|b| dist < b.0) {
                                    best = Some((dist, el.id.clone(), el.start_time));
                                }
                            }
                        }
                    }
                    if let Some((_, id, seam_t)) = best {
                        target_id = Some((id, seam_t));
                    }
                }
            }

            if let Some((id, seam_t)) = target_id {
                self.push_undo();
                if let Some(el) = self.project.active_scene_mut().find_element_mut(&id) {
                    el.transition_in = Some(tr);
                }
                self.selected_ids.clear();
                self.selected_ids.insert(id);
                // Jump playhead to transition midpoint if far away so user previews it immediately
                if (self.playhead.0 - seam_t.0).abs() > MediaTime::from_seconds(dur).0 {
                    self.seek_to(seam_t + MediaTime::from_seconds(dur * 0.45));
                }
                self.preview_dirty = true;
                self.toast(format!("Applied {} cross-clip transition ({:.2}s)", kind.label(), dur));
            } else {
                self.toast("Place two clips back-to-back on the same track (or pick In/Out)");
            }
            return;
        }

        // Collect selected visual clip IDs, or fallback to topmost visual clip under playhead
        let mut target_ids: Vec<String> = self
            .project
            .active_scene()
            .tracks
            .iter()
            .flat_map(|t| t.elements.iter())
            .filter(|e| e.is_visual() && self.selected_ids.contains(&e.id))
            .map(|e| e.id.clone())
            .collect();

        if target_ids.is_empty() {
            if let Some(id) = self
                .project
                .active_scene()
                .tracks
                .iter()
                .filter(|t| !t.hidden)
                .flat_map(|t| t.elements.iter())
                .find(|e| !e.hidden && e.is_visual() && e.contains_time(self.playhead))
                .map(|e| e.id.clone())
            {
                self.selected_ids.insert(id.clone());
                target_ids.push(id);
            }
        }

        if target_ids.is_empty() {
            self.toast("Select a visual clip (or move playhead over one) first");
            return;
        }

        self.push_undo();
        let mode = self.transition_apply_mode;
        for id in &target_ids {
            if let Some(el) = self.project.active_scene_mut().find_element_mut(id) {
                match mode {
                    TransitionApplyMode::Intro => el.transition_in = Some(tr),
                    TransitionApplyMode::Outro => el.transition_out = Some(tr),
                    TransitionApplyMode::Both => {
                        el.transition_in = Some(tr);
                        el.transition_out = Some(tr);
                    }
                    TransitionApplyMode::BetweenClips => {}
                }
            }
        }
        self.preview_dirty = true;
        self.toast(format!(
            "Applied {} ({:.2}s) — {}",
            kind.label(),
            dur,
            mode.label()
        ));
    }

    pub fn clear_selected_transitions(&mut self) {
        let mut target_ids: Vec<String> = self.selected_ids.iter().cloned().collect();
        if target_ids.is_empty() {
            if let Some(id) = self
                .project
                .active_scene()
                .tracks
                .iter()
                .filter(|t| !t.hidden)
                .flat_map(|t| t.elements.iter())
                .find(|e| !e.hidden && e.is_visual() && e.contains_time(self.playhead))
                .map(|e| e.id.clone())
            {
                target_ids.push(id);
            }
        }
        if target_ids.is_empty() {
            return;
        }
        let mut removed = false;
        self.push_undo();
        for id in &target_ids {
            if let Some(el) = self.project.active_scene_mut().find_element_mut(id) {
                if el.transition_in.is_some() || el.transition_out.is_some() {
                    el.transition_in = None;
                    el.transition_out = None;
                    removed = true;
                }
            }
        }
        if removed {
            self.preview_dirty = true;
            self.toast("Removed transitions");
        }
    }
}
