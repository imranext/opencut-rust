use crate::model::*;
use crate::time::{MediaTime, TimeCodeFormat, format_timecode};
use crate::timeline_ops::*;
use crate::ui::state::{OpenCutApp, TimelineDragKind, TimelineDragState};
use crate::ui::theme::{Palette, track_clip_color};
use egui::{Color32, CornerRadius, FontId, Rect, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

const TRACK_HEADER_W: f32 = 164.0;
const RULER_H: f32 = 28.0;
const TRACK_H: f32 = 46.0;
const TRACK_GAP: f32 = 4.0;

pub fn show_timeline_panel(app: &mut OpenCutApp, ctx: &egui::Context, ui: &mut Ui, pal: Palette) {
    show_timeline_toolbar(app, ui, pal);
    ui.separator();

    let total_dur = app.project.active_scene().total_duration();
    let timeline_sec = (total_dur.to_seconds() + 20.0).max(60.0);
    let pps = app.pixels_per_second;
    let content_w = (timeline_sec as f32 * pps).max(ui.available_width() - TRACK_HEADER_W);
    let track_count = app.project.active_scene().tracks.len();
    let tracks_total_h = (track_count as f32 * (TRACK_H + TRACK_GAP) + 32.0).max(160.0);

    // Handle Ctrl+Scroll zoom anywhere over timeline
    if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
        let (ctrl, scroll_y) = ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.smooth_scroll_delta.y));
        if ctrl && scroll_y.abs() > 0.5 {
            let factor = if scroll_y > 0.0 { 1.15 } else { 1.0 / 1.15 };
            app.pixels_per_second = (app.pixels_per_second * factor).clamp(12.0, 400.0);
        }
    }

    let mut add_track_req: Option<TrackType> = None;
    let mut del_track_idx: Option<usize> = None;
    let mut toggle_mute_idx: Option<usize> = None;
    let mut toggle_hide_idx: Option<usize> = None;

    ScrollArea::vertical()
        .id_salt("timeline-vert")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                // Left fixed Track Headers column
                ui.vertical(|ui| {
                    ui.set_width(TRACK_HEADER_W);

                    // Top-left corner above track headers: "+ Track" menu
                    ui.allocate_ui_with_layout(
                        vec2(TRACK_HEADER_W, RULER_H),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.menu_button(RichText::new("+ Add Track").small().strong(), |ui| {
                                for tt in [
                                    TrackType::Video,
                                    TrackType::Text,
                                    TrackType::Graphic,
                                    TrackType::Effect,
                                    TrackType::Audio,
                                ] {
                                    if ui.button(format!("{} Track", tt.label())).clicked() {
                                        add_track_req = Some(tt);
                                        ui.close_menu();
                                    }
                                }
                            });
                        },
                    );

                    // Each track header row
                    let tracks_meta: Vec<(String, TrackType, bool, bool, bool)> = app
                        .project
                        .active_scene()
                        .tracks
                        .iter()
                        .map(|t| (t.name.clone(), t.track_type, t.is_main, t.muted, t.hidden))
                        .collect();

                    for (idx, (name, tt, is_main, muted, hidden)) in tracks_meta.into_iter().enumerate() {
                        let (row_rect, _) = ui.allocate_exact_size(vec2(TRACK_HEADER_W, TRACK_H), Sense::hover());
                        let p = ui.painter_at(row_rect);
                        p.rect_filled(row_rect, 4.0, pal.bg_card);
                        p.rect_stroke(row_rect, 4.0, Stroke::new(1.0_f32, pal.border), egui::StrokeKind::Inside);

                        // Left color stripe matching track type
                        let stripe = Rect::from_min_size(row_rect.min, vec2(4.0, row_rect.height()));
                        p.rect_filled(stripe, 2.0, track_clip_color(tt));

                        let inner_rect = row_rect.shrink2(vec2(8.0, 4.0));
                        ui.scope_builder(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                            ui.horizontal_centered(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&name).strong().size(11.5));
                                    ui.label(
                                        RichText::new(if is_main { "Main" } else { tt.label() })
                                            .size(9.5)
                                            .color(pal.text_muted),
                                    );
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if !is_main && ui.small_button("X").on_hover_text("Delete track").clicked() {
                                        del_track_idx = Some(idx);
                                    }
                                    if matches!(tt, TrackType::Video | TrackType::Audio) {
                                        let m_col = if muted { Color32::from_rgb(239, 68, 68) } else { pal.text_muted };
                                        if ui
                                            .add(egui::Button::new(RichText::new("M").size(10.0).color(m_col)).frame(false))
                                            .on_hover_text("Mute track")
                                            .clicked()
                                        {
                                            toggle_mute_idx = Some(idx);
                                        }
                                    }
                                    if tt != TrackType::Audio {
                                        let h_col = if hidden { Color32::from_rgb(245, 158, 11) } else { pal.text_muted };
                                        if ui
                                            .add(egui::Button::new(RichText::new("H").size(10.0).color(h_col)).frame(false))
                                            .on_hover_text("Hide track")
                                            .clicked()
                                        {
                                            toggle_hide_idx = Some(idx);
                                        }
                                    }
                                });
                            });
                        });
                        ui.add_space(TRACK_GAP);
                    }
                });

                // Right horizontally scrollable Timeline Tracks & Ruler canvas
                ScrollArea::horizontal()
                    .id_salt("timeline-horiz")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let canvas_h = RULER_H + tracks_total_h;
                        let (canvas_rect, resp) =
                            ui.allocate_exact_size(vec2(content_w, canvas_h), Sense::click_and_drag());
                        draw_and_interact_timeline_canvas(app, ctx, ui, canvas_rect, resp, pal);
                    });
            });
        });

    if let Some(tt) = add_track_req {
        app.push_undo();
        let scene = app.project.active_scene_mut();
        let count = scene.tracks.iter().filter(|t| t.track_type == tt).count() + 1;
        let tr = Track::new(format!("{} {}", tt.label(), count), tt, false);
        if tt == TrackType::Audio {
            scene.tracks.push(tr);
        } else {
            scene.tracks.insert(0, tr);
        }
    }
    if let Some(idx) = del_track_idx {
        app.push_undo();
        let scene = app.project.active_scene_mut();
        if idx < scene.tracks.len() && !scene.tracks[idx].is_main {
            scene.tracks.remove(idx);
            app.preview_dirty = true;
        }
    }
    if let Some(idx) = toggle_mute_idx {
        if let Some(tr) = app.project.active_scene_mut().tracks.get_mut(idx) {
            tr.muted = !tr.muted;
        }
    }
    if let Some(idx) = toggle_hide_idx {
        if let Some(tr) = app.project.active_scene_mut().tracks.get_mut(idx) {
            tr.hidden = !tr.hidden;
            app.preview_dirty = true;
        }
    }
}

