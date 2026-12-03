pub mod audio;
pub mod sfx;
pub mod video_mf;

use crate::media::audio::AudioData;
use crate::media::video_mf::{NativeVideoDecoder, RgbaFrame};
use crate::model::{MediaAsset, MediaKind, new_id};
use crate::time::MediaTime;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub struct MediaStore {
    pub images: HashMap<String, Arc<RgbaFrame>>,
    pub thumbnails: HashMap<String, Arc<RgbaFrame>>,
    pub audio: HashMap<String, AudioData>,
    pub video_paths: HashMap<String, PathBuf>,
    video_decoders: HashMap<String, Arc<Mutex<NativeVideoDecoder>>>,
    /// Small frame cache: (media_id, quantized_frame_idx) -> RgbaFrame
    frame_cache: HashMap<(String, i64), Arc<RgbaFrame>>,
    frame_cache_order: Vec<(String, i64)>,
    frame_cache_limit: usize,
    /// Rasterized text / graphic / sticker cache keyed by content+scale hash
    layer_cache: HashMap<u64, Arc<RgbaFrame>>,
    layer_cache_order: Vec<u64>,
}

impl Default for MediaStore {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaStore {
    pub fn new() -> Self {
        Self {
            images: HashMap::new(),
            thumbnails: HashMap::new(),
            audio: HashMap::new(),
            video_paths: HashMap::new(),
            video_decoders: HashMap::new(),
            frame_cache: HashMap::new(),
            frame_cache_order: Vec::new(),
            frame_cache_limit: 24,
            layer_cache: HashMap::new(),
            layer_cache_order: Vec::new(),
        }
    }

    pub fn get_or_render_layer<F>(&mut self, key: u64, render_fn: F) -> Arc<RgbaFrame>
    where
        F: FnOnce() -> RgbaFrame,
    {
        if let Some(hit) = self.layer_cache.get(&key) {
            return hit.clone();
        }
        let arc = Arc::new(render_fn());
        self.layer_cache.insert(key, arc.clone());
        self.layer_cache_order.push(key);
        if self.layer_cache_order.len() > 64 {
            let old = self.layer_cache_order.remove(0);
            self.layer_cache.remove(&old);
        }
        arc
    }

