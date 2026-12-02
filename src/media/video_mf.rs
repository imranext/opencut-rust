use crate::media::audio::{AudioData, TARGET_SAMPLE_RATE};
use std::path::Path;
#[cfg(windows)]
use std::sync::Once;

#[derive(Clone, Debug)]
pub struct RgbaFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl RgbaFrame {
    pub fn new_solid(width: u32, height: u32, color: [u8; 4]) -> Self {
        let mut data = vec![0u8; (width * height * 4) as usize];
        for px in data.chunks_exact_mut(4) {
            px.copy_from_slice(&color);
        }
        Self { width, height, data }
    }

    pub fn resize_bilinear(&self, new_w: u32, new_h: u32) -> Self {
        if self.width == new_w && self.height == new_h {
            return self.clone();
        }
        let img = image::RgbaImage::from_raw(self.width, self.height, self.data.clone())
            .unwrap_or_else(|| image::RgbaImage::new(self.width.max(1), self.height.max(1)));
        let resized = image::imageops::resize(
            &img,
            new_w.max(1),
            new_h.max(1),
            image::imageops::FilterType::Triangle,
        );
        Self {
            width: resized.width(),
            height: resized.height(),
            data: resized.into_raw(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct VideoProbeInfo {
    pub width: u32,
    pub height: u32,
    pub duration_sec: f64,
    pub fps: f64,
    pub has_audio: bool,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::{HSTRING, Interface};

    static MF_INIT: Once = Once::new();

    pub fn ensure_mf_initialized() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        MF_INIT.call_once(|| unsafe {
            let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
        });
    }

    fn unpack_u64_pair(val: u64) -> (u32, u32) {
        ((val >> 32) as u32, (val & 0xFFFF_FFFF) as u32)
    }

    fn pack_u64_pair(hi: u32, lo: u32) -> u64 {
        ((hi as u64) << 32) | (lo as u64)
    }

    fn read_display_aperture(mt: &IMFMediaType, coded_w: u32, coded_h: u32) -> (u32, u32, u32, u32) {
        unsafe {
            let mut area = MFVideoArea::default();
            let dst = std::slice::from_raw_parts_mut(
                (&mut area as *mut MFVideoArea) as *mut u8,
                std::mem::size_of::<MFVideoArea>(),
            );
            if mt.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, dst, None).is_ok()
                || mt.GetBlob(&MF_MT_GEOMETRIC_APERTURE, dst, None).is_ok()
            {
                let ox = (area.OffsetX.value.max(0) as u32).min(coded_w.saturating_sub(1));
                let oy = (area.OffsetY.value.max(0) as u32).min(coded_h.saturating_sub(1));
                let aw = (area.Area.cx.max(1) as u32).min(coded_w.saturating_sub(ox));
                let ah = (area.Area.cy.max(1) as u32).min(coded_h.saturating_sub(oy));
                if aw > 0 && ah > 0 {
                    return (ox, oy, aw, ah);
                }
            }
        }
        (0, 0, coded_w.max(1), coded_h.max(1))
    }

    fn create_video_reader(path: &Path) -> Result<(IMFSourceReader, VideoProbeInfo, i32, u32, u32, u32, u32), String> {
        ensure_mf_initialized();
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 2).map_err(|e| format!("MFCreateAttributes: {e}"))?;
            let attrs = attrs.ok_or("MFCreateAttributes returned None")?;
            let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);

            let url = HSTRING::from(path.as_os_str());
            let reader = MFCreateSourceReaderFromURL(&url, &attrs)
                .map_err(|e| format!("Failed to open video with Media Foundation: {e}"))?;

            // Select video stream and probe native properties
            let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
            reader
                .SetStreamSelection(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, true)
                .map_err(|e| format!("No video stream found: {e}"))?;

            let has_audio = reader
                .GetNativeMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, 0)
                .is_ok();

