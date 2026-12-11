//! Simple Mode (115+ Preset Library, AI Prompt Authoring, Semantic Sliders, A/B Variant Compare)
//! + Advanced Mode (9-Stage Visual Effect Graph, SPIR-V Compiler, Curve/Blackbody Visualizer,
//! Integrated VFX Profiler, 8 Diagnostic Views & Automated Optimization Advisor) (`§4`, `§5`, `§18`, `§22`).

use crate::{theme, EditorApp};
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2 as EguiVec2};
use engine_render::niagara::budget::VfxDiagnosticView;
use engine_render::niagara::graph::{
    VfxCompilerCache, VfxEdge, VfxGraphStage, VfxNode, VfxNodeKind, VfxPortType,
};
use engine_render::niagara::soa_sim::{blackbody_temperature_rgb, EmissionShape, FloatCurve};
use engine_render::niagara::{
    generate_vfx_from_prompt, optimize_vfx_gpu_cost, ScalabilityTier, VfxCostRating,
    VfxPresetCategory,
};
use glam::Vec3;

/// Draws the **Simple Mode** (`§5`) 3-column beginner-friendly interface:
/// - Left: 8-Category Filterable 115+ Preset Library with thumbnails & cost badges
/// - Center: Live 3D Preview + AI Prompt Bar + A/B Variant Comparison + Environment Controls
/// - Right: 12 Intuitive Semantic Controls (`SimpleModeControls`) mutating the canonical `NiagaraSystemAsset`.
pub(super) fn draw_simple_mode_body(ui: &mut egui::Ui, app: &mut EditorApp) {
    let avail = ui.available_size();
    let left_w = (avail.x * 0.30).clamp(260.0, 390.0);
    let right_w = (avail.x * 0.30).clamp(270.0, 390.0);
    let center_w = (avail.x - left_w - right_w - 24.0).max(280.0);
    let total_h = (avail.y - 6.0).max(340.0);

    ui.horizontal_top(|ui| {
        // 1. LEFT: 8-CATEGORY 115+ PRESET LIBRARY BROWSER
        egui::Frame::none()
            .fill(theme::UE5_BG_DARKEST)
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ui.set_min_width(left_w - 16.0);
                ui.set_max_width(left_w - 16.0);
                ui.set_min_height(total_h - 16.0);

                ui.strong(format!(
                    "📚 Libreria Preset VFX ({} Effetti)",
                    app.niagara.vfx.preset_catalog.len()
                ));
                ui.add_sized(
                    [left_w - 20.0, 22.0],
                    egui::TextEdit::singleline(&mut app.niagara_ui.preset_search)
                        .hint_text("🔎 Cerca fuoco, fulmine, aura, kame, fumo..."),
                );

                // Category filter chips
                ui.horizontal_wrapped(|ui| {
                    let all_sel = app.niagara_ui.selected_category.is_none();
                    if ui.selectable_label(all_sel, "Tutti").clicked() {
                        app.niagara_ui.selected_category = None;
                    }
                    for cat in VfxPresetCategory::ALL {
                        let is_sel = app.niagara_ui.selected_category == Some(cat);
                        if ui.selectable_label(is_sel, cat.label()).clicked() {
                            app.niagara_ui.selected_category = Some(cat);
                        }
                    }
                });
                ui.separator();

                let q = app.niagara_ui.preset_search.trim().to_lowercase();
                let cat_filter = app.niagara_ui.selected_category;
                let descriptors: Vec<_> = app
                    .niagara
                    .vfx
                    .preset_catalog
                    .values()
                    .filter(|d| {
                        (cat_filter.is_none() || cat_filter == Some(d.category))
                            && (q.is_empty()
                                || d.id.to_lowercase().contains(&q)
                                || d.display_name.to_lowercase().contains(&q)
                                || d.description.to_lowercase().contains(&q))
                    })
                    .cloned()
                    .collect();

                let mut picked_id: Option<String> = None;
                let mut spawn_id: Option<String> = None;

                egui::ScrollArea::vertical()
                    .id_salt("vfx_simple_preset_scroll")
                    .max_height((total_h - 125.0).max(180.0))
                    .show(ui, |ui| {
                        for desc in &descriptors {
                            let is_active = app.active_niagara_system == desc.id;
                            let cost_col = match desc.cost {
                                VfxCostRating::Featherweight => Color32::from_rgb(80, 210, 120),
                                VfxCostRating::Balanced => Color32::from_rgb(130, 205, 245),
                                VfxCostRating::HeroCinematic => Color32::from_rgb(245, 165, 65),
                            };
                            egui::Frame::none()
                                .fill(if is_active {
                                    Color32::from_rgb(38, 56, 82)
                                } else {
                                    Color32::from_rgb(27, 29, 35)
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if is_active {
                                        theme::UE5_ACCENT
                                    } else {
                                        Color32::from_gray(48)
                                    },
                                ))
                                .rounding(Rounding::same(4.0))
                                .inner_margin(egui::Margin::same(6.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        // Mini procedural category thumbnail
                                        let (thumb_r, _) = ui.allocate_exact_size(
                                            EguiVec2::new(26.0, 26.0),
                                            Sense::hover(),
                                        );
                                        let tp = ui.painter_at(thumb_r);
                                        tp.rect_filled(
                                            thumb_r,
                                            Rounding::same(3.0),
                                            Color32::from_rgb(14, 15, 19),
                                        );
                                        let cat_c = category_accent(desc.category);
                                        tp.circle_filled(thumb_r.center(), 8.0, cat_c);
                                        tp.circle_filled(
                                            thumb_r.center(),
                                            3.5,
                                            Color32::WHITE,
                                        );

                                        ui.vertical(|ui| {
                                            if ui
                                                .selectable_label(is_active, &desc.display_name)
                                                .clicked()
                                            {
                                                picked_id = Some(desc.id.clone());
                                            }
                                            ui.horizontal(|ui| {
                                                ui.small(desc.category.label());
                                                ui.colored_label(
                                                    cost_col,
                                                    egui::RichText::new(format!("{:?}", desc.cost))
                                                        .size(9.5),
                                                );
                                            });
                                        });

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button("▶ 3D")
                                                    .on_hover_text("Spawna subito nella scena 3D")
                                                    .clicked()
                                                {
                                                    spawn_id = Some(desc.id.clone());
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(3.0);
                        }
                    });

                if let Some(pid) = picked_id {
                    app.push_vfx_undo_snapshot();
                    app.active_niagara_system = pid;
                    app.sync_simple_controls_from_active();
                }
                if let Some(sid) = spawn_id {
                    app.active_niagara_system = sid.clone();
                    app.sync_simple_controls_from_active();
                    let pos = app.camera.target + Vec3::new(0.0, 0.4, 0.0);
                    let actor_name = format!("{}_{}", sid, app.niagara.vfx.instances.len() + 1);
                    app.spawn_niagara_actor(actor_name, pos, Some(&sid));
                }
            });

        ui.add_space(8.0);

        // 2. CENTER: LIVE PREVIEW + AI PROMPT AUTHORING + A/B VARIANT COMPARE + ENVIRONMENT
        ui.vertical(|ui| {
            ui.set_min_width(center_w);
            ui.set_max_width(center_w);

            let preview_h = (total_h * 0.48).clamp(180.0, 320.0);
            super::overview::draw_preview_viewport(ui, app, center_w, preview_h);
            ui.add_space(6.0);

            // AI Natural-Language VFX Generator (§18)
            egui::Frame::none()
                .fill(Color32::from_rgb(24, 27, 34))
                .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.strong("🤖 AI VFX Authoring (Linguaggio Naturale -> Sistema Editabile)");
                    ui.add_sized(
                        [center_w - 18.0, 22.0],
                        egui::TextEdit::singleline(&mut app.niagara_ui.ai_prompt).hint_text(
                            "Es: fuoco blu alto 3 metri con scintille e vento / aura dorata con scariche elettriche",
                        ),
                    );
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new("✨ Genera VFX da Prompt").fill(theme::UE5_ACCENT))
                            .clicked()
                        {
                            let bundle = generate_vfx_from_prompt(&app.niagara_ui.ai_prompt);
                            let name = bundle.system.name.clone();
                            app.niagara.vfx.library.insert(name.clone(), bundle.system);
                            app.niagara_ui.active_graph = bundle.graph;
                            app.niagara_ui.simple_controls = bundle.simple_controls;
                            app.active_niagara_system = name.clone();
                            let pos = app.camera.target + Vec3::new(0.0, 0.4, 0.0);
                            app.spawn_niagara_actor(format!("{}_Live", name), pos, Some(&name));
                            app.show_toast(format!("🤖 {}", bundle.summary));
                        }
                        if ui
                            .button("⚡ Ottimizza Costo GPU (-35%)")
                            .on_hover_text(
                                "Riduce spawn/burst compensando l'area ottica sqrt e consolida luci ridondanti",
                            )
                            .clicked()
                        {
                            app.push_vfx_undo_snapshot();
                            if let Some(sys) = app
                                .niagara
                                .vfx
                                .library
                                .get_mut(&app.active_niagara_system)
                            {
                                let rep = optimize_vfx_gpu_cost(sys, 0.35);
                                app.show_toast(format!(
                                    "⚡ Ottimizzato '{}': particelle {} -> {}, luci {} -> {}",
                                    rep.system_name,
                                    rep.particles_before,
                                    rep.particles_after,
                                    rep.dynamic_lights_before,
                                    rep.dynamic_lights_after
                                ));
                            }
                        }
                    });
                });

            ui.add_space(6.0);

            // A/B Variant Comparison + Live Environmental Wind/Rain Reactivity (§5, §7)
            egui::Frame::none()
                .fill(Color32::from_rgb(22, 24, 29))
                .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("🔀 Confronto Varianti A / B:");
                        if ui.small_button("📌 Salva Variante A").clicked() {
                            if let Some(cur) =
                                app.niagara.vfx.library.get(&app.active_niagara_system).cloned()
                            {
                                app.niagara_ui.variant_a_snapshot = Some(cur);
                                app.show_toast("📌 Salvata Variante A di riferimento!");
                            }
                        }
                        let has_a = app.niagara_ui.variant_a_snapshot.is_some();
                        if ui
                            .add_enabled(has_a, egui::Button::new("⇄ Scambia A ↔ B"))
                            .clicked()
                        {
                            if let Some(snap_a) = app.niagara_ui.variant_a_snapshot.take() {
                                if let Some(cur) =
                                    app.niagara.vfx.library.get_mut(&app.active_niagara_system)
                                {
                                    let prev = cur.clone();
                                    *cur = snap_a;
                                    app.niagara_ui.variant_a_snapshot = Some(prev);
                                }
                            }
                        }
                        if ui
                            .small_button("🎬 Test Sequenza Multifase")
                            .on_hover_text("Avvia COMP_CinematicEnergyBlast (8 fasi sincronizzate)")
                            .clicked()
                        {
                            let pos = app.camera.target + Vec3::new(0.0, 1.1, 0.0);
                            let _ = app.niagara.vfx.spawn_composition(
                                "COMP_CinematicEnergyBlast",
                                pos,
                                1.15,
                            );
                            app.show_toast("🎬 Avviata Composizione Multifase (8 stadi + audio + shake)!");
                        }
                    });
                    ui.separator();
                    ui.strong("🌬 Ambiente Globale (Vento, Pioggia & Accessibilità)");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Slider::new(
                                &mut app.niagara.vfx.environment.wind_velocity.x,
                                -8.0..=8.0,
                            )
                            .text("Vento X (m/s)"),
                        );
                        ui.add(
                            egui::Slider::new(
                                &mut app.niagara.vfx.environment.rain_intensity_01,
                                0.0..=1.0,
                            )
                            .text("Pioggia"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut app.niagara.vfx.accessibility.photosensitivity_safe_mode,
                            "Filtro Fotosensibilità Flash",
                        );
                        ui.add(
                            egui::Slider::new(
                                &mut app.niagara.vfx.accessibility.screen_shake_scale,
                                0.0..=1.5,
                            )
                            .text("Shake"),
                        );
                    });
                });
        });

        ui.add_space(8.0);

        // 3. RIGHT: 12 SEMANTIC CONTROLS (`SimpleModeControls`, §5)
        egui::Frame::none()
            .fill(theme::UE5_BG_DARKEST)
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ui.set_min_width(right_w - 16.0);
                ui.set_max_width(right_w - 16.0);
                ui.set_min_height(total_h - 16.0);

                ui.strong(format!("🎛 Controlli Rapidi — {}", app.active_niagara_system));
                ui.small("Modifica direttamente lo stesso asset della Modalità Avanzata.");
                ui.separator();

                let mut changed = false;
                egui::ScrollArea::vertical()
                    .id_salt("simple_controls_scroll")
                    .max_height((total_h - 72.0).max(200.0))
                    .show(ui, |ui| {
                        let c = &mut app.niagara_ui.simple_controls;
                        changed |= ui
                            .add(egui::Slider::new(&mut c.size, 0.2..=4.0).text("1. Dimensione"))
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut c.intensity, 0.1..=5.0)
                                    .text("2. Intensità Emissiva"),
                            )
                            .changed();
                        ui.horizontal(|ui| {
                            ui.label("3. Colore:");
                            changed |= ui.color_edit_button_rgba_unmultiplied(&mut c.color).changed();
                        });
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut c.temperature_kelvin, 800.0..=11000.0)
                                    .text("4. Temperatura (K)"),
                            )
                            .changed();
                        // Live Planck Blackbody color swatch preview!
                        let bb = blackbody_temperature_rgb(c.temperature_kelvin);
                        let (sw_r, _) =
                            ui.allocate_exact_size(EguiVec2::new(right_w - 28.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(
                            sw_r,
                            Rounding::same(3.0),
                            Color32::from_rgb(
                                (bb[0].clamp(0.0, 1.0) * 255.0) as u8,
                                (bb[1].clamp(0.0, 1.0) * 255.0) as u8,
                                (bb[2].clamp(0.0, 1.0) * 255.0) as u8,
                            ),
                        );

                        changed |= ui
                            .add(
                                egui::Slider::new(&mut c.smoke_amount, 0.0..=3.0)
                                    .text("5. Quantità Fumo"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut c.spark_amount, 0.0..=3.0)
                                    .text("6. Scintille & Tizzoni"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut c.turbulence, 0.0..=4.0)
                                    .text("7. Turbolenza Curl"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut c.wind_direction.x, -5.0..=5.0)
                                    .text("8. Vento Locale X"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut c.duration_s, 0.15..=15.0)
                                    .text("9. Durata (s)"),
                            )
                            .changed();
                        ui.horizontal(|ui| {
                            ui.label("10. Qualità:");
                            for tier in [
                                ScalabilityTier::Minimal,
                                ScalabilityTier::Low,
                                ScalabilityTier::Medium,
                                ScalabilityTier::High,
                                ScalabilityTier::Ultra,
                            ] {
                                if ui
                                    .selectable_value(&mut c.quality, tier, format!("{:?}", tier))
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                        changed |= ui
                            .checkbox(&mut c.dynamic_lighting, "11. Luce Dinamica PBR/GI")
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut c.propagation_factor, 0.0..=1.0)
                                    .text("12. Propagazione Fuoco"),
                            )
                            .changed();
                    });

                if changed {
                    if let Some(base) = app.niagara_ui.clean_preset_base.clone() {
                        let mut updated = base;
                        app.niagara_ui.simple_controls.apply_to_system(&mut updated);
                        app.niagara
                            .vfx
                            .library
                            .insert(app.active_niagara_system.clone(), updated);
                    } else if let Some(sys) =
                        app.niagara.vfx.library.get_mut(&app.active_niagara_system)
                    {
                        app.niagara_ui.simple_controls.apply_to_system(sys);
                    }
                }
            });
    });
}

