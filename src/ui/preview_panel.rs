use crate::compositor::element_canvas_bounds;
use crate::model::AnimProperty;
use crate::time::{MediaTime, TimeCodeFormat, format_timecode, parse_timecode};
use crate::ui::state::{OpenCutApp, PreviewDragMode, PreviewDragState, PreviewQuality};
use crate::ui::theme::Palette;
use egui::{Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

pub fn show_preview_panel(app: &mut OpenCutApp, ctx: &egui::Context, ui: &mut Ui, pal: Palette) {
    app.ensure_preview_texture(ctx);

    let total_dur = app.project.active_scene().total_duration();
    let fps = app.project.settings.fps;

    // Top mini-toolbar for canvas info, quality, zoom & fullscreen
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
            let fs_lbl = if app.is_fullscreen { "Exit Full" } else { "Fullscreen" };
            if ui.small_button(fs_lbl).on_hover_text("Toggle fullscreen (Esc to exit)").clicked() {
                app.is_fullscreen = !app.is_fullscreen;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(app.is_fullscreen));
            }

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
                    ui.selectable_value(&mut app.preview_zoom, 0.25, "25%");
                    ui.selectable_value(&mut app.preview_zoom, 0.5, "50%");
                    ui.selectable_value(&mut app.preview_zoom, 0.75, "75%");
                    ui.selectable_value(&mut app.preview_zoom, 1.0, "100%");
                    ui.selectable_value(&mut app.preview_zoom, 1.5, "150%");
                    ui.selectable_value(&mut app.preview_zoom, 2.0, "200%");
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

    // Bookmark Notes Overlay (matches opencut.app "Show bookmark notes" preview overlay!)
    if app.show_bookmark_notes {
        let tolerance = MediaTime::from_ticks(fps.ticks_per_frame() * 2);
        let active_notes: Vec<(String, Color32)> = app
            .project
            .active_scene()
            .bookmarks
            .iter()
            .filter(|b| {
                !b.note.trim().is_empty()
                    && if b.duration > MediaTime::ZERO {
                        app.playhead >= b.time && app.playhead <= b.time + b.duration
                    } else {
                        (app.playhead - b.time).abs() <= tolerance
                    }
            })
            .map(|b| (b.note.clone(), Color32::from_rgba_unmultiplied(b.color[0], b.color[1], b.color[2], 255)))
            .collect();

        if !active_notes.is_empty() {
            let mut y_cursor = canvas_rect.min.y + 10.0;
            for (note, col) in active_notes {
                let galley = painter.layout_no_wrap(note, FontId::proportional(12.5), Color32::WHITE);
                let pill_w = galley.size().x + 22.0;
                let pill_h = galley.size().y + 10.0;
                let pill_rect = Rect::from_min_size(pos2(canvas_rect.min.x + 10.0, y_cursor), vec2(pill_w, pill_h));
                painter.rect_filled(pill_rect, CornerRadius::same(6), Color32::from_black_alpha(205));
                painter.rect_stroke(pill_rect, CornerRadius::same(6), Stroke::new(1.5_f32, col), egui::StrokeKind::Inside);
                painter.circle_filled(pos2(pill_rect.min.x + 9.0, pill_rect.center().y), 3.5, col);
                painter.galley(pos2(pill_rect.min.x + 16.0, pill_rect.min.y + 5.0), galley, Color32::WHITE);
                y_cursor += pill_h + 6.0;
            }
        }
    }

    // Interactive Selection Gizmo (bounding box + 4 corner scale handles + top rotation knob!)
    let sel_id = app.single_selected_id();
    let mut handle_rects: Vec<(PreviewDragMode, Rect)> = Vec::new();
    let mut active_bounds_screen: Option<Rect> = None;
    let mut active_center_screen: Pos2 = canvas_rect.center();

    if let Some(ref id) = sel_id {
        if let Some((_, el)) = app.project.active_scene().find_element(id) {
            if el.is_visual() && !el.hidden && el.contains_time(app.playhead) {
                let (cx, cy, bw, bh) =
                    element_canvas_bounds(el, &app.project.settings, &app.media, app.playhead);
                let screen_center = pos2(
                    canvas_rect.min.x + cx * scale_x,
                    canvas_rect.min.y + cy * scale_y,
                );
                active_center_screen = screen_center;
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

                // Top-center rotation stem & knob handle
                let top_mid = pos2(bbox.center().x, bbox.min.y);
                let rot_pos = pos2(bbox.center().x, bbox.min.y - 22.0);
                painter.line_segment([top_mid, rot_pos], Stroke::new(1.5_f32, pal.accent_cyan));
                painter.circle_filled(rot_pos, 5.5, Color32::WHITE);
                painter.circle_stroke(rot_pos, 5.5, Stroke::new(1.5_f32, pal.accent_blue));
                handle_rects.push((
                    PreviewDragMode::Rotate,
                    Rect::from_center_size(rot_pos, vec2(18.0, 18.0)),
                ));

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

    // Exact OpenCut Preview Canvas Right-Click Context Menu!
    vp_resp.context_menu(|ui| {
        ui.set_min_width(195.0);
        if ui.button("Fit to screen").clicked() {
            app.preview_zoom = 0.0;
            ui.close_menu();
        }
        ui.separator();
        let fs_text = if app.is_fullscreen { "Exit full screen" } else { "Full screen" };
        if ui.button(fs_text).clicked() {
            app.is_fullscreen = !app.is_fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(app.is_fullscreen));
            ui.close_menu();
        }
        if ui.button("Save snapshot").clicked() {
            app.save_snapshot_dialog();
            ui.close_menu();
        }
        if ui.button("Copy snapshot").clicked() {
            app.copy_snapshot_to_clipboard();
            ui.close_menu();
        }
        ui.separator();
        if ui.checkbox(&mut app.show_bookmark_notes, "Show bookmark notes").changed() {
            ui.close_menu();
        }
    });

    // Handle pointer interaction on preview canvas (left mouse drag/click)
    if let Some(ptr) = vp_resp.interact_pointer_pos() {
        if vp_resp.drag_started_by(egui::PointerButton::Primary) {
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
                                center_screen: active_center_screen,
                                orig_transform: el.evaluated_transform(app.playhead),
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
                                    center_screen: active_center_screen,
                                    orig_transform: el.evaluated_transform(app.playhead),
                                    pushed_history: false,
                                });
                                started_drag = true;
                            }
                        }
                    }
                }
            }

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
                            center_screen: active_center_screen,
                            orig_transform: el.evaluated_transform(app.playhead),
                            pushed_history: false,
                        });
                    }
                }
            }
        } else if vp_resp.dragged_by(egui::PointerButton::Primary) {
            if let Some(mut drag) = app.preview_drag.clone() {
                if !drag.pushed_history {
                    app.push_undo();
                    drag.pushed_history = true;
                }
                let dx_canvas = (ptr.x - drag.start_x) / scale_x.max(0.01);
                let dy_canvas = (ptr.y - drag.start_y) / scale_y.max(0.01);

                let playhead = app.playhead;
                if let Some(el) = app.project.active_scene_mut().find_element_mut(&drag.element_id) {
                    let local_t = (playhead - el.start_time).to_seconds().max(0.0);
                    match drag.mode {
                        PreviewDragMode::Move => {
                            let mut nx = drag.orig_transform.x + dx_canvas;
                            let mut ny = drag.orig_transform.y + dy_canvas;
                            if app.snapping_enabled {
                                if nx.abs() < 12.0 { nx = 0.0; }
                                if ny.abs() < 12.0 { ny = 0.0; }
                            }
                            el.set_animated_or_base(AnimProperty::PositionX, local_t, nx);
                            el.set_animated_or_base(AnimProperty::PositionY, local_t, ny);
                        }
                        PreviewDragMode::ScaleCorner(sx, sy) => {
                            let delta = (dx_canvas * sx as f32 + dy_canvas * sy as f32) / 300.0;
                            let factor = (1.0 + delta).clamp(0.05, 8.0);
                            let nsx = (drag.orig_transform.scale_x * factor).clamp(0.05, 8.0);
                            let nsy = (drag.orig_transform.scale_y * factor).clamp(0.05, 8.0);
                            el.set_animated_or_base(AnimProperty::ScaleX, local_t, nsx);
                            el.set_animated_or_base(AnimProperty::ScaleY, local_t, nsy);
                        }
                        PreviewDragMode::Rotate => {
                            let a0 = (drag.start_y - drag.center_screen.y)
                                .atan2(drag.start_x - drag.center_screen.x);
                            let a1 = (ptr.y - drag.center_screen.y)
                                .atan2(ptr.x - drag.center_screen.x);
                            let mut deg = drag.orig_transform.rotation + (a1 - a0).to_degrees();
                            if app.snapping_enabled {
                                for snap_deg in [-180.0_f32, -90.0, 0.0, 90.0, 180.0] {
                                    if (deg - snap_deg).abs() < 4.0 {
                                        deg = snap_deg;
                                        break;
                                    }
                                }
                            }
                            el.set_animated_or_base(AnimProperty::Rotation, local_t, deg.clamp(-360.0, 360.0));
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

    // Bottom Transport Controls Bar (with clickable editable timecode!)
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let cur_tc = format_timecode(app.playhead, TimeCodeFormat::HhMmSsFf, fps);
        let tot_tc = format_timecode(total_dur, TimeCodeFormat::HhMmSsFf, fps);

        if app.editing_timecode {
            let te = ui.add(
                egui::TextEdit::singleline(&mut app.timecode_draft)
                    .desired_width(86.0)
                    .font(egui::TextStyle::Monospace),
            );
            if app.timecode_just_opened {
                te.request_focus();
                app.timecode_just_opened = false;
            }
            let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if enter {
                if let Some(parsed) = parse_timecode(&app.timecode_draft, fps) {
                    app.seek_to(parsed);
                }
                app.editing_timecode = false;
            } else if esc || te.lost_focus() {
                app.editing_timecode = false;
            }
        } else {
            let tc_btn = egui::Button::new(
                RichText::new(&cur_tc)
                    .monospace()
                    .strong()
                    .color(pal.accent_cyan),
            )
            .frame(false);
            if ui
                .add(tc_btn)
                .on_hover_text("Click to type timecode (HH:MM:SS:FF)")
                .clicked()
            {
                app.timecode_draft = cur_tc;
                app.editing_timecode = true;
                app.timecode_just_opened = true;
            }
        }

        ui.label(RichText::new(format!("/ {tot_tc}")).monospace().color(pal.text_muted));

        ui.add_space(12.0);
        if ui.button("|<").on_hover_text("Go to start (Home / Enter)").clicked() {
            app.seek_to(MediaTime::ZERO);
        }
        if ui.button("<").on_hover_text("Previous frame (Left)").clicked() {
            app.step_frames(-1);
        }
        let play_lbl = if app.is_playing { "  Pause  " } else { "  Play  " };
        let play_btn = egui::Button::new(RichText::new(play_lbl).strong().color(Color32::WHITE))
            .fill(if app.is_playing { Color32::from_rgb(220, 38, 38) } else { pal.accent_blue });
        if ui.add(play_btn).on_hover_text("Play / Pause (Space / K)").clicked() {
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
