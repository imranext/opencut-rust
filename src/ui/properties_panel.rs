use crate::compositor::text::FONT_FAMILIES;
use crate::model::*;
use crate::ui::state::{OpenCutApp, PropertiesTab};
use crate::ui::theme::Palette;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui, pos2, vec2};

pub fn show_properties_panel(app: &mut OpenCutApp, ui: &mut Ui, pal: Palette) {
    let Some(sel_id) = app.single_selected_id() else {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            if app.selected_ids.is_empty() {
                ui.label(RichText::new("No Element Selected").strong().color(pal.text_muted));
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Click any clip in the timeline or\non the preview canvas to edit its\ntransform, style, effects, masks & keyframes.")
                        .small()
                        .color(pal.text_muted),
                );
            } else {
                ui.label(
                    RichText::new(format!("{} elements selected", app.selected_ids.len()))
                        .strong(),
                );
                ui.label(
                    RichText::new("Select a single element to inspect properties")
                        .small()
                        .color(pal.text_muted),
                );
            }
        });
        return;
    };

    let Some((_, el_clone)) = app.project.active_scene().find_element(&sel_id) else {
        return;
    };
    let mut el = el_clone.clone();
    let local_time_sec = (app.playhead - el.start_time).to_seconds().max(0.0);

    // Header & Property Tabs
    ui.horizontal(|ui| {
        ui.label(RichText::new(&el.name).strong().size(13.5));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(el.track_type().label())
                    .small()
                    .color(pal.accent_cyan),
            );
        });
    });

    ui.horizontal(|ui| {
        for (tab, label) in [
            (PropertiesTab::Basic, "Basic"),
            (PropertiesTab::Effects, "Effects"),
            (PropertiesTab::Masks, "Masks"),
            (PropertiesTab::Animation, "Keyframes"),
        ] {
            let active = app.properties_tab == tab;
            if ui.selectable_label(active, label).clicked() {
                app.properties_tab = tab;
            }
        }
    });
    ui.separator();

    let mut changed = false;
    let mut push_undo = false;

    ScrollArea::vertical()
        .id_salt("properties-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| match app.properties_tab {
            PropertiesTab::Basic => {
                changed |= show_basic_tab(ui, &mut el, local_time_sec, pal, &mut push_undo);
            }
            PropertiesTab::Effects => {
                changed |= show_effects_inspector(ui, &mut el, pal, &mut push_undo);
            }
            PropertiesTab::Masks => {
                changed |= show_masks_inspector(ui, &mut el, pal, &mut push_undo);
            }
            PropertiesTab::Animation => {
                let mut seek_req = None;
                changed |= show_animation_inspector(
                    ui,
                    &mut el,
                    local_time_sec,
                    &mut app.selected_anim_prop,
                    pal,
                    &mut push_undo,
                    &mut seek_req,
                );
                if let Some(target_local) = seek_req {
                    let target = el.start_time + crate::time::MediaTime::from_seconds(target_local);
                    app.seek_to(target);
                }
            }
        });

    if changed {
        if push_undo {
            app.push_undo();
        }
        if let Some(target_el) = app.project.active_scene_mut().find_element_mut(&sel_id) {
            *target_el = el;
        }
        app.preview_dirty = true;
    }
}

fn kf_button(ui: &mut Ui, el: &mut TimelineElement, prop: AnimProperty, local_t: f64, val: f32, pal: Palette) -> bool {
    let has = el.animations.has_keyframe_near(prop, local_t);
    let btn = egui::Button::new(
        RichText::new(if has { "◆" } else { "◇" })
            .size(12.0)
            .color(if has { pal.accent_cyan } else { pal.text_muted }),
    )
    .frame(false);
    if ui.add(btn).on_hover_text("Toggle keyframe at playhead").clicked() {
        el.animations.toggle_keyframe(prop, local_t, val);
        return true;
    }
    false
}

