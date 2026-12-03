use crate::media::audio::AudioData;
use crate::media::sfx::{BUILTIN_SFX, SFX_SAMPLE_RATE, synthesize_sfx};
use crate::model::*;
use crate::time::{FrameRate, MediaTime, TimeCodeFormat, format_timecode};
use crate::timeline_ops::*;
use crate::ui::state::{AssetsTab, MediaSortKey, OpenCutApp};
use crate::ui::theme::{Palette, track_clip_color};
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Sense, Stroke, Ui, vec2};

pub fn show_assets_panel(app: &mut OpenCutApp, ctx: &egui::Context, ui: &mut Ui, pal: Palette) {
    ui.horizontal_top(|ui| {
        // Left vertical tab bar (just like OpenCut Classic!)
        Frame::new()
            .fill(pal.bg_app)
            .inner_margin(Margin::symmetric(4, 6))
            .corner_radius(CornerRadius::same(6))
            .show(ui, |ui| {
                ui.set_width(58.0);
                ui.vertical_centered_justified(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for &(tab, short_lbl, tooltip) in AssetsTab::ALL {
                        let active = app.assets_tab == tab;
                        let btn = egui::Button::new(
                            RichText::new(short_lbl)
                                .size(11.0)
                                .strong()
                                .color(if active { Color32::WHITE } else { pal.text_muted }),
                        )
                        .fill(if active { pal.accent_blue } else { Color32::TRANSPARENT })
                        .stroke(if active {
                            Stroke::new(1.0_f32, pal.accent_cyan)
                        } else {
                            Stroke::NONE
                        })
                        .min_size(vec2(52.0, 32.0));
                        if ui.add(btn).on_hover_text(tooltip).clicked() {
                            app.assets_tab = tab;
                        }
                    }
                });
            });

        ui.add_space(4.0);

        // Tab Content Area
        ui.vertical(|ui| {
            ui.set_min_width(ui.available_width());
            ScrollArea::vertical()
                .id_salt("assets-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| match app.assets_tab {
                    AssetsTab::Media => show_media_tab(app, ctx, ui, pal),
                    AssetsTab::Sounds => show_sounds_tab(app, ui, pal),
                    AssetsTab::Text => show_text_tab(app, ui, pal),
                    AssetsTab::Stickers => show_stickers_tab(app, ui, pal),
                    AssetsTab::Effects => show_effects_tab(app, ui, pal),
                    AssetsTab::Transitions => show_transitions_tab(app, ui, pal),
                    AssetsTab::Captions => show_captions_tab(app, ui, pal),
                    AssetsTab::Settings => show_settings_tab(app, ui, pal),
                });
        });
    });
}

