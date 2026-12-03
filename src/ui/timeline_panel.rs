use crate::model::*;
use crate::time::{MediaTime, TimeCodeFormat, format_timecode};
use crate::timeline_ops::*;
use crate::ui::state::{
    BookmarkDragState, KeyframeDragState, OpenCutApp, TimelineContextTarget, TimelineDragKind,
    TimelineDragState,
};
use crate::ui::theme::{Palette, track_clip_color};
use egui::{
    Color32, CornerRadius, FontId, Rect, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2,
};

const TRACK_HEADER_W: f32 = 168.0;
const RULER_H: f32 = 34.0;
const TRACK_H: f32 = 46.0;
const KF_LANE_H: f32 = 22.0;
const TRACK_GAP: f32 = 4.0;

#[derive(Clone)]
struct TrackLayoutRow {
    track_idx: usize,
    y_top: f32,
    total_h: f32,
    expanded_rows: Vec<(String, AnimProperty)>,
}

fn compute_track_layouts(scene: &Scene, expanded_ids: &std::collections::HashSet<String>) -> Vec<TrackLayoutRow> {
    let mut rows = Vec::with_capacity(scene.tracks.len());
    let mut y = 0.0_f32;
    for (idx, tr) in scene.tracks.iter().enumerate() {
        let mut exp: Vec<(String, AnimProperty)> = Vec::new();
        for el in &tr.elements {
            if expanded_ids.contains(&el.id) {
                for &prop in el.animations.channels.keys() {
                    exp.push((el.id.clone(), prop));
                }
            }
        }
        let total_h = TRACK_H + exp.len() as f32 * KF_LANE_H;
        rows.push(TrackLayoutRow {
            track_idx: idx,
            y_top: y,
            total_h,
            expanded_rows: exp,
        });
        y += total_h + TRACK_GAP;
    }
    rows
}

pub fn show_timeline_panel(app: &mut OpenCutApp, ctx: &egui::Context, ui: &mut Ui, pal: Palette) {
    show_timeline_toolbar(app, ui, pal);
    ui.separator();

    let total_dur = app.project.active_scene().total_duration();
    let timeline_sec = (total_dur.to_seconds() + 20.0).max(60.0);
    let pps = app.pixels_per_second;
    let content_w = (timeline_sec as f32 * pps).max(ui.available_width() - TRACK_HEADER_W);
    let layouts = compute_track_layouts(app.project.active_scene(), &app.expanded_element_ids);
    let tracks_total_h = layouts
        .last()
        .map(|r| r.y_top + r.total_h + 36.0)
        .unwrap_or(160.0)
        .max(160.0);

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
    let mut move_up_idx: Option<usize> = None;
    let mut move_down_idx: Option<usize> = None;

    ScrollArea::vertical()
        .id_salt("timeline-vert")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                // Left fixed Track Headers column
                ui.vertical(|ui| {
                    ui.set_width(TRACK_HEADER_W);
                    ui.spacing_mut().item_spacing.y = 0.0;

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

                    let tracks_meta: Vec<(String, TrackType, bool, bool, bool)> = app
                        .project
                        .active_scene()
                        .tracks
                        .iter()
                        .map(|t| (t.name.clone(), t.track_type, t.is_main, t.muted, t.hidden))
                        .collect();

                    let main_idx = app
                        .project
                        .active_scene()
                        .tracks
                        .iter()
                        .position(|t| t.is_main)
                        .unwrap_or(0);

                    for (layout, (name, tt, is_main, muted, hidden)) in
                        layouts.iter().zip(tracks_meta.into_iter())
                    {
                        let idx = layout.track_idx;
                        let is_overlay = !is_main && tt != TrackType::Audio;
                        let can_move_up = is_overlay && idx > 0;
                        let can_move_down = is_overlay && idx + 1 < main_idx;
                        let (row_rect, _) =
                            ui.allocate_exact_size(vec2(TRACK_HEADER_W, TRACK_H), Sense::hover());
                        let p = ui.painter_at(row_rect);
                        p.rect_filled(row_rect, 4.0, pal.bg_card);
                        p.rect_stroke(row_rect, 4.0, Stroke::new(1.0_f32, pal.border), egui::StrokeKind::Inside);

                        let stripe = Rect::from_min_size(row_rect.min, vec2(4.0, row_rect.height()));
                        p.rect_filled(stripe, 2.0, track_clip_color(tt));

                        let inner_rect = row_rect.shrink2(vec2(7.0, 4.0));
                        ui.scope_builder(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&name).strong().size(11.0));
                                    ui.label(
                                        RichText::new(if is_main { "Main" } else { tt.label() })
                                            .size(9.5)
                                            .color(pal.text_muted),
                                    );
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    if !is_main && ui.small_button("X").on_hover_text("Delete track").clicked() {
                                        del_track_idx = Some(idx);
                                    }
                                    if is_overlay {
                                        if ui
                                            .add_enabled(
                                                can_move_down,
                                                egui::Button::new(RichText::new("▼").size(9.0)).frame(false),
                                            )
                                            .on_hover_text("Move layer down (behind)")
                                            .clicked()
                                        {
                                            move_down_idx = Some(idx);
                                        }
                                        if ui
                                            .add_enabled(
                                                can_move_up,
                                                egui::Button::new(RichText::new("▲").size(9.0)).frame(false),
                                            )
                                            .on_hover_text("Move layer up (in front)")
                                            .clicked()
                                        {
                                            move_up_idx = Some(idx);
                                        }
                                    }
                                    if matches!(tt, TrackType::Video | TrackType::Audio) {
                                        let m_col = if muted {
                                            Color32::from_rgb(239, 68, 68)
                                        } else {
                                            pal.text_muted
                                        };
                                        if ui
                                            .add(egui::Button::new(RichText::new("M").size(10.0).color(m_col)).frame(false))
                                            .on_hover_text(if muted { "Unmute track" } else { "Mute track" })
                                            .clicked()
                                        {
                                            toggle_mute_idx = Some(idx);
                                        }
                                    }
                                    if tt != TrackType::Audio {
                                        let h_col = if hidden {
                                            Color32::from_rgb(245, 158, 11)
                                        } else {
                                            pal.text_muted
                                        };
                                        if ui
                                            .add(egui::Button::new(RichText::new("H").size(10.0).color(h_col)).frame(false))
                                            .on_hover_text(if hidden { "Show track" } else { "Hide track" })
                                            .clicked()
                                        {
                                            toggle_hide_idx = Some(idx);
                                        }
                                    }
                                });
                            });
                        });

                        // Expanded keyframe property lane labels
                        for (_, prop) in &layout.expanded_rows {
                            let (kf_rect, _) =
                                ui.allocate_exact_size(vec2(TRACK_HEADER_W, KF_LANE_H), Sense::hover());
                            let kp = ui.painter_at(kf_rect);
                            kp.rect_filled(kf_rect, 2.0, pal.bg_panel);
                            kp.text(
                                pos2(kf_rect.min.x + 14.0, kf_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                format!("◆ {}", prop.label()),
                                FontId::proportional(10.5),
                                pal.text_muted,
                            );
                        }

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
                        draw_and_interact_timeline_canvas(app, ctx, ui, canvas_rect, resp, &layouts, pal);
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
    if let Some(idx) = move_up_idx {
        app.push_undo();
        if move_track_up(app.project.active_scene_mut(), idx) {
            app.preview_dirty = true;
            app.toast("Moved layer up (in front)");
        }
    }
    if let Some(idx) = move_down_idx {
        app.push_undo();
        if move_track_down(app.project.active_scene_mut(), idx) {
            app.preview_dirty = true;
            app.toast("Moved layer down (behind)");
        }
    }
}

