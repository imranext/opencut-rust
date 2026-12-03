use crate::export::{ExportConfig, ExportFormat, ExportJob, ExportQuality};
use crate::time::{FrameRate, MediaTime, TimeCodeFormat, format_timecode};
use crate::ui::state::OpenCutApp;
use crate::ui::theme::Palette;
use egui::{Color32, ProgressBar, RichText, Window, vec2};

pub fn show_dialogs(app: &mut OpenCutApp, ctx: &egui::Context, pal: Palette) {
    if app.show_export_dialog {
        show_export_modal(app, ctx, pal);
    }
    if app.show_shortcuts_dialog {
        show_shortcuts_modal(app, ctx, pal);
    }
    if app.editing_bookmark_idx.is_some() {
        show_bookmark_editor_modal(app, ctx, pal);
    }
}

fn show_export_modal(app: &mut OpenCutApp, ctx: &egui::Context, pal: Palette) {
    if let Some(ref mut job) = app.export_job {
        job.poll();
        if job.is_running {
            ctx.request_repaint();
        }
    }

    let mut open = app.show_export_dialog;
    Window::new("Export Project")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(380.0)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            let is_running = app.export_job.as_ref().is_some_and(|j| j.is_running);
            let raw_dur = app.project.active_scene().total_duration();
            let is_empty_timeline = raw_dur <= MediaTime::ZERO;
            let scene_dur = raw_dur.max(MediaTime::ZERO);
            let dur_str = format_timecode(scene_dur, TimeCodeFormat::HhMmSsFf, app.project.settings.fps);

            ui.label(
                RichText::new(format!(
                    "{} • {}x{} • {} • Duration {}",
                    app.project.metadata.name,
                    app.project.settings.canvas_size.width,
                    app.project.settings.canvas_size.height,
                    app.project.settings.fps.label(),
                    dur_str
                ))
                .small()
                .color(pal.text_muted),
            );
            ui.separator();

            ui.add_enabled_ui(!is_running, |ui| {
                ui.label(RichText::new("Format").strong());
                for &fmt in ExportFormat::ALL {
                    ui.radio_value(&mut app.export_format, fmt, fmt.label());
                }

                if matches!(app.export_format, ExportFormat::Mp4 | ExportFormat::Gif) {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Quality").strong());
                    for &q in ExportQuality::ALL {
                        ui.radio_value(&mut app.export_quality, q, q.label());
                    }
                }

                if app.export_format == ExportFormat::Mp4 {
                    ui.add_space(6.0);
                    ui.checkbox(&mut app.export_include_audio, "Include Audio (AAC 192 kbps)");
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Export FPS:");
                    egui::ComboBox::from_id_salt("export-fps")
                        .selected_text(app.project.settings.fps.label())
                        .show_ui(ui, |ui| {
                            for &(fps, label) in FrameRate::PRESETS {
                                ui.selectable_value(&mut app.project.settings.fps, fps, label);
                            }
                        });
                });
            });

            ui.add_space(10.0);

            if let Some(ref job) = app.export_job {
                ui.add(
                    ProgressBar::new(job.progress)
                        .show_percentage()
                        .animate(job.is_running),
                );
                ui.label(
                    RichText::new(&job.status)
                        .small()
                        .color(if job.error.is_some() {
                            Color32::from_rgb(239, 68, 68)
                        } else if job.finished_path.is_some() {
                            Color32::from_rgb(34, 197, 94)
                        } else {
                            pal.text_muted
                        }),
                );
                ui.add_space(6.0);
            }

            ui.horizontal(|ui| {
                if is_running {
                    if ui
                        .add_sized(vec2(ui.available_width(), 34.0), egui::Button::new("Cancel Export"))
                        .clicked()
                    {
                        if let Some(ref job) = app.export_job {
                            job.request_cancel();
                        }
                    }
                } else {
                    if is_empty_timeline {
                        ui.label(
                            RichText::new("Add at least one clip to the timeline before exporting.")
                                .small()
                                .color(Color32::from_rgb(245, 158, 11)),
                        );
                    }
                    let export_btn = egui::Button::new(
                        RichText::new("Choose Location & Export")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(pal.accent_blue)
                    .min_size(vec2(ui.available_width(), 34.0));

                    if ui.add_enabled(!is_empty_timeline, export_btn).clicked() {
                        let ext = app.export_format.extension();
                        let default_name = format!(
                            "{}.{}",
                            app.project.metadata.name.replace(' ', "_"),
                            ext
                        );
                        if let Some(out_path) = rfd::FileDialog::new()
                            .set_file_name(&default_name)
                            .add_filter(app.export_format.label(), &[ext])
                            .save_file()
                        {
                            let config = ExportConfig {
                                format: app.export_format,
                                quality: app.export_quality,
                                include_audio: app.export_include_audio,
                                fps: app.project.settings.fps,
                                output_path: out_path,
                            };
                            let job = ExportJob::start(
                                app.project.active_scene().clone(),
                                app.project.settings.clone(),
                                app.media.snapshot_for_export(),
                                config,
                            );
                            app.export_job = Some(job);
                        }
                    }
                }
            });

            if let Some(path) = app.export_job.as_ref().and_then(|j| j.finished_path.clone()) {
                ui.add_space(4.0);
                let reveal_lbl = if cfg!(windows) { "Reveal in Explorer" } else { "Open Output Folder" };
                if ui.button(reveal_lbl).clicked() {
                    #[cfg(windows)]
                    let _ = std::process::Command::new("explorer")
                        .arg(format!("/select,{}", path.display()))
                        .spawn();
                    #[cfg(not(windows))]
                    if let Some(parent) = path.parent() {
                        let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
                    }
                }
            }
        });

    if !open {
        if let Some(ref job) = app.export_job {
            if job.is_running {
                job.request_cancel();
            }
        }
        app.export_job = None;
    }
    app.show_export_dialog = open;
}