fn show_media_tab(app: &mut OpenCutApp, ctx: &egui::Context, ui: &mut Ui, pal: Palette) {
    ui.horizontal(|ui| {
        if ui
            .button(RichText::new("+ Import").strong())
            .clicked()
        {
            if let Some(files) = rfd::FileDialog::new()
                .add_filter(
                    "Video, Image & Audio",
                    &["mp4", "mov", "wmv", "avi", "m4v", "png", "jpg", "jpeg", "webp", "bmp", "gif", "mp3", "wav", "ogg", "flac", "m4a", "aac"],
                )
                .pick_files()
            {
                app.import_files(files);
            }
        }
        let view_lbl = if app.media_grid_view { "List" } else { "Grid" };
        if ui.button(view_lbl).on_hover_text("Toggle grid/list view").clicked() {
            app.media_grid_view = !app.media_grid_view;
        }
        let arrow = if app.media_sort_asc { "↑" } else { "↓" };
        ui.menu_button(format!("{} {}", app.media_sort_by.label(), arrow), |ui| {
            for &(key, label) in MediaSortKey::ALL {
                let active = app.media_sort_by == key;
                let text = if active { format!("{label} {arrow}") } else { label.to_string() };
                if ui.selectable_label(active, text).clicked() {
                    if app.media_sort_by == key {
                        app.media_sort_asc = !app.media_sort_asc;
                    } else {
                        app.media_sort_by = key;
                        app.media_sort_asc = true;
                    }
                    ui.close_menu();
                }
            }
        });
    });

    ui.add(
        egui::TextEdit::singleline(&mut app.media_search)
            .hint_text("Search media...")
            .desired_width(f32::INFINITY),
    );
    ui.add_space(4.0);

    if app.project.media_assets.is_empty() {
        Frame::new()
            .fill(pal.bg_card)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No media yet").strong());
                    ui.label(
                        RichText::new("Click '+ Import' or drag & drop\nMP4, MOV, PNG, JPG, MP3, WAV, SRT files here")
                            .small()
                            .color(pal.text_muted),
                    );
                });
            });
        return;
    }

    let query = app.media_search.to_ascii_lowercase();
    let mut assets: Vec<MediaAsset> = app
        .project
        .media_assets
        .iter()
        .filter(|a| query.is_empty() || a.name.to_ascii_lowercase().contains(&query))
        .cloned()
        .collect();

    assets.sort_by(|a, b| {
        let ord = match app.media_sort_by {
            MediaSortKey::Name => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
            MediaSortKey::Type => format!("{:?}", a.kind).cmp(&format!("{:?}", b.kind)),
            MediaSortKey::Duration => a.duration.cmp(&b.duration),
            MediaSortKey::Size => a.file_size.cmp(&b.file_size),
        };
        if app.media_sort_asc { ord } else { ord.reverse() }
    });

    let highlighted_id = app
        .highlight_media_id
        .as_ref()
        .and_then(|(id, at)| if at.elapsed().as_secs_f32() < 3.0 { Some(id.clone()) } else { None });

    let mut to_add: Option<String> = None;
    let mut to_export: Option<String> = None;
    let mut to_remove: Option<String> = None;

    if app.media_grid_view {
        let avail_w = ui.available_width().max(180.0);
        let card_w = ((avail_w - 8.0) * 0.5).max(96.0);
        let thumb_h = (card_w * 9.0 / 16.0).clamp(54.0, 96.0);

        for chunk in assets.chunks(2) {
            ui.horizontal_top(|ui| {
                for asset in chunk {
                    let thumb_tex = app.get_thumb_texture(ctx, &asset.id);
                    let dur_str = format_timecode(asset.duration, TimeCodeFormat::MmSs, app.project.settings.fps);
                    let badge_col = match asset.kind {
                        MediaKind::Video => pal.accent_blue,
                        MediaKind::Image => Color32::from_rgb(34, 197, 94),
                        MediaKind::Audio => track_clip_color(TrackType::Audio),
                    };
                    let kind_tag = match asset.kind {
                        MediaKind::Video => "VID",
                        MediaKind::Image => "IMG",
                        MediaKind::Audio => "AUD",
                    };
                    let is_highlighted = highlighted_id.as_deref() == Some(asset.id.as_str());

                    let mut card_thumb_rect = egui::Rect::NOTHING;
                    let frame_resp = Frame::new()
                        .fill(if is_highlighted { pal.accent_blue.gamma_multiply(0.25) } else { pal.bg_card })
                        .stroke(Stroke::new(
                            if is_highlighted { 2.0_f32 } else { 1.0_f32 },
                            if is_highlighted { pal.accent_cyan } else { pal.border },
                        ))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(4))
                        .show(ui, |ui| {
                            ui.set_width(card_w - 10.0);
                            ui.vertical(|ui| {
                                let img_w = (card_w - 10.0).max(60.0);
                                let thumb_resp = if let Some(tex) = thumb_tex {
                                    ui.add(
                                        egui::Image::new(&tex)
                                            .fit_to_exact_size(vec2(img_w, thumb_h))
                                            .corner_radius(4.0)
                                            .sense(Sense::click()),
                                    )
                                } else {
                                    let (rect, resp) = ui.allocate_exact_size(vec2(img_w, thumb_h), Sense::click());
                                    ui.painter().rect_filled(rect, 4.0, badge_col.gamma_multiply(0.45));
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        kind_tag,
                                        egui::FontId::proportional(13.0),
                                        Color32::WHITE,
                                    );
                                    resp
                                };
                                card_thumb_rect = thumb_resp.rect;
                                if thumb_resp.double_clicked() {
                                    to_add = Some(asset.id.clone());
                                }
                                thumb_resp.context_menu(|ui| {
                                    ui.set_min_width(150.0);
                                    if ui.button("Add to timeline").clicked() {
                                        to_add = Some(asset.id.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Export clips").clicked() {
                                        to_export = Some(asset.id.clone());
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui
                                        .button(RichText::new("Delete").color(Color32::from_rgb(239, 68, 68)))
                                        .clicked()
                                    {
                                        to_remove = Some(asset.id.clone());
                                        ui.close_menu();
                                    }
                                });

                                ui.horizontal(|ui| {
                                    let short_name: String = asset.name.chars().take(13).collect();
                                    ui.label(RichText::new(short_name).size(11.0).strong());
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new("+").strong().color(Color32::WHITE))
                                                    .fill(pal.accent_blue)
                                                    .min_size(vec2(20.0, 18.0)),
                                            )
                                            .on_hover_text("Add to timeline at playhead")
                                            .clicked()
                                        {
                                            to_add = Some(asset.id.clone());
                                        }
                                    });
                                });
                                ui.label(RichText::new(format!("{kind_tag} • {dur_str}")).size(10.0).color(pal.text_muted));
                            });
                        });
                    let _ = (frame_resp, card_thumb_rect);
                }
            });
        }
    } else {
        for asset in &assets {
            let thumb_tex = app.get_thumb_texture(ctx, &asset.id);
            let dur_str = format_timecode(asset.duration, TimeCodeFormat::MmSs, app.project.settings.fps);
            let badge_col = match asset.kind {
                MediaKind::Video => pal.accent_blue,
                MediaKind::Image => Color32::from_rgb(34, 197, 94),
                MediaKind::Audio => track_clip_color(TrackType::Audio),
            };
            let kind_tag = match asset.kind {
                MediaKind::Video => "VID",
                MediaKind::Image => "IMG",
                MediaKind::Audio => "AUD",
            };
            let is_highlighted = highlighted_id.as_deref() == Some(asset.id.as_str());

            Frame::new()
                .fill(if is_highlighted { pal.accent_blue.gamma_multiply(0.25) } else { pal.bg_card })
                .stroke(Stroke::new(
                    if is_highlighted { 2.0_f32 } else { 1.0_f32 },
                    if is_highlighted { pal.accent_cyan } else { pal.border },
                ))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let thumb_resp = if let Some(tex) = thumb_tex {
                            ui.add(
                                egui::Image::new(&tex)
                                    .fit_to_exact_size(vec2(56.0, 34.0))
                                    .corner_radius(4.0)
                                    .sense(Sense::click()),
                            )
                        } else {
                            let (rect, resp) = ui.allocate_exact_size(vec2(56.0, 34.0), Sense::click());
                            ui.painter().rect_filled(rect, 4.0, badge_col.gamma_multiply(0.45));
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                kind_tag,
                                egui::FontId::proportional(11.0),
                                Color32::WHITE,
                            );
                            resp
                        };
                        if thumb_resp.double_clicked() {
                            to_add = Some(asset.id.clone());
                        }
                        thumb_resp.context_menu(|ui| {
                            ui.set_min_width(150.0);
                            if ui.button("Add to timeline").clicked() {
                                to_add = Some(asset.id.clone());
                                ui.close_menu();
                            }
                            if ui.button("Export clips").clicked() {
                                to_export = Some(asset.id.clone());
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui
                                .button(RichText::new("Delete").color(Color32::from_rgb(239, 68, 68)))
                                .clicked()
                            {
                                to_remove = Some(asset.id.clone());
                                ui.close_menu();
                            }
                        });

                        ui.vertical(|ui| {
                            ui.label(RichText::new(&asset.name).strong().size(12.0));
                            let meta = if asset.width > 0 {
                                format!("{kind_tag} • {}x{} • {dur_str}", asset.width, asset.height)
                            } else {
                                format!("{kind_tag} • {dur_str}")
                            };
                            ui.label(RichText::new(meta).small().color(pal.text_muted));
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("X").on_hover_text("Delete").clicked() {
                                to_remove = Some(asset.id.clone());
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("+").strong().color(Color32::WHITE))
                                        .fill(pal.accent_blue)
                                        .min_size(vec2(22.0, 20.0)),
                                )
                                .on_hover_text("Add to timeline at playhead")
                                .clicked()
                            {
                                to_add = Some(asset.id.clone());
                            }
                        });
                    });
                });
        }
    }

    if let Some(id) = to_add {
        app.add_media_asset_to_timeline(&id);
    }
    if let Some(id) = to_export {
        app.export_single_media_asset(&id);
    }
    if let Some(id) = to_remove {
        app.remove_media_asset(&id);
    }
}

