use crate::model::*;
use crate::time::{FrameRate, MediaTime};
use std::collections::HashSet;

#[derive(Clone, Debug)]
pub struct HistoryManager {
    undo_stack: Vec<Vec<Scene>>,
    redo_stack: Vec<Vec<Scene>>,
    max_entries: usize,
}

impl Default for HistoryManager {
    fn default() -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_entries: 100,
        }
    }
}

impl HistoryManager {
    pub fn push_snapshot(&mut self, scenes: &[Scene]) {
        self.undo_stack.push(scenes.to_vec());
        if self.undo_stack.len() > self.max_entries {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self, current: &mut Vec<Scene>) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(current.clone());
            *current = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self, current: &mut Vec<Scene>) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(current.clone());
            *current = next;
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

pub fn has_overlap(track: &Track, start: MediaTime, duration: MediaTime, exclude_id: Option<&str>) -> bool {
    let end = start + duration;
    track.elements.iter().any(|el| {
        if Some(el.id.as_str()) == exclude_id {
            return false;
        }
        el.start_time < end && el.end_time() > start
    })
}

/// Inserts an element into an existing non-overlapping compatible track, or creates a new compatible track.
pub fn insert_element_smart(scene: &mut Scene, element: TimelineElement) -> String {
    let target_type = element.track_type();
    let el_id = element.id.clone();

    // Prefer main track for video/image if non-overlapping
    if target_type == TrackType::Video {
        if let Some(main_idx) = scene.tracks.iter().position(|t| t.is_main) {
            if !has_overlap(&scene.tracks[main_idx], element.start_time, element.duration, None) {
                scene.tracks[main_idx].elements.push(element);
                sort_track_elements(&mut scene.tracks[main_idx]);
                return el_id;
            }
        }
    }

    // Try any compatible existing track without overlap
    for track in &mut scene.tracks {
        if track.track_type == target_type
            && !has_overlap(track, element.start_time, element.duration, None)
        {
            track.elements.push(element);
            sort_track_elements(track);
            return el_id;
        }
    }

    // Create a new compatible track in the right position (Audio goes at bottom; overlays go above main)
    let count = scene.tracks.iter().filter(|t| t.track_type == target_type).count() + 1;
    let mut new_track = Track::new(format!("{} {}", target_type.label(), count), target_type, false);
    new_track.elements.push(element);

    if target_type == TrackType::Audio {
        scene.tracks.push(new_track);
    } else {
        scene.tracks.insert(0, new_track);
    }
    el_id
}

pub fn sort_track_elements(track: &mut Track) {
    track.elements.sort_by_key(|e| e.start_time);
}

/// Moves a visual overlay track up one z-layer (closer to index 0 = rendered ON TOP).
pub fn move_track_up(scene: &mut Scene, track_idx: usize) -> bool {
    if track_idx == 0 || track_idx >= scene.tracks.len() {
        return false;
    }
    if scene.tracks[track_idx].is_main || scene.tracks[track_idx].track_type == TrackType::Audio {
        return false;
    }
    if scene.tracks[track_idx - 1].is_main || scene.tracks[track_idx - 1].track_type == TrackType::Audio {
        return false;
    }
    scene.tracks.swap(track_idx, track_idx - 1);
    true
}

/// Moves a visual overlay track down one z-layer (closer to Main Video = rendered BEHIND upper tracks).
pub fn move_track_down(scene: &mut Scene, track_idx: usize) -> bool {
    if track_idx + 1 >= scene.tracks.len() {
        return false;
    }
    if scene.tracks[track_idx].is_main || scene.tracks[track_idx].track_type == TrackType::Audio {
        return false;
    }
    if scene.tracks[track_idx + 1].is_main || scene.tracks[track_idx + 1].track_type == TrackType::Audio {
        return false;
    }
    scene.tracks.swap(track_idx, track_idx + 1);
    true
}

/// Brings an element forward in z-order (moves its overlay track up, or pops it out of Main Video to a new top track).
pub fn bring_element_forward(scene: &mut Scene, element_id: &str) -> bool {
    let Some(t_idx) = scene
        .tracks
        .iter()
        .position(|t| t.elements.iter().any(|e| e.id == element_id))
    else {
        return false;
    };
    if scene.tracks[t_idx].track_type == TrackType::Audio {
        return false;
    }
    if scene.tracks[t_idx].is_main {
        // Move element from Main track to a new overlay track right above Main
        if let Some(pos) = scene.tracks[t_idx].elements.iter().position(|e| e.id == element_id) {
            let el = scene.tracks[t_idx].elements.remove(pos);
            let tt = el.track_type();
            let count = scene.tracks.iter().filter(|t| t.track_type == tt).count() + 1;
            let mut new_tr = Track::new(format!("{} {}", tt.label(), count), tt, false);
            new_tr.elements.push(el);
            scene.tracks.insert(t_idx, new_tr);
            return true;
        }
        return false;
    }
    move_track_up(scene, t_idx)
}

/// Sends an element backward in z-order (moves its overlay track down toward Main Video).
pub fn send_element_backward(scene: &mut Scene, element_id: &str) -> bool {
    let Some(t_idx) = scene
        .tracks
        .iter()
        .position(|t| t.elements.iter().any(|e| e.id == element_id))
    else {
        return false;
    };
    move_track_down(scene, t_idx)
}

/// Splits selected elements (or any element under playhead if none selected) at `playhead`.
pub fn split_at_playhead(
    scene: &mut Scene,
    playhead: MediaTime,
    selected: &HashSet<String>,
    min_dur: MediaTime,
) -> Vec<String> {
    let mut newly_created = Vec::new();
    let has_selection = !selected.is_empty();

    for track in &mut scene.tracks {
        let mut to_add = Vec::new();
        for el in &mut track.elements {
            if has_selection && !selected.contains(&el.id) {
                continue;
            }
            if playhead <= el.start_time + min_dur || playhead >= el.end_time() - min_dur {
                continue;
            }
            let left_dur = playhead - el.start_time;
            let right_dur = el.end_time() - playhead;
            let split_local_sec = left_dur.to_seconds();
            let src_advance = MediaTime::from_seconds(split_local_sec * el.playback_speed());
            let src_right = MediaTime::from_seconds(right_dur.to_seconds() * el.playback_speed());

            let mut right = el.clone();
            right.id = new_id();
            right.start_time = playhead;
            right.duration = right_dur;
            right.trim_start = el.trim_start + src_advance;
            right.transition_in = None;
            // Shift right keyframes backward by split_local_sec
            for kfs in right.animations.channels.values_mut() {
                kfs.retain_mut(|kf| {
                    kf.local_time_sec -= split_local_sec;
                    kf.local_time_sec >= -0.001
                });
                for kf in kfs.iter_mut() {
                    kf.local_time_sec = kf.local_time_sec.max(0.0);
                }
            }
            right.animations.channels.retain(|_, v| !v.is_empty());

            // Trim left element
            el.duration = left_dur;
            el.trim_end = el.trim_end + src_right;
            el.transition_out = None;
            for kfs in el.animations.channels.values_mut() {
                kfs.retain(|kf| kf.local_time_sec <= split_local_sec + 0.001);
            }
            el.animations.channels.retain(|_, v| !v.is_empty());

            newly_created.push(right.id.clone());
            to_add.push(right);
        }
        if !to_add.is_empty() {
            track.elements.extend(to_add);
            sort_track_elements(track);
        }
    }
    newly_created
}

/// Split and remove left portion before playhead (`Q`)
pub fn split_left(
    scene: &mut Scene,
    playhead: MediaTime,
    selected: &HashSet<String>,
    ripple: bool,
    min_dur: MediaTime,
) -> bool {
    let has_selection = !selected.is_empty();
    let mut changed = false;

    for track in &mut scene.tracks {
        let mut ripple_shift = MediaTime::ZERO;
        for el in &mut track.elements {
            if has_selection && !selected.contains(&el.id) {
                continue;
            }
            if playhead > el.start_time + min_dur && playhead < el.end_time() - min_dur {
                let cut = playhead - el.start_time;
                let src_cut = MediaTime::from_seconds(cut.to_seconds() * el.playback_speed());
                el.trim_start = el.trim_start + src_cut;
                el.duration = el.duration - cut;
                if ripple {
                    ripple_shift = ripple_shift + cut;
                } else {
                    el.start_time = playhead;
                }
                let cut_sec = cut.to_seconds();
                for kfs in el.animations.channels.values_mut() {
                    kfs.retain_mut(|kf| {
                        kf.local_time_sec -= cut_sec;
                        kf.local_time_sec >= -0.001
                    });
                    for kf in kfs.iter_mut() {
                        kf.local_time_sec = kf.local_time_sec.max(0.0);
                    }
                }
                changed = true;
            }
        }
        if ripple && ripple_shift > MediaTime::ZERO {
            for el in &mut track.elements {
                if el.start_time >= playhead {
                    el.start_time = (el.start_time - ripple_shift).max(MediaTime::ZERO);
                }
            }
        }
        sort_track_elements(track);
    }
    changed
}

/// Split and remove right portion after playhead (`W`)
pub fn split_right(
    scene: &mut Scene,
    playhead: MediaTime,
    selected: &HashSet<String>,
    ripple: bool,
    min_dur: MediaTime,
) -> bool {
    let has_selection = !selected.is_empty();
    let mut changed = false;

    for track in &mut scene.tracks {
        let mut shift_after: Option<(MediaTime, MediaTime)> = None;
        for el in &mut track.elements {
            if has_selection && !selected.contains(&el.id) {
                continue;
            }
            if playhead > el.start_time + min_dur && playhead < el.end_time() - min_dur {
                let old_end = el.end_time();
                let removed = old_end - playhead;
                let src_removed = MediaTime::from_seconds(removed.to_seconds() * el.playback_speed());
                el.duration = playhead - el.start_time;
                el.trim_end = el.trim_end + src_removed;
                let max_local = el.duration.to_seconds();
                for kfs in el.animations.channels.values_mut() {
                    kfs.retain(|kf| kf.local_time_sec <= max_local + 0.001);
                }
                if ripple {
                    shift_after = Some((old_end, removed));
                }
                changed = true;
            }
        }
        if let Some((after_time, delta)) = shift_after {
            for el in &mut track.elements {
                if el.start_time >= after_time {
                    el.start_time = (el.start_time - delta).max(MediaTime::ZERO);
                }
            }
        }
        sort_track_elements(track);
    }
    changed
}

/// Deletes selected elements; if `ripple` is true, shifts later elements on the same track left to close the gap.
pub fn delete_selected(scene: &mut Scene, selected: &HashSet<String>, ripple: bool) -> bool {
    if selected.is_empty() {
        return false;
    }
    let mut changed = false;
    for track in &mut scene.tracks {
        let mut removed_ranges: Vec<(MediaTime, MediaTime)> = Vec::new();
        track.elements.retain(|el| {
            if selected.contains(&el.id) {
                removed_ranges.push((el.start_time, el.duration));
                changed = true;
                false
            } else {
                true
            }
        });
        if ripple && !removed_ranges.is_empty() {
            // Sort descending by start_time so multiple deletions shift cleanly
            removed_ranges.sort_by(|a, b| b.0.cmp(&a.0));
            for (rem_start, rem_dur) in removed_ranges {
                for el in &mut track.elements {
                    if el.start_time >= rem_start {
                        el.start_time = (el.start_time - rem_dur).max(MediaTime::ZERO);
                    }
                }
            }
        }
        sort_track_elements(track);
    }
    changed
}

pub fn duplicate_selected(scene: &mut Scene, selected: &HashSet<String>) -> Vec<String> {
    let mut new_ids = Vec::new();
    let mut clones = Vec::new();

    for track in &scene.tracks {
        for el in &track.elements {
            if selected.contains(&el.id) {
                let mut copy = el.clone();
                copy.id = new_id();
                copy.name = format!("{} (Copy)", el.name);
                copy.start_time = el.end_time();
                clones.push(copy);
            }
        }
    }

    for copy in clones {
        new_ids.push(insert_element_smart(scene, copy));
    }
    new_ids
}

/// Separates embedded audio from a Video element into a dedicated Audio track, or re-enables source audio.
pub fn toggle_source_audio(scene: &mut Scene, element_id: &str) -> Option<String> {
    let mut extracted_audio: Option<TimelineElement> = None;
    let mut toggled = false;

    for track in &mut scene.tracks {
        if let Some(el) = track.elements.iter_mut().find(|e| e.id == element_id) {
            if let ElementKind::Video {
                media_id,
                source_audio_enabled,
                volume,
                speed,
            } = &mut el.kind
            {
                if *source_audio_enabled {
                    *source_audio_enabled = false;
                    let mut audio_el = TimelineElement::new_default(
                        format!("{} (Audio)", el.name),
                        el.start_time,
                        el.duration,
                        ElementKind::Audio {
                            media_id: media_id.clone(),
                            volume: *volume,
                            speed: *speed,
                            muted: false,
                            fade_in_sec: 0.0,
                            fade_out_sec: 0.0,
                        },
                    );
                    audio_el.trim_start = el.trim_start;
                    audio_el.trim_end = el.trim_end;
                    audio_el.source_duration = el.source_duration;
                    extracted_audio = Some(audio_el);
                    toggled = true;
                } else {
                    *source_audio_enabled = true;
                    toggled = true;
                }
            }
            break;
        }
    }

    if let Some(audio_el) = extracted_audio {
        Some(insert_element_smart(scene, audio_el))
    } else if toggled {
        Some(element_id.to_string())
    } else {
        None
    }
}

pub fn toggle_bookmark(scene: &mut Scene, playhead: MediaTime, rate: FrameRate) {
    let snapped = playhead.round_to_frame(rate);
    let tolerance = MediaTime::from_ticks(rate.ticks_per_frame() * 2);
    if let Some(idx) = scene
        .bookmarks
        .iter()
        .position(|b| (b.time - snapped).abs() <= tolerance)
    {
        scene.bookmarks.remove(idx);
    } else {
        scene.bookmarks.push(Bookmark {
            time: snapped,
            note: String::new(),
            color: [0, 157, 255, 255], // OpenCut #009dff
            duration: MediaTime::ZERO,
        });
        scene.bookmarks.sort_by_key(|b| b.time);
    }
}

pub fn collect_snap_points(scene: &Scene, playhead: MediaTime, exclude_ids: &HashSet<String>) -> Vec<MediaTime> {
    let mut pts = vec![MediaTime::ZERO, playhead];
    for bm in &scene.bookmarks {
        pts.push(bm.time);
    }
    for track in &scene.tracks {
        for el in &track.elements {
            if exclude_ids.contains(&el.id) {
                continue;
            }
            pts.push(el.start_time);
            pts.push(el.end_time());
        }
    }
    pts
}

pub fn snap_time(candidate: MediaTime, snap_points: &[MediaTime], threshold: MediaTime) -> (MediaTime, Option<MediaTime>) {
    let mut best = None;
    let mut best_dist = threshold + MediaTime::from_ticks(1);
    for &pt in snap_points {
        let dist = (candidate - pt).abs();
        if dist <= threshold && dist < best_dist {
            best_dist = dist;
            best = Some(pt);
        }
    }
    if let Some(snapped) = best {
        (snapped, Some(snapped))
    } else {
        (candidate, None)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionPreset {
    FadeIn,
    FadeOut,
    FadeInOut,
    SlideInLeft,
    SlideInRight,
    ZoomIn,
    PopBounce,
    SpinIn,
}

impl TransitionPreset {
    pub const ALL: &'static [Self] = &[
        Self::FadeIn,
        Self::FadeOut,
        Self::FadeInOut,
        Self::SlideInLeft,
        Self::SlideInRight,
        Self::ZoomIn,
        Self::PopBounce,
        Self::SpinIn,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::FadeIn => "Fade In",
            Self::FadeOut => "Fade Out",
            Self::FadeInOut => "Fade In & Out",
            Self::SlideInLeft => "Slide In Left",
            Self::SlideInRight => "Slide In Right",
            Self::ZoomIn => "Smooth Zoom In",
            Self::PopBounce => "Pop Bounce",
            Self::SpinIn => "Spin In",
        }
    }
}

pub fn apply_transition_preset(el: &mut TimelineElement, preset: TransitionPreset, duration_sec: f64) {
    let total = el.duration.to_seconds().max(0.1);
    let d = duration_sec.min(total * 0.45).max(0.05);
    match preset {
        TransitionPreset::FadeIn => {
            el.animations.set_keyframe(AnimProperty::Opacity, 0.0, 0.0, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::Opacity, d, 1.0, CubicBezier::LINEAR);
        }
        TransitionPreset::FadeOut => {
            el.animations.set_keyframe(AnimProperty::Opacity, (total - d).max(0.0), 1.0, CubicBezier::EASE_IN);
            el.animations.set_keyframe(AnimProperty::Opacity, total, 0.0, CubicBezier::LINEAR);
        }
        TransitionPreset::FadeInOut => {
            el.animations.set_keyframe(AnimProperty::Opacity, 0.0, 0.0, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::Opacity, d, 1.0, CubicBezier::LINEAR);
            el.animations.set_keyframe(AnimProperty::Opacity, (total - d).max(d), 1.0, CubicBezier::EASE_IN);
            el.animations.set_keyframe(AnimProperty::Opacity, total, 0.0, CubicBezier::LINEAR);
        }
        TransitionPreset::SlideInLeft => {
            let target_x = el.transform.x;
            el.animations.set_keyframe(AnimProperty::PositionX, 0.0, target_x - 600.0, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::PositionX, d, target_x, CubicBezier::LINEAR);
            el.animations.set_keyframe(AnimProperty::Opacity, 0.0, 0.0, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::Opacity, d * 0.5, 1.0, CubicBezier::LINEAR);
        }
        TransitionPreset::SlideInRight => {
            let target_x = el.transform.x;
            el.animations.set_keyframe(AnimProperty::PositionX, 0.0, target_x + 600.0, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::PositionX, d, target_x, CubicBezier::LINEAR);
            el.animations.set_keyframe(AnimProperty::Opacity, 0.0, 0.0, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::Opacity, d * 0.5, 1.0, CubicBezier::LINEAR);
        }
        TransitionPreset::ZoomIn => {
            let sx = el.transform.scale_x;
            let sy = el.transform.scale_y;
            el.animations.set_keyframe(AnimProperty::ScaleX, 0.0, sx * 0.6, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::ScaleX, d, sx, CubicBezier::LINEAR);
            el.animations.set_keyframe(AnimProperty::ScaleY, 0.0, sy * 0.6, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::ScaleY, d, sy, CubicBezier::LINEAR);
            el.animations.set_keyframe(AnimProperty::Opacity, 0.0, 0.0, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::Opacity, d * 0.6, 1.0, CubicBezier::LINEAR);
        }
        TransitionPreset::PopBounce => {
            let sx = el.transform.scale_x;
            let sy = el.transform.scale_y;
            el.animations.set_keyframe(AnimProperty::ScaleX, 0.0, 0.05, CubicBezier::OVERSHOOT);
            el.animations.set_keyframe(AnimProperty::ScaleX, d, sx, CubicBezier::LINEAR);
            el.animations.set_keyframe(AnimProperty::ScaleY, 0.0, 0.05, CubicBezier::OVERSHOOT);
            el.animations.set_keyframe(AnimProperty::ScaleY, d, sy, CubicBezier::LINEAR);
        }
        TransitionPreset::SpinIn => {
            let r = el.transform.rotation;
            el.animations.set_keyframe(AnimProperty::Rotation, 0.0, r - 180.0, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::Rotation, d, r, CubicBezier::LINEAR);
            el.animations.set_keyframe(AnimProperty::ScaleX, 0.0, 0.2, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::ScaleX, d, el.transform.scale_x, CubicBezier::LINEAR);
            el.animations.set_keyframe(AnimProperty::ScaleY, 0.0, 0.2, CubicBezier::EASE_OUT);
            el.animations.set_keyframe(AnimProperty::ScaleY, d, el.transform.scale_y, CubicBezier::LINEAR);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubtitleCue {
    pub start: MediaTime,
    pub end: MediaTime,
    pub text: String,
}

/// Parses `.srt` subtitle files into timed cues.
pub fn parse_srt(content: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    let normalized = content.replace("\r\n", "\n");
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        if lines.len() < 2 {
            continue;
        }
        let time_line_idx = if lines[0].contains("-->") { 0 } else { 1 };
        if time_line_idx >= lines.len() || !lines[time_line_idx].contains("-->") {
            continue;
        }
        let parts: Vec<&str> = lines[time_line_idx].split("-->").collect();
        if parts.len() != 2 {
            continue;
        }
        if let (Some(start), Some(end)) = (parse_srt_timestamp(parts[0]), parse_srt_timestamp(parts[1])) {
            let text = lines[time_line_idx + 1..].join("\n");
            if !text.is_empty() && end > start {
                cues.push(SubtitleCue { start, end, text });
            }
        }
    }
    cues
}

fn parse_srt_timestamp(raw: &str) -> Option<MediaTime> {
    let s = raw.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: f64 = parts[0].parse().ok()?;
    let m: f64 = parts[1].parse().ok()?;
    let sec: f64 = parts[2].parse().ok()?;
    Some(MediaTime::from_seconds(h * 3600.0 + m * 60.0 + sec))
}

pub fn insert_subtitles(scene: &mut Scene, cues: &[SubtitleCue], canvas_height: u32) -> usize {
    let mut inserted = 0;
    for cue in cues {
        let mut style = TextStyle::default();
        style.content = cue.text.clone();
        style.font_size = (canvas_height as f32 * 0.048).clamp(24.0, 64.0);
        style.background_color = [0, 0, 0, 170];
        style.background_padding = 12.0;
        style.background_radius = 8.0;
        let mut el = TimelineElement::new_default(
            cue.text.lines().next().unwrap_or("Caption").chars().take(24).collect::<String>(),
            cue.start,
            cue.end - cue.start,
            ElementKind::Text(style),
        );
        el.transform.y = canvas_height as f32 * 0.36;
        insert_element_smart(scene, el);
        inserted += 1;
    }
    inserted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_ripple_delete_work() {
        let mut scene = Scene::new("Test", true);
        let el1 = TimelineElement::new_default(
            "Clip 1",
            MediaTime::ZERO,
            MediaTime::from_seconds(10.0),
            ElementKind::Text(TextStyle::default()),
        );
        let id1 = insert_element_smart(&mut scene, el1);
        let mut sel = HashSet::new();
        sel.insert(id1.clone());

        let created = split_at_playhead(&mut scene, MediaTime::from_seconds(4.0), &sel, MediaTime::from_seconds(0.1));
        assert_eq!(created.len(), 1);
        let (_, left) = scene.find_element(&id1).unwrap();
        let (_, right) = scene.find_element(&created[0]).unwrap();
        assert_eq!(left.duration, MediaTime::from_seconds(4.0));
        assert_eq!(right.start_time, MediaTime::from_seconds(4.0));
        assert_eq!(right.duration, MediaTime::from_seconds(6.0));

        // Ripple delete left clip -> right clip shifts to 0
        delete_selected(&mut scene, &sel, true);
        let (_, right_after) = scene.find_element(&created[0]).unwrap();
        assert_eq!(right_after.start_time, MediaTime::ZERO);
    }

    #[test]
    fn parses_srt_cues() {
        let srt = "1\n00:00:01,500 --> 00:00:04,000\nHello OpenCut\n\n2\n00:00:05,000 --> 00:00:07,250\nLine 1\nLine 2\n";
        let cues = parse_srt(srt);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "Hello OpenCut");
        assert_eq!(cues[0].start, MediaTime::from_seconds(1.5));
        assert_eq!(cues[1].text, "Line 1\nLine 2");
    }

    #[test]
    fn speed_aware_split_advances_source_trim_correctly() {
        let mut scene = Scene::new("SpeedTest", true);
        let el = TimelineElement::new_default(
            "FastVideo",
            MediaTime::ZERO,
            MediaTime::from_seconds(5.0),
            ElementKind::Video {
                media_id: "vid1".to_string(),
                source_audio_enabled: true,
                volume: 1.0,
                speed: 2.0,
            },
        );
        let id = insert_element_smart(&mut scene, el);
        let mut sel = HashSet::new();
        sel.insert(id.clone());

        // Splitting at t=2.0s on a 2.0x clip should advance right clip's source trim_start by 4.0s!
        let created = split_at_playhead(&mut scene, MediaTime::from_seconds(2.0), &sel, MediaTime::from_seconds(0.1));
        assert_eq!(created.len(), 1);
        let (_, right) = scene.find_element(&created[0]).unwrap();
        assert_eq!(right.trim_start, MediaTime::from_seconds(4.0));
        assert_eq!(right.duration, MediaTime::from_seconds(3.0));
    }

    #[test]
    fn bring_forward_and_send_backward_reorder_overlay_tracks() {
        let mut scene = Scene::new("LayerOrder", true);
        let logo = TimelineElement::new_default(
            "Logo",
            MediaTime::ZERO,
            MediaTime::from_seconds(5.0),
            ElementKind::Image { media_id: "logo".to_string() },
        );
        // Put a dummy video on main track first so Logo goes to an overlay Video track
        insert_element_smart(
            &mut scene,
            TimelineElement::new_default(
                "BG",
                MediaTime::ZERO,
                MediaTime::from_seconds(5.0),
                ElementKind::Video {
                    media_id: "bg".to_string(),
                    source_audio_enabled: false,
                    volume: 1.0,
                    speed: 1.0,
                },
            ),
        );
        let logo_id = insert_element_smart(&mut scene, logo);
        let rect_id = insert_element_smart(
            &mut scene,
            TimelineElement::new_default(
                "Rect",
                MediaTime::ZERO,
                MediaTime::from_seconds(5.0),
                ElementKind::Graphic(GraphicStyle::new(GraphicShape::Rectangle)),
            ),
        );

        let logo_idx = scene.tracks.iter().position(|t| t.elements.iter().any(|e| e.id == logo_id)).unwrap();
        let rect_idx = scene.tracks.iter().position(|t| t.elements.iter().any(|e| e.id == rect_id)).unwrap();
        assert!(rect_idx < logo_idx, "Rect starts above Logo");

        assert!(bring_element_forward(&mut scene, &logo_id));
        let logo_idx2 = scene.tracks.iter().position(|t| t.elements.iter().any(|e| e.id == logo_id)).unwrap();
        let rect_idx2 = scene.tracks.iter().position(|t| t.elements.iter().any(|e| e.id == rect_id)).unwrap();
        assert!(logo_idx2 < rect_idx2, "Logo should now be above Rect (rendered in front)");

        assert!(send_element_backward(&mut scene, &logo_id));
        let logo_idx3 = scene.tracks.iter().position(|t| t.elements.iter().any(|e| e.id == logo_id)).unwrap();
        assert_eq!(logo_idx3, logo_idx);
    }
}