/// Draws the **9-Stage Visual Effect Graph Canvas** (`§4`) with stage columns, node search,
/// typed pins & bezier wires, `+ Add Node` palette, and cached WGSL -> Vulkan 1.3 SPIR-V compilation!
pub(super) fn draw_9_stage_vfx_graph(
    ui: &mut egui::Ui,
    app: &mut EditorApp,
    width: f32,
    height: f32,
) {
    ui.horizontal(|ui| {
        ui.strong("🕸 9-Stage Visual Effect Graph");
        ui.add_sized(
            [170.0, 18.0],
            egui::TextEdit::singleline(&mut app.niagara_ui.graph_node_search)
                .hint_text("🔎 Filtra nodi..."),
        );
        egui::ComboBox::from_id_salt("vfx_add_node_combo")
            .selected_text("+ Aggiungi Nodo")
            .show_ui(ui, |ui| {
                let templates: [(&str, VfxNodeKind, VfxPortType); 12] = [
                    (
                        "Spawn Continuous (Rate)",
                        VfxNodeKind::SpawnContinuous { rate: 65.0 },
                        VfxPortType::Float,
                    ),
                    (
                        "Spawn Burst",
                        VfxNodeKind::SpawnBurst { count: 48 },
                        VfxPortType::Float,
                    ),
                    (
                        "Sphere Shape",
                        VfxNodeKind::SpawnShape(EmissionShape::Sphere {
                            radius: 0.6,
                            surface_only: false,
                        }),
                        VfxPortType::Vec3,
                    ),
                    (
                        "Torus Shape",
                        VfxNodeKind::SpawnShape(EmissionShape::Torus {
                            major_radius: 1.0,
                            minor_radius: 0.2,
                        }),
                        VfxPortType::Vec3,
                    ),
                    (
                        "Curl Noise Turbulence",
                        VfxNodeKind::ProceduralNoise {
                            frequency: 1.6,
                            strength: 2.4,
                            octaves: 3,
                            curl: true,
                        },
                        VfxPortType::Vec3,
                    ),
                    (
                        "Thermal Buoyancy (Fire)",
                        VfxNodeKind::ThermalBuoyancy {
                            ambient_kelvin: 295.0,
                            buoyancy_coeff: 2.2,
                            cooling_rate: 280.0,
                        },
                        VfxPortType::Vec3,
                    ),
                    (
                        "Vortex Force",
                        VfxNodeKind::Vortex {
                            strength: 4.5,
                            pull: 1.2,
                        },
                        VfxPortType::Vec3,
                    ),
                    (
                        "Wind Sensor",
                        VfxNodeKind::WindForce {
                            velocity: [2.0, 0.1, 0.4],
                            drag: 0.8,
                        },
                        VfxPortType::Vec3,
                    ),
                    (
                        "SDF Sphere Collision",
                        VfxNodeKind::SdfSphereCollision {
                            center: [0.0, 0.5, 0.0],
                            radius: 0.8,
                            restitution: 0.55,
                        },
                        VfxPortType::Vec3,
                    ),
                    (
                        "Trigger Sub-Emitter",
                        VfxNodeKind::TriggerSubEmitter {
                            emitter_name: "Sparks".into(),
                            max_depth: 2,
                        },
                        VfxPortType::Event,
                    ),
                    (
                        "Dynamic Point Light",
                        VfxNodeKind::DynamicLight {
                            color: [1.0, 0.55, 0.15],
                            intensity: 3.2,
                            radius: 6.0,
                        },
                        VfxPortType::Color,
                    ),
                    (
                        "Screen Distortion",
                        VfxNodeKind::ScreenDistortion {
                            refraction_strength: 0.08,
                        },
                        VfxPortType::Float,
                    ),
                ];
                for (label, kind, ptype) in templates {
                    if ui.button(label).clicked() {
                        let next_id = app
                            .niagara_ui
                            .active_graph
                            .nodes
                            .iter()
                            .map(|n| n.id)
                            .max()
                            .unwrap_or(0)
                            + 1;
                        let prev_last = app
                            .niagara_ui
                            .active_graph
                            .nodes
                            .iter()
                            .rev()
                            .find(|n| !n.kind.is_sink())
                            .map(|n| n.id);
                        app.niagara_ui
                            .active_graph
                            .nodes
                            .push(VfxNode::new(next_id, label, kind, ptype));
                        if let Some(pid) = prev_last {
                            app.niagara_ui.active_graph.edges.push(VfxEdge {
                                from_node: pid,
                                to_node: next_id,
                                port_type: VfxPortType::Vec3,
                            });
                        }
                    }
                }
            });

        if ui
            .add(egui::Button::new("⚡ Compile SPIR-V").fill(theme::UE5_PLAY_GREEN))
            .clicked()
        {
            match VfxCompilerCache::global().compile_shader_cached(&app.niagara_ui.active_graph) {
                Ok(res) => {
                    app.niagara_ui.last_compile_status = format!(
                        "✓ SPIR-V OK ({} words · live={} · DCE={} · folded={} · cache_hit={})",
                        res.spirv_words.len(),
                        res.live_node_count,
                        res.dead_nodes_eliminated,
                        res.constants_folded,
                        res.cache_hit
                    );
                    app.show_toast(app.niagara_ui.last_compile_status.clone());
                }
                Err(e) => {
                    app.niagara_ui.last_compile_status = format!("✗ Graph Error: {}", e);
                    app.show_toast(app.niagara_ui.last_compile_status.clone());
                }
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(&app.niagara_ui.last_compile_status);
        });
    });

    let (canvas_rect, resp) = ui.allocate_exact_size(
        EguiVec2::new(width, (height - 26.0).max(180.0)),
        Sense::click_and_drag(),
    );
    if resp.dragged() {
        app.niagara_ui.graph_pan += resp.drag_delta();
    }
    let p = ui.painter_at(canvas_rect);
    p.rect_filled(
        canvas_rect,
        Rounding::same(4.0),
        Color32::from_rgb(18, 20, 25),
    );

    // Draw 9 Stage swimlanes horizontally so every stage of §4 is visually organized!
    let col_w = 175.0;
    let pan = app.niagara_ui.graph_pan;
    let q = app.niagara_ui.graph_node_search.trim().to_lowercase();
    let mut node_centers = std::collections::HashMap::new();

    for (si, stage) in VfxGraphStage::ALL.iter().enumerate() {
        let sx = canvas_rect.left() + 14.0 + pan.x + si as f32 * (col_w + 14.0);
        let lane = Rect::from_min_size(
            Pos2::new(sx, canvas_rect.top() + 10.0 + pan.y),
            EguiVec2::new(col_w, (canvas_rect.height() - 24.0).max(160.0)),
        );
        if canvas_rect.intersects(lane) {
            p.rect_filled(
                lane,
                Rounding::same(5.0),
                Color32::from_rgba_unmultiplied(30, 34, 44, 150),
            );
            p.text(
                Pos2::new(lane.left() + 8.0, lane.top() + 13.0),
                Align2::LEFT_CENTER,
                stage.label(),
                FontId::proportional(11.0),
                Color32::from_rgb(135, 195, 250),
            );
        }

        let stage_nodes: Vec<_> = app
            .niagara_ui
            .active_graph
            .nodes
            .iter()
            .filter(|n| n.kind.default_stage() == *stage)
            .collect();
        for (ni, node) in stage_nodes.iter().enumerate() {
            let matches_q = q.is_empty() || node.label.to_lowercase().contains(&q);
            let nr = Rect::from_min_size(
                Pos2::new(sx + 8.0, lane.top() + 30.0 + ni as f32 * 56.0),
                EguiVec2::new(col_w - 16.0, 46.0),
            );
            node_centers.insert(node.id, (nr.left_center(), nr.right_center()));
            if !canvas_rect.intersects(nr) {
                continue;
            }
            let pin_c = port_color(node.output_type);
            p.rect_filled(
                nr,
                Rounding::same(4.0),
                if matches_q {
                    Color32::from_rgb(38, 42, 52)
                } else {
                    Color32::from_rgb(25, 27, 32)
                },
            );
            let hdr = Rect::from_min_size(nr.min, EguiVec2::new(nr.width(), 17.0));
            p.rect_filled(
                hdr,
                Rounding {
                    nw: 4.0,
                    ne: 4.0,
                    sw: 0.0,
                    se: 0.0,
                },
                pin_c.gamma_multiply(0.55),
            );
            p.text(
                hdr.left_center() + EguiVec2::new(6.0, 0.0),
                Align2::LEFT_CENTER,
                &node.label,
                FontId::proportional(10.5),
                Color32::WHITE,
            );
            p.text(
                Pos2::new(nr.left() + 6.0, nr.bottom() - 12.0),
                Align2::LEFT_CENTER,
                format!("#{} -> {:?}", node.id, node.output_type),
                FontId::proportional(9.5),
                Color32::from_gray(175),
            );
            p.circle_filled(nr.left_center(), 3.8, Color32::from_gray(190));
            p.circle_filled(nr.right_center(), 4.2, pin_c);
            p.rect_stroke(nr, Rounding::same(4.0), Stroke::new(1.0_f32, pin_c));
        }
    }

    // Draw typed wires connecting stages!
    for edge in &app.niagara_ui.active_graph.edges {
        if let (Some(&(_, out_pt)), Some(&(in_pt, _))) = (
            node_centers.get(&edge.from_node),
            node_centers.get(&edge.to_node),
        ) {
            p.line_segment(
                [out_pt, in_pt],
                Stroke::new(2.0_f32, port_color(edge.port_type)),
            );
        }
    }
    p.rect_stroke(
        canvas_rect,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, theme::UE5_BORDER),
    );
}