fn show_sounds_tab(app: &mut OpenCutApp, ui: &mut Ui, pal: Palette) {
    ui.label(RichText::new("Built-in Studio SFX").strong());
    ui.label(
        RichText::new("Synthesized offline — preview or add straight to timeline")
            .small()
            .color(pal.text_muted),
    );
    ui.add_space(6.0);

    for sfx in BUILTIN_SFX {
        Frame::new()
            .fill(pal.bg_card)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(sfx.name).strong().size(12.5));
                        ui.label(
                            RichText::new(format!("{} • {:.2}s", sfx.category, sfx.duration_sec))
                                .small()
                                .color(pal.text_muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("+ Add").clicked() {
                            let asset = app.media.register_builtin_sfx(sfx.key, sfx.name);
                            let id = asset.id.clone();
                            app.project.media_assets.push(asset);
                            app.add_media_asset_to_timeline(&id);
                        }
                        if ui.small_button("Play").clicked() {
                            let (samples, _) = synthesize_sfx(sfx.key);
                            let ad = AudioData::from_stereo_samples(samples, SFX_SAMPLE_RATE);
                            app.audio_engine.preview_sound(&ad);
                        }
                    });
                });
            });
    }
}

fn show_text_tab(app: &mut OpenCutApp, ui: &mut Ui, pal: Palette) {
    ui.label(RichText::new("Text Presets").strong());
    ui.add_space(4.0);

    let presets: &[(&str, &str, f32, bool, [u8; 4], [u8; 4], f32)] = &[
        ("Default Text", "Default text", 72.0, true, [255, 255, 255, 255], [0, 0, 0, 0], 0.0),
        ("Bold Headline", "BIG HEADLINE", 110.0, true, [255, 255, 255, 255], [0, 0, 0, 0], 0.0),
        ("Subtitle Pill", "Subtitle caption text", 46.0, false, [255, 255, 255, 255], [0, 0, 0, 195], 340.0),
        ("Lower Third", "Speaker Name\nCreative Director", 48.0, true, [255, 255, 255, 255], [37, 103, 236, 225], 300.0),
        ("Yellow Highlight", "HIGHLIGHT", 84.0, true, [20, 20, 24, 255], [250, 204, 21, 255], 0.0),
        ("Minimal Tag", "CHAPTER 01", 40.0, true, [56, 189, 248, 255], [15, 23, 42, 210], -320.0),
    ];

    for &(label, text, size, bold, col, bg, y_off) in presets {
        Frame::new()
            .fill(pal.bg_card)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(label).strong());
                        ui.label(
                            RichText::new(text.replace('\n', " / "))
                                .small()
                                .color(pal.text_muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("+ Add").clicked() {
                            app.push_undo();
                            let mut style = TextStyle::default();
                            style.content = text.to_string();
                            style.font_size = size;
                            style.bold = bold;
                            style.color = col;
                            style.background_color = bg;
                            let mut el = TimelineElement::new_default(
                                label,
                                app.playhead,
                                MediaTime::from_seconds(5.0),
                                ElementKind::Text(style),
                            );
                            el.transform.y = y_off;
                            let id = insert_element_smart(app.project.active_scene_mut(), el);
                            app.selected_ids.clear();
                            app.selected_ids.insert(id);
                            app.preview_dirty = true;
                        }
                    });
                });
            });
    }
}

