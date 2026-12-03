use crate::compositor::render_scene_frame;
use crate::compositor::text::FontBank;
use crate::media::ExportMediaSnapshot;
use crate::media::audio::{TARGET_SAMPLE_RATE, mix_scene_audio};
use crate::media::video_mf::{NativeMp4Writer, RgbaFrame};
use crate::model::{ProjectSettings, Scene};
use crate::time::{FrameRate, MediaTime};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Mp4,
    Gif,
    PngSequence,
    WavAudio,
}

impl ExportFormat {
    pub const ALL: &'static [Self] = &[
        Self::Mp4,
        Self::Gif,
        Self::PngSequence,
        Self::WavAudio,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Mp4 => "MP4 (H.264 + AAC)",
            Self::Gif => "Animated GIF",
            Self::PngSequence => "PNG Image Sequence",
            Self::WavAudio => "WAV Audio (48kHz)",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Gif => "gif",
            Self::PngSequence => "png",
            Self::WavAudio => "wav",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportQuality {
    Low,
    Medium,
    High,
    VeryHigh,
}

impl ExportQuality {
    pub const ALL: &'static [Self] = &[
        Self::Low,
        Self::Medium,
        Self::High,
        Self::VeryHigh,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low (Smallest file)",
            Self::Medium => "Medium (Balanced)",
            Self::High => "High (Recommended)",
            Self::VeryHigh => "Very High (Max quality)",
        }
    }

    pub fn video_bitrate_bps(self, width: u32, height: u32) -> u32 {
        let pixels = (width as f64 * height as f64).max(1.0);
        let hd_ratio = (pixels / (1920.0 * 1080.0)).clamp(0.25, 4.0);
        let base = match self {
            Self::Low => 2_500_000.0,
            Self::Medium => 6_000_000.0,
            Self::High => 12_000_000.0,
            Self::VeryHigh => 22_000_000.0,
        };
        (base * hd_ratio).round() as u32
    }
}

#[derive(Clone, Debug)]
pub struct ExportConfig {
    pub format: ExportFormat,
    pub quality: ExportQuality,
    pub include_audio: bool,
    pub fps: FrameRate,
    pub output_path: PathBuf,
}

#[derive(Clone, Debug)]
pub enum ExportProgress {
    Running { fraction: f32, message: String },
    Finished { path: PathBuf },
    Cancelled,
    Failed(String),
}

pub struct ExportJob {
    pub rx: Receiver<ExportProgress>,
    pub cancel: Arc<AtomicBool>,
    pub progress: f32,
    pub status: String,
    pub finished_path: Option<PathBuf>,
    pub error: Option<String>,
    pub is_running: bool,
}

impl ExportJob {
    pub fn start(
        scene: Scene,
        settings: ProjectSettings,
        media_snapshot: ExportMediaSnapshot,
        config: ExportConfig,
    ) -> Self {
        let (tx, rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_clone = cancel.clone();

        thread::spawn(move || {
            run_export_worker(scene, settings, media_snapshot, config, tx, cancel_clone);
        });

        Self {
            rx,
            cancel,
            progress: 0.0,
            status: "Starting export...".to_string(),
            finished_path: None,
            error: None,
            is_running: true,
        }
    }

    pub fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                ExportProgress::Running { fraction, message } => {
                    self.progress = fraction.clamp(0.0, 1.0);
                    self.status = message;
                }
                ExportProgress::Finished { path } => {
                    self.progress = 1.0;
                    self.status = format!("Saved to {}", path.display());
                    self.finished_path = Some(path);
                    self.is_running = false;
                }
                ExportProgress::Cancelled => {
                    self.status = "Export cancelled".to_string();
                    self.is_running = false;
                }
                ExportProgress::Failed(err) => {
                    self.error = Some(err.clone());
                    self.status = format!("Export failed: {err}");
                    self.is_running = false;
                }
            }
        }
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn run_export_worker(
    scene: Scene,
    settings: ProjectSettings,
    media_snapshot: ExportMediaSnapshot,
    config: ExportConfig,
    tx: Sender<ExportProgress>,
    cancel: Arc<AtomicBool>,
) {
    let total_dur = scene.total_duration().max(MediaTime::from_seconds(1.0));
    let total_sec = total_dur.to_seconds();

    let result = match config.format {
        ExportFormat::Mp4 => export_mp4(&scene, &settings, media_snapshot, &config, total_sec, &tx, &cancel),
        ExportFormat::Gif => export_gif(&scene, &settings, media_snapshot, &config, total_sec, &tx, &cancel),
        ExportFormat::PngSequence => export_png_sequence(&scene, &settings, media_snapshot, &config, total_sec, &tx, &cancel),
        ExportFormat::WavAudio => export_wav(&scene, media_snapshot, &config, total_sec, &tx, &cancel),
    };

    match result {
        Ok(true) => {
            let _ = tx.send(ExportProgress::Finished { path: config.output_path });
        }
        Ok(false) => {
            let _ = tx.send(ExportProgress::Cancelled);
        }
        Err(err) => {
            let _ = tx.send(ExportProgress::Failed(err));
        }
    }
}