            let native_type = reader
                .GetNativeMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0)
                .map_err(|e| format!("Failed to read video media type: {e}"))?;

            let frame_size = native_type.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(pack_u64_pair(1920, 1080));
            let (width, height) = unpack_u64_pair(frame_size);

            let fps = native_type
                .GetUINT64(&MF_MT_FRAME_RATE)
                .map(|v| {
                    let (n, d) = unpack_u64_pair(v);
                    if d > 0 { n as f64 / d as f64 } else { 30.0 }
                })
                .unwrap_or(30.0);

            let duration_sec = reader
                .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                .ok()
                .and_then(|pv| i64::try_from(&pv).ok())
                .map(|hns| hns as f64 / 10_000_000.0)
                .unwrap_or(5.0)
                .max(0.1);

            // Configure output type to RGB32 (32-bit BGRX)
            let out_type = MFCreateMediaType().map_err(|e| format!("MFCreateMediaType: {e}"))?;
            out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| e.to_string())?;
            out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| e.to_string())?;
            reader
                .SetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, None, &out_type)
                .map_err(|e| format!("Failed to configure RGB32 output: {e}"))?;

            let current_type = reader
                .GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
                .map_err(|e| e.to_string())?;
            let (cur_w, cur_h) = current_type
                .GetUINT64(&MF_MT_FRAME_SIZE)
                .map(unpack_u64_pair)
                .unwrap_or((width, height));

            let (crop_x, crop_y, vis_w, vis_h) = read_display_aperture(&current_type, cur_w, cur_h);

            let stride = current_type
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map(|v| v as i32)
                .unwrap_or((cur_w * 4) as i32);

            Ok((
                reader,
                VideoProbeInfo {
                    width: vis_w.max(1),
                    height: vis_h.max(1),
                    duration_sec,
                    fps: if fps.is_finite() && fps > 0.5 && fps < 240.0 { fps } else { 30.0 },
                    has_audio,
                },
                stride,
                cur_w.max(1),
                cur_h.max(1),
                crop_x,
                crop_y,
            ))
        }
    }

    pub struct NativeVideoDecoder {
        reader: IMFSourceReader,
        pub info: VideoProbeInfo,
        stride: i32,
        coded_width: u32,
        coded_height: u32,
        crop_x: u32,
        crop_y: u32,
        last_timestamp_hns: i64,
        last_frame: Option<RgbaFrame>,
    }

    impl NativeVideoDecoder {
        pub fn open(path: &Path) -> Result<Self, String> {
            let (reader, info, stride, coded_width, coded_height, crop_x, crop_y) =
                create_video_reader(path)?;
            Ok(Self {
                reader,
                info,
                stride,
                coded_width,
                coded_height,
                crop_x,
                crop_y,
                last_timestamp_hns: i64::MIN,
                last_frame: None,
            })
        }

        pub fn decode_frame_at(&mut self, time_sec: f64) -> Result<RgbaFrame, String> {
            let clamped = time_sec.clamp(0.0, (self.info.duration_sec - 0.001).max(0.0));
            let target_hns = (clamped * 10_000_000.0).round() as i64;
            let frame_hns = (10_000_000.0 / self.info.fps.max(1.0)).round() as i64;

            // If we already decoded this exact frame, return cached copy immediately
            if let Some(ref frame) = self.last_frame {
                if (target_hns - self.last_timestamp_hns).abs() < frame_hns / 2 {
                    return Ok(frame.clone());
                }
            }

            // Decide whether we need to seek or just step forward
            let need_seek = self.last_timestamp_hns == i64::MIN
                || target_hns < self.last_timestamp_hns
                || (target_hns - self.last_timestamp_hns) > frame_hns * 12;

            unsafe {
                if need_seek {
                    let seek_pos = PROPVARIANT::from(target_hns);
                    let _ = self.reader.SetCurrentPosition(&windows::core::GUID::zeroed(), &seek_pos);
                    self.last_timestamp_hns = i64::MIN;
                }

                let mut best_frame: Option<RgbaFrame> = self.last_frame.clone();
                for _ in 0..90 {
                    let mut flags: u32 = 0;
                    let mut timestamp: i64 = 0;
                    let mut sample: Option<IMFSample> = None;

                    let hr = self.reader.ReadSample(
                        MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                        0,
                        None,
                        Some(&mut flags),
                        Some(&mut timestamp),
                        Some(&mut sample),
                    );
                    if hr.is_err() {
                        break;
                    }
                    if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
                        if let Ok(ct) = self.reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32) {
                            if let Ok(sz) = ct.GetUINT64(&MF_MT_FRAME_SIZE) {
                                let (w, h) = unpack_u64_pair(sz);
                                self.coded_width = w.max(1);
                                self.coded_height = h.max(1);
                                let (cx, cy, vw, vh) = read_display_aperture(&ct, self.coded_width, self.coded_height);
                                self.crop_x = cx;
                                self.crop_y = cy;
                                self.info.width = vw;
                                self.info.height = vh;
                            }
                            if let Ok(st) = ct.GetUINT32(&MF_MT_DEFAULT_STRIDE) {
                                self.stride = st as i32;
                            }
                        }
                    }
                    if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                        break;
                    }
                    let Some(sample) = sample else {
                        continue;
                    };

                    if let Ok(frame) = sample_to_rgba(
                        &sample,
                        self.coded_width,
                        self.coded_height,
                        self.crop_x,
                        self.crop_y,
                        self.info.width,
                        self.info.height,
                        self.stride,
                    ) {
                        self.last_timestamp_hns = timestamp;
                        best_frame = Some(frame);
                        if timestamp + frame_hns / 2 >= target_hns {
                            break;
                        }
                    }
                }

                if let Some(frame) = best_frame {
                    self.last_frame = Some(frame.clone());
                    Ok(frame)
                } else {
                    Ok(RgbaFrame::new_solid(self.info.width, self.info.height, [0, 0, 0, 255]))
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn sample_to_rgba(
        sample: &IMFSample,
        coded_w: u32,
        coded_h: u32,
        crop_x: u32,
        crop_y: u32,
        vis_w: u32,
        vis_h: u32,
        default_stride: i32,
    ) -> Result<RgbaFrame, String> {
        let buffer = unsafe { sample.ConvertToContiguousBuffer().map_err(|e| e.to_string())? };
        let w = vis_w as usize;
        let h = vis_h as usize;
        let ox = crop_x as usize;
        let oy = crop_y as usize;
        let ch = coded_h as usize;
        let mut rgba = vec![0u8; w * h * 4];

        // Prefer IMF2DBuffer if available for exact pitch
        if let Ok(buf2d) = buffer.cast::<IMF2DBuffer>() {
            let mut scanline0: *mut u8 = std::ptr::null_mut();
            let mut pitch: i32 = 0;
            if unsafe { buf2d.Lock2D(&mut scanline0, &mut pitch) }.is_ok() {
                for y in 0..h {
                    let row_ptr = unsafe { scanline0.offset((y + oy) as isize * pitch as isize) };
                    let src_row = unsafe { std::slice::from_raw_parts(row_ptr, (ox + w) * 4) };
                    let dst_row = &mut rgba[y * w * 4..(y + 1) * w * 4];
                    for x in 0..w {
                        let s = (ox + x) * 4;
                        let d = x * 4;
                        dst_row[d] = src_row[s + 2];     // R
                        dst_row[d + 1] = src_row[s + 1]; // G
                        dst_row[d + 2] = src_row[s];     // B
                        dst_row[d + 3] = 255;            // A
                    }
                }
                let _ = unsafe { buf2d.Unlock2D() };
                return Ok(RgbaFrame { width: vis_w, height: vis_h, data: rgba });
            }
        }

        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut max_len: u32 = 0;
        let mut cur_len: u32 = 0;
        unsafe { buffer.Lock(&mut ptr, Some(&mut max_len), Some(&mut cur_len)) }
            .map_err(|e| e.to_string())?;

        let raw = unsafe { std::slice::from_raw_parts(ptr, cur_len as usize) };
        let abs_stride = default_stride.unsigned_abs().max(coded_w * 4) as usize;
        let bottom_up = default_stride < 0;

        for y in 0..h {
            let src_y = if bottom_up {
                ch.saturating_sub(1).saturating_sub(y + oy)
            } else {
                y + oy
            };
            let row_off = src_y * abs_stride;
            if row_off + (ox + w) * 4 > raw.len() {
                break;
            }
            let src_row = &raw[row_off..row_off + (ox + w) * 4];
            let dst_row = &mut rgba[y * w * 4..(y + 1) * w * 4];
            for x in 0..w {
                let s = (ox + x) * 4;
                let d = x * 4;
                dst_row[d] = src_row[s + 2];
                dst_row[d + 1] = src_row[s + 1];
                dst_row[d + 2] = src_row[s];
                dst_row[d + 3] = 255;
            }
        }
        let _ = unsafe { buffer.Unlock() };
        Ok(RgbaFrame { width: vis_w, height: vis_h, data: rgba })
    }

    #[allow(dead_code)]
    pub fn probe_video(path: &Path) -> Result<VideoProbeInfo, String> {
        let (_, info, ..) = create_video_reader(path)?;
        Ok(info)
    }

    pub fn extract_video_audio(path: &Path) -> Result<AudioData, String> {
        ensure_mf_initialized();
        unsafe {
            let url = HSTRING::from(path.as_os_str());
            let reader = MFCreateSourceReaderFromURL(&url, None)
                .map_err(|e| format!("Audio reader open failed: {e}"))?;

            let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
            reader
                .SetStreamSelection(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, true)
                .map_err(|e| format!("No audio stream: {e}"))?;

            let pcm_type = MFCreateMediaType().map_err(|e| e.to_string())?;
            pcm_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(|e| e.to_string())?;
            pcm_type.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).map_err(|e| e.to_string())?;
            pcm_type.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2).map_err(|e| e.to_string())?;
            pcm_type.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, TARGET_SAMPLE_RATE).map_err(|e| e.to_string())?;
            pcm_type.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).map_err(|e| e.to_string())?;
            reader
                .SetCurrentMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, None, &pcm_type)
                .map_err(|e| format!("Set PCM type failed: {e}"))?;

            let actual = reader
                .GetCurrentMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32)
                .map_err(|e| e.to_string())?;
            let channels = actual.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2).max(1) as usize;
            let sample_rate = actual.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(TARGET_SAMPLE_RATE);

            let mut stereo_raw: Vec<f32> = Vec::new();
            loop {
                let mut flags: u32 = 0;
                let mut sample: Option<IMFSample> = None;
                let hr = reader.ReadSample(
                    MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                );
                if hr.is_err() || (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                    break;
                }
                let Some(sample) = sample else { continue; };
                if let Ok(buf) = sample.ConvertToContiguousBuffer() {
                    let mut ptr: *mut u8 = std::ptr::null_mut();
                    let mut max_len = 0u32;
                    let mut cur_len = 0u32;
                    if buf.Lock(&mut ptr, Some(&mut max_len), Some(&mut cur_len)).is_ok() {
                        let bytes = std::slice::from_raw_parts(ptr, cur_len as usize);
                        let i16_count = bytes.len() / 2;
                        let frames = i16_count / channels;
                        stereo_raw.reserve(frames * 2);
                        for f in 0..frames {
                            let b0 = (f * channels) * 2;
                            let l = i16::from_le_bytes([bytes[b0], bytes[b0 + 1]]) as f32 / 32768.0;
                            let r = if channels >= 2 {
                                let b1 = (f * channels + 1) * 2;
                                i16::from_le_bytes([bytes[b1], bytes[b1 + 1]]) as f32 / 32768.0
                            } else {
                                l
                            };
                            stereo_raw.push(l);
                            stereo_raw.push(r);
                        }
                        let _ = buf.Unlock();
                    }
                }
            }

            if stereo_raw.is_empty() {
                return Err("No audio samples decoded".to_string());
            }
            let resampled = if sample_rate != TARGET_SAMPLE_RATE {
                crate::media::audio::resample_stereo(&stereo_raw, sample_rate, TARGET_SAMPLE_RATE)
            } else {
                stereo_raw
            };
            Ok(AudioData::from_stereo_samples(resampled, TARGET_SAMPLE_RATE))
        }
    }

    pub struct NativeMp4Writer {
        writer: IMFSinkWriter,
        video_stream: u32,
        audio_stream: Option<u32>,
        width: u32,
        height: u32,
        fps_num: u32,
        fps_den: u32,
        frame_index: u64,
    }

    impl NativeMp4Writer {
        pub fn create(
            output_path: &Path,
            width: u32,
            height: u32,
            fps_num: u32,
            fps_den: u32,
            video_bitrate: u32,
            include_audio: bool,
        ) -> Result<Self, String> {
            ensure_mf_initialized();
            // H.264 requires even dimensions
            let w = (width & !1).max(2);
            let h = (height & !1).max(2);

            unsafe {
                let mut attrs: Option<IMFAttributes> = None;
                MFCreateAttributes(&mut attrs, 2).map_err(|e| format!("MFCreateAttributes: {e}"))?;
                let attrs = attrs.ok_or("MFCreateAttributes returned None")?;
                let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);

                let url = HSTRING::from(output_path.as_os_str());
                let writer = MFCreateSinkWriterFromURL(&url, None, &attrs)
                    .map_err(|e| format!("MFCreateSinkWriterFromURL failed: {e}"))?;

                // Output H.264 stream
                let out_video = MFCreateMediaType().map_err(|e| e.to_string())?;
                out_video.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| e.to_string())?;
                out_video.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).map_err(|e| e.to_string())?;
                out_video.SetUINT32(&MF_MT_AVG_BITRATE, video_bitrate).map_err(|e| e.to_string())?;
                out_video.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(|e| e.to_string())?;
                out_video.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64_pair(w, h)).map_err(|e| e.to_string())?;
                out_video.SetUINT64(&MF_MT_FRAME_RATE, pack_u64_pair(fps_num, fps_den)).map_err(|e| e.to_string())?;
                out_video.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64_pair(1, 1)).map_err(|e| e.to_string())?;

                let video_stream = writer.AddStream(&out_video).map_err(|e| format!("AddStream H.264: {e}"))?;

                // Input RGB32 stream
                let in_video = MFCreateMediaType().map_err(|e| e.to_string())?;
                in_video.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| e.to_string())?;
                in_video.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| e.to_string())?;
                in_video.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(|e| e.to_string())?;
                in_video.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64_pair(w, h)).map_err(|e| e.to_string())?;
                in_video.SetUINT64(&MF_MT_FRAME_RATE, pack_u64_pair(fps_num, fps_den)).map_err(|e| e.to_string())?;
                in_video.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64_pair(1, 1)).map_err(|e| e.to_string())?;
                // Top-down RGB32 stride
                in_video.SetUINT32(&MF_MT_DEFAULT_STRIDE, w * 4).map_err(|e| e.to_string())?;

                writer
                    .SetInputMediaType(video_stream, &in_video, None)
                    .map_err(|e| format!("SetInputMediaType RGB32: {e}"))?;

                let audio_stream = if include_audio {
                    let out_audio = MFCreateMediaType().map_err(|e| e.to_string())?;
                    out_audio.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(|e| e.to_string())?;
                    out_audio.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC).map_err(|e| e.to_string())?;
                    out_audio.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).map_err(|e| e.to_string())?;
                    out_audio.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, TARGET_SAMPLE_RATE).map_err(|e| e.to_string())?;
                    out_audio.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2).map_err(|e| e.to_string())?;
                    out_audio.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000).map_err(|e| e.to_string())?; // 192 kbps

                    if let Ok(a_idx) = writer.AddStream(&out_audio) {
                        let in_audio = MFCreateMediaType().map_err(|e| e.to_string())?;
                        in_audio.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(|e| e.to_string())?;
                        in_audio.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).map_err(|e| e.to_string())?;
                        in_audio.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).map_err(|e| e.to_string())?;
                        in_audio.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, TARGET_SAMPLE_RATE).map_err(|e| e.to_string())?;
                        in_audio.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2).map_err(|e| e.to_string())?;
                        in_audio.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4).map_err(|e| e.to_string())?;
                        in_audio.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, TARGET_SAMPLE_RATE * 4).map_err(|e| e.to_string())?;
                        if writer.SetInputMediaType(a_idx, &in_audio, None).is_ok() {
                            Some(a_idx)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };

                writer.BeginWriting().map_err(|e| format!("BeginWriting failed: {e}"))?;

                Ok(Self {
                    writer,
                    video_stream,
                    audio_stream,
                    width: w,
                    height: h,
                    fps_num,
                    fps_den,
                    frame_index: 0,
                })
            }
        }

        pub fn write_video_frame(&mut self, frame: &RgbaFrame) -> Result<(), String> {
            let src = if frame.width != self.width || frame.height != self.height {
                std::borrow::Cow::Owned(frame.resize_bilinear(self.width, self.height))
            } else {
                std::borrow::Cow::Borrowed(frame)
            };

            let byte_len = (self.width * self.height * 4) as u32;
            let frame_dur_hns = ((10_000_000u64 * self.fps_den as u64) / self.fps_num.max(1) as u64) as i64;
            let sample_time = self.frame_index as i64 * frame_dur_hns;

            unsafe {
                let buf = MFCreateMemoryBuffer(byte_len).map_err(|e| e.to_string())?;
                let mut ptr: *mut u8 = std::ptr::null_mut();
                buf.Lock(&mut ptr, None, None).map_err(|e| e.to_string())?;
                let dst = std::slice::from_raw_parts_mut(ptr, byte_len as usize);
                // Convert RGBA -> BGRX (MF RGB32)
                for (d_px, s_px) in dst.chunks_exact_mut(4).zip(src.data.chunks_exact(4)) {
                    d_px[0] = s_px[2]; // B
                    d_px[1] = s_px[1]; // G
                    d_px[2] = s_px[0]; // R
                    d_px[3] = 255;     // X
                }
                buf.Unlock().map_err(|e| e.to_string())?;
                buf.SetCurrentLength(byte_len).map_err(|e| e.to_string())?;

                let sample = MFCreateSample().map_err(|e| e.to_string())?;
                sample.AddBuffer(&buf).map_err(|e| e.to_string())?;
                sample.SetSampleTime(sample_time).map_err(|e| e.to_string())?;
                sample.SetSampleDuration(frame_dur_hns).map_err(|e| e.to_string())?;

                self.writer
                    .WriteSample(self.video_stream, &sample)
                    .map_err(|e| format!("WriteSample video failed: {e}"))?;
            }

            self.frame_index += 1;
            Ok(())
        }

        pub fn write_audio_stereo_f32(&mut self, stereo_samples: &[f32]) -> Result<(), String> {
            let Some(audio_stream) = self.audio_stream else {
                return Ok(());
            };
            let total_frames = stereo_samples.len() / 2;
            let chunk_frames = 1024usize;
            let mut offset_frames = 0usize;

            unsafe {
                while offset_frames < total_frames {
                    let count = (total_frames - offset_frames).min(chunk_frames);
                    let byte_len = (count * 4) as u32;
                    let buf = MFCreateMemoryBuffer(byte_len).map_err(|e| e.to_string())?;
                    let mut ptr: *mut u8 = std::ptr::null_mut();
                    buf.Lock(&mut ptr, None, None).map_err(|e| e.to_string())?;
                    let dst = std::slice::from_raw_parts_mut(ptr, byte_len as usize);
                    for i in 0..count {
                        let f_idx = offset_frames + i;
                        let l = (stereo_samples[f_idx * 2].clamp(-1.0, 1.0) * 32767.0) as i16;
                        let r = (stereo_samples[f_idx * 2 + 1].clamp(-1.0, 1.0) * 32767.0) as i16;
                        dst[i * 4..i * 4 + 2].copy_from_slice(&l.to_le_bytes());
                        dst[i * 4 + 2..i * 4 + 4].copy_from_slice(&r.to_le_bytes());
                    }
                    buf.Unlock().map_err(|e| e.to_string())?;
                    buf.SetCurrentLength(byte_len).map_err(|e| e.to_string())?;

                    let sample = MFCreateSample().map_err(|e| e.to_string())?;
                    sample.AddBuffer(&buf).map_err(|e| e.to_string())?;
                    let time_hns = (offset_frames as i64 * 10_000_000) / TARGET_SAMPLE_RATE as i64;
                    let dur_hns = (count as i64 * 10_000_000) / TARGET_SAMPLE_RATE as i64;
                    sample.SetSampleTime(time_hns).map_err(|e| e.to_string())?;
                    sample.SetSampleDuration(dur_hns).map_err(|e| e.to_string())?;

                    self.writer
                        .WriteSample(audio_stream, &sample)
                        .map_err(|e| format!("WriteSample audio failed: {e}"))?;

                    offset_frames += count;
                }
            }
            Ok(())
        }

        pub fn finalize(self) -> Result<(), String> {
            unsafe {
                self.writer
                    .Finalize()
                    .map_err(|e| format!("MP4 Finalize failed: {e}"))
            }
        }
    }
}