fn show_stickers_tab(app: &mut OpenCutApp, ui: &mut Ui, pal: Palette) {
    ui.label(RichText::new("Vector Shapes").strong());
    ui.horizontal_wrapped(|ui| {
        for &shape in GraphicShape::ALL {
            if ui
                .add_sized(vec2(105.0, 34.0), egui::Button::new(format!("+ {}", shape.label())))
                .clicked()
            {
                app.push_undo();
                let style = GraphicStyle::new(shape);
                let el = TimelineElement::new_default(
                    shape.label(),
                    app.playhead,
                    MediaTime::from_seconds(5.0),
                    ElementKind::Graphic(style),
                );
                let id = insert_element_smart(app.project.active_scene_mut(), el);
                app.selected_ids.clear();
                app.selected_ids.insert(id);
                app.preview_dirty = true;
            }
        }
    });

    ui.add_space(10.0);
    ui.label(RichText::new("Stickers & Badges").strong());
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for &kind in StickerKind::ALL {
            let c = kind.primary_color();
            let swatch = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 255);
            let btn = egui::Button::new(RichText::new(kind.label()).size(12.0))
                .stroke(Stroke::new(1.0_f32, swatch))
                .min_size(vec2(105.0, 34.0));
            if ui.add(btn).clicked() {
                app.push_undo();
                let el = TimelineElement::new_default(
                    kind.label(),
                    app.playhead,
                    MediaTime::from_seconds(4.0),
                    ElementKind::Sticker {
                        kind,
                        tint: kind.primary_color(),
                    },
                );
                let id = insert_element_smart(app.project.active_scene_mut(), el);
                app.selected_ids.clear();
                app.selected_ids.insert(id);
                app.preview_dirty = true;
            }
        }
    });
    let _ = pal;
}

