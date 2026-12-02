use crate::compositor::element_canvas_bounds;
use crate::time::{MediaTime, TimeCodeFormat, format_timecode};
use crate::ui::state::{OpenCutApp, PreviewDragMode, PreviewDragState, PreviewQuality};
use crate::ui::theme::Palette;
use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

pub fn show_preview_panel(app: &mut OpenCutApp, ctx: &egui::Context, ui: &mut Ui, pal: Palette) {
    app.ensure_preview_texture(ctx);

    let total_dur = app.project.active_scene().total_duration();
    let fps = app.project.settings.fps;

    // Top mini-toolbar for zoom & preview quality
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "{}x{} • {}",
                app.project.settings.canvas_size.width,
                app.project.settings.canvas_size.height,
                fps.label()
            ))
            .small()
            .color(pal.text_muted),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            egui::ComboBox::from_id_salt("preview-quality")
                .selected_text(app.preview_quality.label())
                .width(115.0)
                .show_ui(ui, |ui| {
                    for q in [PreviewQuality::Fast, PreviewQuality::Balanced, PreviewQuality::Full] {
                        if ui.selectable_value(&mut app.preview_quality, q, q.label()).changed() {
                            app.preview_dirty = true;
                        }
                    }
                });

            let zoom_label = if app.preview_zoom <= 0.01 {
                "Fit".to_string()
            } else {
                format!("{}%", (app.preview_zoom * 100.0).round() as i32)
            };
            egui::ComboBox::from_id_salt("preview-zoom")
                .selected_text(zoom_label)
                .width(68.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut app.preview_zoom, 0.0, "Fit");
                    ui.selectable_value(&mut app.preview_zoom, 0.5, "50%");
                    ui.selectable_value(&mut app.preview_zoom, 0.75, "75%");
                    ui.selectable_value(&mut app.preview_zoom, 1.0, "100%");
                    ui.selectable_value(&mut app.preview_zoom, 1.5, "150%");
                });
        });
    });

    ui.add_space(2.0);

    // Main Canvas Viewport (reserve 38px at bottom for transport bar)
    let transport_h = 38.0;
    let avail = ui.available_size();
    let vp_size = vec2(avail.x.max(120.0), (avail.y - transport_h).max(120.0));
    let (vp_rect, vp_resp) = ui.allocate_exact_size(vp_size, Sense::click_and_drag());

    let painter = ui.painter_at(vp_rect);
    painter.rect_filled(vp_rect, 6.0, pal.bg_app);

    let cw = app.project.settings.canvas_size.width.max(1) as f32;
    let ch = app.project.settings.canvas_size.height.max(1) as f32;
    let aspect = cw / ch;

    let max_w = (vp_rect.width() - 24.0).max(40.0);
    let max_h = (vp_rect.height() - 24.0).max(40.0);
    let (fit_w, fit_h) = if max_w / max_h > aspect {
        (max_h * aspect, max_h)
    } else {
        (max_w, max_w / aspect)
    };

    let (draw_w, draw_h) = if app.preview_zoom <= 0.01 {
        (fit_w, fit_h)
    } else {
        (fit_w * app.preview_zoom, fit_h * app.preview_zoom)
    };

    let canvas_rect = Rect::from_center_size(vp_rect.center(), vec2(draw_w, draw_h));
    let scale_x = canvas_rect.width() / cw;
    let scale_y = canvas_rect.height() / ch;

    if let Some(ref tex) = app.preview_texture {
        painter.image(
            tex.id(),
            canvas_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    painter.rect_stroke(
        canvas_rect,
        0.0,
        Stroke::new(1.0_f32, pal.border),
        egui::StrokeKind::Outside,
    );

    // Interactive Selection Gizmo & Drag-to-Transform on Preview Canvas
    let sel_id = app.single_selected_id();
    let mut handle_rects: Vec<(PreviewDragMode, Rect)> = Vec::new();
    let mut active_bounds_screen: Option<Rect> = None;

    if let Some(ref id) = sel_id {
        if let Some((_, el)) = app.project.active_scene().find_element(id) {
            if el.is_visual() && !el.hidden && el.contains_time(app.playhead) {
                let (cx, cy, bw, bh) =
                    element_canvas_bounds(el, &app.project.settings, &app.media, app.playhead);
                let screen_center = pos2(
                    canvas_rect.min.x + cx * scale_x,
                    canvas_rect.min.y + cy * scale_y,
                );
                let screen_size = vec2(bw * scale_x, bh * scale_y);
                let bbox = Rect::from_center_size(screen_center, screen_size);
                active_bounds_screen = Some(bbox);

                painter.rect_stroke(
                    bbox,
                    0.0,
                    Stroke::new(1.5_f32, pal.accent_cyan),
                    egui::StrokeKind::Outside,
                );

                // Center snap guides if near center
                let tr = el.evaluated_transform(app.playhead);
                if tr.x.abs() < 6.0 {
                    painter.line_segment(
                        [
                            pos2(canvas_rect.center().x, canvas_rect.min.y),
                            pos2(canvas_rect.center().x, canvas_rect.max.y),
                        ],
                        Stroke::new(1.0_f32, pal.accent_cyan.gamma_multiply(0.7)),
                    );
                }
                if tr.y.abs() < 6.0 {
                    painter.line_segment(
                        [
                            pos2(canvas_rect.min.x, canvas_rect.center().y),
                            pos2(canvas_rect.max.x, canvas_rect.center().y),
                        ],
                        Stroke::new(1.0_f32, pal.accent_cyan.gamma_multiply(0.7)),
                    );
                }

                // 4 corner scale handles
                for (sx, sy, corner) in [
                    (-1, -1, bbox.left_top()),
                    (1, -1, bbox.right_top()),
                    (-1, 1, bbox.left_bottom()),
                    (1, 1, bbox.right_bottom()),
                ] {
                    let hr = Rect::from_center_size(corner, vec2(10.0, 10.0));
                    painter.rect_filled(hr, 2.0, Color32::WHITE);
                    painter.rect_stroke(hr, 2.0, Stroke::new(1.5_f32, pal.accent_blue), egui::StrokeKind::Outside);
                    handle_rects.push((PreviewDragMode::ScaleCorner(sx, sy), hr.expand(4.0)));
                }
            }
        }
    }

    // Handle pointer interaction on preview canvas
    if let Some(ptr) = vp_resp.interact_pointer_pos() {
        if vp_resp.drag_started() {
            let mut started_drag = false;
            if let Some(ref id) = sel_id {
                for &(mode, hr) in &handle_rects {
                    if hr.contains(ptr) {
                        if let Some((_, el)) = app.project.active_scene().find_element(id) {
                            app.preview_drag = Some(PreviewDragState {
                                element_id: id.clone(),
                                mode,
                                start_x: ptr.x,
                                start_y: ptr.y,
                                orig_transform: el.transform,
                                pushed_history: false,
                            });
                            started_drag = true;
                        }
                        break;
                    }
                }
                if !started_drag {
                    if let Some(bbox) = active_bounds_screen {
                        if bbox.contains(ptr) {
                            if let Some((_, el)) = app.project.active_scene().find_element(id) {
                                app.preview_drag = Some(PreviewDragState {
                                    element_id: id.clone(),
                                    mode: PreviewDragMode::Move,
                                    start_x: ptr.x,
                                    start_y: ptr.y,
                                    orig_transform: el.transform,
                                    pushed_history: false,
                                });
                                started_drag = true;
                            }
                        }
                    }
                }
            }

            // If user clicked another visible layer, select & drag it!
            if !started_drag && canvas_rect.contains(ptr) {
                if let Some(hit_id) = hit_test_canvas(app, ptr, canvas_rect, scale_x, scale_y) {
                    app.selected_ids.clear();
                    app.selected_ids.insert(hit_id.clone());
                    if let Some((_, el)) = app.project.active_scene().find_element(&hit_id) {
                        app.preview_drag = Some(PreviewDragState {
                            element_id: hit_id,
                            mode: PreviewDragMode::Move,
                            start_x: ptr.x,
                            start_y: ptr.y,
                            orig_transform: el.transform,
                            pushed_history: false,
                        });
                    }
                }
            }
        } else if vp_resp.dragged() {
            if let Some(mut drag) = app.preview_drag.clone() {
                if !drag.pushed_history {
                    app.push_undo();
                    drag.pushed_history = true;
                }
                let dx_canvas = (ptr.x - drag.start_x) / scale_x.max(0.01);
                let dy_canvas = (ptr.y - drag.start_y) / scale_y.max(0.01);

                if let Some(el) = app.project.active_scene_mut().find_element_mut(&drag.element_id) {
                    match drag.mode {
                        PreviewDragMode::Move => {
                            let mut nx = drag.orig_transform.x + dx_canvas;
                            let mut ny = drag.orig_transform.y + dy_canvas;
                            if app.snapping_enabled {
                                if nx.abs() < 12.0 { nx = 0.0; }
                                if ny.abs() < 12.0 { ny = 0.0; }
                            }
                            el.transform.x = nx;
                            el.transform.y = ny;
                        }
                        PreviewDragMode::ScaleCorner(sx, sy) => {
                            let delta = (dx_canvas * sx as f32 + dy_canvas * sy as f32) / 300.0;
                            let factor = (1.0 + delta).clamp(0.05, 8.0);
                            el.transform.scale_x = (drag.orig_transform.scale_x * factor).clamp(0.05, 8.0);
                            el.transform.scale_y = (drag.orig_transform.scale_y * factor).clamp(0.05, 8.0);
                        }
                    }
                    app.preview_dirty = true;
                }
                app.preview_drag = Some(drag);
            }
        }
    }
    if vp_resp.drag_stopped() {
        app.preview_drag = None;
    }

    if vp_resp.clicked() && app.preview_drag.is_none() {
        if let Some(ptr) = vp_resp.interact_pointer_pos() {
            if canvas_rect.contains(ptr) {
                if let Some(hit_id) = hit_test_canvas(app, ptr, canvas_rect, scale_x, scale_y) {
                    app.selected_ids.clear();
                    app.selected_ids.insert(hit_id);
                } else {
                    app.selected_ids.clear();
                }
            }
        }
    }

    // Bottom Transport Controls Bar
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let cur_tc = format_timecode(app.playhead, TimeCodeFormat::HhMmSsFf, fps);
        let tot_tc = format_timecode(total_dur, TimeCodeFormat::HhMmSsFf, fps);
        ui.label(
            RichText::new(cur_tc)
                .monospace()
                .strong()
                .color(pal.accent_cyan),
        );
        ui.label(RichText::new(format!("/ {tot_tc}")).monospace().color(pal.text_muted));

        ui.add_space(12.0);
        if ui.button("|<").on_hover_text("Go to start (Home)").clicked() {
            app.seek_to(MediaTime::ZERO);
        }
        if ui.button("<").on_hover_text("Previous frame (Left)").clicked() {
            app.step_frames(-1);
        }
        let play_lbl = if app.is_playing { "  Pause  " } else { "  Play  " };
        let play_btn = egui::Button::new(RichText::new(play_lbl).strong().color(Color32::WHITE))
            .fill(if app.is_playing { Color32::from_rgb(220, 38, 38) } else { pal.accent_blue });
        if ui.add(play_btn).on_hover_text("Play / Pause (Space)").clicked() {
            app.toggle_play();
        }
        if ui.button(">").on_hover_text("Next frame (Right)").clicked() {
            app.step_frames(1);
        }
        if ui.button(">|").on_hover_text("Go to end (End)").clicked() {
            app.seek_to(total_dur);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut vol = app.audio_engine.master_volume;
            if ui
                .add(egui::Slider::new(&mut vol, 0.0..=1.5).show_value(false))
                .on_hover_text(format!("Master volume: {}%", (vol * 100.0).round() as i32))
                .changed()
            {
                app.audio_engine.set_volume(vol);
            }
            let mute_lbl = if app.audio_engine.muted { "Muted" } else { "Vol" };
            if ui.button(mute_lbl).clicked() {
                let m = !app.audio_engine.muted;
                app.audio_engine.set_muted(m);
            }
        });
    });
}

fn hit_test_canvas(
    app: &OpenCutApp,
    ptr: Pos2,
    canvas_rect: Rect,
    scale_x: f32,
    scale_y: f32,
) -> Option<String> {
    // Check top-to-bottom tracks so topmost visible element wins
    for track in &app.project.active_scene().tracks {
        if track.hidden {
            continue;
        }
        for el in &track.elements {
            if el.hidden || !el.is_visual() || !el.contains_time(app.playhead) {
                continue;
            }
            let (cx, cy, bw, bh) =
                element_canvas_bounds(el, &app.project.settings, &app.media, app.playhead);
            let screen_center = pos2(
                canvas_rect.min.x + cx * scale_x,
                canvas_rect.min.y + cy * scale_y,
            );
            let bbox = Rect::from_center_size(screen_center, vec2(bw * scale_x, bh * scale_y));
            if bbox.contains(ptr) {
                return Some(el.id.clone());
            }
        }
    }
    None
}