#[cfg(windows)]
pub use imp::{NativeMp4Writer, NativeVideoDecoder, extract_video_audio};

#[cfg(not(windows))]
mod linux_imp {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};

    pub struct NativeVideoDecoder {
        path: PathBuf,
        pub info: VideoProbeInfo,
        last_frame_idx: i64,
        last_frame: Option<RgbaFrame>,
    }

    impl NativeVideoDecoder {
        pub fn open(path: &Path) -> Result<Self, String> {
            let output = Command::new("ffprobe")
                .args([
                    "-v", "error",
                    "-show_entries", "stream=codec_type,width,height,r_frame_rate:format=duration",
                    "-of", "json",
                ])
                .arg(path)
                .output()
                .map_err(|e| format!("Failed to run ffprobe (install ffmpeg): {e}"))?;

            if !output.status.success() {
                return Err(format!(
                    "ffprobe failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                ));
            }

            let val: serde_json::Value = serde_json::from_slice(&output.stdout)
                .map_err(|e| format!("Failed to parse ffprobe output: {e}"))?;

            let mut width = 1280u32;
            let mut height = 720u32;
            let mut fps = 30.0f64;
            let mut has_audio = false;
            let mut has_video = false;

            if let Some(streams) = val.get("streams").and_then(|s| s.as_array()) {
                for s in streams {
                    let ctype = s.get("codec_type").and_then(|v| v.as_str()).unwrap_or("");
                    if ctype == "video" && !has_video {
                        has_video = true;
                        width = s.get("width").and_then(|v| v.as_u64()).unwrap_or(1280) as u32;
                        height = s.get("height").and_then(|v| v.as_u64()).unwrap_or(720) as u32;
                        if let Some(rate_str) = s.get("r_frame_rate").and_then(|v| v.as_str()) {
                            let parts: Vec<&str> = rate_str.split('/').collect();
                            if parts.len() == 2 {
                                if let (Ok(n), Ok(d)) = (parts[0].parse::<f64>(), parts[1].parse::<f64>()) {
                                    if d > 0.0 && n > 0.0 {
                                        fps = (n / d).clamp(1.0, 240.0);
                                    }
                                }
                            }
                        }
                    } else if ctype == "audio" {
                        has_audio = true;
                    }
                }
            }

            if !has_video {
                return Err("No video stream found in file".to_string());
            }

            let duration_sec = val
                .get("format")
                .and_then(|f| f.get("duration"))
                .and_then(|d| d.as_str())
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(5.0)
                .max(0.1);

            Ok(Self {
                path: path.to_path_buf(),
                info: VideoProbeInfo {
                    width: width.max(1),
                    height: height.max(1),
                    duration_sec,
                    fps,
                    has_audio,
                },
                last_frame_idx: i64::MIN,
                last_frame: None,
            })
        }

        pub fn decode_frame_at(&mut self, time_sec: f64) -> Result<RgbaFrame, String> {
            let clamped = time_sec.clamp(0.0, (self.info.duration_sec - 0.001).max(0.0));
            let f_idx = (clamped * self.info.fps).round() as i64;
            if f_idx == self.last_frame_idx {
                if let Some(ref f) = self.last_frame {
                    return Ok(f.clone());
                }
            }

            let expected_len = (self.info.width as usize) * (self.info.height as usize) * 4;
            let output = Command::new("ffmpeg")
                .args([
                    "-v", "error",
                    "-ss", &format!("{:.4}", clamped),
                    "-i",
                ])
                .arg(&self.path)
                .args([
                    "-frames:v", "1",
                    "-f", "rawvideo",
                    "-pix_fmt", "rgba",
                    "-",
                ])
                .output()
                .map_err(|e| format!("ffmpeg decode failed: {e}"))?;

            if output.stdout.len() >= expected_len {
                let mut data = output.stdout;
                data.truncate(expected_len);
                let frame = RgbaFrame {
                    width: self.info.width,
                    height: self.info.height,
                    data,
                };
                self.last_frame_idx = f_idx;
                self.last_frame = Some(frame.clone());
                Ok(frame)
            } else if let Some(ref prev) = self.last_frame {
                Ok(prev.clone())
            } else {
                Ok(RgbaFrame::new_solid(self.info.width, self.info.height, [0, 0, 0, 255]))
            }
        }
    }

    pub fn extract_video_audio(path: &Path) -> Result<AudioData, String> {
        let output = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args([
                "-vn",
                "-f", "s16le",
                "-ac", "2",
                "-ar", &TARGET_SAMPLE_RATE.to_string(),
                "-",
            ])
            .output()
            .map_err(|e| format!("ffmpeg audio extraction failed: {e}"))?;

        if output.stdout.len() < 4 {
            return Err("No audio samples decoded".to_string());
        }
        let mut samples = Vec::with_capacity(output.stdout.len() / 2);
        for chunk in output.stdout.chunks_exact(2) {
            let s = i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0;
            samples.push(s);
        }
        Ok(AudioData::from_stereo_samples(samples, TARGET_SAMPLE_RATE))
    }

    pub struct NativeMp4Writer {
        output_path: PathBuf,
        temp_video_path: PathBuf,
        child: Child,
        width: u32,
        height: u32,
        include_audio: bool,
        audio_samples: Vec<f32>,
    }

    impl NativeMp4Writer {
        pub fn create(
            output_path: &Path,
            width: u32,
            height: u32,
            fps_num: u32,
            fps_den: u32,
            video_bitrate: u32,
            include_audio: bool,
        ) -> Result<Self, String> {
            let w = (width & !1).max(2);
            let h = (height & !1).max(2);
            let fps_str = if fps_den <= 1 {
                format!("{}", fps_num.max(1))
            } else {
                format!("{}/{}", fps_num.max(1), fps_den)
            };

            let temp_video_path = if include_audio {
                std::env::temp_dir().join(format!("opencut_vid_{}.mp4", uuid::Uuid::new_v4()))
            } else {
                output_path.to_path_buf()
            };

            let child = Command::new("ffmpeg")
                .args([
                    "-y",
                    "-v", "error",
                    "-f", "rawvideo",
                    "-pix_fmt", "rgba",
                    "-s", &format!("{}x{}", w, h),
                    "-r", &fps_str,
                    "-i", "pipe:0",
                    "-c:v", "libx264",
                    "-b:v", &format!("{}", video_bitrate),
                    "-pix_fmt", "yuv420p",
                    "-movflags", "+faststart",
                ])
                .arg(&temp_video_path)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Failed to start ffmpeg encoder (install ffmpeg): {e}"))?;

            Ok(Self {
                output_path: output_path.to_path_buf(),
                temp_video_path,
                child,
                width: w,
                height: h,
                include_audio,
                audio_samples: Vec::new(),
            })
        }

        pub fn write_video_frame(&mut self, frame: &RgbaFrame) -> Result<(), String> {
            let src = if frame.width != self.width || frame.height != self.height {
                std::borrow::Cow::Owned(frame.resize_bilinear(self.width, self.height))
            } else {
                std::borrow::Cow::Borrowed(frame)
            };
            let stdin = self
                .child
                .stdin
                .as_mut()
                .ok_or_else(|| "ffmpeg stdin closed".to_string())?;
            stdin
                .write_all(&src.data)
                .map_err(|e| format!("Failed writing frame to ffmpeg: {e}"))
        }

        pub fn write_audio_stereo_f32(&mut self, stereo_samples: &[f32]) -> Result<(), String> {
            if self.include_audio {
                self.audio_samples.extend_from_slice(stereo_samples);
            }
            Ok(())
        }

        pub fn finalize(mut self) -> Result<(), String> {
            drop(self.child.stdin.take());
            let out = self
                .child
                .wait_with_output()
                .map_err(|e| format!("ffmpeg wait failed: {e}"))?;
            if !out.status.success() {
                let _ = std::fs::remove_file(&self.temp_video_path);
                return Err(format!(
                    "ffmpeg video encode failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                ));
            }

            if self.include_audio && !self.audio_samples.is_empty() {
                let temp_wav = std::env::temp_dir().join(format!("opencut_aud_{}.wav", uuid::Uuid::new_v4()));
                let spec = hound::WavSpec {
                    channels: 2,
                    sample_rate: TARGET_SAMPLE_RATE,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                };
                if let Ok(mut w) = hound::WavWriter::create(&temp_wav, spec) {
                    for s in &self.audio_samples {
                        let _ = w.write_sample((s.clamp(-1.0, 1.0) * 32767.0) as i16);
                    }
                    let _ = w.finalize();
                }

                let mux = Command::new("ffmpeg")
                    .args(["-y", "-v", "error", "-i"])
                    .arg(&self.temp_video_path)
                    .args(["-i"])
                    .arg(&temp_wav)
                    .args([
                        "-c:v", "copy",
                        "-c:a", "aac",
                        "-b:a", "192k",
                        "-shortest",
                        "-movflags", "+faststart",
                    ])
                    .arg(&self.output_path)
                    .output()
                    .map_err(|e| format!("ffmpeg audio mux failed: {e}"))?;

                let _ = std::fs::remove_file(&self.temp_video_path);
                let _ = std::fs::remove_file(&temp_wav);
                if !mux.status.success() {
                    return Err(format!(
                        "ffmpeg mux failed: {}",
                        String::from_utf8_lossy(&mux.stderr)
                    ));
                }
            } else if self.temp_video_path != self.output_path {
                std::fs::rename(&self.temp_video_path, &self.output_path)
                    .or_else(|_| {
                        std::fs::copy(&self.temp_video_path, &self.output_path)?;
                        std::fs::remove_file(&self.temp_video_path)
                    })
                    .map_err(|e| format!("Failed saving final MP4: {e}"))?;
            }
            Ok(())
        }
    }
}

#[cfg(not(windows))]
pub use linux_imp::{NativeMp4Writer, NativeVideoDecoder, extract_video_audio};
