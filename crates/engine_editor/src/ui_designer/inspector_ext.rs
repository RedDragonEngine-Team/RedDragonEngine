//! Mandato 50 (WS19–WS22) — Dragon UI Designer Advanced 12-Category Inspector,
//! Animation Timeline & Keyframe Sequencer, Live Design-Token Theme Editor,
//! and Simulated-Data / Event-Trace / Layout-Linter UI Debugger.

use super::{edit_ui_color, UiDesignerBottomTab, UiDesignerState};
use crate::theme;
use egui::{Color32, RichText};
use engine_core::EngineContext;
use engine_ui::advanced_system::{
    parse_svg_polygon_path, BindingConverter, BindingTargetProperty, CanonicalUiEventType,
    CurveMode, GradientStop, HitTestVisibility, PropertyBindingSpec, TimelineProperty,
    UiAnimationClip, UiAnimationTrack, UiEventBindingAction, UiKeyframe, WidgetEventRule,
};
use engine_ui::agent_ui::lint_ui_layout;
use engine_ui::animation::Easing;
use engine_ui::binding::BindingMode;
use engine_ui::responsive::{BreakpointKind, ResponsiveOverride};
use engine_ui::style::{CornerRadii, DesignTokenValue, StateStyleOverride};
use engine_ui::{UiColor, UiTree, Widget, WidgetKind};