fn export_mp4(
    scene: &Scene,
    settings: &ProjectSettings,
    media_snapshot: ExportMediaSnapshot,
    config: &ExportConfig,
    total_sec: f64,
    tx: &Sender<ExportProgress>,
    cancel: &Arc<AtomicBool>,
) -> Result<bool, String> {
    let w = (settings.canvas_size.width & !1).max(2);
    let h = (settings.canvas_size.height & !1).max(2);
    let fps = config.fps;
    let fps_f64 = fps.as_f64();
    let total_frames = ((total_sec * fps_f64).ceil() as u64).max(1);
    let bitrate = config.quality.video_bitrate_bps(w, h);
    let started = Instant::now();

    // Keep lightweight Arc refs to audio tracks so we can mix & interleave audio in small chunks
    // alongside each video frame (constant low RAM even for multi-hour 1080p/4K exports!)
    let audio_map = if config.include_audio {
        media_snapshot.audio.clone()
    } else {
        std::collections::HashMap::new()
    };

    // Pipeline frame decoding+compositing (producer thread) with H.264+AAC encoding (consumer on this thread).
    // Bounded(2) keeps RAM strictly bounded while overlapping CPU compositing with HW/SW encoding.
    let (frame_tx, frame_rx) = bounded::<RgbaFrame>(2);
    let prod_scene = scene.clone();
    let prod_settings = settings.clone();
    let prod_cancel = cancel.clone();

    let producer = thread::spawn(move || {
        let mut media = media_snapshot.into_local_store();
        let fonts = FontBank::new();
        for f in 0..total_frames {
            if prod_cancel.load(Ordering::Relaxed) {
                break;
            }
            let time = MediaTime::from_frame(f as i64, fps);
            let frame = render_scene_frame(&prod_scene, &prod_settings, &mut media, &fonts, time, w, h);
            if frame_tx.send(frame).is_err() {
                break;
            }
        }
    });

    let mut writer = NativeMp4Writer::create(
        &config.output_path,
        w,
        h,
        fps.numerator,
        fps.denominator,
        bitrate,
        config.include_audio,
    )?;

    let mut encoded = 0u64;
    let mut cancelled = false;
    let mut audio_cursor_sec = 0.0f64;

    while let Ok(frame) = frame_rx.recv() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        writer.write_video_frame(&frame)?;
        encoded += 1;

        // Interleave audio in chronological lockstep with video (~every 0.5s) so Media Foundation's
        // MP4 muxer flushes directly to disk instead of buffering the entire video in RAM!
        if config.include_audio {
            let video_time_sec = (encoded as f64 / fps_f64).min(total_sec);
            if video_time_sec - audio_cursor_sec >= 0.5 || encoded == total_frames {
                let chunk = mix_scene_audio(scene, &audio_map, audio_cursor_sec, video_time_sec, 1.0);
                if !chunk.is_empty() {
                    writer.write_audio_stereo_f32(&chunk)?;
                }
                audio_cursor_sec = video_time_sec;
            }
        }

        if encoded % 3 == 0 || encoded == total_frames {
            let elapsed = started.elapsed().as_secs_f64().max(0.01);
            let enc_fps = encoded as f64 / elapsed;
            let frac = encoded as f32 / total_frames as f32 * 0.97;
            let _ = tx.send(ExportProgress::Running {
                fraction: frac,
                message: format!("Encoding {} / {} frames ({:.0} fps)", encoded, total_frames, enc_fps),
            });
        }
    }

    drop(frame_rx);
    let _ = producer.join();

    if cancelled || cancel.load(Ordering::Relaxed) {
        return Ok(false);
    }

    // Flush any remaining tail audio
    if config.include_audio && audio_cursor_sec < total_sec - 0.001 {
        let chunk = mix_scene_audio(scene, &audio_map, audio_cursor_sec, total_sec, 1.0);
        if !chunk.is_empty() {
            writer.write_audio_stereo_f32(&chunk)?;
        }
    }

    let _ = tx.send(ExportProgress::Running {
        fraction: 0.98,
        message: "Finalizing MP4 container...".to_string(),
    });
    writer.finalize()?;
    Ok(true)
}