fn show_basic_tab(
    ui: &mut Ui,
    el: &mut TimelineElement,
    local_t: f64,
    pal: Palette,
    push_undo: &mut bool,
) -> bool {
    let mut changed = false;

    // Name & Visibility
    ui.horizontal(|ui| {
        ui.label("Name:");
        if ui.text_edit_singleline(&mut el.name).changed() {
            changed = true;
        }
    });

    if el.is_visual() {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Transform").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Reset").clicked() {
                    *push_undo = true;
                    el.transform = Transform2D::default();
                    el.opacity = 1.0;
                    el.blend_mode = BlendMode::Normal;
                    changed = true;
                }
            });
        });

        let eval_tr = el.evaluated_transform(el.start_time + crate::time::MediaTime::from_seconds(local_t));
        let eval_op = el.evaluated_opacity(el.start_time + crate::time::MediaTime::from_seconds(local_t));

        ui.horizontal(|ui| {
            changed |= kf_button(ui, el, AnimProperty::PositionX, local_t, eval_tr.x, pal);
            ui.label("X:");
            let mut x = eval_tr.x;
            if ui.add(egui::DragValue::new(&mut x).speed(2.0).suffix("px")).changed() {
                el.set_animated_or_base(AnimProperty::PositionX, local_t, x);
                changed = true;
            }
            changed |= kf_button(ui, el, AnimProperty::PositionY, local_t, eval_tr.y, pal);
            ui.label("Y:");
            let mut y = eval_tr.y;
            if ui.add(egui::DragValue::new(&mut y).speed(2.0).suffix("px")).changed() {
                el.set_animated_or_base(AnimProperty::PositionY, local_t, y);
                changed = true;
            }
        });

        ui.horizontal(|ui| {
            changed |= kf_button(ui, el, AnimProperty::ScaleX, local_t, eval_tr.scale_x, pal);
            ui.label("Scale:");
            let mut pct_x = eval_tr.scale_x * 100.0;
            if ui.add(egui::DragValue::new(&mut pct_x).range(5.0..=500.0).speed(1.0).suffix("%")).changed() {
                let sx = pct_x / 100.0;
                el.set_animated_or_base(AnimProperty::ScaleX, local_t, sx);
                if el.transform.uniform_scale {
                    el.set_animated_or_base(AnimProperty::ScaleY, local_t, sx);
                }
                changed = true;
            }
            if !el.transform.uniform_scale {
                let mut pct_y = eval_tr.scale_y * 100.0;
                if ui.add(egui::DragValue::new(&mut pct_y).range(5.0..=500.0).speed(1.0).suffix("%")).changed() {
                    el.set_animated_or_base(AnimProperty::ScaleY, local_t, pct_y / 100.0);
                    changed = true;
                }
            }
            ui.checkbox(&mut el.transform.uniform_scale, "Lock");
        });

        ui.horizontal(|ui| {
            changed |= kf_button(ui, el, AnimProperty::Rotation, local_t, eval_tr.rotation, pal);
            ui.label("Rotate:");
            let mut rot = eval_tr.rotation;
            if ui.add(egui::Slider::new(&mut rot, -360.0..=360.0).suffix("°")).changed() {
                el.set_animated_or_base(AnimProperty::Rotation, local_t, rot);
                changed = true;
            }
        });

        ui.horizontal(|ui| {
            if ui.checkbox(&mut el.transform.flip_x, "Flip H").changed() {
                *push_undo = true;
                changed = true;
            }
            if ui.checkbox(&mut el.transform.flip_y, "Flip V").changed() {
                *push_undo = true;
                changed = true;
            }
            if ui.checkbox(&mut el.hidden, "Hidden").changed() {
                *push_undo = true;
                changed = true;
            }
        });

        ui.add_space(6.0);
        ui.label(RichText::new("Blending").strong());
        ui.horizontal(|ui| {
            changed |= kf_button(ui, el, AnimProperty::Opacity, local_t, eval_op, pal);
            ui.label("Opacity:");
            let mut op = eval_op * 100.0;
            if ui.add(egui::Slider::new(&mut op, 0.0..=100.0).suffix("%")).changed() {
                el.set_animated_or_base(AnimProperty::Opacity, local_t, op / 100.0);
                changed = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label("Blend Mode:");
            egui::ComboBox::from_id_salt("blend-mode")
                .selected_text(el.blend_mode.label())
                .show_ui(ui, |ui| {
                    for &m in BlendMode::ALL {
                        if ui.selectable_value(&mut el.blend_mode, m, m.label()).changed() {
                            *push_undo = true;
                            changed = true;
                        }
                    }
                });
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Transitions").strong());
            if el.transition_in.is_some() || el.transition_out.is_some() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Clear").clicked() {
                        *push_undo = true;
                        el.transition_in = None;
                        el.transition_out = None;
                        changed = true;
                    }
                });
            }
        });

        // Intro (In) Transition
        ui.horizontal(|ui| {
            ui.label("Intro:");
            let in_label = el
                .transition_in
                .map(|t| t.kind.label())
                .unwrap_or("None");
            egui::ComboBox::from_id_salt("transition-in")
                .selected_text(in_label)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(el.transition_in.is_none(), "None").clicked() {
                        *push_undo = true;
                        el.transition_in = None;
                        changed = true;
                    }
                    for &kind in TransitionType::ALL {
                        let active = el.transition_in.is_some_and(|t| t.kind == kind);
                        if ui.selectable_label(active, kind.label()).clicked() {
                            *push_undo = true;
                            let dur = el.transition_in.map(|t| t.duration_sec).unwrap_or(0.6);
                            el.transition_in = Some(ClipTransition::new(kind, dur));
                            changed = true;
                        }
                    }
                });
        });
        if let Some(ref mut tin) = el.transition_in {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.label(RichText::new("Duration:").small().color(pal.text_muted));
                if ui
                    .add(
                        egui::Slider::new(&mut tin.duration_sec, 0.1..=3.0)
                            .fixed_decimals(2)
                            .suffix("s"),
                    )
                    .changed()
                {
                    changed = true;
                }
            });
        }

        // Outro (Out) Transition
        ui.horizontal(|ui| {
            ui.label("Outro:");
            let out_label = el
                .transition_out
                .map(|t| t.kind.label())
                .unwrap_or("None");
            egui::ComboBox::from_id_salt("transition-out")
                .selected_text(out_label)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(el.transition_out.is_none(), "None").clicked() {
                        *push_undo = true;
                        el.transition_out = None;
                        changed = true;
                    }
                    for &kind in TransitionType::ALL {
                        let active = el.transition_out.is_some_and(|t| t.kind == kind);
                        if ui.selectable_label(active, kind.label()).clicked() {
                            *push_undo = true;
                            let dur = el.transition_out.map(|t| t.duration_sec).unwrap_or(0.6);
                            el.transition_out = Some(ClipTransition::new(kind, dur));
                            changed = true;
                        }
                    }
                });
        });
        if let Some(ref mut tout) = el.transition_out {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.label(RichText::new("Duration:").small().color(pal.text_muted));
                if ui
                    .add(
                        egui::Slider::new(&mut tout.duration_sec, 0.1..=3.0)
                            .fixed_decimals(2)
                            .suffix("s"),
                    )
                    .changed()
                {
                    changed = true;
                }
            });
        }
    }

    ui.separator();

    // Kind-specific section
    match &mut el.kind {
        ElementKind::Text(ts) => {
            ui.label(RichText::new("Typography").strong());
            if ui.add(egui::TextEdit::multiline(&mut ts.content).desired_rows(3).desired_width(f32::INFINITY)).changed() {
                changed = true;
            }
            ui.horizontal(|ui| {
                ui.label("Font:");
                egui::ComboBox::from_id_salt("font-family")
                    .selected_text(&ts.font_family)
                    .show_ui(ui, |ui| {
                        for &fam in FONT_FAMILIES {
                            if ui.selectable_value(&mut ts.font_family, fam.to_string(), fam).changed() {
                                changed = true;
                            }
                        }
                    });
                if ui.checkbox(&mut ts.bold, "Bold").changed() {
                    changed = true;
                }
            });
            if ui.add(egui::Slider::new(&mut ts.font_size, 14.0..=260.0).text("Size")).changed() {
                changed = true;
            }
            ui.horizontal(|ui| {
                ui.label("Align:");
                for (a, l) in [(TextAlign::Left, "Left"), (TextAlign::Center, "Center"), (TextAlign::Right, "Right")] {
                    if ui.selectable_value(&mut ts.align, a, l).changed() {
                        changed = true;
                    }
                }
            });
            changed |= color_row(ui, "Text Color", &mut ts.color);
            changed |= color_row(ui, "Background", &mut ts.background_color);
            if ts.background_color[3] > 0 {
                if ui.add(egui::Slider::new(&mut ts.background_padding, 0.0..=64.0).text("Padding")).changed() {
                    changed = true;
                }
                if ui.add(egui::Slider::new(&mut ts.background_radius, 0.0..=64.0).text("Radius")).changed() {
                    changed = true;
                }
            }
            changed |= color_row(ui, "Outline Color", &mut ts.stroke_color);
            if ui.add(egui::Slider::new(&mut ts.stroke_width, 0.0..=12.0).text("Outline")).changed() {
                changed = true;
            }
            if ui.checkbox(&mut ts.shadow_enabled, "Drop Shadow").changed() {
                changed = true;
            }
            if ui.add(egui::Slider::new(&mut ts.line_height, 0.8..=2.4).text("Line Height")).changed() {
                changed = true;
            }
            if ui.add(egui::Slider::new(&mut ts.letter_spacing, -5.0..=24.0).text("Letter Spacing")).changed() {
                changed = true;
            }
        }
        ElementKind::Graphic(gs) => {
            ui.label(RichText::new("Graphic Shape").strong());
            ui.horizontal(|ui| {
                ui.label("Shape:");
                egui::ComboBox::from_id_salt("graphic-shape")
                    .selected_text(gs.shape.label())
                    .show_ui(ui, |ui| {
                        for &s in GraphicShape::ALL {
                            if ui.selectable_value(&mut gs.shape, s, s.label()).changed() {
                                changed = true;
                            }
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label("W:");
                changed |= ui.add(egui::DragValue::new(&mut gs.width).range(20.0..=1920.0).speed(2.0)).changed();
                ui.label("H:");
                changed |= ui.add(egui::DragValue::new(&mut gs.height).range(20.0..=1920.0).speed(2.0)).changed();
            });
            changed |= color_row(ui, "Fill Color", &mut gs.fill_color);
            changed |= color_row(ui, "Stroke Color", &mut gs.stroke_color);
            changed |= ui.add(egui::Slider::new(&mut gs.stroke_width, 0.0..=40.0).text("Stroke")).changed();
            if gs.shape == GraphicShape::Rectangle {
                changed |= ui.add(egui::Slider::new(&mut gs.corner_radius, 0.0..=180.0).text("Radius")).changed();
            }
            if matches!(gs.shape, GraphicShape::Polygon | GraphicShape::Star) {
                changed |= ui.add(egui::Slider::new(&mut gs.sides, 3..=16).text("Sides")).changed();
            }
            if gs.shape == GraphicShape::Star {
                changed |= ui.add(egui::Slider::new(&mut gs.inner_radius_ratio, 0.15..=0.85).text("Inner Ratio")).changed();
            }
        }
        ElementKind::Sticker { kind, tint } => {
            ui.label(RichText::new("Sticker").strong());
            ui.horizontal(|ui| {
                ui.label("Type:");
                egui::ComboBox::from_id_salt("sticker-kind")
                    .selected_text(kind.label())
                    .show_ui(ui, |ui| {
                        for &k in StickerKind::ALL {
                            if ui.selectable_value(kind, k, k.label()).changed() {
                                *tint = k.primary_color();
                                changed = true;
                            }
                        }
                    });
            });
            changed |= color_row(ui, "Tint Color", tint);
        }
        ElementKind::Video { source_audio_enabled, volume, speed, .. } => {
            ui.label(RichText::new("Video & Audio").strong());
            changed |= ui.checkbox(source_audio_enabled, "Enable Source Audio").changed();
            if *source_audio_enabled {
                let mut v = *volume * 100.0;
                if ui.add(egui::Slider::new(&mut v, 0.0..=200.0).text("Volume").suffix("%")).changed() {
                    *volume = v / 100.0;
                    changed = true;
                }
            }
            changed |= ui.add(egui::Slider::new(speed, 0.25..=4.0).text("Speed").suffix("x")).changed();
        }
        ElementKind::Audio { volume, speed, muted, fade_in_sec, fade_out_sec, .. } => {
            ui.label(RichText::new("Audio Properties").strong());
            changed |= ui.checkbox(muted, "Mute Clip").changed();
            let mut v = *volume * 100.0;
            if ui.add(egui::Slider::new(&mut v, 0.0..=200.0).text("Volume").suffix("%")).changed() {
                *volume = v / 100.0;
                changed = true;
            }
            changed |= ui.add(egui::Slider::new(speed, 0.25..=4.0).text("Speed").suffix("x")).changed();
            changed |= ui.add(egui::Slider::new(fade_in_sec, 0.0..=5.0).text("Fade In (s)")).changed();
            changed |= ui.add(egui::Slider::new(fade_out_sec, 0.0..=5.0).text("Fade Out (s)")).changed();
        }
        ElementKind::EffectLayer(effect) => {
            ui.label(RichText::new("Effect Adjustment Layer").strong());
            changed |= edit_effect_controls(ui, effect);
        }
        ElementKind::Image { .. } => {
            ui.label(RichText::new("Image Layer").color(pal.text_muted));
        }
    }

    changed
}

fn show_effects_inspector(
    ui: &mut Ui,
    el: &mut TimelineElement,
    pal: Palette,
    push_undo: &mut bool,
) -> bool {
    let mut changed = false;

    if let ElementKind::EffectLayer(ref mut effect) = el.kind {
        return edit_effect_controls(ui, effect);
    }

    ui.menu_button("+ Add Effect", |ui| {
        for &kind in EffectType::ALL {
            if ui.button(kind.label()).clicked() {
                *push_undo = true;
                el.effects.push(Effect::new(kind));
                changed = true;
                ui.close_menu();
            }
        }
    });
    ui.add_space(6.0);

    if el.effects.is_empty() {
        ui.label(RichText::new("No effects applied to this clip.").small().color(pal.text_muted));
        return changed;
    }

    let mut remove_idx = None;
    for (idx, effect) in el.effects.iter_mut().enumerate() {
        Frame::new()
            .fill(pal.bg_card)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut effect.enabled, "").changed();
                    ui.label(RichText::new(effect.kind.label()).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("X").clicked() {
                            remove_idx = Some(idx);
                        }
                    });
                });
                if effect.enabled {
                    changed |= edit_effect_controls(ui, effect);
                }
            });
    }

    if let Some(idx) = remove_idx {
        *push_undo = true;
        el.effects.remove(idx);
        changed = true;
    }

    changed
}