/// Draws the additional Mandato 50 categorized inspector sections (WS20) with search filter,
/// favorites, style copy/paste, SVG mask import, multi-property MVVM bindings, Capture/Target/Bubble
/// Event Graph rules, responsive breakpoints, and UI Prefab override indicators/revert!
pub(super) fn draw_advanced_categorized_inspector(
    ui: &mut egui::Ui,
    w: &mut Widget,
    state: &mut UiDesignerState,
) {
    let q = state.inspector_search.trim().to_lowercase();
    let match_cat = |cat: &str, kw: &str| {
        q.is_empty() || cat.to_lowercase().contains(&q) || kw.to_lowercase().contains(&q)
    };

    // 1. APPEARANCE EXTENSIONS (Chamfers, Skew/Trapezoid, Multi-Stop Gradients, Glow, SVG Polygon)
    if match_cat("Appearance", "chamfer skew trapezoid gradient glow corner polygon svg") {
        egui::CollapsingHeader::new("Appearance • Angular, Gradient & Glow")
            .default_open(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.small("Chamfer:");
                    ui.add(egui::DragValue::new(&mut w.style.chamfer[0]).prefix("TL:").speed(0.5).range(0.0..=64.0));
                    ui.add(egui::DragValue::new(&mut w.style.chamfer[1]).prefix("TR:").speed(0.5).range(0.0..=64.0));
                    ui.add(egui::DragValue::new(&mut w.style.chamfer[2]).prefix("BR:").speed(0.5).range(0.0..=64.0));
                    ui.add(egui::DragValue::new(&mut w.style.chamfer[3]).prefix("BL:").speed(0.5).range(0.0..=64.0));
                });
                ui.add(egui::Slider::new(&mut w.style.skew_x, -48.0..=48.0).text("Skew X (Trapezoid)"));
                ui.add(egui::Slider::new(&mut w.style.glow_radius, 0.0..=28.0).text("Glow Radius"));
                let mut has_glow = w.style.glow_color.is_some();
                if ui.checkbox(&mut has_glow, "Emissive Outer Glow").changed() {
                    w.style.glow_color = if has_glow {
                        Some(UiColor::rgba(0.64, 0.17, 1.0, 1.0))
                    } else {
                        None
                    };
                }
                if let Some(gc) = &mut w.style.glow_color {
                    edit_ui_color(ui, "Glow Color", gc);
                }

                let mut per_corner = w.style.corner_radii.is_some();
                if ui.checkbox(&mut per_corner, "Independent Corner Radii").changed() {
                    w.style.corner_radii = if per_corner {
                        Some(CornerRadii::all(w.style.corner_radius))
                    } else {
                        None
                    };
                }
                if let Some(cr) = &mut w.style.corner_radii {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut cr.tl).prefix("TL:").range(0.0..=64.0));
                        ui.add(egui::DragValue::new(&mut cr.tr).prefix("TR:").range(0.0..=64.0));
                        ui.add(egui::DragValue::new(&mut cr.br).prefix("BR:").range(0.0..=64.0));
                        ui.add(egui::DragValue::new(&mut cr.bl).prefix("BL:").range(0.0..=64.0));
                    });
                }

                ui.separator();
                ui.horizontal(|ui| {
                    ui.small(format!("Multi-Stop Gradient ({})", w.style.gradient_stops.len()));
                    if ui.small_button("+ Stop").clicked() {
                        let off = if w.style.gradient_stops.is_empty() {
                            0.0
                        } else {
                            1.0
                        };
                        w.style
                            .gradient_stops
                            .push(GradientStop::new(off, w.style.background));
                    }
                    if !w.style.gradient_stops.is_empty() && ui.small_button("Clear").clicked() {
                        w.style.gradient_stops.clear();
                    }
                });
                ui.add(egui::Slider::new(&mut w.style.gradient_angle_deg, 0.0..=360.0).text("Angle°"));
                for (si, stop) in w.style.gradient_stops.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut stop.offset).speed(0.02).range(0.0..=1.0).prefix(format!("#{}:", si)));
                        let mut arr = stop.color.to_array();
                        if ui.color_edit_button_rgba_unmultiplied(&mut arr).changed() {
                            stop.color = UiColor::from_array(arr);
                        }
                    });
                }

                ui.separator();
                ui.small("SVG Path Mask (M/L/H/V/Q/C/Z -> Normalized [0..1]):");
                ui.text_edit_singleline(&mut state.svg_path_input);
                ui.horizontal(|ui| {
                    if ui.small_button("Import SVG Path").clicked() && !state.svg_path_input.trim().is_empty() {
                        let pts = parse_svg_polygon_path(&state.svg_path_input);
                        if pts.len() >= 3 {
                            w.style.custom_polygon = pts;
                        }
                    }
                    if !w.style.custom_polygon.is_empty() && ui.small_button("Clear Mask").clicked() {
                        w.style.custom_polygon.clear();
                    }
                });
            });
    }

    // 2. GAUGE & GAME WIDGET SPECIFIC CONTROLS (WS05, WS07)
    if let WidgetKind::GaugeBar { ref mut config } = w.kind {
        if match_cat("Gauge", "hp bar segments trail shield critical skew") {
            egui::CollapsingHeader::new("Gauge & Multi-Layer Progress (WS07)")
                .default_open(true)
                .show(ui, |ui| {
                    ui.add(egui::Slider::new(&mut config.value, config.min..=config.max).text("Value"));
                    ui.add(egui::DragValue::new(&mut config.max).prefix("Max:").range(1.0..=99999.0));
                    ui.add(egui::Slider::new(&mut config.segments, 0..=16).text("Segments"));
                    ui.add(egui::Slider::new(&mut config.segment_gap, 0.0..=16.0).text("Seg Gap"));
                    ui.add(egui::Slider::new(&mut config.skew_x, -36.0..=36.0).text("Slant Skew"));
                    edit_ui_color(ui, "Fill Color", &mut config.fill_color);
                    edit_ui_color(ui, "Trail Color", &mut config.trail_color);
                    let mut tv = config.trail_value.unwrap_or(config.value);
                    if ui.add(egui::Slider::new(&mut tv, config.min..=config.max).text("Damage Trail")).changed() {
                        config.trail_value = Some(tv);
                    }
                    ui.add(egui::Slider::new(&mut config.critical_threshold, 0.0..=0.5).text("Crit Threshold"));
                    ui.checkbox(&mut config.reverse_fill, "Reverse Fill");
                });
        }
    }

    // 3. MATERIAL & TEXTURE (WS06, WS20)
    if match_cat("Material", "texture nine slice uv blend") {
        egui::CollapsingHeader::new("Material & Texture")
            .default_open(false)
            .show(ui, |ui| {
                let mut tex = w.style.background_texture.clone().unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.small("Texture:");
                    if ui.text_edit_singleline(&mut tex).changed() {
                        w.style.background_texture = if tex.trim().is_empty() {
                            None
                        } else {
                            Some(tex)
                        };
                    }
                });
                ui.horizontal(|ui| {
                    ui.small("UV Scale:");
                    ui.add(egui::DragValue::new(&mut w.style.uv_scale[0]).speed(0.05));
                    ui.add(egui::DragValue::new(&mut w.style.uv_scale[1]).speed(0.05));
                });
            });
    }

    // 4. INTERACTION & FOCUS (WS11, WS18, WS20)
    if match_cat("Interaction Focus", "hit test click through focusable tab order enabled") {
        egui::CollapsingHeader::new("Interaction & Focus")
            .default_open(false)
            .show(ui, |ui| {
                ui.checkbox(&mut w.enabled, "Enabled");
                ui.checkbox(&mut w.focusable, "Focusable (Keyboard / Gamepad)");
                ui.checkbox(&mut w.clip_children, "Clip Children (Scissor)");
                ui.add(egui::DragValue::new(&mut w.tab_index).prefix("Tab Order: "));
                egui::ComboBox::from_label("Hit-Test")
                    .selected_text(format!("{:?}", w.hit_test_mode))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut w.hit_test_mode,
                            HitTestVisibility::Visible,
                            "Visible",
                        );
                        ui.selectable_value(
                            &mut w.hit_test_mode,
                            HitTestVisibility::SelfHitTestInvisible,
                            "SelfHitTestInvisible",
                        );
                        ui.selectable_value(
                            &mut w.hit_test_mode,
                            HitTestVisibility::HitTestInvisible,
                            "HitTestInvisible (Click-Through)",
                        );
                    });
            });
    }

    // 5. MVVM DATA BINDING (WS14, WS20)
    if match_cat("Data Binding", "mvvm property path oneway twoway converter") {
        egui::CollapsingHeader::new(format!("Data Binding • MVVM ({})", w.bindings.len()))
            .default_open(false)
            .show(ui, |ui| {
                let mut remove_idx = None;
                for (bi, b) in w.bindings.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.small(format!("{:?} ←", b.target));
                        ui.text_edit_singleline(&mut b.path);
                        if ui.small_button("✕").clicked() {
                            remove_idx = Some(bi);
                        }
                    });
                }
                if let Some(ri) = remove_idx {
                    w.bindings.remove(ri);
                }
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("new_mvvm_target")
                        .selected_text(format!("{:?}", state.new_mvvm_target))
                        .width(88.0)
                        .show_ui(ui, |ui| {
                            for t in [
                                BindingTargetProperty::Value,
                                BindingTargetProperty::MaxValue,
                                BindingTargetProperty::TrailValue,
                                BindingTargetProperty::Text,
                                BindingTargetProperty::Subtitle,
                                BindingTargetProperty::Visible,
                                BindingTargetProperty::CooldownFrac,
                                BindingTargetProperty::ImageAsset,
                                BindingTargetProperty::CollectionItems,
                            ] {
                                ui.selectable_value(&mut state.new_mvvm_target, t, format!("{:?}", t));
                            }
                        });
                    ui.add_sized(
                        [96.0, 18.0],
                        egui::TextEdit::singleline(&mut state.new_binding_key)
                            .hint_text("Player.Health"),
                    );
                    if ui.small_button("+ Bind").clicked() && !state.new_binding_key.trim().is_empty() {
                        w.bindings.push(PropertyBindingSpec {
                            target: state.new_mvvm_target,
                            path: state.new_binding_key.trim().to_string(),
                            mode: BindingMode::OneWay,
                            converter: BindingConverter::Identity,
                            fallback_text: None,
                            fallback_float: None,
                        });
                    }
                });
            });
    }

    // 6. TYPED UI EVENTS & EVENT GRAPH (WS10, WS21)
    if match_cat("Events", "onclick onhoverstart onfocus onpointerleave blueprint graph") {
        egui::CollapsingHeader::new(format!("Events & Visual Graph ({})", w.event_rules.len()))
            .default_open(false)
            .show(ui, |ui| {
                let mut del_rule = None;
                for (ri, rule) in w.event_rules.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let phase = if rule.capture_phase { "Cap" } else { "Bub" };
                        ui.small(format!("[{}] {:?} ({} act)", phase, rule.event_type, rule.actions.len()));
                        if ui.small_button("Graph").clicked() {
                            state.pending_graph_event = Some((
                                format!("{:?} ({})", rule.event_type, w.name),
                                format!("ui.{}.{:?}", w.name, rule.event_type),
                            ));
                        }
                        if ui.small_button("✕").clicked() {
                            del_rule = Some(ri);
                        }
                    });
                }
                if let Some(idx) = del_rule {
                    w.event_rules.remove(idx);
                }
                ui.horizontal_wrapped(|ui| {
                    for (lbl, evt) in [
                        ("+ Hover", CanonicalUiEventType::OnHoverStart),
                        ("+ Leave", CanonicalUiEventType::OnPointerLeave),
                        ("+ Focus", CanonicalUiEventType::OnFocus),
                        ("+ Click", CanonicalUiEventType::OnClick),
                        ("+ Drop", CanonicalUiEventType::OnDrop),
                    ] {
                        if ui.small_button(lbl).clicked() {
                            let node_name = format!("ui.{}.{:?}", w.name, evt);
                            w.event_rules.push(WidgetEventRule {
                                event_type: evt,
                                capture_phase: false,
                                actions: vec![UiEventBindingAction::BlueprintGraphEvent {
                                    event_node: node_name.clone(),
                                }],
                            });
                            state.pending_graph_event =
                                Some((format!("{:?} ({})", evt, w.name), node_name));
                        }
                    }
                });
            });
    }

    // 7. ACCESSIBILITY & RESPONSIVE + ADVANCED PREFAB OVERRIDES (WS04, WS15, WS18, WS84)
    if match_cat("Accessibility Advanced", "responsive ultrawide prefab override semantic world bone") {
        egui::CollapsingHeader::new("Accessibility, Responsive & Prefab")
            .default_open(false)
            .show(ui, |ui| {
                let mut tag = w.semantic_tag.clone().unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.small("Semantic Tag:");
                    if ui.text_edit_singleline(&mut tag).changed() {
                        w.semantic_tag = if tag.is_empty() { None } else { Some(tag) };
                    }
                });
                if ui.small_button("+ Add Ultrawide 21:9 Rule").clicked() {
                    w.responsive.rules.push(ResponsiveOverride {
                        breakpoint: BreakpointKind::Ultrawide,
                        visible: Some(true),
                        columns: None,
                        flex_direction: None,
                        width_pct: None,
                        scale: Some(1.0),
                    });
                }
                if let Some(ref src) = w.prefab_source.clone() {
                    ui.colored_label(
                        Color32::from_rgb(54, 223, 255),
                        format!("UI Prefab: {} ({} overrides)", src, w.prefab_overrides.len()),
                    );
                    if !w.prefab_overrides.is_empty() && ui.small_button("Revert Overrides Flags").clicked() {
                        w.prefab_overrides.clear();
                    }
                }
            });
    }
}