    pub fn import_file(&mut self, path: &Path) -> Result<MediaAsset, String> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Media")
            .to_string();
        let file_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let id = new_id();

        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" => {
                let img = image::open(path)
                    .map_err(|e| format!("Failed to load image '{}': {e}", name))?
                    .to_rgba8();
                let (w, h) = img.dimensions();
                let frame = Arc::new(RgbaFrame {
                    width: w,
                    height: h,
                    data: img.into_raw(),
                });
                let thumb = make_thumbnail(&frame, 160, 90);
                self.images.insert(id.clone(), frame);
                self.thumbnails.insert(id.clone(), Arc::new(thumb));
                Ok(MediaAsset {
                    id,
                    name,
                    path: path.to_string_lossy().to_string(),
                    kind: MediaKind::Image,
                    duration: MediaTime::from_seconds(5.0),
                    width: w,
                    height: h,
                    fps: 30.0,
                    has_audio: false,
                    file_size,
                    builtin_sfx: None,
                })
            }
            "mp3" | "wav" | "ogg" | "flac" | "m4a" | "aac" => {
                let audio_data = audio::decode_audio_file(path)
                    .or_else(|_| video_mf::extract_video_audio(path))?;
                let dur = MediaTime::from_seconds(audio_data.duration_sec.max(0.1));
                self.audio.insert(id.clone(), audio_data);
                Ok(MediaAsset {
                    id,
                    name,
                    path: path.to_string_lossy().to_string(),
                    kind: MediaKind::Audio,
                    duration: dur,
                    width: 0,
                    height: 0,
                    fps: 0.0,
                    has_audio: true,
                    file_size,
                    builtin_sfx: None,
                })
            }
            "mp4" | "mov" | "m4v" | "wmv" | "avi" | "mkv" | "webm" => {
                let mut decoder = NativeVideoDecoder::open(path)?;
                let info = decoder.info.clone();
                let thumb_t = (info.duration_sec * 0.1).min(1.5).max(0.0);
                if let Ok(sample_frame) = decoder.decode_frame_at(thumb_t).or_else(|_| decoder.decode_frame_at(0.0)) {
                    let thumb = make_thumbnail(&sample_frame, 160, 90);
                    self.thumbnails.insert(id.clone(), Arc::new(thumb));
                }
                let mut has_audio = info.has_audio;
                if has_audio {
                    if let Ok(audio_data) = video_mf::extract_video_audio(path) {
                        self.audio.insert(id.clone(), audio_data);
                    } else {
                        has_audio = false;
                    }
                }
                self.video_paths.insert(id.clone(), path.to_path_buf());
                self.video_decoders
                    .insert(id.clone(), Arc::new(Mutex::new(decoder)));
                Ok(MediaAsset {
                    id,
                    name,
                    path: path.to_string_lossy().to_string(),
                    kind: MediaKind::Video,
                    duration: MediaTime::from_seconds(info.duration_sec.max(0.1)),
                    width: info.width,
                    height: info.height,
                    fps: info.fps,
                    has_audio,
                    file_size,
                    builtin_sfx: None,
                })
            }
            _ => Err(format!("Unsupported file extension '.{ext}'")),
        }
    }

    pub fn register_builtin_sfx(&mut self, sfx_key: &str, name: &str) -> MediaAsset {
        let id = new_id();
        let (samples, dur) = sfx::synthesize_sfx(sfx_key);
        let audio_data = AudioData::from_stereo_samples(samples, sfx::SFX_SAMPLE_RATE);
        self.audio.insert(id.clone(), audio_data);
        MediaAsset {
            id,
            name: name.to_string(),
            path: String::new(),
            kind: MediaKind::Audio,
            duration: MediaTime::from_seconds(dur),
            width: 0,
            height: 0,
            fps: 0.0,
            has_audio: true,
            file_size: 0,
            builtin_sfx: Some(sfx_key.to_string()),
        }
    }

    pub fn register_freeze_frame(&mut self, name: String, frame: RgbaFrame) -> MediaAsset {
        let id = new_id();
        let w = frame.width;
        let h = frame.height;
        let thumb = make_thumbnail(&frame, 160, 90);
        self.images.insert(id.clone(), Arc::new(frame));
        self.thumbnails.insert(id.clone(), Arc::new(thumb));
        MediaAsset {
            id,
            name,
            path: String::new(),
            kind: MediaKind::Image,
            duration: MediaTime::from_seconds(3.0),
            width: w,
            height: h,
            fps: 30.0,
            has_audio: false,
            file_size: 0,
            builtin_sfx: None,
        }
    }

    /// Rehydrates assets after loading a `.opencut` project file from disk.
    pub fn hydrate_assets(&mut self, assets: &[MediaAsset]) {
        for asset in assets {
            if self.images.contains_key(&asset.id)
                || self.audio.contains_key(&asset.id)
                || self.video_paths.contains_key(&asset.id)
            {
                continue;
            }
            if let Some(sfx_key) = &asset.builtin_sfx {
                let (samples, _) = sfx::synthesize_sfx(sfx_key);
                self.audio.insert(
                    asset.id.clone(),
                    AudioData::from_stereo_samples(samples, sfx::SFX_SAMPLE_RATE),
                );
                continue;
            }
            if asset.path.is_empty() {
                continue;
            }
            let path = Path::new(&asset.path);
            if !path.exists() {
                continue;
            }
            match asset.kind {
                MediaKind::Image => {
                    if let Ok(img) = image::open(path) {
                        let rgba = img.to_rgba8();
                        let frame = Arc::new(RgbaFrame {
                            width: rgba.width(),
                            height: rgba.height(),
                            data: rgba.into_raw(),
                        });
                        let thumb = make_thumbnail(&frame, 160, 90);
                        self.thumbnails.insert(asset.id.clone(), Arc::new(thumb));
                        self.images.insert(asset.id.clone(), frame);
                    }
                }
                MediaKind::Audio => {
                    if let Ok(ad) = audio::decode_audio_file(path)
                        .or_else(|_| video_mf::extract_video_audio(path))
                    {
                        self.audio.insert(asset.id.clone(), ad);
                    }
                }
                MediaKind::Video => {
                    if let Ok(mut dec) = NativeVideoDecoder::open(path) {
                        if let Ok(f) = dec.decode_frame_at(0.0) {
                            self.thumbnails.insert(asset.id.clone(), Arc::new(make_thumbnail(&f, 160, 90)));
                        }
                        if asset.has_audio {
                            if let Ok(ad) = video_mf::extract_video_audio(path) {
                                self.audio.insert(asset.id.clone(), ad);
                            }
                        }
                        self.video_paths.insert(asset.id.clone(), path.to_path_buf());
                        self.video_decoders.insert(asset.id.clone(), Arc::new(Mutex::new(dec)));
                    }
                }
            }
        }
    }

    pub fn get_image(&self, media_id: &str) -> Option<Arc<RgbaFrame>> {
        self.images.get(media_id).cloned()
    }

    pub fn get_video_frame(&mut self, media_id: &str, time_sec: f64, fps: f64) -> Option<Arc<RgbaFrame>> {
        let q_fps = fps.clamp(1.0, 60.0);
        let q_idx = (time_sec.max(0.0) * q_fps).round() as i64;
        let cache_key = (media_id.to_string(), q_idx);
        if let Some(hit) = self.frame_cache.get(&cache_key) {
            return Some(hit.clone());
        }

        let decoder_arc = self.video_decoders.get(media_id)?.clone();
        let arc_frame = {
            let mut guard = decoder_arc.lock().ok()?;
            guard.decode_frame_at(time_sec).ok()?
        };
        if self.frame_cache_limit > 0 {
            self.frame_cache.insert(cache_key.clone(), arc_frame.clone());
            self.frame_cache_order.push(cache_key);
            while self.frame_cache_order.len() > self.frame_cache_limit {
                let old = self.frame_cache_order.remove(0);
                self.frame_cache.remove(&old);
            }
        }
        Some(arc_frame)
    }

    /// Creates a fresh snapshot of paths & static images/audio for background export threads
    /// so export does not contend with the live preview decoders!
    pub fn snapshot_for_export(&self) -> ExportMediaSnapshot {
        ExportMediaSnapshot {
            images: self.images.clone(),
            audio: self.audio.clone(),
            video_paths: self.video_paths.clone(),
        }
    }

    pub fn remove_asset(&mut self, media_id: &str) {
        self.images.remove(media_id);
        self.thumbnails.remove(media_id);
        self.audio.remove(media_id);
        self.video_paths.remove(media_id);
        self.video_decoders.remove(media_id);
        self.frame_cache.retain(|(id, _), _| id != media_id);
        self.frame_cache_order.retain(|(id, _)| id != media_id);
    }
}