fn show_effects_tab(app: &mut OpenCutApp, ui: &mut Ui, pal: Palette) {
    ui.label(RichText::new("Visual Effects").strong());
    ui.label(
        RichText::new("Apply to the selected clip or add as a global Effect Track layer")
            .small()
            .color(pal.text_muted),
    );
    ui.add_space(6.0);

    let sel_id = app.single_selected_id();

    for &kind in EffectType::ALL {
        Frame::new()
            .fill(pal.bg_card)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new(kind.label()).strong());
                ui.label(RichText::new(kind.description()).small().color(pal.text_muted));
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(sel_id.is_some(), egui::Button::new("Apply to Clip"))
                        .clicked()
                    {
                        if let Some(ref id) = sel_id {
                            app.push_undo();
                            if let Some(el) = app.project.active_scene_mut().find_element_mut(id) {
                                el.effects.push(Effect::new(kind));
                                app.properties_tab = crate::ui::state::PropertiesTab::Effects;
                                app.preview_dirty = true;
                                app.toast(format!("Applied {} to clip", kind.label()));
                            }
                        }
                    }
                    if ui.button("+ Effect Layer").clicked() {
                        app.push_undo();
                        let el = TimelineElement::new_default(
                            format!("FX: {}", kind.label()),
                            app.playhead,
                            MediaTime::from_seconds(5.0),
                            ElementKind::EffectLayer(Effect::new(kind)),
                        );
                        let id = insert_element_smart(app.project.active_scene_mut(), el);
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.preview_dirty = true;
                    }
                });
            });
    }
}