/// Draws the **Integrated VFX Profiler, 8 Diagnostic Views, Curve/Thermal Visualizer & Automated Optimization Advisor** (`§22`, `§26`).
pub(super) fn draw_vfx_profiler_and_diagnostics(
    ui: &mut egui::Ui,
    app: &mut EditorApp,
    height: f32,
) {
    let snap = app.niagara.vfx.budget.telemetry.clone();
    let advices = app.niagara.vfx.budget.analyze_inefficiencies();

    egui::ScrollArea::vertical()
        .id_salt("vfx_profiler_scroll")
        .max_height((height - 12.0).max(95.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    Color32::from_rgb(95, 220, 135),
                    format!(
                        "Particelle: {} / {}  ·  Emitters: {}  ·  CPU Sim: {:.3} ms  ·  GPU Render Est: {:.3} ms",
                        snap.active_particles,
                        app.niagara.vfx.budget.max_particles,
                        snap.active_emitters,
                        snap.cpu_sim_ms,
                        snap.gpu_render_ms
                    ),
                );
                ui.separator();
                ui.small(format!(
                    "RAM SoA: {} KB  ·  VRAM GPU: {} KB  ·  Draw Calls VFX: {} (Alpha+Additive)  ·  Overdraw: {:.2}x  ·  Luci Dinamiche: {}  ·  Shader Cache Hits/Miss: {}/{}",
                    snap.ram_bytes / 1024,
                    snap.vram_bytes / 1024,
                    snap.draw_calls.max(2),
                    snap.overdraw_factor,
                    snap.dynamic_lights_active,
                    snap.shader_cache_hits,
                    snap.shader_cache_misses
                ));
            });

            ui.horizontal_wrapped(|ui| {
                ui.small("🔬 Vista Diagnostica:");
                for mode in VfxDiagnosticView::ALL {
                    ui.selectable_value(
                        &mut app.niagara.vfx.budget.diagnostic_view,
                        mode,
                        mode.label(),
                    );
                }
                ui.separator();
                ui.small("⚡ Stress Test Rapido:");
                for (lbl, cnt) in [
                    ("1k", 1_000usize),
                    ("10k", 10_000),
                    ("100k", 100_000),
                    ("500k", 500_000),
                    ("1M", 1_000_000),
                ] {
                    if ui.small_button(lbl).clicked() {
                        app.spawn_vfx_stress_burst(cnt);
                    }
                }
            });

            // Mini Curve LUT64 + Blackbody Thermal Gradient Strip (§4, §7)
            ui.horizontal(|ui| {
                ui.small("📈 Curva Size-Over-Life (LUT64) & Spettro Termico Corpo Nero (800K -> 10000K):");
                let (strip_r, _) = ui.allocate_exact_size(EguiVec2::new(220.0, 12.0), Sense::hover());
                let sp = ui.painter_at(strip_r);
                let cols = 32;
                let cw = strip_r.width() / cols as f32;
                for i in 0..cols {
                    let k = 800.0 + (i as f32 / (cols - 1) as f32) * 9200.0;
                    let rgb = blackbody_temperature_rgb(k);
                    let r_seg = Rect::from_min_size(
                        Pos2::new(strip_r.left() + i as f32 * cw, strip_r.top()),
                        EguiVec2::new(cw + 0.5, strip_r.height()),
                    );
                    sp.rect_filled(
                        r_seg,
                        Rounding::ZERO,
                        Color32::from_rgb(
                            (rgb[0].clamp(0.0, 1.0) * 255.0) as u8,
                            (rgb[1].clamp(0.0, 1.0) * 255.0) as u8,
                            (rgb[2].clamp(0.0, 1.0) * 255.0) as u8,
                        ),
                    );
                }
                let curve = FloatCurve {
                    keys: vec![(0.0, 0.25), (0.25, 1.0), (1.0, 0.05)],
                };
                let lut = curve.bake_lut64();
                let (crv_r, _) = ui.allocate_exact_size(EguiVec2::new(110.0, 14.0), Sense::hover());
                let cp = ui.painter_at(crv_r);
                cp.rect_filled(crv_r, Rounding::same(2.0), Color32::from_rgb(16, 18, 22));
                for i in 0..63 {
                    let x0 = crv_r.left() + (i as f32 / 63.0) * crv_r.width();
                    let x1 = crv_r.left() + ((i + 1) as f32 / 63.0) * crv_r.width();
                    let y0 = crv_r.bottom() - lut[i] * (crv_r.height() - 2.0);
                    let y1 = crv_r.bottom() - lut[i + 1] * (crv_r.height() - 2.0);
                    cp.line_segment(
                        [Pos2::new(x0, y0), Pos2::new(x1, y1)],
                        Stroke::new(1.5_f32, Color32::from_rgb(95, 205, 255)),
                    );
                }
            });

            if advices.is_empty() {
                ui.colored_label(
                    Color32::from_rgb(90, 210, 130),
                    "✓ Optimization Advisor: Nessuna inefficienza rilevata (budget, overdraw, luci e culling ottimali).",
                );
            } else {
                for adv in advices {
                    ui.colored_label(
                        Color32::from_rgb(245, 185, 75),
                        format!(
                            "⚠ [{}] {}: {} -> {} (~{:.0}% GPU save)",
                            adv.severity, adv.system_name, adv.issue, adv.suggestion, adv.estimated_gpu_saving_pct
                        ),
                    );
                }
            }
        });
}

