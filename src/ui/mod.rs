pub mod assets_panel;
pub mod dialogs;
pub mod header;
pub mod preview_panel;
pub mod properties_panel;
pub mod state;
pub mod theme;
pub mod timeline_panel;

use crate::time::MediaTime;
use crate::ui::state::OpenCutApp;
use crate::ui::theme::apply_opencut_theme;
use egui::{CentralPanel, Frame, Margin, SidePanel, TopBottomPanel};
use std::time::Instant;

impl eframe::App for OpenCutApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let pal = apply_opencut_theme(ctx, self.dark_mode);

        // Handle OS Drag-and-Drop of media/subtitle/project files anywhere on the window!
        let dropped_paths: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped_paths.is_empty() {
            self.import_files(dropped_paths);
        }

        // Advance playback clock smoothly (only re-render preview when crossing a frame boundary!)
        if self.is_playing {
            let now = Instant::now();
            let dt = now.duration_since(self.last_tick).as_secs_f64();
            self.last_tick = now;
            if dt > 0.0 && dt < 0.5 {
                self.playhead = self.playhead + MediaTime::from_seconds(dt);
                let cur_frame = self.playhead.to_frame_floor(self.project.settings.fps);
                if self.last_rendered_frame_idx != Some(cur_frame) {
                    self.preview_dirty = true;
                }
                let total = self.project.active_scene().total_duration();
                if total > MediaTime::ZERO && self.playhead >= total {
                    self.playhead = total;
                    self.preview_dirty = true;
                    self.stop_playback();
                }
            }
            ctx.request_repaint();
        }

        // Keyboard shortcuts
        self.handle_keyboard_shortcuts(ctx);

        // 1. Top Header Bar
        TopBottomPanel::top("opencut-header")
            .exact_height(46.0)
            .frame(Frame::new().fill(pal.bg_panel).inner_margin(Margin::symmetric(12, 6)))
            .show(ctx, |ui| {
                header::show_header(self, ui, pal);
            });

        // 2. Bottom Multi-Track Timeline Panel (default ~44% height, resizable!)
        let screen_h = ctx.screen_rect().height();
        TopBottomPanel::bottom("opencut-timeline")
            .resizable(true)
            .default_height((screen_h * 0.43).clamp(220.0, 520.0))
            .min_height(190.0)
            .frame(Frame::new().fill(pal.bg_panel).inner_margin(Margin::symmetric(8, 6)))
            .show(ctx, |ui| {
                timeline_panel::show_timeline_panel(self, ctx, ui, pal);
            });

        // 3. Left Assets Panel (~25% width, resizable!)
        let screen_w = ctx.screen_rect().width();
        SidePanel::left("opencut-assets")
            .resizable(true)
            .default_width((screen_w * 0.25).clamp(260.0, 420.0))
            .min_width(235.0)
            .frame(Frame::new().fill(pal.bg_panel).inner_margin(Margin::same(6)))
            .show(ctx, |ui| {
                assets_panel::show_assets_panel(self, ctx, ui, pal);
            });

        // 4. Right Properties Inspector Panel (~24% width, resizable!)
        SidePanel::right("opencut-properties")
            .resizable(true)
            .default_width((screen_w * 0.24).clamp(250.0, 400.0))
            .min_width(230.0)
            .frame(Frame::new().fill(pal.bg_panel).inner_margin(Margin::same(8)))
            .show(ctx, |ui| {
                properties_panel::show_properties_panel(self, ui, pal);
            });

        // 5. Center Preview Viewport Panel
        CentralPanel::default()
            .frame(Frame::new().fill(pal.bg_app).inner_margin(Margin::same(8)))
            .show(ctx, |ui| {
                preview_panel::show_preview_panel(self, ctx, ui, pal);
            });

        // 6. Floating Modals (Export & Shortcuts)
        dialogs::show_dialogs(self, ctx, pal);
    }
}