fn edit_effect_controls(ui: &mut Ui, effect: &mut Effect) -> bool {
    let mut changed = false;
    match effect.kind {
        EffectType::ColorAdjust => {
            changed |= ui.add(egui::Slider::new(&mut effect.brightness, -100.0..=100.0).text("Brightness")).changed();
            changed |= ui.add(egui::Slider::new(&mut effect.contrast, -100.0..=100.0).text("Contrast")).changed();
            changed |= ui.add(egui::Slider::new(&mut effect.saturation, -100.0..=100.0).text("Saturation")).changed();
            changed |= ui.add(egui::Slider::new(&mut effect.hue, -180.0..=180.0).text("Hue").suffix("°")).changed();
        }
        _ => {
            changed |= ui.add(egui::Slider::new(&mut effect.intensity, 0.0..=100.0).text("Intensity")).changed();
        }
    }
    changed
}

fn show_masks_inspector(
    ui: &mut Ui,
    el: &mut TimelineElement,
    pal: Palette,
    push_undo: &mut bool,
) -> bool {
    if !el.is_maskable() {
        ui.label(
            RichText::new("Masks can be applied to Video, Image, and Graphic layers.")
                .small()
                .color(pal.text_muted),
        );
        return false;
    }

    let mut changed = false;
    ui.menu_button("+ Add Mask", |ui| {
        for &shape in MaskShape::ALL {
            if ui.button(shape.label()).clicked() {
                *push_undo = true;
                el.masks.push(Mask::new(shape));
                changed = true;
                ui.close_menu();
            }
        }
    });
    ui.add_space(6.0);

    if el.masks.is_empty() {
        ui.label(RichText::new("No masks applied.").small().color(pal.text_muted));
        return changed;
    }

    let mut remove_idx = None;
    for (idx, mask) in el.masks.iter_mut().enumerate() {
        Frame::new()
            .fill(pal.bg_card)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut mask.enabled, "").changed();
                    ui.label(RichText::new(mask.shape.label()).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("X").clicked() {
                            remove_idx = Some(idx);
                        }
                    });
                });
                if mask.enabled {
                    changed |= ui.checkbox(&mut mask.inverted, "Invert Mask").changed();
                    changed |= ui.add(egui::Slider::new(&mut mask.center_x, -0.5..=0.5).text("Center X")).changed();
                    changed |= ui.add(egui::Slider::new(&mut mask.center_y, -0.5..=0.5).text("Center Y")).changed();
                    changed |= ui.add(egui::Slider::new(&mut mask.width, 0.05..=1.5).text("Width")).changed();
                    changed |= ui.add(egui::Slider::new(&mut mask.height, 0.05..=1.5).text("Height")).changed();
                    changed |= ui.add(egui::Slider::new(&mut mask.rotation, -180.0..=180.0).text("Rotate").suffix("°")).changed();
                    if mask.shape == MaskShape::Rectangle {
                        changed |= ui.add(egui::Slider::new(&mut mask.corner_radius, 0.0..=300.0).text("Radius")).changed();
                    }
                    changed |= ui.add(egui::Slider::new(&mut mask.feather, 0.0..=150.0).text("Feather")).changed();
                }
            });
    }

    if let Some(idx) = remove_idx {
        *push_undo = true;
        el.masks.remove(idx);
        changed = true;
    }
    changed
}