fn port_color(pt: VfxPortType) -> Color32 {
    match pt {
        VfxPortType::Float => Color32::from_rgb(95, 205, 115),
        VfxPortType::Vec3 => Color32::from_rgb(235, 185, 65),
        VfxPortType::Color => Color32::from_rgb(195, 115, 245),
        VfxPortType::Bool => Color32::from_rgb(225, 75, 75),
        VfxPortType::Event => Color32::from_rgb(75, 185, 250),
    }
}

fn category_accent(cat: VfxPresetCategory) -> Color32 {
    match cat {
        VfxPresetCategory::FireCombustion => Color32::from_rgb(250, 110, 35),
        VfxPresetCategory::WaterLiquids => Color32::from_rgb(55, 165, 245),
        VfxPresetCategory::Electricity => Color32::from_rgb(115, 215, 255),
        VfxPresetCategory::SmokeAtmosphere => Color32::from_rgb(155, 162, 175),
        VfxPresetCategory::ImpactsDestruction => Color32::from_rgb(245, 175, 65),
        VfxPresetCategory::AnimeEnergy => Color32::from_rgb(215, 85, 255),
        VfxPresetCategory::Environmental => Color32::from_rgb(95, 215, 135),
        VfxPresetCategory::GameplayFeedback => Color32::from_rgb(250, 215, 75),
    }
}