fn show_timeline_toolbar(app: &mut OpenCutApp, ui: &mut Ui, pal: Palette) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;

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

        let sel_video = app.single_selected_id().and_then(|id| {
            app.project.active_scene().find_element(&id).and_then(|(_, el)| {
                if let ElementKind::Video { source_audio_enabled, .. } = el.kind {
                    Some((id, source_audio_enabled))
                } else {
                    None
                }
            })
        });
        let audio_btn_label = match sel_video {
            Some((_, false)) => "Recover Audio",
            _ => "Extract Audio",
        };
        if ui
            .add_enabled(sel_video.is_some(), egui::Button::new(audio_btn_label))
            .on_hover_text("Separate or recover video source audio")
            .clicked()
        {
            if let Some((vid_id, _)) = sel_video {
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
            .on_hover_text("Delete selected (Del / Backspace)")
            .clicked()
        {
            app.push_undo();
            if delete_selected(app.project.active_scene_mut(), &app.selected_ids, app.ripple_editing) {
                app.selected_ids.clear();
                app.preview_dirty = true;
            }
        }

        ui.separator();

        let fps = app.project.settings.fps;
        let tol = MediaTime::from_ticks(fps.ticks_per_frame() * 2);
        let is_bookmarked = app
            .project
            .active_scene()
            .bookmarks
            .iter()
            .any(|b| (b.time - app.playhead).abs() <= tol);
        let bm_btn = egui::Button::new(
            RichText::new(if is_bookmarked { "Bookmark ★" } else { "Bookmark (B)" })
                .color(if is_bookmarked { Color32::WHITE } else { pal.text_primary }),
        )
        .fill(if is_bookmarked { pal.bookmark } else { pal.bg_card });
        if ui
            .add(bm_btn)
            .on_hover_text(if is_bookmarked { "Remove bookmark at playhead (B)" } else { "Add bookmark at playhead (B)" })
            .clicked()
        {
            app.push_undo();
            toggle_bookmark(app.project.active_scene_mut(), app.playhead, fps);
        }

        // Keyframe graph inspector shortcut button (matches OpenCut toolbar!)
        let sel_has_kf = app.single_selected_id().is_some_and(|id| {
            app.project
                .active_scene()
                .find_element(&id)
                .is_some_and(|(_, el)| !el.animations.channels.is_empty())
        });
        if ui
            .add_enabled(sel_has_kf, egui::Button::new("Curves"))
            .on_hover_text("Open keyframe easing curve editor in Properties")
            .clicked()
        {
            app.properties_tab = crate::ui::state::PropertiesTab::Animation;
        }

        // Center Scene Selector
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
                        app.expanded_element_ids.clear();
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
                app.expanded_element_ids.clear();
                app.playhead = MediaTime::ZERO;
                app.preview_dirty = true;
                ui.close_menu();
            }
        });

        // Right Section: Snap, Ripple, Zoom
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
    layouts: &[TrackLayoutRow],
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
            pos2(x + 4.0, ruler_rect.min.y + 3.0),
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

    // Draw Bookmarks on bottom half of Ruler (with optional range highlight bar!)
    struct BookmarkHit {
        idx: usize,
        rect: Rect,
    }
    let mut bookmark_hits: Vec<BookmarkHit> = Vec::new();
    for (b_idx, bm) in app.project.active_scene().bookmarks.iter().enumerate() {
        let bx = time_to_x(bm.time);
        let col = Color32::from_rgba_unmultiplied(bm.color[0], bm.color[1], bm.color[2], 255);
        let top_y = ruler_rect.max.y - 14.0;
        let bot_y = ruler_rect.max.y - 1.0;

        if bm.duration > MediaTime::ZERO {
            let bw = (bm.duration.to_seconds() as f32 * pps).max(2.0);
            let range_rect = Rect::from_min_size(pos2(bx, top_y + 2.0), vec2(bw, 10.0));
            painter.rect_filled(range_rect, 2.0, col.gamma_multiply(0.35));
        }

        // Pentagon bookmark marker matching opencut.app
        let pts = vec![
            pos2(bx - 5.0, top_y),
            pos2(bx + 5.0, top_y),
            pos2(bx + 5.0, bot_y - 4.0),
            pos2(bx, bot_y),
            pos2(bx - 5.0, bot_y - 4.0),
        ];
        painter.add(egui::Shape::convex_polygon(pts, col, Stroke::new(1.0_f32, pal.bg_app)));
        bookmark_hits.push(BookmarkHit {
            idx: b_idx,
            rect: Rect::from_min_max(pos2(bx - 7.0, top_y - 2.0), pos2(bx + 7.0, bot_y + 2.0)),
        });
    }

    // Track lane backgrounds, clips & expanded keyframe sub-lanes
    struct ClipHit {
        track_idx: usize,
        element_id: String,
        rect: Rect,
    }
    struct KeyframeHit {
        element_id: String,
        prop: AnimProperty,
        kf_index: usize,
        rect: Rect,
    }
    let mut clip_hits: Vec<ClipHit> = Vec::new();
    let mut kf_hits: Vec<KeyframeHit> = Vec::new();
    let mut track_rects: Vec<(usize, Rect)> = Vec::new();

    let tracks_snapshot = app.project.active_scene().tracks.clone();

    for (layout, track) in layouts.iter().zip(tracks_snapshot.iter()) {
        let t_idx = layout.track_idx;
        let y_top = canvas_rect.min.y + RULER_H + layout.y_top;
        let lane_rect =
            Rect::from_min_size(pos2(canvas_rect.min.x, y_top), vec2(canvas_rect.width(), layout.total_h));
        track_rects.push((t_idx, lane_rect));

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
            let fill_col = if el.hidden || track.hidden || el.is_muted() {
                base_col.gamma_multiply(0.45)
            } else {
                base_col
            };

            painter.rect_filled(clip_rect, CornerRadius::same(5), fill_col);

            // Filmstrip thumbnail strip for Video / Image clips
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

            // Real audio waveform peaks for Audio clips or Video clips with source audio
            let audio_media_id = match &el.kind {
                ElementKind::Audio { media_id, muted: false, .. } => Some(media_id.as_str()),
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

            // Visual Transition wedges & cross-clip seam badges!
            if let Some(tin) = el.transition_in {
                let eff_dur = tin.duration_sec.min(el.duration.to_seconds() * 0.5).max(0.05);
                let tw = (eff_dur as f32 * pps).clamp(10.0, clip_rect.width() * 0.5);
                let wedge_col = Color32::from_rgba_unmultiplied(56, 189, 248, 125);
                let pts = vec![
                    clip_rect.min,
                    pos2(clip_rect.min.x + tw, clip_rect.min.y),
                    pos2(clip_rect.min.x, clip_rect.max.y),
                ];
                painter.add(egui::Shape::convex_polygon(
                    pts,
                    wedge_col,
                    Stroke::new(1.0_f32, Color32::from_rgb(56, 189, 248)),
                ));

                // Check if this is an active Cross-Clip (A -> B) seam transition
                let tol = MediaTime::from_seconds(0.08).0;
                let has_prev = track.elements.iter().any(|o| {
                    o.id != el.id
                        && !o.hidden
                        && o.is_visual()
                        && (el.start_time.0 - o.end_time().0).abs() <= tol
                });
                if has_prev {
                    let pill = Rect::from_center_size(
                        pos2(clip_rect.min.x, clip_rect.center().y),
                        vec2(20.0, 16.0),
                    );
                    painter.rect_filled(pill, CornerRadius::same(4), Color32::from_rgb(14, 165, 233));
                    painter.rect_stroke(
                        pill,
                        CornerRadius::same(4),
                        Stroke::new(1.0_f32, Color32::WHITE),
                        egui::StrokeKind::Inside,
                    );
                    painter.text(
                        pill.center(),
                        egui::Align2::CENTER_CENTER,
                        "⇄",
                        FontId::proportional(10.5),
                        Color32::WHITE,
                    );
                }
            }
            if let Some(tout) = el.transition_out {
                let eff_dur = tout.duration_sec.min(el.duration.to_seconds() * 0.5).max(0.05);
                let tw = (eff_dur as f32 * pps).clamp(10.0, clip_rect.width() * 0.5);
                let wedge_col = Color32::from_rgba_unmultiplied(245, 158, 11, 125);
                let pts = vec![
                    pos2(clip_rect.max.x - tw, clip_rect.min.y),
                    pos2(clip_rect.max.x, clip_rect.min.y),
                    clip_rect.max,
                ];
                painter.add(egui::Shape::convex_polygon(
                    pts,
                    wedge_col,
                    Stroke::new(1.0_f32, Color32::from_rgb(245, 158, 11)),
                ));
            }

            // Clip label
            let clip_p = painter.with_clip_rect(clip_rect.shrink(3.0));
            let prefix = if el.hidden { "[Hidden] " } else if el.is_muted() { "[Muted] " } else { "" };
            clip_p.text(
                pos2(clip_rect.min.x + 6.0, clip_rect.min.y + 4.0),
                egui::Align2::LEFT_TOP,
                format!("{prefix}{}", el.name),
                FontId::proportional(11.0),
                Color32::WHITE,
            );

            // Keyframe diamonds on clip body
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

            // Selection border + left/right resize grips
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

        // Draw expanded per-property keyframe sub-lanes!
        for (sub_i, (exp_el_id, prop)) in layout.expanded_rows.iter().enumerate() {
            let sub_y = y_top + TRACK_H + sub_i as f32 * KF_LANE_H;
            let sub_rect = Rect::from_min_size(pos2(canvas_rect.min.x, sub_y), vec2(canvas_rect.width(), KF_LANE_H));
            painter.rect_filled(sub_rect, 0.0, pal.bg_panel.gamma_multiply(0.85));
            painter.line_segment(
                [pos2(sub_rect.min.x, sub_rect.max.y), pos2(sub_rect.max.x, sub_rect.max.y)],
                Stroke::new(1.0_f32, pal.border.gamma_multiply(0.4)),
            );

            if let Some(el) = track.elements.iter().find(|e| &e.id == exp_el_id) {
                let ex0 = time_to_x(el.start_time);
                let ex1 = time_to_x(el.end_time());
                painter.rect_filled(
                    Rect::from_min_max(pos2(ex0, sub_y + 2.0), pos2(ex1, sub_y + KF_LANE_H - 2.0)),
                    2.0,
                    pal.bg_card,
                );
                if let Some(kfs) = el.animations.channels.get(prop) {
                    let cy = sub_rect.center().y;
                    for (kf_i, kf) in kfs.iter().enumerate() {
                        let kx = time_to_x(el.start_time + MediaTime::from_seconds(kf.local_time_sec));
                        let pts = vec![
                            pos2(kx, cy - 5.5),
                            pos2(kx + 5.5, cy),
                            pos2(kx, cy + 5.5),
                            pos2(kx - 5.5, cy),
                        ];
                        painter.add(egui::Shape::convex_polygon(
                            pts,
                            Color32::from_rgb(250, 204, 21),
                            Stroke::new(1.0_f32, Color32::BLACK),
                        ));
                        kf_hits.push(KeyframeHit {
                            element_id: exp_el_id.clone(),
                            prop: *prop,
                            kf_index: kf_i,
                            rect: Rect::from_center_size(pos2(kx, cy), vec2(14.0, 14.0)),
                        });
                    }
                }
            }
        }
    }

    // Marquee Selection Box
    if let Some((a, b)) = app.marquee_select {
        let sel_rect = Rect::from_two_pos(a, b);
        painter.rect_filled(sel_rect, 2.0, pal.accent_cyan.gamma_multiply(0.18));
        painter.rect_stroke(sel_rect, 2.0, Stroke::new(1.5_f32, pal.accent_cyan), egui::StrokeKind::Inside);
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

    // ---- Detect Right-Click target BEFORE opening egui context menu ----
    if resp.secondary_clicked() {
        if let Some(ptr) = resp.interact_pointer_pos() {
            if let Some(bm) = bookmark_hits.iter().rev().find(|b| b.rect.contains(ptr)) {
                app.timeline_context = Some(TimelineContextTarget::Bookmark { bookmark_idx: bm.idx });
            } else if let Some(hit) = clip_hits.iter().rev().find(|c| c.rect.contains(ptr)) {
                // Exact OpenCut behavior: right-clicking an unselected clip selects it!
                if !app.selected_ids.contains(&hit.element_id) {
                    app.selected_ids.clear();
                    app.selected_ids.insert(hit.element_id.clone());
                }
                app.timeline_context = Some(TimelineContextTarget::Clip {
                    element_id: hit.element_id.clone(),
                });
            } else if let Some((t_idx, _)) = track_rects.iter().find(|(_, r)| r.contains(ptr)) {
                app.timeline_context = Some(TimelineContextTarget::Track { track_idx: *t_idx });
            } else {
                app.timeline_context = None;
            }
        }
    }

    // ---- Exact OpenCut Timeline Right-Click Context Menus ----
    resp.context_menu(|ui| {
        let Some(target) = app.timeline_context.clone() else {
            ui.close_menu();
            return;
        };
        match target {
            TimelineContextTarget::Clip { element_id } => {
                show_clip_context_menu(app, ui, &element_id, pal);
            }
            TimelineContextTarget::Track { track_idx } => {
                show_track_context_menu(app, ui, track_idx);
            }
            TimelineContextTarget::Bookmark { bookmark_idx } => {
                ui.set_min_width(160.0);
                if ui.button("Edit bookmark...").clicked() {
                    app.editing_bookmark_idx = Some(bookmark_idx);
                    ui.close_menu();
                }
                ui.separator();
                if ui
                    .button(RichText::new("Delete bookmark").color(Color32::from_rgb(239, 68, 68)))
                    .clicked()
                {
                    app.push_undo();
                    let scene = app.project.active_scene_mut();
                    if bookmark_idx < scene.bookmarks.len() {
                        scene.bookmarks.remove(bookmark_idx);
                    }
                    ui.close_menu();
                }
            }
        }
    });

    // ---- Left-Mouse Pointer Interaction ----
    let shift_held = ctx.input(|i| i.modifiers.shift || i.modifiers.ctrl);

    if let Some(ptr) = resp.interact_pointer_pos() {
        // Double-click bookmark -> open bookmark Note/Color/Duration editor!
        if resp.double_clicked() {
            if let Some(bm) = bookmark_hits.iter().rev().find(|b| b.rect.contains(ptr)) {
                app.editing_bookmark_idx = Some(bm.idx);
                return;
            }
        }

        if resp.clicked() {
            if let Some(bm) = bookmark_hits.iter().rev().find(|b| b.rect.contains(ptr)) {
                if let Some(b) = app.project.active_scene().bookmarks.get(bm.idx) {
                    let t = b.time;
                    app.seek_to(t);
                }
            } else if ptr.y <= ruler_rect.max.y {
                app.seek_to(x_to_time(ptr.x));
            } else if let Some(kh) = kf_hits.iter().rev().find(|k| k.rect.contains(ptr)) {
                app.selected_ids.clear();
                app.selected_ids.insert(kh.element_id.clone());
                app.selected_anim_prop = kh.prop;
                app.properties_tab = crate::ui::state::PropertiesTab::Animation;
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

        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(bm) = bookmark_hits.iter().rev().find(|b| b.rect.contains(ptr)) {
                if let Some(b) = app.project.active_scene().bookmarks.get(bm.idx) {
                    app.bookmark_drag = Some(BookmarkDragState {
                        bookmark_idx: bm.idx,
                        initial_time: b.time,
                        pointer_start_x: ptr.x,
                        pushed_history: false,
                    });
                }
            } else if ptr.y <= ruler_rect.max.y {
                app.scrubbing_playhead = true;
                app.seek_to(x_to_time(ptr.x));
            } else if let Some(kh) = kf_hits.iter().rev().find(|k| k.rect.contains(ptr)) {
                if let Some((_, el)) = app.project.active_scene().find_element(&kh.element_id) {
                    if let Some(kf) = el.animations.channels.get(&kh.prop).and_then(|v| v.get(kh.kf_index)) {
                        app.keyframe_drag = Some(KeyframeDragState {
                            element_id: kh.element_id.clone(),
                            prop: kh.prop,
                            kf_index: kh.kf_index,
                            initial_local_sec: kf.local_time_sec,
                            pointer_start_x: ptr.x,
                            pushed_history: false,
                        });
                    }
                }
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
                    let group_initial_starts: Vec<(String, MediaTime)> = app
                        .project
                        .active_scene()
                        .tracks
                        .iter()
                        .flat_map(|t| t.elements.iter())
                        .filter(|e| app.selected_ids.contains(&e.id) && e.id != hit.element_id)
                        .map(|e| (e.id.clone(), e.start_time))
                        .collect();

                    app.timeline_drag = Some(TimelineDragState {
                        element_id: hit.element_id.clone(),
                        track_idx: hit.track_idx,
                        kind,
                        initial_start: el.start_time,
                        initial_duration: el.duration,
                        initial_trim_start: el.trim_start,
                        initial_animations: el.animations.clone(),
                        group_initial_starts,
                        pointer_start_x: ptr.x,
                        snap_guide: None,
                        pushed_history: false,
                    });
                }
            } else {
                // Start marquee box selection on empty track background!
                app.marquee_select = Some((ptr, ptr));
            }
        }

        if resp.dragged_by(egui::PointerButton::Primary) {
            if app.scrubbing_playhead {
                app.seek_to(x_to_time(ptr.x));
            } else if let Some((start_p, _)) = app.marquee_select {
                app.marquee_select = Some((start_p, ptr));
                let box_rect = Rect::from_two_pos(start_p, ptr);
                if box_rect.width() > 4.0 || box_rect.height() > 4.0 {
                    app.selected_ids.clear();
                    for hit in &clip_hits {
                        if box_rect.intersects(hit.rect) {
                            app.selected_ids.insert(hit.element_id.clone());
                        }
                    }
                }
            } else if let Some(mut bdrag) = app.bookmark_drag.clone() {
                if !bdrag.pushed_history {
                    app.push_undo();
                    bdrag.pushed_history = true;
                }
                let dx_sec = (ptr.x - bdrag.pointer_start_x) as f64 / pps as f64;
                let new_t = (bdrag.initial_time + MediaTime::from_seconds(dx_sec))
                    .max(MediaTime::ZERO)
                    .round_to_frame(fps);
                if let Some(bm) = app.project.active_scene_mut().bookmarks.get_mut(bdrag.bookmark_idx) {
                    bm.time = new_t;
                }
                app.bookmark_drag = Some(bdrag);
            } else if let Some(mut kdrag) = app.keyframe_drag.clone() {
                if !kdrag.pushed_history {
                    app.push_undo();
                    kdrag.pushed_history = true;
                }
                let dx_sec = (ptr.x - kdrag.pointer_start_x) as f64 / pps as f64;
                if let Some(el) = app.project.active_scene_mut().find_element_mut(&kdrag.element_id) {
                    let max_sec = el.duration.to_seconds();
                    if let Some(kfs) = el.animations.channels.get_mut(&kdrag.prop) {
                        if let Some(kf) = kfs.get_mut(kdrag.kf_index) {
                            kf.local_time_sec = (kdrag.initial_local_sec + dx_sec).clamp(0.0, max_sec);
                            app.preview_dirty = true;
                        }
                    }
                }
                app.keyframe_drag = Some(kdrag);
            } else if let Some(mut drag) = app.timeline_drag.clone() {
                if !drag.pushed_history {
                    app.push_undo();
                    drag.pushed_history = true;
                }
                let dx_sec = (ptr.x - drag.pointer_start_x) as f64 / pps as f64;
                let delta_t = MediaTime::from_seconds(dx_sec);
                let min_dur = MediaTime::from_seconds(0.1);
                let snap_thresh = MediaTime::from_seconds(10.0 / pps as f64);

                let exclude = app.selected_ids.clone();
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
                        let actual_delta = final_start - drag.initial_start;

                        // Check vertical track reassignment (only for single-clip drag)
                        let target_track_idx = track_rects
                            .iter()
                            .find(|(_, r)| ptr.y >= r.min.y && ptr.y <= r.max.y)
                            .map(|(i, _)| *i)
                            .unwrap_or(drag.track_idx);

                        let scene = app.project.active_scene_mut();
                        if drag.group_initial_starts.is_empty() && target_track_idx != drag.track_idx {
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
                        // Move all other group-selected elements by the exact same delta!
                        for (other_id, other_init) in &drag.group_initial_starts {
                            if let Some(el) = scene.find_element_mut(other_id) {
                                el.start_time = (*other_init + actual_delta).max(MediaTime::ZERO);
                            }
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
                        drag.snap_guide = guide;

                        if let Some(el) = app.project.active_scene_mut().find_element_mut(&drag.element_id) {
                            let speed = el.playback_speed();
                            let src_shift = MediaTime::from_seconds(shift.to_seconds() * speed);
                            let new_trim_start = (drag.initial_trim_start + src_shift).max(MediaTime::ZERO);
                            let actual_src_shift = new_trim_start - drag.initial_trim_start;
                            let actual_shift = MediaTime::from_seconds(actual_src_shift.to_seconds() / speed);
                            el.start_time = drag.initial_start + actual_shift;
                            el.trim_start = new_trim_start;
                            el.duration = (drag.initial_duration - actual_shift).max(min_dur);
                            // Keep keyframes synchronized with the original clip content!
                            let shift_sec = actual_shift.to_seconds();
                            let mut shifted_anim = drag.initial_animations.clone();
                            for kfs in shifted_anim.channels.values_mut() {
                                for kf in kfs.iter_mut() {
                                    kf.local_time_sec = (kf.local_time_sec - shift_sec).max(0.0);
                                }
                            }
                            el.animations = shifted_anim;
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
                            if let Some(src_dur) = el.source_duration
                                && matches!(el.kind, ElementKind::Video { .. } | ElementKind::Audio { .. })
                            {
                                let remaining_src = (src_dur - el.trim_start).to_seconds().max(0.1);
                                let max_dur = MediaTime::from_seconds(remaining_src / el.playback_speed()).max(min_dur);
                                new_dur = new_dur.min(max_dur);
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
        app.marquee_select = None;
        if let Some(kdrag) = app.keyframe_drag.take() {
            if let Some(el) = app.project.active_scene_mut().find_element_mut(&kdrag.element_id) {
                if let Some(kfs) = el.animations.channels.get_mut(&kdrag.prop) {
                    kfs.sort_by(|a, b| a.local_time_sec.total_cmp(&b.local_time_sec));
                }
            }
        }
        if app.bookmark_drag.take().is_some() {
            app.project.active_scene_mut().bookmarks.sort_by_key(|b| b.time);
        }
        if app.timeline_drag.take().is_some() {
            for tr in &mut app.project.active_scene_mut().tracks {
                sort_track_elements(tr);
            }
        }
    }
}

fn menu_row_with_shortcut(ui: &mut Ui, label: &str, shortcut: &str, destructive: bool) -> bool {
    let text_col = if destructive {
        Color32::from_rgb(239, 68, 68)
    } else {
        ui.visuals().text_color()
    };
    let mut btn = egui::Button::new(RichText::new(label).color(text_col)).frame(false);
    if !shortcut.is_empty() {
        btn = btn.shortcut_text(RichText::new(shortcut).small().weak());
    }
    ui.add_sized(vec2(ui.available_width(), 24.0), btn).clicked()
}

/// Exact clone of opencut.app's Timeline Clip Right-Click Context Menu!
fn show_clip_context_menu(app: &mut OpenCutApp, ui: &mut Ui, element_id: &str, _pal: Palette) {
    ui.set_min_width(215.0);
    let Some((_, el_snap)) = app.project.active_scene().find_element(element_id) else {
        ui.close_menu();
        return;
    };
    let el = el_snap.clone();
    let sel_count = app.selected_ids.len().max(1);
    let is_multi = sel_count > 1;
    let has_kf = !el.animations.channels.is_empty();
    let is_expanded = app.expanded_element_ids.contains(element_id);

    // 1. Split
    if menu_row_with_shortcut(ui, "Split", "S", false) {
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
            app.toast("Split element at playhead");
        }
        ui.close_menu();
    }

    // 2. Copy
    if menu_row_with_shortcut(ui, "Copy", "CTRL C", false) {
        app.copy_selected();
        ui.close_menu();
    }

    // 3. Duplicate (single selection)
    if !is_multi && menu_row_with_shortcut(ui, "Duplicate", "CTRL D", false) {
        app.push_undo();
        let ids = duplicate_selected(app.project.active_scene_mut(), &app.selected_ids);
        if !ids.is_empty() {
            app.selected_ids = ids.into_iter().collect();
            app.preview_dirty = true;
        }
        ui.close_menu();
    }

    // 4. Mute / Unmute (for Audio & Video with audio)
    if el.has_audio_capability() {
        let mute_lbl = if el.is_muted() {
            if is_multi { format!("Unmute {sel_count} clips") } else { "Unmute".to_string() }
        } else if is_multi {
            format!("Mute {sel_count} clips")
        } else {
            "Mute".to_string()
        };
        if menu_row_with_shortcut(ui, &mute_lbl, "CTRL M", false) {
            app.toggle_selected_muted();
            ui.close_menu();
        }
    }

    // 5. Extract audio / Recover audio (for Video clips)
    if !is_multi {
        if let ElementKind::Video { source_audio_enabled, .. } = el.kind {
            let lbl = if source_audio_enabled { "Extract audio" } else { "Recover audio" };
            if menu_row_with_shortcut(ui, lbl, "", false) {
                app.push_undo();
                if let Some(res_id) = toggle_source_audio(app.project.active_scene_mut(), element_id) {
                    app.selected_ids.clear();
                    app.selected_ids.insert(res_id);
                    app.toast(if source_audio_enabled { "Extracted audio track" } else { "Recovered source audio" });
                }
                ui.close_menu();
            }
        }
    }

    // 6. Hide / Show (Video, Image, Text, Graphic, Sticker — NOT Audio or Effect)
    if el.can_be_hidden() {
        let vis_lbl = if el.hidden {
            if is_multi { format!("Show {sel_count} elements") } else { "Show".to_string() }
        } else if is_multi {
            format!("Hide {sel_count} elements")
        } else {
            "Hide".to_string()
        };
        if menu_row_with_shortcut(ui, &vis_lbl, "SHIFT H", false) {
            app.toggle_selected_hidden();
            ui.close_menu();
        }
    }

    // 6b. Bring forward / Send backward (z-layer ordering for visual clips!)
    if !is_multi && el.is_visual() {
        if menu_row_with_shortcut(ui, "Bring forward (layer up)", "", false) {
            app.push_undo();
            if bring_element_forward(app.project.active_scene_mut(), element_id) {
                app.preview_dirty = true;
                app.toast("Brought layer forward");
            }
            ui.close_menu();
        }
        if menu_row_with_shortcut(ui, "Send backward (layer down)", "", false) {
            app.push_undo();
            if send_element_backward(app.project.active_scene_mut(), element_id) {
                app.preview_dirty = true;
                app.toast("Sent layer backward");
            }
            ui.close_menu();
        }
    }

    // 7. Expand / Collapse keyframes (when element has keyframes)
    if has_kf {
        let kf_lbl = if is_expanded { "Collapse keyframes" } else { "Expand keyframes" };
        if menu_row_with_shortcut(ui, kf_lbl, "", false) {
            if is_expanded {
                app.expanded_element_ids.remove(element_id);
            } else {
                app.expanded_element_ids.insert(element_id.to_string());
            }
            ui.close_menu();
        }
    }

    // 8. Reveal media & Replace media (single media-backed clip)
    if !is_multi {
        if let Some(mid) = el.media_id().map(|s| s.to_string()) {
            if menu_row_with_shortcut(ui, "Reveal media", "", false) {
                app.reveal_media(&mid);
                ui.close_menu();
            }
            if menu_row_with_shortcut(ui, "Replace media", "", false) {
                app.replace_element_media(element_id);
                ui.close_menu();
            }
        }
    }

    // 8b. Transitions quick actions
    if el.is_visual() {
        if el.transition_in.is_none() && menu_row_with_shortcut(ui, "Add Cross Dissolve (In)", "", false) {
            app.push_undo();
            let dur = app.transition_duration_sec.clamp(0.1, 3.0);
            if let Some(target) = app.project.active_scene_mut().find_element_mut(element_id) {
                target.transition_in = Some(ClipTransition::new(TransitionType::CrossDissolve, dur));
                app.preview_dirty = true;
                app.toast(format!("Added Cross Dissolve ({dur:.2}s)"));
            }
            ui.close_menu();
        }
        if (el.transition_in.is_some() || el.transition_out.is_some())
            && menu_row_with_shortcut(ui, "Remove transitions", "", false)
        {
            app.push_undo();
            if let Some(target) = app.project.active_scene_mut().find_element_mut(element_id) {
                target.transition_in = None;
                target.transition_out = None;
                app.preview_dirty = true;
                app.toast("Removed clip transitions");
            }
            ui.close_menu();
        }
    }

    ui.separator();

    // 9. Delete clip / Delete text / Delete N elements
    let del_lbl = if is_multi {
        format!("Delete {sel_count} elements")
    } else if matches!(el.kind, ElementKind::Text(_)) {
        "Delete text".to_string()
    } else {
        "Delete clip".to_string()
    };
    if menu_row_with_shortcut(ui, &del_lbl, "BACKSPACE", true) {
        app.push_undo();
        if delete_selected(app.project.active_scene_mut(), &app.selected_ids, app.ripple_editing) {
            app.selected_ids.clear();
            app.preview_dirty = true;
            app.toast("Deleted selected");
        }
        ui.close_menu();
    }
}

/// Exact clone of opencut.app's Empty Timeline Track Right-Click Context Menu!
fn show_track_context_menu(app: &mut OpenCutApp, ui: &mut Ui, track_idx: usize) {
    ui.set_min_width(180.0);
    let Some((tt, is_main, muted, hidden)) = app
        .project
        .active_scene()
        .tracks
        .get(track_idx)
        .map(|t| (t.track_type, t.is_main, t.muted, t.hidden))
    else {
        ui.close_menu();
        return;
    };

    if menu_row_with_shortcut(ui, "Paste elements", "CTRL V", false) {
        app.paste_clipboard();
        ui.close_menu();
    }

    if matches!(tt, TrackType::Video | TrackType::Audio) {
        let mute_lbl = if muted { "Unmute track" } else { "Mute track" };
        if menu_row_with_shortcut(ui, mute_lbl, "", false) {
            if let Some(tr) = app.project.active_scene_mut().tracks.get_mut(track_idx) {
                tr.muted = !tr.muted;
            }
            if app.is_playing {
                app.stop_playback();
                app.toggle_play();
            }
            ui.close_menu();
        }
    }

    if tt != TrackType::Audio {
        let hide_lbl = if hidden { "Show track" } else { "Hide track" };
        if menu_row_with_shortcut(ui, hide_lbl, "", false) {
            if let Some(tr) = app.project.active_scene_mut().tracks.get_mut(track_idx) {
                tr.hidden = !tr.hidden;
                app.preview_dirty = true;
            }
            ui.close_menu();
        }
    }

    if !is_main && tt != TrackType::Audio {
        if menu_row_with_shortcut(ui, "Move track up (in front)", "", false) {
            app.push_undo();
            if move_track_up(app.project.active_scene_mut(), track_idx) {
                app.preview_dirty = true;
            }
            ui.close_menu();
        }
        if menu_row_with_shortcut(ui, "Move track down (behind)", "", false) {
            app.push_undo();
            if move_track_down(app.project.active_scene_mut(), track_idx) {
                app.preview_dirty = true;
            }
            ui.close_menu();
        }
    }

    if !is_main {
        ui.separator();
        if menu_row_with_shortcut(ui, "Delete track", "", true) {
            app.push_undo();
            let scene = app.project.active_scene_mut();
            if track_idx < scene.tracks.len() && !scene.tracks[track_idx].is_main {
                scene.tracks.remove(track_idx);
                app.preview_dirty = true;
            }
            ui.close_menu();
        }
    }
}