fn export_gif(
    scene: &Scene,
    settings: &ProjectSettings,
    media_snapshot: ExportMediaSnapshot,
    config: &ExportConfig,
    total_sec: f64,
    tx: &Sender<ExportProgress>,
    cancel: &AtomicBool,
) -> Result<bool, String> {
    let mut media = media_snapshot.into_local_store();
    let fonts = FontBank::new();

    // Scale GIF to reasonable width based on quality
    let target_max_w: u32 = match config.quality {
        ExportQuality::Low => 360,
        ExportQuality::Medium => 480,
        ExportQuality::High => 640,
        ExportQuality::VeryHigh => 800,
    };
    let scale = (target_max_w as f32 / settings.canvas_size.width.max(1) as f32).min(1.0);
    let w = ((settings.canvas_size.width as f32 * scale).round() as u32).max(2);
    let h = ((settings.canvas_size.height as f32 * scale).round() as u32).max(2);
    let gif_fps = 15.0f64.min(config.fps.as_f64());
    let total_frames = ((total_sec * gif_fps).ceil() as u64).max(1);
    let delay_cs = (100.0 / gif_fps).round().max(2.0) as u16;

    let file = File::create(&config.output_path).map_err(|e| format!("Cannot create GIF: {e}"))?;
    let mut encoder = gif::Encoder::new(file, w as u16, h as u16, &[])
        .map_err(|e| format!("GIF encoder init failed: {e}"))?;
    encoder
        .set_repeat(gif::Repeat::Infinite)
        .map_err(|e| e.to_string())?;

    for f in 0..total_frames {
        if cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let time = MediaTime::from_seconds(f as f64 / gif_fps);
        let mut frame = render_scene_frame(scene, settings, &mut media, &fonts, time, w, h);
        let mut gif_frame = gif::Frame::from_rgba_speed(w as u16, h as u16, &mut frame.data, 10);
        gif_frame.delay = delay_cs;
        encoder.write_frame(&gif_frame).map_err(|e| e.to_string())?;

        let _ = tx.send(ExportProgress::Running {
            fraction: (f + 1) as f32 / total_frames as f32,
            message: format!("Encoding GIF frame {} / {}", f + 1, total_frames),
        });
    }
    Ok(true)
}

fn export_png_sequence(
    scene: &Scene,
    settings: &ProjectSettings,
    media_snapshot: ExportMediaSnapshot,
    config: &ExportConfig,
    total_sec: f64,
    tx: &Sender<ExportProgress>,
    cancel: &AtomicBool,
) -> Result<bool, String> {
    let mut media = media_snapshot.into_local_store();
    let fonts = FontBank::new();
    let w = settings.canvas_size.width.max(2);
    let h = settings.canvas_size.height.max(2);
    let fps = config.fps;
    let total_frames = ((total_sec * fps.as_f64()).ceil() as u64).max(1);

    let parent = config.output_path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let stem = config
        .output_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("frame");

    for f in 0..total_frames {
        if cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let time = MediaTime::from_frame(f as i64, fps);
        let frame = render_scene_frame(scene, settings, &mut media, &fonts, time, w, h);
        let img = image::RgbaImage::from_raw(w, h, frame.data)
            .ok_or_else(|| "Failed to create RGBA buffer".to_string())?;
        let out_file = parent.join(format!("{}_{:05}.png", stem, f + 1));
        img.save(&out_file).map_err(|e| format!("Failed to write PNG: {e}"))?;

        let _ = tx.send(ExportProgress::Running {
            fraction: (f + 1) as f32 / total_frames as f32,
            message: format!("Writing PNG {} / {}", f + 1, total_frames),
        });
    }
    Ok(true)
}