fn show_timeline_toolbar(app: &mut OpenCutApp, ui: &mut Ui, pal: Palette) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;

        // Left Editing Tools (exact OpenCut Classic toolbar set!)
        if ui.button("Split (S)").on_hover_text("Split element at playhead (S)").clicked() {
            app.push_undo();
            let min_d = MediaTime::from_ticks(app.project.settings.fps.ticks_per_frame());
            let created = split_at_playhead(
                app.project.active_scene_mut(),
                app.playhead,
                &app.selected_ids,
                min_d,
            );
            if !created.is_empty() {
                app.preview_dirty = true;
                app.toast("Split at playhead");
            }
        }
        if ui.button("|< Trim L (Q)").on_hover_text("Split & remove left (Q)").clicked() {
            app.push_undo();
            let min_d = MediaTime::from_ticks(app.project.settings.fps.ticks_per_frame());
            if split_left(app.project.active_scene_mut(), app.playhead, &app.selected_ids, app.ripple_editing, min_d) {
                app.preview_dirty = true;
            }
        }
        if ui.button("Trim R >| (W)").on_hover_text("Split & remove right (W)").clicked() {
            app.push_undo();
            let min_d = MediaTime::from_ticks(app.project.settings.fps.ticks_per_frame());
            if split_right(app.project.active_scene_mut(), app.playhead, &app.selected_ids, app.ripple_editing, min_d) {
                app.preview_dirty = true;
            }
        }

        // Extract / Toggle Source Audio for selected Video clip
        let sel_video_id = app.single_selected_id().and_then(|id| {
            app.project.active_scene().find_element(&id).and_then(|(_, el)| {
                if matches!(el.kind, ElementKind::Video { .. }) { Some(id) } else { None }
            })
        });
        if ui
            .add_enabled(sel_video_id.is_some(), egui::Button::new("Extract Audio"))
            .on_hover_text("Separate or restore video source audio")
            .clicked()
        {
            if let Some(vid_id) = sel_video_id {
                app.push_undo();
                if let Some(res_id) = toggle_source_audio(app.project.active_scene_mut(), &vid_id) {
                    app.selected_ids.clear();
                    app.selected_ids.insert(res_id);
                    app.toast("Toggled video source audio");
                }
            }
        }

        if ui
            .add_enabled(!app.selected_ids.is_empty(), egui::Button::new("Duplicate"))
            .on_hover_text("Duplicate selected (Ctrl+D)")
            .clicked()
        {
            app.push_undo();
            let ids = duplicate_selected(app.project.active_scene_mut(), &app.selected_ids);
            if !ids.is_empty() {
                app.selected_ids = ids.into_iter().collect();
                app.preview_dirty = true;
            }
        }

        if ui.button("Freeze").on_hover_text("Capture current frame as a 3s image clip").clicked() {
            app.create_freeze_frame();
        }

        if ui
            .add_enabled(!app.selected_ids.is_empty(), egui::Button::new("Delete"))
            .on_hover_text("Delete selected (Del)")
            .clicked()
        {
            app.push_undo();
            if delete_selected(app.project.active_scene_mut(), &app.selected_ids, app.ripple_editing) {
                app.selected_ids.clear();
                app.preview_dirty = true;
            }
        }

        ui.separator();

        if ui.button("Bookmark (B)").on_hover_text("Toggle bookmark at playhead (B)").clicked() {
            app.push_undo();
            let fps = app.project.settings.fps;
            toggle_bookmark(app.project.active_scene_mut(), app.playhead, fps);
        }

        // Center Scene Selector (multi-scene support just like OpenCut Classic!)
        ui.separator();
        let active_scene_name = app.project.active_scene().name.clone();
        ui.menu_button(RichText::new(format!("Scene: {active_scene_name}")).strong(), |ui| {
            ui.set_min_width(180.0);
            let scene_list: Vec<(String, String, bool)> = app
                .project
                .scenes
                .iter()
                .map(|s| (s.id.clone(), s.name.clone(), s.is_main))
                .collect();
            for (sid, sname, is_main) in scene_list {
                let active = app.project.current_scene_id == sid;
                ui.horizontal(|ui| {
                    if ui.selectable_label(active, &sname).clicked() {
                        app.stop_playback();
                        app.project.current_scene_id = sid.clone();
                        app.selected_ids.clear();
                        app.playhead = MediaTime::ZERO;
                        app.preview_dirty = true;
                        ui.close_menu();
                    }
                    if !is_main && ui.small_button("X").clicked() {
                        app.project.scenes.retain(|s| s.id != sid);
                        if app.project.current_scene_id == sid {
                            app.project.current_scene_id = app.project.scenes[0].id.clone();
                        }
                        app.preview_dirty = true;
                    }
                });
            }
            ui.separator();
            if ui.button("+ New Scene").clicked() {
                let n = app.project.scenes.len() + 1;
                let s = Scene::new(format!("Scene {n}"), false);
                let sid = s.id.clone();
                app.project.scenes.push(s);
                app.project.current_scene_id = sid;
                app.selected_ids.clear();
                app.playhead = MediaTime::ZERO;
                app.preview_dirty = true;
                ui.close_menu();
            }
        });

        // Right Section: Snap, Ripple, Zoom Slider
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("+").on_hover_text("Zoom in").clicked() {
                app.pixels_per_second = (app.pixels_per_second * 1.25).min(400.0);
            }
            ui.add(
                egui::Slider::new(&mut app.pixels_per_second, 12.0..=400.0)
                    .logarithmic(true)
                    .show_value(false),
            )
            .on_hover_text("Timeline zoom (Ctrl + Mouse Wheel)");
            if ui.small_button("-").on_hover_text("Zoom out").clicked() {
                app.pixels_per_second = (app.pixels_per_second / 1.25).max(12.0);
            }

            ui.separator();

            let rip_btn = egui::Button::new(
                RichText::new("Ripple")
                    .size(11.5)
                    .color(if app.ripple_editing { Color32::WHITE } else { pal.text_muted }),
            )
            .fill(if app.ripple_editing { pal.accent_blue } else { pal.bg_card });
            if ui.add(rip_btn).on_hover_text("Ripple editing (auto-close gaps)").clicked() {
                app.ripple_editing = !app.ripple_editing;
            }

            let snap_btn = egui::Button::new(
                RichText::new("Snap")
                    .size(11.5)
                    .color(if app.snapping_enabled { Color32::WHITE } else { pal.text_muted }),
            )
            .fill(if app.snapping_enabled { pal.accent_blue } else { pal.bg_card });
            if ui.add(snap_btn).on_hover_text("Magnetic auto-snapping (N)").clicked() {
                app.snapping_enabled = !app.snapping_enabled;
            }
        });
    });
}