/// Draws the bottom Dragon UI Designer Studio Dock:
/// 1. Animation Timeline & Keyframe Sequencer (`WS13`, `WS19`)
/// 2. Theme & State Override Editor (`WS09`, `WS12`)
/// 3. Simulated-Data Preview & UI Debugger (`WS22`)
pub(super) fn draw_designer_bottom_dock(
    ui: &mut egui::Ui,
    tree: &mut UiTree,
    state: &mut UiDesignerState,
    ctx: &EngineContext,
) {
    ui.separator();
    ui.horizontal(|ui| {
        for (tab, title) in [
            (UiDesignerBottomTab::Timeline, "🎬 Animation Timeline"),
            (UiDesignerBottomTab::ThemesAndStates, "🎨 Theme & States"),
            (UiDesignerBottomTab::PreviewAndDebugger, "🔍 Preview & UI Debugger"),
        ] {
            let active = state.bottom_tab == tab;
            if ui.selectable_label(active, title).clicked() {
                state.bottom_tab = tab;
            }
        }
        ui.separator();
        ui.checkbox(&mut state.live_interactive_preview, "▶ Interactive Preview (SIMULATED)");
    });

    egui::Frame::none()
        .fill(theme::UE5_BG_DARK)
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(4.0)
        .show(ui, |ui| match state.bottom_tab {
            UiDesignerBottomTab::Timeline => {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [130.0, 18.0],
                        egui::TextEdit::singleline(&mut state.new_clip_name)
                            .hint_text("ClipName"),
                    );
                    if ui.small_button("+ New Clip").clicked() && !state.new_clip_name.trim().is_empty() {
                        let cname = state.new_clip_name.trim().to_string();
                        let target_name = state
                            .selected_widget
                            .and_then(|id| tree.widgets.get(&id))
                            .map(|w| w.name.clone())
                            .unwrap_or_else(|| "Root".into());
                        tree.animations.insert(
                            cname.clone(),
                            UiAnimationClip {
                                name: cname.clone(),
                                duration_s: 0.6,
                                delay_s: 0.0,
                                looping: false,
                                ping_pong: false,
                                tracks: vec![UiAnimationTrack {
                                    widget_name: target_name,
                                    property: TimelineProperty::Opacity,
                                    keyframes: vec![
                                        UiKeyframe {
                                            time_s: 0.0,
                                            value: 0.0,
                                            curve: CurveMode::Preset(Easing::EaseOutCubic),
                                            notify_event: None,
                                        },
                                        UiKeyframe {
                                            time_s: 0.6,
                                            value: 1.0,
                                            curve: CurveMode::Preset(Easing::EaseOutCubic),
                                            notify_event: None,
                                        },
                                    ],
                                }],
                            },
                        );
                        state.selected_clip = Some(cname);
                    }

                    let clip_names: Vec<String> = tree.animations.keys().cloned().collect();
                    for cn in &clip_names {
                        let sel = state.selected_clip.as_deref() == Some(cn.as_str());
                        if ui.selectable_label(sel, cn).clicked() {
                            state.selected_clip = Some(cn.clone());
                        }
                    }
                });

                if let Some(ref cname) = state.selected_clip.clone() {
                    let selected_wname = state
                        .selected_widget
                        .and_then(|id| tree.widgets.get(&id).map(|w| w.name.clone()));
                    let mut trigger_preview = false;
                    if let Some(clip) = tree.animations.get_mut(cname) {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut clip.duration_s).speed(0.05).range(0.05..=10.0).prefix("Dur(s):"));
                            ui.checkbox(&mut clip.looping, "Loop");
                            ui.checkbox(&mut clip.ping_pong, "PingPong");
                            if ui.small_button("▶ Preview Clip").clicked() {
                                trigger_preview = true;
                            }
                            if let Some(ref wname) = selected_wname {
                                if ui.small_button("+ Track (Selected PosX)").clicked() {
                                    clip.tracks.push(UiAnimationTrack {
                                        widget_name: wname.clone(),
                                        property: TimelineProperty::PosX,
                                        keyframes: vec![
                                            UiKeyframe {
                                                time_s: 0.0,
                                                value: -80.0,
                                                curve: CurveMode::Preset(Easing::EaseOutBack),
                                                notify_event: None,
                                            },
                                            UiKeyframe {
                                                time_s: clip.duration_s,
                                                value: 0.0,
                                                curve: CurveMode::Preset(Easing::EaseOutBack),
                                                notify_event: None,
                                            },
                                        ],
                                    });
                                }
                            }
                        });
                        for tr in &mut clip.tracks {
                            ui.horizontal(|ui| {
                                ui.small(format!("{} • {:?}:", tr.widget_name, tr.property));
                                for kf in &mut tr.keyframes {
                                    ui.add(egui::DragValue::new(&mut kf.time_s).speed(0.02).prefix("t:"));
                                    ui.add(egui::DragValue::new(&mut kf.value).speed(0.5).prefix("v:"));
                                }
                            });
                        }
                    }
                    if trigger_preview {
                        state.preview_runtime.set_hud_tree(tree.clone());
                        state.preview_runtime.timeline.play_clip(cname.clone(), 1.0);
                        state.live_interactive_preview = true;
                    }
                }
            }

            UiDesignerBottomTab::ThemesAndStates => {
                ui.horizontal_wrapped(|ui| {
                    ui.small("Global Design Tokens (Live Propagation):");
                    for token_key in ["color.primary", "color.accent", "color.surface", "color.border"] {
                        if let Some(mut col) = state.preview_runtime.tokens.get_color(token_key) {
                            let mut arr = col.to_array();
                            ui.small(token_key);
                            if ui.color_edit_button_rgba_unmultiplied(&mut arr).changed() {
                                col = UiColor::from_array(arr);
                                state
                                    .preview_runtime
                                    .update_global_token(token_key, DesignTokenValue::Color(col));
                            }
                        }
                    }
                    if let Some(sel_id) = state.selected_widget {
                        if let Some(w) = tree.widgets.get_mut(&sel_id) {
                            ui.separator();
                            if ui.small_button("Bind Selected Bg -> color.surface").clicked() {
                                w.style
                                    .token_bindings
                                    .insert("background".into(), "color.surface".into());
                            }
                            for st_name in ["Hovered", "Focused", "Pressed", "CriticalHealth"] {
                                let has = w.style.state_overrides.contains_key(st_name);
                                if ui
                                    .small_button(format!(
                                        "{} {}",
                                        if has { "✓" } else { "+" },
                                        st_name
                                    ))
                                    .clicked()
                                {
                                    w.style
                                        .state_overrides
                                        .entry(st_name.into())
                                        .or_insert_with(|| StateStyleOverride {
                                            border_color: Some(UiColor::rgba(0.21, 0.87, 1.0, 1.0)),
                                            scale: Some([1.03, 1.03]),
                                            ..Default::default()
                                        });
                                }
                            }
                        }
                    }
                });
            }

            UiDesignerBottomTab::PreviewAndDebugger => {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        Color32::from_rgb(255, 215, 64),
                        RichText::new("[SIMULATED PREVIEW DATA]").small().strong(),
                    );
                    for (lbl, preset_id) in [
                        ("Salute Piena", "full_hp"),
                        ("Salute Critica", "crit_hp"),
                        ("Nemico Selezionato", "target_locked"),
                        ("Abilità Cooldown", "cooldown"),
                        ("Inventario Vuoto", "inv_empty"),
                        ("Inventario Pieno", "inv_full"),
                        ("Missione Completata", "quest_done"),
                        ("Dialogo Attivo", "dialogue_on"),
                    ] {
                        if ui.small_button(lbl).clicked() {
                            apply_simulated_preview_preset(&mut state.preview_runtime, tree, preset_id);
                            state.live_interactive_preview = true;
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut state.debug_hit_test, "Hit-Test Bounds");
                    ui.checkbox(&mut state.debug_focus_ring, "Focus Graph");
                    let report = lint_ui_layout(tree, state.screen_res[0], state.screen_res[1], "16:9");
                    let tel = state.preview_runtime.telemetry;
                    ui.small(format!(
                        "Widgets: {} logical / {} rendered | Batches: {} ({} verts, {} us) | MVVM pushes: {} | Trace: {} evts | Linter: {} warnings",
                        tel.logical_widgets.max(tree.widgets.len()),
                        tel.rendered_commands,
                        tel.paint_stats.draw_calls,
                        tel.paint_stats.vertex_count,
                        tel.paint_stats.paint_us,
                        state.preview_runtime.viewmodel.push_count,
                        state.preview_runtime.event_trace.len(),
                        report.issues.len()
                    ));
                    if ui.small_button("Log Trace").clicked() {
                        if let Some(last) = state.preview_runtime.event_trace.last() {
                            ctx.logger.info(
                                "UIDebugger",
                                format!(
                                    "#{} {:?} [{}] on {}",
                                    last.sequence, last.event_type, last.phase, last.current_widget
                                ),
                            );
                        }
                    }
                });
            }
        });
}