pub struct ExportMediaSnapshot {
    pub images: HashMap<String, Arc<RgbaFrame>>,
    pub audio: HashMap<String, AudioData>,
    pub video_paths: HashMap<String, PathBuf>,
}

impl ExportMediaSnapshot {
    pub fn into_local_store(self) -> MediaStore {
        let mut store = MediaStore::new();
        // Sequential export never revisits old frames — keep only 2 frames cached to avoid wasting ~400 MB RAM!
        store.frame_cache_limit = 2;
        store.images = self.images;
        store.audio = self.audio;
        for (id, path) in self.video_paths {
            if let Ok(dec) = NativeVideoDecoder::open(&path) {
                store.video_paths.insert(id.clone(), path);
                store.video_decoders.insert(id, Arc::new(Mutex::new(dec)));
            }
        }
        store
    }
}

fn make_thumbnail(frame: &RgbaFrame, max_w: u32, max_h: u32) -> RgbaFrame {
    let scale = (max_w as f32 / frame.width.max(1) as f32)
        .min(max_h as f32 / frame.height.max(1) as f32)
        .min(1.0);
    let tw = ((frame.width as f32 * scale).round() as u32).max(1);
    let th = ((frame.height as f32 * scale).round() as u32).max(1);
    frame.resize_bilinear(tw, th)
}
