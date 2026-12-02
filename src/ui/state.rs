use crate::compositor::render_scene_frame;
use crate::compositor::text::FontBank;
use crate::export::{ExportFormat, ExportJob, ExportQuality};
use crate::media::MediaStore;
use crate::media::audio::{AudioPlaybackEngine, mix_scene_audio};
use crate::model::*;
use crate::time::MediaTime;
use crate::timeline_ops::*;
use egui::{ColorImage, TextureHandle, TextureOptions};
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
    pub pointer_start_x: f32,
    pub snap_guide: Option<MediaTime>,
    pub pushed_history: bool,
}

#[derive(Clone, Debug)]
pub struct PreviewDragState {
    pub element_id: String,
    pub mode: PreviewDragMode,
    pub start_x: f32,
    pub start_y: f32,
    pub orig_transform: Transform2D,
    pub pushed_history: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewDragMode {
    Move,
    ScaleCorner(i8, i8),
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
    pub transition_duration_sec: f64,
    pub selected_anim_prop: AnimProperty,

    // Timeline State
    pub pixels_per_second: f32,
    pub snapping_enabled: bool,
    pub ripple_editing: bool,
    pub timeline_drag: Option<TimelineDragState>,
    pub scrubbing_playhead: bool,

    // Preview State
    pub preview_zoom: f32, // 0.0 = Fit
    pub preview_quality: PreviewQuality,
    pub preview_texture: Option<TextureHandle>,
    pub preview_dirty: bool,
    pub preview_drag: Option<PreviewDragState>,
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
        // Seed a helpful sample starter title so the user immediately sees live rendering on launch!
        let mut welcome = TextStyle::default();
        welcome.content = "OpenCut Classic".to_string();
        welcome.font_size = 92.0;
        welcome.bold = true;
        welcome.color = [255, 255, 255, 255];
        welcome.shadow_enabled = true;
        let mut el = TimelineElement::new_default(
            "Title: OpenCut Classic",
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
            transition_duration_sec: 0.6,
            selected_anim_prop: AnimProperty::Opacity,
            pixels_per_second: 80.0,
            snapping_enabled: true,
            ripple_editing: false,
            timeline_drag: None,
            scrubbing_playhead: false,
            preview_zoom: 0.0,
            preview_quality: PreviewQuality::Balanced,
            preview_texture: None,
            preview_dirty: true,
            preview_drag: None,
            thumb_textures: HashMap::new(),
            show_export_dialog: false,
            show_shortcuts_dialog: false,
            export_format: ExportFormat::Mp4,
            export_quality: ExportQuality::High,
            export_include_audio: true,
            export_job: None,
            toast_message: Some(("Welcome to OpenCut Classic (Native Rust Edition)".to_string(), Instant::now())),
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
            if total > MediaTime::ZERO && self.playhead >= total {
                self.playhead = MediaTime::ZERO;
            }
            self.is_playing = true;
            self.last_tick = Instant::now();

            // Render mixed audio from playhead to end of scene (capped to 180s per playback start)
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

    pub fn import_files(&mut self, paths: Vec<PathBuf>) {
        let mut count = 0usize;
        let mut last_err = None;
        for path in paths {
            // Check if subtitle file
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
        let cw = self.project.settings.canvas_size.width;
        let ch = self.project.settings.canvas_size.height;
        let frame = render_scene_frame(
            self.project.active_scene(),
            &self.project.settings,
            &mut self.media,
            &self.fonts,
            self.playhead,
            cw,
            ch,
        );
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
        // Don't hijack typing inside text fields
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
        } else if input.key_pressed(egui::Key::Home) {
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
            self.selected_ids.clear();
            self.timeline_drag = None;
            self.preview_drag = None;
        }
    }
}
