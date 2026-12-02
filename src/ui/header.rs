use crate::ui::state::OpenCutApp;
use crate::ui::theme::Palette;
use egui::{Align, Button, Color32, CornerRadius, Layout, RichText, Stroke, Ui, vec2};

pub fn show_header(app: &mut OpenCutApp, ui: &mut Ui, pal: Palette) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;

        // OpenCut brand dropdown menu
        ui.menu_button(
            RichText::new("  OpenCut  ")
                .strong()
                .size(14.0)
                .color(Color32::WHITE),
            |ui| {
                ui.set_min_width(180.0);
                if ui.button("New Project").clicked() {
                    app.new_project();
                    ui.close_menu();
                }
                if ui.button("Open Project (.opencut)...").clicked() {
                    app.open_project_dialog();
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Save Project  (Ctrl+S)").clicked() {
                    app.save_project(false);
                    ui.close_menu();
                }
                if ui.button("Save Project As...  (Ctrl+Shift+S)").clicked() {
                    app.save_project(true);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Import Media...").clicked() {
                    if let Some(files) = rfd::FileDialog::new()
                        .add_filter(
                            "Media & Subtitles",
                            &["mp4", "mov", "wmv", "avi", "m4v", "png", "jpg", "jpeg", "webp", "bmp", "gif", "mp3", "wav", "ogg", "flac", "m4a", "aac", "srt"],
                        )
                        .pick_files()
                    {
                        app.import_files(files);
                    }
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Keyboard Shortcuts").clicked() {
                    app.show_shortcuts_dialog = true;
                    ui.close_menu();
                }
            },
        );

        ui.separator();

        // Inline editable project name (just like OpenCut Classic header!)
        let name_edit = egui::TextEdit::singleline(&mut app.project.metadata.name)
            .desired_width(190.0)
            .frame(false)
            .font(egui::TextStyle::Body);
        ui.add(name_edit);

        // Undo / Redo quick controls
        ui.separator();
        if ui
            .add_enabled(app.history.can_undo(), Button::new("Undo"))
            .on_hover_text("Undo (Ctrl+Z)")
            .clicked()
        {
            app.undo();
        }
        if ui
            .add_enabled(app.history.can_redo(), Button::new("Redo"))
            .on_hover_text("Redo (Ctrl+Shift+Z / Ctrl+Y)")
            .clicked()
        {
            app.redo();
        }

        // Right-aligned section: Toast + Theme toggle + OpenCut signature blue Export button
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Signature OpenCut blue gradient-styled Export button
            let export_btn = Button::new(
                RichText::new("  Export  ")
                    .strong()
                    .size(13.5)
                    .color(Color32::WHITE),
            )
            .fill(pal.accent_blue)
            .stroke(Stroke::new(1.5_f32, pal.accent_cyan))
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(92.0, 28.0));

            if ui.add(export_btn).clicked() {
                app.stop_playback();
                app.show_export_dialog = true;
            }

            // Theme toggle
            let theme_lbl = if app.dark_mode { "Light" } else { "Dark" };
            if ui
                .button(theme_lbl)
                .on_hover_text("Toggle Dark / Light Theme")
                .clicked()
            {
                app.dark_mode = !app.dark_mode;
            }

            if ui
                .button("Shortcuts")
                .on_hover_text("View keyboard shortcuts")
                .clicked()
            {
                app.show_shortcuts_dialog = true;
            }

            // Active status toast
            if let Some((msg, at)) = &app.toast_message {
                if at.elapsed().as_secs_f32() < 4.5 {
                    ui.label(RichText::new(msg).small().color(pal.accent_cyan));
                }
            }
        });
    });
}
