use crate::model::{ElementKind, Scene};
use crate::time::MediaTime;
#[cfg(windows)]
use rodio::{OutputStream, OutputStreamHandle, Sink, buffer::SamplesBuffer};
use std::collections::HashMap;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const TARGET_SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Debug)]
pub struct AudioData {
    /// Interleaved stereo f32 samples at `sample_rate`
    pub samples: Arc<Vec<f32>>,
    pub sample_rate: u32,
    pub duration_sec: f64,
    /// Normalized peak amplitudes (0.0..1.0) downsampled for fast timeline waveform drawing
    pub waveform_peaks: Arc<Vec<f32>>,
}

impl AudioData {
    pub fn from_stereo_samples(samples: Vec<f32>, sample_rate: u32) -> Self {
        let frames = samples.len() / 2;
        let duration_sec = frames as f64 / sample_rate.max(1) as f64;
        let waveform_peaks = compute_waveform_peaks(&samples, 1024);
        Self {
            samples: Arc::new(samples),
            sample_rate,
            duration_sec,
            waveform_peaks: Arc::new(waveform_peaks),
        }
    }

    pub fn sample_stereo_at(&self, time_sec: f64) -> (f32, f32) {
        if time_sec < 0.0 || self.samples.len() < 2 {
            return (0.0, 0.0);
        }
        let f_idx = time_sec * self.sample_rate as f64;
        let idx = f_idx as usize;
        let frames = self.samples.len() / 2;
        if idx >= frames {
            return (0.0, 0.0);
        }
        let frac = (f_idx - idx as f64) as f32;
        let l0 = self.samples[idx * 2];
        let r0 = self.samples[idx * 2 + 1];
        if idx + 1 < frames {
            let l1 = self.samples[(idx + 1) * 2];
            let r1 = self.samples[(idx + 1) * 2 + 1];
            (l0 + (l1 - l0) * frac, r0 + (r1 - r0) * frac)
        } else {
            (l0, r0)
        }
    }
}

pub fn compute_waveform_peaks(stereo_samples: &[f32], num_bins: usize) -> Vec<f32> {
    let frames = stereo_samples.len() / 2;
    if frames == 0 || num_bins == 0 {
        return vec![0.0; num_bins.max(1)];
    }
    let bins = num_bins.min(frames.max(1));
    let mut peaks = vec![0.0f32; bins];
    for (bin_idx, peak_out) in peaks.iter_mut().enumerate() {
        let start = (bin_idx * frames) / bins;
        let end = (((bin_idx + 1) * frames) / bins).max(start + 1).min(frames);
        let mut max_amp = 0.0f32;
        let stride = ((end - start) / 64).max(1);
        let mut i = start;
        while i < end {
            let l = stereo_samples[i * 2].abs();
            let r = stereo_samples[i * 2 + 1].abs();
            max_amp = max_amp.max(l).max(r);
            i += stride;
        }
        *peak_out = max_amp.min(1.0);
    }
    peaks
}

/// Decodes any audio file supported by Symphonia (WAV, MP3, OGG, FLAC, AAC/M4A) into stereo 48kHz f32.
pub fn decode_audio_file(path: &Path) -> Result<AudioData, String> {
    let file = File::open(path).map_err(|e| format!("Failed to open audio file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("Unsupported audio format: {e}"))?;

    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL)
        .ok_or_else(|| "No decodable audio track found".to_string())?;

    let track_id = track.id;
    let src_sample_rate = track.codec_params.sample_rate.unwrap_or(TARGET_SAMPLE_RATE);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Failed to initialize audio decoder: {e}"))?;

    let mut stereo_raw: Vec<f32> = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(ref e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymphoniaError::ResetRequired) => break,
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                let channels = spec.channels.count().max(1);
                let buf = sample_buf.get_or_insert_with(|| {
                    SampleBuffer::<f32>::new(decoded.capacity() as u64, spec)
                });
                buf.copy_interleaved_ref(decoded);
                let samples = buf.samples();
                let frames = samples.len() / channels;
                stereo_raw.reserve(frames * 2);
                for f in 0..frames {
                    let l = samples[f * channels];
                    let r = if channels >= 2 { samples[f * channels + 1] } else { l };
                    stereo_raw.push(l);
                    stereo_raw.push(r);
                }
            }
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }

    if stereo_raw.is_empty() {
        return Err("Audio stream contained no samples".to_string());
    }

    let resampled = if src_sample_rate != TARGET_SAMPLE_RATE {
        resample_stereo(&stereo_raw, src_sample_rate, TARGET_SAMPLE_RATE)
    } else {
        stereo_raw
    };

    Ok(AudioData::from_stereo_samples(resampled, TARGET_SAMPLE_RATE))
}