fn draw_and_interact_timeline_canvas(
    app: &mut OpenCutApp,
    ctx: &egui::Context,
    ui: &mut Ui,
    canvas_rect: Rect,
    resp: egui::Response,
    pal: Palette,
) {
    let painter = ui.painter_at(canvas_rect);
    let pps = app.pixels_per_second;
    let fps = app.project.settings.fps;

    let time_to_x = |t: MediaTime| -> f32 { canvas_rect.min.x + t.to_seconds() as f32 * pps };
    let x_to_time = |x: f32| -> MediaTime {
        let sec = ((x - canvas_rect.min.x) / pps).max(0.0) as f64;
        MediaTime::from_seconds(sec)
    };

    // Background
    painter.rect_filled(canvas_rect, 0.0, pal.bg_app);

    // Ruler background
    let ruler_rect = Rect::from_min_size(canvas_rect.min, vec2(canvas_rect.width(), RULER_H));
    painter.rect_filled(ruler_rect, 0.0, pal.bg_panel);
    painter.line_segment(
        [pos2(ruler_rect.min.x, ruler_rect.max.y), pos2(ruler_rect.max.x, ruler_rect.max.y)],
        Stroke::new(1.0_f32, pal.border),
    );

    // Adaptive ruler ticks
    let major_step_sec: f64 = if pps > 200.0 {
        0.5
    } else if pps > 90.0 {
        1.0
    } else if pps > 45.0 {
        2.0
    } else if pps > 22.0 {
        5.0
    } else {
        10.0
    };
    let minor_div = 5;
    let total_sec = (canvas_rect.width() / pps) as f64;
    let steps = (total_sec / major_step_sec).ceil() as usize;

    for i in 0..=steps {
        let sec = i as f64 * major_step_sec;
        let x = canvas_rect.min.x + (sec as f32 * pps);
        painter.line_segment(
            [pos2(x, ruler_rect.max.y - 10.0), pos2(x, ruler_rect.max.y)],
            Stroke::new(1.0_f32, pal.text_muted),
        );
        let lbl = format_timecode(MediaTime::from_seconds(sec), TimeCodeFormat::MmSs, fps);
        painter.text(
            pos2(x + 4.0, ruler_rect.min.y + 4.0),
            egui::Align2::LEFT_TOP,
            lbl,
            FontId::monospace(10.0),
            pal.text_muted,
        );

        for m in 1..minor_div {
            let ms = sec + (major_step_sec * m as f64) / minor_div as f64;
            let mx = canvas_rect.min.x + (ms as f32 * pps);
            painter.line_segment(
                [pos2(mx, ruler_rect.max.y - 5.0), pos2(mx, ruler_rect.max.y)],
                Stroke::new(1.0_f32, pal.border),
            );
        }
    }

    // Draw Bookmarks on Ruler (#009dff)
    for bm in &app.project.active_scene().bookmarks {
        let bx = time_to_x(bm.time);
        let cy = ruler_rect.max.y - 6.0;
        let pts = vec![
            pos2(bx, cy - 5.0),
            pos2(bx + 5.0, cy),
            pos2(bx, cy + 5.0),
            pos2(bx - 5.0, cy),
        ];
        painter.add(egui::Shape::convex_polygon(pts, pal.bookmark, Stroke::NONE));
    }

    // Track lane backgrounds & clips
    struct ClipHit {
        track_idx: usize,
        element_id: String,
        rect: Rect,
    }
    let mut clip_hits: Vec<ClipHit> = Vec::new();

    // Clone minimal clip rendering info so we can fetch thumb textures without borrow conflicts
    let tracks_snapshot = app.project.active_scene().tracks.clone();

    for (t_idx, track) in tracks_snapshot.iter().enumerate() {
        let y_top = canvas_rect.min.y + RULER_H + t_idx as f32 * (TRACK_H + TRACK_GAP);
        let lane_rect = Rect::from_min_size(pos2(canvas_rect.min.x, y_top), vec2(canvas_rect.width(), TRACK_H));
        let lane_bg = if track.is_main {
            pal.bg_panel
        } else {
            pal.bg_app.linear_multiply(1.15)
        };
        painter.rect_filled(lane_rect, 0.0, lane_bg);
        painter.line_segment(
            [pos2(lane_rect.min.x, lane_rect.max.y), pos2(lane_rect.max.x, lane_rect.max.y)],
            Stroke::new(1.0_f32, pal.border.gamma_multiply(0.5)),
        );

        for el in &track.elements {
            let x0 = time_to_x(el.start_time);
            let x1 = time_to_x(el.end_time()).max(x0 + 8.0);
            let clip_rect = Rect::from_min_max(pos2(x0, y_top + 2.0), pos2(x1, y_top + TRACK_H - 2.0));
            clip_hits.push(ClipHit {
                track_idx: t_idx,
                element_id: el.id.clone(),
                rect: clip_rect,
            });

            let is_sel = app.selected_ids.contains(&el.id);
            let base_col = track_clip_color(track.track_type);
            let fill_col = if el.hidden || track.hidden {
                base_col.gamma_multiply(0.4)
            } else {
                base_col
            };

            painter.rect_filled(clip_rect, CornerRadius::same(5), fill_col);

            // Render thumbnail strip for Video / Image clips
            match &el.kind {
                ElementKind::Video { media_id, .. } | ElementKind::Image { media_id } => {
                    if let Some(tex) = app.get_thumb_texture(ctx, media_id) {
                        let thumb_w = (clip_rect.height() * 16.0 / 9.0).max(28.0);
                        let mut tx = clip_rect.min.x;
                        let clip_painter = painter.with_clip_rect(clip_rect);
                        while tx < clip_rect.max.x {
                            let tr = Rect::from_min_size(pos2(tx, clip_rect.min.y), vec2(thumb_w, clip_rect.height()));
                            clip_painter.image(
                                tex.id(),
                                tr,
                                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                Color32::from_white_alpha(if el.hidden { 100 } else { 220 }),
                            );
                            tx += thumb_w;
                        }
                    }
                }
                _ => {}
            }

            // Render real Audio Waveform peaks for Audio clips or Video clips with source audio!
            let audio_media_id = match &el.kind {
                ElementKind::Audio { media_id, .. } => Some(media_id.as_str()),
                ElementKind::Video { media_id, source_audio_enabled: true, .. } => Some(media_id.as_str()),
                _ => None,
            };
            if let Some(mid) = audio_media_id {
                if let Some(ad) = app.media.audio.get(mid) {
                    let peaks = &ad.waveform_peaks;
                    if !peaks.is_empty() && ad.duration_sec > 0.001 {
                        let bar_step = 3.0f32;
                        let clip_w = clip_rect.width();
                        let bars = (clip_w / bar_step).floor().clamp(1.0, 600.0) as usize;
                        let trim_s = el.trim_start.to_seconds();
                        let dur_s = el.duration.to_seconds();
                        let wf_h = if track.track_type == TrackType::Audio {
                            clip_rect.height() * 0.72
                        } else {
                            clip_rect.height() * 0.32
                        };
                        let mid_y = if track.track_type == TrackType::Audio {
                            clip_rect.center().y
                        } else {
                            clip_rect.max.y - wf_h * 0.55
                        };
                        let wf_col = Color32::from_rgba_unmultiplied(255, 255, 255, 178);
                        for b in 0..bars {
                            let frac = b as f64 / bars.max(1) as f64;
                            let sample_t = trim_s + frac * dur_s;
                            let p_idx = ((sample_t / ad.duration_sec) * peaks.len() as f64)
                                .clamp(0.0, (peaks.len() - 1) as f64) as usize;
                            let amp = peaks[p_idx].clamp(0.05, 1.0);
                            let bx = clip_rect.min.x + b as f32 * bar_step + 1.0;
                            let hh = amp * wf_h * 0.5;
                            painter.line_segment(
                                [pos2(bx, mid_y - hh), pos2(bx, mid_y + hh)],
                                Stroke::new(1.5_f32, wf_col),
                            );
                        }
                    }
                }
            }

            // Clip label pill
            let clip_p = painter.with_clip_rect(clip_rect.shrink(3.0));
            clip_p.text(
                pos2(clip_rect.min.x + 6.0, clip_rect.min.y + 4.0),
                egui::Align2::LEFT_TOP,
                &el.name,
                FontId::proportional(11.0),
                Color32::WHITE,
            );

            // Keyframe diamonds along bottom of clip
            if !el.animations.channels.is_empty() {
                let ky = clip_rect.max.y - 6.0;
                for kfs in el.animations.channels.values() {
                    for kf in kfs {
                        let kx = time_to_x(el.start_time + MediaTime::from_seconds(kf.local_time_sec));
                        if kx >= clip_rect.min.x && kx <= clip_rect.max.x {
                            let pts = vec![
                                pos2(kx, ky - 3.5),
                                pos2(kx + 3.5, ky),
                                pos2(kx, ky + 3.5),
                                pos2(kx - 3.5, ky),
                            ];
                            painter.add(egui::Shape::convex_polygon(pts, Color32::from_rgb(250, 204, 21), Stroke::NONE));
                        }
                    }
                }
            }

            // Selection border + left/right trim handle grips
            if is_sel {
                painter.rect_stroke(
                    clip_rect,
                    CornerRadius::same(5),
                    Stroke::new(2.0_f32, Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
                let grip_l = Rect::from_min_size(clip_rect.min, vec2(6.0, clip_rect.height()));
                let grip_r = Rect::from_min_size(pos2(clip_rect.max.x - 6.0, clip_rect.min.y), vec2(6.0, clip_rect.height()));
                painter.rect_filled(grip_l, CornerRadius::same(3), pal.accent_cyan);
                painter.rect_filled(grip_r, CornerRadius::same(3), pal.accent_cyan);
            } else {
                painter.rect_stroke(
                    clip_rect,
                    CornerRadius::same(5),
                    Stroke::new(1.0_f32, Color32::from_black_alpha(120)),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }

    // Active Magnetic Snap Guide Line
    if let Some(ref drag) = app.timeline_drag {
        if let Some(snap_t) = drag.snap_guide {
            let sx = time_to_x(snap_t);
            painter.line_segment(
                [pos2(sx, canvas_rect.min.y), pos2(sx, canvas_rect.max.y)],
                Stroke::new(1.5_f32, pal.snap_line),
            );
        }
    }

    // Playhead Scrub Line & Handle
    let ph_x = time_to_x(app.playhead);
    painter.line_segment(
        [pos2(ph_x, ruler_rect.min.y), pos2(ph_x, canvas_rect.max.y)],
        Stroke::new(1.8_f32, pal.playhead),
    );
    let head_pts = vec![
        pos2(ph_x - 6.0, ruler_rect.min.y + 2.0),
        pos2(ph_x + 6.0, ruler_rect.min.y + 2.0),
        pos2(ph_x + 6.0, ruler_rect.min.y + 11.0),
        pos2(ph_x, ruler_rect.min.y + 18.0),
        pos2(ph_x - 6.0, ruler_rect.min.y + 11.0),
    ];
    painter.add(egui::Shape::convex_polygon(head_pts, pal.playhead, Stroke::NONE));

    // ---- Pointer Interaction ----
    let shift_held = ctx.input(|i| i.modifiers.shift || i.modifiers.ctrl);

    if let Some(ptr) = resp.interact_pointer_pos() {
        // Click or drag in ruler -> scrub playhead
        if resp.clicked() {
            if ptr.y <= ruler_rect.max.y {
                app.seek_to(x_to_time(ptr.x));
            } else if let Some(hit) = clip_hits.iter().rev().find(|c| c.rect.contains(ptr)) {
                if shift_held {
                    if !app.selected_ids.remove(&hit.element_id) {
                        app.selected_ids.insert(hit.element_id.clone());
                    }
                } else {
                    app.selected_ids.clear();
                    app.selected_ids.insert(hit.element_id.clone());
                }
            } else {
                app.selected_ids.clear();
                app.seek_to(x_to_time(ptr.x));
            }
        }

        if resp.drag_started() {
            if ptr.y <= ruler_rect.max.y {
                app.scrubbing_playhead = true;
                app.seek_to(x_to_time(ptr.x));
            } else if let Some(hit) = clip_hits.iter().rev().find(|c| c.rect.contains(ptr)) {
                if !app.selected_ids.contains(&hit.element_id) {
                    app.selected_ids.clear();
                    app.selected_ids.insert(hit.element_id.clone());
                }
                let kind = if (ptr.x - hit.rect.min.x).abs() <= 9.0 && hit.rect.width() > 22.0 {
                    TimelineDragKind::TrimLeft
                } else if (ptr.x - hit.rect.max.x).abs() <= 9.0 && hit.rect.width() > 22.0 {
                    TimelineDragKind::TrimRight
                } else {
                    TimelineDragKind::Move
                };
                if let Some((_, el)) = app.project.active_scene().find_element(&hit.element_id) {
                    app.timeline_drag = Some(TimelineDragState {
                        element_id: hit.element_id.clone(),
                        track_idx: hit.track_idx,
                        kind,
                        initial_start: el.start_time,
                        initial_duration: el.duration,
                        initial_trim_start: el.trim_start,
                        pointer_start_x: ptr.x,
                        snap_guide: None,
                        pushed_history: false,
                    });
                }
            } else {
                app.scrubbing_playhead = true;
                app.seek_to(x_to_time(ptr.x));
            }
        }

        if resp.dragged() {
            if app.scrubbing_playhead {
                app.seek_to(x_to_time(ptr.x));
            } else if let Some(mut drag) = app.timeline_drag.clone() {
                if !drag.pushed_history {
                    app.push_undo();
                    drag.pushed_history = true;
                }
                let dx_sec = (ptr.x - drag.pointer_start_x) as f64 / pps as f64;
                let delta_t = MediaTime::from_seconds(dx_sec);
                let min_dur = MediaTime::from_seconds(0.1);
                let snap_thresh = MediaTime::from_seconds(10.0 / pps as f64);

                let mut exclude = std::collections::HashSet::new();
                exclude.insert(drag.element_id.clone());
                let snap_pts = if app.snapping_enabled {
                    collect_snap_points(app.project.active_scene(), app.playhead, &exclude)
                } else {
                    Vec::new()
                };

                drag.snap_guide = None;

                match drag.kind {
                    TimelineDragKind::Move => {
                        let raw_start = (drag.initial_start + delta_t).max(MediaTime::ZERO);
                        let (mut final_start, guide_l) = if app.snapping_enabled {
                            snap_time(raw_start, &snap_pts, snap_thresh)
                        } else {
                            (raw_start, None)
                        };
                        let mut guide = guide_l;
                        if guide.is_none() && app.snapping_enabled {
                            let raw_end = raw_start + drag.initial_duration;
                            let (snapped_end, guide_r) = snap_time(raw_end, &snap_pts, snap_thresh);
                            if guide_r.is_some() {
                                final_start = (snapped_end - drag.initial_duration).max(MediaTime::ZERO);
                                guide = guide_r;
                            }
                        }
                        drag.snap_guide = guide;

                        // Check vertical track reassignment
                        let target_track_idx = (((ptr.y - canvas_rect.min.y - RULER_H) / (TRACK_H + TRACK_GAP)).floor() as isize)
                            .clamp(0, app.project.active_scene().tracks.len().saturating_sub(1) as isize) as usize;

                        let scene = app.project.active_scene_mut();
                        if target_track_idx != drag.track_idx {
                            let compatible = scene
                                .tracks
                                .get(drag.track_idx)
                                .zip(scene.tracks.get(target_track_idx))
                                .is_some_and(|(a, b)| a.track_type == b.track_type);
                            if compatible {
                                if let Some(pos) = scene.tracks[drag.track_idx]
                                    .elements
                                    .iter()
                                    .position(|e| e.id == drag.element_id)
                                {
                                    let mut moved = scene.tracks[drag.track_idx].elements.remove(pos);
                                    moved.start_time = final_start;
                                    scene.tracks[target_track_idx].elements.push(moved);
                                    sort_track_elements(&mut scene.tracks[target_track_idx]);
                                    drag.track_idx = target_track_idx;
                                }
                            }
                        }
                        if let Some(el) = scene.find_element_mut(&drag.element_id) {
                            el.start_time = final_start;
                        }
                        app.preview_dirty = true;
                    }
                    TimelineDragKind::TrimLeft => {
                        let initial_end = drag.initial_start + drag.initial_duration;
                        let max_start = initial_end - min_dur;
                        let raw_start = (drag.initial_start + delta_t).clamp(MediaTime::ZERO, max_start);
                        let (snapped, guide) = if app.snapping_enabled {
                            snap_time(raw_start, &snap_pts, snap_thresh)
                        } else {
                            (raw_start, None)
                        };
                        let new_start = snapped.clamp(MediaTime::ZERO, max_start);
                        let shift = new_start - drag.initial_start;
                        let new_trim_start = (drag.initial_trim_start + shift).max(MediaTime::ZERO);
                        let actual_shift = new_trim_start - drag.initial_trim_start;
                        drag.snap_guide = guide;

                        if let Some(el) = app.project.active_scene_mut().find_element_mut(&drag.element_id) {
                            el.start_time = drag.initial_start + actual_shift;
                            el.trim_start = new_trim_start;
                            el.duration = (drag.initial_duration - actual_shift).max(min_dur);
                            app.preview_dirty = true;
                        }
                    }
                    TimelineDragKind::TrimRight => {
                        let raw_end = (drag.initial_start + drag.initial_duration + delta_t)
                            .max(drag.initial_start + min_dur);
                        let (snapped_end, guide) = if app.snapping_enabled {
                            snap_time(raw_end, &snap_pts, snap_thresh)
                        } else {
                            (raw_end, None)
                        };
                        drag.snap_guide = guide;
                        if let Some(el) = app.project.active_scene_mut().find_element_mut(&drag.element_id) {
                            let mut new_dur = (snapped_end - drag.initial_start).max(min_dur);
                            if let Some(src_dur) = el.source_duration {
                                if matches!(el.kind, ElementKind::Video { .. } | ElementKind::Audio { .. }) {
                                    let max_dur = (src_dur - el.trim_start).max(min_dur);
                                    new_dur = new_dur.min(max_dur);
                                }
                            }
                            el.duration = new_dur;
                            app.preview_dirty = true;
                        }
                    }
                }
                app.timeline_drag = Some(drag);
            }
        }
    }

    if resp.drag_stopped() {
        app.scrubbing_playhead = false;
        if app.timeline_drag.take().is_some() {
            for tr in &mut app.project.active_scene_mut().tracks {
                sort_track_elements(tr);
            }
        }
    }
}