fn show_transitions_tab(app: &mut OpenCutApp, ui: &mut Ui, pal: Palette) {
    use crate::ui::state::TransitionApplyMode;

    ui.label(RichText::new("Transitions").strong());
    ui.label(
        RichText::new("Apply real visual transitions to clip Intro, Outro, or seamlessly across adjacent clips (A -> B)")
            .small()
            .color(pal.text_muted),
    );
    ui.add_space(6.0);

    // Target Mode selector pills
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for mode in [
            TransitionApplyMode::Intro,
            TransitionApplyMode::Outro,
            TransitionApplyMode::Both,
            TransitionApplyMode::BetweenClips,
        ] {
            let active = app.transition_apply_mode == mode;
            let btn = egui::Button::new(
                RichText::new(mode.label())
                    .size(11.5)
                    .color(if active { Color32::WHITE } else { pal.text_primary }),
            )
            .fill(if active { pal.accent_blue } else { pal.bg_card })
            .stroke(Stroke::new(1.0_f32, if active { pal.accent_blue } else { pal.border }))
            .corner_radius(CornerRadius::same(5));
            if ui.add(btn).on_hover_text(mode.tooltip()).clicked() {
                app.transition_apply_mode = mode;
            }
        }
    });

    ui.add_space(5.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Duration:").small());
        ui.add(
            egui::Slider::new(&mut app.transition_duration_sec, 0.1..=3.0)
                .fixed_decimals(2)
                .suffix("s"),
        );
        if ui
            .small_button("Clear")
            .on_hover_text("Remove transitions from selected clip(s)")
            .clicked()
        {
            app.clear_selected_transitions();
        }
    });

    // Determine currently active transition on selected clip for card highlight
    let (sel_in, sel_out) = app
        .single_selected_id()
        .and_then(|id| app.project.active_scene().find_element(&id))
        .map(|(_, el)| (el.transition_in.map(|t| t.kind), el.transition_out.map(|t| t.kind)))
        .unwrap_or((None, None));

    ui.add_space(6.0);

    let categories = ["Dissolve", "Wipe & Iris", "Slide", "Zoom & Spin"];
    for cat in categories {
        ui.label(RichText::new(cat).small().strong().color(pal.text_muted));
        ui.add_space(2.0);
        let items: Vec<TransitionType> = TransitionType::ALL
            .iter()
            .copied()
            .filter(|t| t.category() == cat)
            .collect();

        let avail_w = ui.available_width().max(180.0);
        let card_w = ((avail_w - 6.0) * 0.5).floor();

        for row in items.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for &kind in row {
                    let is_active = match app.transition_apply_mode {
                        TransitionApplyMode::Intro | TransitionApplyMode::BetweenClips => {
                            sel_in == Some(kind)
                        }
                        TransitionApplyMode::Outro => sel_out == Some(kind),
                        TransitionApplyMode::Both => sel_in == Some(kind) && sel_out == Some(kind),
                    };
                    let badge = match kind {
                        TransitionType::CrossDissolve => "◐",
                        TransitionType::DipToBlack => "■",
                        TransitionType::DipToWhite => "□",
                        TransitionType::BlurDissolve => "◎",
                        TransitionType::WipeLeft => "◧",
                        TransitionType::WipeRight => "◨",
                        TransitionType::WipeUp => "⬒",
                        TransitionType::WipeDown => "⬓",
                        TransitionType::CircleIris => "◉",
                        TransitionType::SlideLeft => "←",
                        TransitionType::SlideRight => "→",
                        TransitionType::SlideUp => "↑",
                        TransitionType::SlideDown => "↓",
                        TransitionType::ZoomIn => "⊕",
                        TransitionType::ZoomOut => "⊖",
                        TransitionType::Spin => "↻",
                    };
                    let fill = if is_active {
                        pal.accent_blue.gamma_multiply(0.28)
                    } else {
                        pal.bg_card
                    };
                    let border = if is_active { pal.accent_blue } else { pal.border };

                    let btn = egui::Button::new(
                        RichText::new(format!("{badge}  {}", kind.label()))
                            .size(11.5)
                            .color(if is_active { Color32::WHITE } else { pal.text_primary }),
                    )
                    .min_size(vec2(card_w, 30.0))
                    .fill(fill)
                    .stroke(Stroke::new(if is_active { 1.5_f32 } else { 1.0_f32 }, border))
                    .corner_radius(CornerRadius::same(6));

                    if ui.add(btn).clicked() {
                        app.apply_clip_transition(kind);
                    }
                }
            });
            ui.add_space(4.0);
        }
        ui.add_space(3.0);
    }

    ui.separator();
    egui::CollapsingHeader::new(RichText::new("Motion Keyframe Presets").small().strong())
        .default_open(false)
        .show(ui, |ui| {
            let sel_id = app.single_selected_id();
            for &preset in TransitionPreset::ALL {
                let clicked = ui
                    .add_enabled(
                        sel_id.is_some(),
                        egui::Button::new(preset.label())
                            .min_size(vec2(ui.available_width(), 26.0)),
                    )
                    .clicked();
                if clicked {
                    if let Some(ref id) = sel_id {
                        app.push_undo();
                        let dur = app.transition_duration_sec;
                        if let Some(el) = app.project.active_scene_mut().find_element_mut(id) {
                            apply_transition_preset(el, preset, dur);
                            app.preview_dirty = true;
                            app.toast(format!("Applied {} keyframes", preset.label()));
                        }
                    }
                }
            }
        });
}