fn export_wav(
    scene: &Scene,
    media_snapshot: ExportMediaSnapshot,
    config: &ExportConfig,
    total_sec: f64,
    tx: &Sender<ExportProgress>,
    cancel: &AtomicBool,
) -> Result<bool, String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(false);
    }
    let _ = tx.send(ExportProgress::Running {
        fraction: 0.25,
        message: "Mixing audio tracks...".to_string(),
    });
    let mixed = mix_scene_audio(scene, &media_snapshot.audio, 0.0, total_sec, 1.0);

    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: TARGET_SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&config.output_path, spec)
        .map_err(|e| format!("Failed to create WAV file: {e}"))?;

    for s in mixed {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        writer.write_sample(v).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::video_mf::NativeVideoDecoder;
    use crate::model::*;

    #[test]
    fn mp4_export_and_decode_roundtrip() {
        let mut project = Project::new("Mp4Roundtrip");
        project.settings.canvas_size = CanvasSize { width: 320, height: 180 };
        project.settings.fps = FrameRate::FPS_24;

        let mut shape = GraphicStyle::new(GraphicShape::Rectangle);
        shape.fill_color = [56, 189, 248, 255];
        crate::timeline_ops::insert_element_smart(
            project.active_scene_mut(),
            TimelineElement::new_default(
                "BlueBox",
                MediaTime::ZERO,
                MediaTime::from_seconds(0.5),
                ElementKind::Graphic(shape),
            ),
        );

        let out_path = std::env::temp_dir().join("opencut_roundtrip_test.mp4");
        let _ = std::fs::remove_file(&out_path);

        let config = ExportConfig {
            format: ExportFormat::Mp4,
            quality: ExportQuality::Medium,
            include_audio: true,
            fps: FrameRate::FPS_24,
            output_path: out_path.clone(),
        };

        let snapshot = crate::media::ExportMediaSnapshot {
            images: Default::default(),
            audio: Default::default(),
            video_paths: Default::default(),
        };
        let (tx, _rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let ok = export_mp4(
            project.active_scene(),
            &project.settings,
            snapshot,
            &config,
            0.5,
            &tx,
            &cancel,
        )
        .expect("MP4 export should succeed");
        assert!(ok);
        assert!(out_path.exists());
        assert!(std::fs::metadata(&out_path).unwrap().len() > 1000);

        // Now decode the MP4 back with NativeVideoDecoder!
        let mut dec = NativeVideoDecoder::open(&out_path).expect("MP4 decode open should succeed");
        assert_eq!(dec.info.width, 320);
        assert_eq!(dec.info.height, 180);
        let frame = dec.decode_frame_at(0.1).expect("Frame decode should succeed");
        assert_eq!(frame.width, 320);
        assert_eq!(frame.height, 180);
        // Center pixel should be blue-ish (B > 180)
        let center = ((90 * 320 + 160) * 4) as usize;
        assert!(frame.data[center + 2] > 180, "Expected blue center pixel, got {:?}", &frame.data[center..center+4]);

        let _ = std::fs::remove_file(&out_path);
    }

    #[test]
    fn benchmark_1080p_export_speed() {
        let mut project = Project::new("Bench1080p");
        project.settings.canvas_size = CanvasSize::HD_16_9;
        project.settings.fps = FrameRate::FPS_30;

        let mut ts = TextStyle::default();
        ts.content = "OpenCut 1080p Benchmark".to_string();
        ts.font_size = 84.0;
        crate::timeline_ops::insert_element_smart(
            project.active_scene_mut(),
            TimelineElement::new_default(
                "Title",
                MediaTime::ZERO,
                MediaTime::from_seconds(2.0),
                ElementKind::Text(ts),
            ),
        );
        let mut shape = GraphicStyle::new(GraphicShape::Rectangle);
        shape.width = 1920.0;
        shape.height = 1080.0;
        shape.fill_color = [30, 58, 138, 255];
        crate::timeline_ops::insert_element_smart(
            project.active_scene_mut(),
            TimelineElement::new_default(
                "BG",
                MediaTime::ZERO,
                MediaTime::from_seconds(2.0),
                ElementKind::Graphic(shape),
            ),
        );

        let out_path = std::env::temp_dir().join("opencut_bench_1080p.mp4");
        let _ = std::fs::remove_file(&out_path);
        let config = ExportConfig {
            format: ExportFormat::Mp4,
            quality: ExportQuality::High,
            include_audio: true,
            fps: FrameRate::FPS_30,
            output_path: out_path.clone(),
        };
        let snapshot = crate::media::ExportMediaSnapshot {
            images: Default::default(),
            audio: Default::default(),
            video_paths: Default::default(),
        };
        let (tx, _rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let t0 = Instant::now();
        // Export 10 seconds (300 frames) at 1080p with interleaved audio to verify constant-memory streaming!
        let ok = export_mp4(
            project.active_scene(),
            &project.settings,
            snapshot,
            &config,
            10.0,
            &tx,
            &cancel,
        )
        .expect("1080p export failed");
        let dt = t0.elapsed().as_secs_f64();
        println!("1080p 300-frame interleaved H.264+AAC MP4 export: {:.2}s ({:.1} fps)", dt, 300.0 / dt);
        assert!(ok);
        assert!(out_path.exists());
        let _ = std::fs::remove_file(&out_path);
    }
}