fn show_animation_inspector(
    ui: &mut Ui,
    el: &mut TimelineElement,
    local_t: f64,
    selected_prop: &mut AnimProperty,
    pal: Palette,
    push_undo: &mut bool,
    seek_req: &mut Option<f64>,
) -> bool {
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.label("Channel:");
        egui::ComboBox::from_id_salt("anim-prop")
            .selected_text(selected_prop.label())
            .show_ui(ui, |ui| {
                for &p in AnimProperty::ALL {
                    ui.selectable_value(selected_prop, p, p.label());
                }
            });
    });

    let cur_val = match *selected_prop {
        AnimProperty::PositionX => el.transform.x,
        AnimProperty::PositionY => el.transform.y,
        AnimProperty::ScaleX => el.transform.scale_x,
        AnimProperty::ScaleY => el.transform.scale_y,
        AnimProperty::Rotation => el.transform.rotation,
        AnimProperty::Opacity => el.opacity,
        AnimProperty::Volume => 1.0,
    };

    ui.horizontal(|ui| {
        if ui.button("+ Add Keyframe at Playhead").clicked() {
            *push_undo = true;
            let eval = el.animations.evaluate(*selected_prop, local_t, cur_val);
            el.animations.set_keyframe(*selected_prop, local_t, eval, CubicBezier::EASE_IN_OUT);
            changed = true;
        }
        if ui.small_button("Clear").clicked() {
            *push_undo = true;
            el.animations.channels.remove(selected_prop);
            changed = true;
        }
    });

    ui.add_space(6.0);
    if let Some(kfs) = el.animations.channels.get_mut(selected_prop) {
        let mut del_idx = None;
        for (idx, kf) in kfs.iter_mut().enumerate() {
            Frame::new()
                .fill(pal.bg_card)
                .stroke(Stroke::new(1.0_f32, pal.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.small_button(format!("{:.2}s", kf.local_time_sec)).on_hover_text("Jump to keyframe").clicked() {
                            *seek_req = Some(kf.local_time_sec);
                        }
                        ui.label("Val:");
                        changed |= ui.add(egui::DragValue::new(&mut kf.value).speed(0.05)).changed();
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("X").clicked() {
                                del_idx = Some(idx);
                            }
                        });
                    });

                    // Easing preset dropdown
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Easing:").small().color(pal.text_muted));
                        for &(preset, name) in CubicBezier::PRESETS {
                            let active = kf.easing == preset;
                            if ui.selectable_label(active, RichText::new(name).small()).clicked() {
                                kf.easing = preset;
                                changed = true;
                            }
                        }
                    });
                });
        }
        if let Some(idx) = del_idx {
            *push_undo = true;
            kfs.remove(idx);
            changed = true;
        }

        // Draw Cubic Bezier curve preview for the first segment!
        if let Some(first) = kfs.first() {
            ui.add_space(6.0);
            ui.label(RichText::new("Easing Curve Graph").small().color(pal.text_muted));
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().min(200.0), 90.0), egui::Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 6.0, pal.bg_app);
            p.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, pal.border), egui::StrokeKind::Inside);
            let inner = rect.shrink(10.0);
            let mut pts = Vec::with_capacity(33);
            for i in 0..=32 {
                let t = i as f32 / 32.0;
                let y = first.easing.evaluate(t);
                pts.push(pos2(
                    inner.min.x + t * inner.width(),
                    inner.max.y - y.clamp(-0.2, 1.2) * inner.height(),
                ));
            }
            p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, pal.accent_cyan)));
        }
    } else {
        ui.label(
            RichText::new("No keyframes on this channel yet.\nClick '+ Add Keyframe' or use Transitions.")
                .small()
                .color(pal.text_muted),
        );
    }

    changed
}

fn color_row(ui: &mut Ui, label: &str, rgba: &mut [u8; 4]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        let mut c = Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
        if ui.color_edit_button_srgba(&mut c).changed() {
            *rgba = [c.r(), c.g(), c.b(), c.a()];
            changed = true;
        }
    });
    changed
}