fn show_captions_tab(app: &mut OpenCutApp, ui: &mut Ui, pal: Palette) {
    ui.label(RichText::new("Captions & Subtitles").strong());
    ui.label(
        RichText::new("Import .SRT subtitle files directly onto the timeline or create captions manually")
            .small()
            .color(pal.text_muted),
    );
    ui.add_space(8.0);

    if ui
        .add_sized(
            vec2(ui.available_width(), 34.0),
            egui::Button::new(RichText::new("Import .SRT Subtitle File").strong()),
        )
        .clicked()
    {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("SubRip Subtitles", &["srt"])
            .pick_file()
        {
            app.import_files(vec![path]);
        }
    }

    ui.add_space(6.0);
    if ui
        .add_sized(
            vec2(ui.available_width(), 32.0),
            egui::Button::new("+ Add Caption at Playhead"),
        )
        .clicked()
    {
        app.push_undo();
        let ch = app.project.settings.canvas_size.height;
        let mut style = TextStyle::default();
        style.content = "New caption text".to_string();
        style.font_size = (ch as f32 * 0.048).clamp(24.0, 64.0);
        style.background_color = [0, 0, 0, 185];
        style.background_padding = 12.0;
        style.background_radius = 8.0;
        let mut el = TimelineElement::new_default(
            "Caption",
            app.playhead,
            MediaTime::from_seconds(3.0),
            ElementKind::Text(style),
        );
        el.transform.y = ch as f32 * 0.36;
        let id = insert_element_smart(app.project.active_scene_mut(), el);
        app.selected_ids.clear();
        app.selected_ids.insert(id);
        app.preview_dirty = true;
    }
}

fn show_settings_tab(app: &mut OpenCutApp, ui: &mut Ui, pal: Palette) {
    ui.label(RichText::new("Project Settings").strong());
    ui.add_space(6.0);

    // Canvas resolution presets
    ui.label(RichText::new("Canvas Aspect Ratio & Size").color(pal.text_muted));
    for &(preset, label) in CanvasSize::PRESETS {
        let active = app.project.settings.canvas_size == preset;
        if ui.selectable_label(active, label).clicked() {
            app.project.settings.canvas_size = preset;
            app.preview_dirty = true;
        }
    }

    ui.horizontal(|ui| {
        ui.label("W:");
        let mut w = app.project.settings.canvas_size.width;
        if ui.add(egui::DragValue::new(&mut w).range(320..=3840).speed(8)).changed() {
            app.project.settings.canvas_size.width = w;
            app.preview_dirty = true;
        }
        ui.label("H:");
        let mut h = app.project.settings.canvas_size.height;
        if ui.add(egui::DragValue::new(&mut h).range(240..=2160).speed(8)).changed() {
            app.project.settings.canvas_size.height = h;
            app.preview_dirty = true;
        }
    });

    ui.add_space(10.0);
    ui.label(RichText::new("Frame Rate (FPS)").color(pal.text_muted));
    ui.horizontal_wrapped(|ui| {
        for &(fps, label) in FrameRate::PRESETS {
            let active = app.project.settings.fps == fps;
            if ui.selectable_label(active, label).clicked() {
                app.project.settings.fps = fps;
                app.preview_dirty = true;
            }
        }
    });

    ui.add_space(10.0);
    ui.label(RichText::new("Canvas Background").color(pal.text_muted));
    let is_blur = matches!(app.project.settings.background, Background::Blur { .. });
    ui.horizontal(|ui| {
        if ui.selectable_label(!is_blur, "Solid Color").clicked() && is_blur {
            app.project.settings.background = Background::Color([0, 0, 0, 255]);
            app.preview_dirty = true;
        }
        if ui.selectable_label(is_blur, "Blurred Video").clicked() && !is_blur {
            app.project.settings.background = Background::Blur { intensity: 35.0 };
            app.preview_dirty = true;
        }
    });

    match &mut app.project.settings.background {
        Background::Color(rgba) => {
            let mut c = Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], 255);
            ui.horizontal(|ui| {
                ui.label("Color:");
                if ui.color_edit_button_srgba(&mut c).changed() {
                    *rgba = [c.r(), c.g(), c.b(), 255];
                    app.preview_dirty = true;
                }
            });
        }
        Background::Blur { intensity } => {
            if ui.add(egui::Slider::new(intensity, 5.0..=100.0).text("Blur")).changed() {
                app.preview_dirty = true;
            }
        }
    }
}