pub fn resample_stereo(input: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    let src_frames = input.len() / 2;
    if src_frames == 0 || src_rate == 0 || dst_rate == 0 {
        return Vec::new();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let dst_frames = ((src_frames as f64) / ratio).round() as usize;
    let mut out = Vec::with_capacity(dst_frames * 2);
    for i in 0..dst_frames {
        let pos = i as f64 * ratio;
        let idx = (pos as usize).min(src_frames.saturating_sub(1));
        let next = (idx + 1).min(src_frames.saturating_sub(1));
        let frac = (pos - idx as f64) as f32;
        let l = input[idx * 2] + (input[next * 2] - input[idx * 2]) * frac;
        let r = input[idx * 2 + 1] + (input[next * 2 + 1] - input[idx * 2 + 1]) * frac;
        out.push(l);
        out.push(r);
    }
    out
}

/// Mixes all audible timeline tracks (Audio tracks + Video tracks with enabled source audio)
/// over `[start_sec, end_sec)` at 48kHz interleaved stereo f32.
pub fn mix_scene_audio(
    scene: &Scene,
    audio_map: &HashMap<String, AudioData>,
    start_sec: f64,
    end_sec: f64,
    master_volume: f32,
) -> Vec<f32> {
    let dur = (end_sec - start_sec).max(0.0);
    let total_frames = (dur * TARGET_SAMPLE_RATE as f64).ceil() as usize;
    if total_frames == 0 {
        return Vec::new();
    }
    let mut mix = vec![0.0f32; total_frames * 2];

    for track in &scene.tracks {
        if track.muted {
            continue;
        }
        for el in &track.elements {
            let (media_id, speed) = match &el.kind {
                ElementKind::Audio { media_id, speed, muted, .. } => {
                    if *muted { continue; }
                    (media_id, (*speed).max(0.1))
                }
                ElementKind::Video { media_id, source_audio_enabled, speed, .. } => {
                    if !*source_audio_enabled || el.hidden { continue; }
                    (media_id, (*speed).max(0.1))
                }
                _ => continue,
            };

            let Some(audio) = audio_map.get(media_id) else {
                continue;
            };

            let el_start = el.start_time.to_seconds();
            let el_end = el.end_time().to_seconds();
            let overlap_start = start_sec.max(el_start);
            let overlap_end = end_sec.min(el_end);
            if overlap_end <= overlap_start {
                continue;
            }

            let trim_start_sec = el.trim_start.to_seconds();
            let first_frame = ((overlap_start - start_sec) * TARGET_SAMPLE_RATE as f64).floor() as usize;
            let last_frame = (((overlap_end - start_sec) * TARGET_SAMPLE_RATE as f64).ceil() as usize).min(total_frames);

            // Evaluate volume envelope in small 256-sample blocks for high speed
            let block = 256;
            let mut f = first_frame;
            while f < last_frame {
                let block_end = (f + block).min(last_frame);
                let mid_time = start_sec + (f as f64 + (block_end - f) as f64 * 0.5) / TARGET_SAMPLE_RATE as f64;
                let gain = el.evaluated_volume(MediaTime::from_seconds(mid_time)) * master_volume;
                if gain > 1e-4 {
                    for i in f..block_end {
                        let t = start_sec + i as f64 / TARGET_SAMPLE_RATE as f64;
                        let local = t - el_start;
                        let src_t = trim_start_sec + local * speed as f64;
                        let (l, r) = audio.sample_stereo_at(src_t);
                        mix[i * 2] += l * gain;
                        mix[i * 2 + 1] += r * gain;
                    }
                }
                f = block_end;
            }
        }
    }

    // Soft-clip master bus
    for s in &mut mix {
        if *s > 1.0 || *s < -1.0 {
            *s = s.tanh();
        }
    }
    mix
}

/// Real-time audio player backed by Rodio on Windows.
#[cfg(windows)]
pub struct AudioPlaybackEngine {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    sink: Option<Sink>,
    pub master_volume: f32,
    pub muted: bool,
}

#[cfg(windows)]
impl AudioPlaybackEngine {
    pub fn new() -> Self {
        match OutputStream::try_default() {
            Ok((stream, handle)) => Self {
                _stream: Some(stream),
                handle: Some(handle),
                sink: None,
                master_volume: 1.0,
                muted: false,
            },
            Err(_) => Self {
                _stream: None,
                handle: None,
                sink: None,
                master_volume: 1.0,
                muted: false,
            },
        }
    }

    pub fn start_playback(&mut self, samples: Vec<f32>) {
        self.stop();
        if samples.is_empty() || self.muted {
            return;
        }
        let Some(handle) = &self.handle else { return; };
        if let Ok(sink) = Sink::try_new(handle) {
            sink.set_volume(self.master_volume);
            let source = SamplesBuffer::new(2, TARGET_SAMPLE_RATE, samples);
            sink.append(source);
            sink.play();
            self.sink = Some(sink);
        }
    }

    pub fn stop(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
    }

    pub fn set_volume(&mut self, vol: f32) {
        self.master_volume = vol.clamp(0.0, 2.0);
        if let Some(sink) = &self.sink {
            sink.set_volume(if self.muted { 0.0 } else { self.master_volume });
        }
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if let Some(sink) = &self.sink {
            sink.set_volume(if self.muted { 0.0 } else { self.master_volume });
        }
    }

    pub fn preview_sound(&mut self, audio: &AudioData) {
        self.start_playback((*audio.samples).clone());
    }
}

/// Real-time audio player on Linux using Ubuntu's built-in PipeWire/PulseAudio (`paplay` / `pw-play` / `aplay`).
#[cfg(not(windows))]
pub struct AudioPlaybackEngine {
    child: Option<std::process::Child>,
    pub master_volume: f32,
    pub muted: bool,
}

#[cfg(not(windows))]
impl AudioPlaybackEngine {
    pub fn new() -> Self {
        Self {
            child: None,
            master_volume: 1.0,
            muted: false,
        }
    }

    pub fn start_playback(&mut self, samples: Vec<f32>) {
        self.stop();
        if samples.is_empty() || self.muted {
            return;
        }
        let vol = self.master_volume;
        let mut pcm_bytes = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            let v = ((s * vol).clamp(-1.0, 1.0) * 32767.0) as i16;
            pcm_bytes.extend_from_slice(&v.to_le_bytes());
        }

        use std::io::Write;
        use std::process::{Command, Stdio};

        let spawned = Command::new("paplay")
            .args([
                "--raw",
                "--rate=48000",
                "--channels=2",
                "--format=s16le",
                "--client-name=OpenCut",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .or_else(|_| {
                Command::new("aplay")
                    .args(["-q", "-t", "raw", "-f", "S16_LE", "-r", "48000", "-c", "2"])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
            });

        if let Ok(mut child) = spawned {
            if let Some(mut stdin) = child.stdin.take() {
                std::thread::spawn(move || {
                    let _ = stdin.write_all(&pcm_bytes);
                });
            }
            self.child = Some(child);
        }
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn set_volume(&mut self, vol: f32) {
        self.master_volume = vol.clamp(0.0, 2.0);
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if muted {
            self.stop();
        }
    }

    pub fn preview_sound(&mut self, audio: &AudioData) {
        self.start_playback((*audio.samples).clone());
    }
}

#[cfg(not(windows))]
impl Drop for AudioPlaybackEngine {
    fn drop(&mut self) {
        self.stop();
    }
}