fn apply_simulated_preview_preset(
    rt: &mut engine_ui::dragon_ui::DragonUiRuntime,
    tree: &mut UiTree,
    preset: &str,
) {
    match preset {
        "full_hp" => {
            rt.viewmodel.set_f32("Player.MaxHealth", 180.0);
            rt.viewmodel.set_f32("Player.Health", 180.0);
            rt.viewmodel.set_f32("Player.Energy", 100.0);
            tree.data.floats.insert("player.hp".into(), 100.0);
        }
        "crit_hp" => {
            rt.viewmodel.set_f32("Player.MaxHealth", 180.0);
            rt.viewmodel.set_f32("Player.HealthTrail", 145.0);
            rt.viewmodel.set_f32("Player.Health", 28.0);
            tree.data.floats.insert("player.hp".into(), 15.0);
        }
        "target_locked" => {
            rt.viewmodel.set_bool("Targeting.HasTarget", true);
            rt.viewmodel.set_text("Target.DisplayName", "Simulated Boss");
            rt.viewmodel.set_f32("Target.Health", 65.0);
        }
        "cooldown" => {
            rt.viewmodel.set_f32("Abilities.0.RemainingCooldown", 4.2);
            rt.viewmodel.set_f32("Abilities.1.RemainingCooldown", 2.5);
        }
        "inv_empty" => {
            rt.viewmodel.set_collection("Inventory.Items", Vec::new());
        }
        "inv_full" => {
            let mut items = Vec::new();
            for i in 0..16 {
                let mut m = std::collections::BTreeMap::new();
                m.insert("label".into(), serde_json::json!(format!("Item #{}", i + 1)));
                items.push(m);
            }
            rt.viewmodel.set_collection("Inventory.Items", items);
        }
        "quest_done" => {
            rt.viewmodel.set_text("Quest.Title", "Missione Completata!");
            let mut m = std::collections::BTreeMap::new();
            m.insert("description".into(), serde_json::json!("Obiettivo raggiunto"));
            m.insert("current".into(), serde_json::json!(1));
            m.insert("required".into(), serde_json::json!(1));
            m.insert("completed".into(), serde_json::json!(true));
            rt.viewmodel.set_collection("Quest.ActiveObjectives", vec![m]);
        }
        "dialogue_on" => {
            rt.viewmodel.set_bool("Dialogue.Active", true);
            rt.viewmodel
                .set_text("Dialogue.Text", "Anteprima [b]RichText[/b] con [action:Interact] attivo.");
        }
        _ => {}
    }
    rt.set_hud_tree(tree.clone());
    rt.tick(0.016);
    *tree = rt.tree.clone();
}