fn show_shortcuts_modal(app: &mut OpenCutApp, ctx: &egui::Context, pal: Palette) {
    let mut open = app.show_shortcuts_dialog;
    Window::new("Keyboard Shortcuts")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(420.0)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            let rows = [
                ("Space / K", "Play / Pause"),
                ("J / L", "Seek backward / forward 1 second"),
                ("Left / Right", "Step 1 frame backward / forward"),
                ("Shift + Left / Right", "Jump 5 seconds backward / forward"),
                ("Home / Enter / End", "Go to timeline start / end"),
                ("S", "Split element(s) at playhead"),
                ("Q / W", "Split & remove left / right of playhead"),
                ("Delete / Backspace", "Delete selected element(s)"),
                ("Ctrl + C / Ctrl + V", "Copy / Paste at playhead"),
                ("Ctrl + D", "Duplicate selected element(s)"),
                ("Ctrl + M / Shift + H", "Mute / Hide selected element(s)"),
                ("Ctrl + A / Esc", "Select all / Deselect / Exit Fullscreen"),
                ("N", "Toggle magnetic snapping"),
                ("B", "Toggle bookmark at playhead"),
                ("Ctrl + Z / Ctrl + Y", "Undo / Redo"),
                ("Ctrl + S", "Save project (.opencut)"),
                ("Ctrl + Mouse Wheel", "Zoom timeline in / out"),
                ("Right-Click", "Context menu on Clip, Track, Preview, Media"),
            ];

            egui::Grid::new("shortcuts-grid")
                .num_columns(2)
                .striped(true)
                .spacing([20.0, 6.0])
                .show(ui, |ui| {
                    for (key, desc) in rows {
                        ui.label(RichText::new(key).monospace().strong().color(pal.accent_cyan));
                        ui.label(desc);
                        ui.end_row();
                    }
                });
        });
    app.show_shortcuts_dialog = open;
}

fn show_bookmark_editor_modal(app: &mut OpenCutApp, ctx: &egui::Context, pal: Palette) {
    let Some(idx) = app.editing_bookmark_idx else {
        return;
    };
    let total_dur = app.project.active_scene().total_duration();
    let fps = app.project.settings.fps;
    let Some(bm_clone) = app.project.active_scene().bookmarks.get(idx).cloned() else {
        app.editing_bookmark_idx = None;
        return;
    };

    let mut open = true;
    let mut note = bm_clone.note.clone();
    let mut color = bm_clone.color;
    let mut dur_sec = bm_clone.duration.to_seconds();
    let mut delete_req = false;
    let tc = format_timecode(bm_clone.time, TimeCodeFormat::HhMmSsFf, fps);

    Window::new(format!("Bookmark @ {tc}"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(280.0)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.label(RichText::new("Note").small().color(pal.text_muted));
            ui.add(
                egui::TextEdit::singleline(&mut note)
                    .hint_text("Add a note...")
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label(RichText::new("Color").small().color(pal.text_muted));
                let mut c = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], 255);
                if ui.color_edit_button_srgba(&mut c).changed() {
                    color = [c.r(), c.g(), c.b(), 255];
                }
                if ui.small_button("Reset").clicked() {
                    color = [0, 157, 255, 255];
                }
            });
            ui.add_space(6.0);

            let max_dur = (total_dur - bm_clone.time).to_seconds().max(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Duration (s)").small().color(pal.text_muted));
                ui.add(egui::DragValue::new(&mut dur_sec).range(0.0..=max_dur).speed(0.1).fixed_decimals(2));
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .button(RichText::new("Delete").color(Color32::from_rgb(239, 68, 68)))
                    .clicked()
                {
                    delete_req = true;
                }
            });
        });

    if delete_req {
        app.push_undo();
        let scene = app.project.active_scene_mut();
        if idx < scene.bookmarks.len() {
            scene.bookmarks.remove(idx);
        }
        app.editing_bookmark_idx = None;
    } else {
        if let Some(bm) = app.project.active_scene_mut().bookmarks.get_mut(idx) {
            bm.note = note;
            bm.color = color;
            bm.duration = MediaTime::from_seconds(dur_sec.max(0.0));
        }
        if !open {
            app.editing_bookmark_idx = None;
        }
    }
}
