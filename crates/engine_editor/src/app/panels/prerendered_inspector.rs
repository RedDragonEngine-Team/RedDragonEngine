//! Dedicated UE5 Details Inspector for `BP_PreRenderedLevelManager` and `BP_PreRenderedCameraZone`
//! (`prerendered_inspector.rs`):
//! - Interactive 2D Top-Down Zone & Camera Frustum Map (click any zone to preview!)
//! - 1-click `⚡ Preload All Plates in VRAM` (zero-stutter 0ms camera cuts)
//! - Live Zone Diagnostics (`validate_zones`: missing plates, inverted AABBs, priority overlaps)
//! - Full per-zone editor: Transition modes, SoftTrack/Rail camera modes, Foreground Occlusion Layers,
//!   Dynamic Shadow Lights (with flicker & RGB color), Ambient Tint, Hysteresis & Zone Duplication.

use crate::app::editor_tabs::EditorTab;
use crate::{theme, ue5_panels};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use engine_gameplay::camera::Camera;
use engine_render::vulkan_renderer::VulkanRenderer;
use glam::Vec3;
use plugin_prerendered_bg::{
    CameraCutTransition, CameraPanMode, DynamicShadowLight, ForegroundMaskLayer,
    PreRenderedCameraZone,
};
use std::path::{Path, PathBuf};

fn resolve_plate_path(ws: &Path, raw: &str) -> PathBuf {
    let p = Path::new(raw);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        ws.join(p)
    }
}

/// Disjoint mutable context passed to `draw_prerendered_details_section` so it can run safely
/// while `World` is write-locked by the Details panel (zero RwLock deadlock!).
pub(crate) struct PreRenderedInspectorCtx<'a> {
    pub plugin: &'a mut plugin_prerendered_bg::PreRenderedBgPlugin,
    pub camera: &'a mut Camera,
    pub renderer: &'a mut Option<VulkanRenderer>,
    pub status_toast: &'a mut Option<(String, std::time::Instant)>,
    pub active_blueprint_name: &'a mut String,
    pub open_tabs: &'a mut Vec<EditorTab>,
    pub active_tab: &'a mut EditorTab,
    pub level_name: &'a str,
}

impl<'a> PreRenderedInspectorCtx<'a> {
    /// Activates a `PreRenderedCameraZone` in the Editor Viewport & Vulkan renderer,
    /// and optionally preloads adjacent zones into VRAM for zero-stutter switching.
    pub fn apply_zone_preview(&mut self, zone: &PreRenderedCameraZone) {
        self.plugin.enabled = true;
        self.plugin.active_zone_id = Some(zone.id.clone());
        self.camera.position = zone.camera_pos;
        self.camera.target = zone.camera_target;
        self.camera.fov_degrees = zone.fov_degrees;
        let ws = crate::packager::resolve_workspace_root();
        if let Some(r) = self.renderer.as_mut() {
            r.prerendered_mode = true;
            if self.plugin.preload_adjacent_plates {
                for (adj_c, adj_d) in self.plugin.adjacent_preload_plates(&zone.id) {
                    let cp = resolve_plate_path(&ws, &adj_c);
                    let dp = adj_d.as_deref().map(|d| resolve_plate_path(&ws, d));
                    let _ = r.load_prerendered_plate(&cp, dp.as_deref());
                }
            }
            let plate = resolve_plate_path(&ws, &zone.background_plate_path);
            let depth = zone
                .depth_mask_path
                .as_deref()
                .map(|d| resolve_plate_path(&ws, d));
            let _ = r.load_prerendered_plate(&plate, depth.as_deref());
        }
        *self.status_toast = Some((
            format!("👁 Inquadratura attiva: {}", zone.display_title),
            std::time::Instant::now(),
        ));
    }

    /// Preloads every zone's 2D plate and depth mask into Vulkan VRAM cache for 0ms camera cuts.
    pub fn preload_all_plates_vram(&mut self) -> usize {
        let ws = crate::packager::resolve_workspace_root();
        let mut loaded = 0usize;
        if let Some(r) = self.renderer.as_mut() {
            for z in &self.plugin.zones {
                let plate = resolve_plate_path(&ws, &z.background_plate_path);
                let depth = z
                    .depth_mask_path
                    .as_deref()
                    .map(|d| resolve_plate_path(&ws, d));
                if r.load_prerendered_plate(&plate, depth.as_deref()).is_ok() {
                    loaded += 1;
                }
            }
            // Restore active zone descriptor set
            if let Some(act) = self.plugin.active_zone().cloned() {
                let plate = resolve_plate_path(&ws, &act.background_plate_path);
                let depth = act
                    .depth_mask_path
                    .as_deref()
                    .map(|d| resolve_plate_path(&ws, d));
                let _ = r.load_prerendered_plate(&plate, depth.as_deref());
            }
        }
        loaded
    }
}

/// Interactive 2D Top-Down Map (X-Z plane) of all Pre-Rendered Camera Zones, Camera Frustums & Lights.
/// Returns the index of a zone if the user clicked on it in the map.
fn draw_2d_zone_map(
    ui: &mut egui::Ui,
    plugin: &plugin_prerendered_bg::PreRenderedBgPlugin,
) -> Option<usize> {
    if plugin.zones.is_empty() {
        return None;
    }
    let w = ui.available_width().clamp(180.0, 320.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 138.0), Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(18, 21, 26));
    p.rect_stroke(
        rect,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, Color32::from_rgb(56, 62, 72)),
    );

    // Compute world XZ bounds
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    let mut min_z = f32::MAX;
    let mut max_z = f32::MIN;
    for z in &plugin.zones {
        min_x = min_x.min(z.trigger_min.x).min(z.camera_pos.x);
        max_x = max_x.max(z.trigger_max.x).max(z.camera_pos.x);
        min_z = min_z.min(z.trigger_min.z).min(z.camera_pos.z);
        max_z = max_z.max(z.trigger_max.z).max(z.camera_pos.z);
    }
    let span_x = (max_x - min_x).max(4.0);
    let span_z = (max_z - min_z).max(4.0);
    let pad = 14.0;
    let inner = Rect::from_min_max(rect.min + Vec2::splat(pad), rect.max - Vec2::splat(pad));
    let to_pt = |wx: f32, wz: f32| -> Pos2 {
        let nx = (wx - min_x) / span_x;
        let nz = (wz - min_z) / span_z;
        Pos2::new(
            inner.left() + nx * inner.width(),
            inner.top() + nz * inner.height(),
        )
    };

    let palette = [
        Color32::from_rgb(76, 168, 224),
        Color32::from_rgb(224, 146, 72),
        Color32::from_rgb(148, 118, 228),
        Color32::from_rgb(86, 202, 142),
    ];

    let mut clicked_idx = None;
    let click_pos = if resp.clicked() {
        resp.interact_pointer_pos()
    } else {
        None
    };

    for (idx, z) in plugin.zones.iter().enumerate() {
        let is_act = plugin.active_zone_id.as_deref() == Some(z.id.as_str());
        let base_col = palette[idx % palette.len()];
        let p0 = to_pt(z.trigger_min.x, z.trigger_min.z);
        let p1 = to_pt(z.trigger_max.x, z.trigger_max.z);
        let zr = Rect::from_two_pos(p0, p1);
        let fill = Color32::from_rgba_unmultiplied(
            base_col.r(),
            base_col.g(),
            base_col.b(),
            if is_act { 85 } else { 35 },
        );
        p.rect_filled(zr, Rounding::same(2.0), fill);
        p.rect_stroke(
            zr,
            Rounding::same(2.0),
            Stroke::new(
                if is_act { 2.0_f32 } else { 1.0_f32 },
                if is_act {
                    Color32::from_rgb(125, 240, 160)
                } else {
                    base_col
                },
            ),
        );
        p.text(
            zr.center(),
            Align2::CENTER_CENTER,
            &z.id,
            FontId::monospace(9.5),
            Color32::WHITE,
        );

        // Camera dot & sightline arrow
        let cp = to_pt(z.camera_pos.x, z.camera_pos.z);
        let tp = to_pt(z.camera_target.x, z.camera_target.z);
        p.line_segment(
            [cp, tp],
            Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(245, 220, 110, 180)),
        );
        p.circle_filled(cp, 3.5, Color32::from_rgb(250, 212, 84));

        // Dynamic lights of active zone
        if is_act {
            for l in &z.dynamic_lights {
                let lp = to_pt(l.position.x, l.position.z);
                p.circle_filled(lp, 3.0, Color32::from_rgb(255, 148, 68));
            }
        }

        if let Some(mp) = click_pos {
            if zr.contains(mp) {
                clicked_idx = Some(idx);
            }
        }
    }

    p.text(
        rect.min + Vec2::new(6.0, 4.0),
        Align2::LEFT_TOP,
        "MAPPA ZONE 2D (X-Z) — Click per anteprima",
        FontId::monospace(8.5),
        Color32::from_gray(170),
    );
    clicked_idx
}

/// Renders the dedicated Pre-Rendered Level Manager / Fixed Camera Zone inspector at the top of Details.
pub(crate) fn draw_prerendered_details_section(
    ui: &mut egui::Ui,
    ent_name: &str,
    ent_class: &str,
    pctx: &mut PreRenderedInspectorCtx<'_>,
) -> Option<engine_core::world::Entity> {
    let mut open_pre_bp: Option<String> = None;
    let mut spawn_ent: Option<engine_core::world::Entity> = None;

    if ent_class == "BP_PreRenderedLevelManager" || ent_name == "BP_PreRenderedLevelManager" {
        egui::CollapsingHeader::new("🎬 Pre-Rendered Level Manager v2.0")
            .default_open(true)
            .show(ui, |ui| {
                if ui
                    .checkbox(
                        &mut pctx.plugin.enabled,
                        "Fondali Pre-Renderizzati Attivi (GC/RE)",
                    )
                    .changed()
                {
                    if let Some(r) = pctx.renderer.as_mut() {
                        r.prerendered_mode = pctx.plugin.enabled;
                    }
                }
                ui.checkbox(
                    &mut pctx.plugin.preload_adjacent_plates,
                    "Auto-Preload Zone Adiacenti in VRAM (0ms)",
                );
                ui.add(
                    egui::Slider::new(&mut pctx.plugin.hysteresis_margin_m, 0.0..=1.2)
                        .text("Hysteresis (m)"),
                )
                .on_hover_text("Margine anti-sfarfallio sui bordi tra due telecamere fisse");

                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(
                            egui::Button::new("⚡ Preload All VRAM")
                                .fill(Color32::from_rgb(56, 118, 188)),
                        )
                        .clicked()
                    {
                        let n = pctx.preload_all_plates_vram();
                        *pctx.status_toast = Some((
                            format!("⚡ Pre-caricati {} fondali in VRAM (cambio camera 0ms)", n),
                            std::time::Instant::now(),
                        ));
                    }
                    if ui.small_button("🏛 Preset Biblioteca 3-Cam").clicked() {
                        pctx.plugin.zones =
                            plugin_prerendered_bg::PreRenderedBgPlugin::victorian_library_zones();
                        if let Some(first) = pctx.plugin.zones.first().cloned() {
                            pctx.apply_zone_preview(&first);
                        }
                    }
                });

                ui.add_space(4.0);
                if let Some(clicked_zi) = draw_2d_zone_map(ui, pctx.plugin) {
                    if let Some(z) = pctx.plugin.zones.get(clicked_zi).cloned() {
                        pctx.apply_zone_preview(&z);
                    }
                }

                // Live Diagnostics Badge
                let ws = crate::packager::resolve_workspace_root();
                let issues = pctx.plugin.validate_zones(&ws);
                if issues.is_empty() {
                    ui.colored_label(
                        Color32::from_rgb(108, 224, 146),
                        format!(
                            "✓ Diagnostica OK ({} zone · {} switch)",
                            pctx.plugin.zones.len(),
                            pctx.plugin.total_switches
                        ),
                    );
                } else {
                    egui::CollapsingHeader::new(
                        RichText::new(format!("⚠ Diagnostica ({} avvisi)", issues.len()))
                            .color(Color32::from_rgb(245, 192, 82)),
                    )
                    .show(ui, |ui| {
                        for d in &issues {
                            ui.small(format!("[{}] {}: {}", d.severity, d.zone_id, d.message));
                        }
                    });
                }

                ui.separator();
                ui.small(format!(
                    "Inquadrature Fisse nel Livello ({}):",
                    pctx.plugin.zones.len()
                ));
                let mut preview_idx: Option<usize> = None;
                let mut dup_idx: Option<usize> = None;
                let mut remove_idx: Option<usize> = None;
                for (zi, z) in pctx.plugin.zones.iter().enumerate() {
                    let is_act = pctx.plugin.active_zone_id.as_deref() == Some(z.id.as_str());
                    ui.horizontal(|ui| {
                        let lbl = if is_act {
                            format!("● {}", z.id)
                        } else {
                            z.id.clone()
                        };
                        ui.label(RichText::new(lbl).small().strong().color(if is_act {
                            Color32::from_rgb(125, 235, 160)
                        } else {
                            Color32::from_rgb(205, 212, 224)
                        }));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("✕").on_hover_text("Rimuovi zona").clicked() {
                                remove_idx = Some(zi);
                            }
                            if ui.small_button("⧉").on_hover_text("Duplica zona").clicked() {
                                dup_idx = Some(zi);
                            }
                            if ui
                                .small_button("👁")
                                .on_hover_text("Anteprima nella Viewport")
                                .clicked()
                            {
                                preview_idx = Some(zi);
                            }
                        });
                    });
                }
                if let Some(zi) = preview_idx {
                    if let Some(z) = pctx.plugin.zones.get(zi).cloned() {
                        pctx.apply_zone_preview(&z);
                    }
                }
                if let Some(zi) = dup_idx {
                    if let Some(new_id) = pctx.plugin.duplicate_zone(zi) {
                        *pctx.status_toast = Some((
                            format!("⧉ Duplicata zona -> '{}'", new_id),
                            std::time::Instant::now(),
                        ));
                    }
                }
                if let Some(zi) = remove_idx {
                    if zi < pctx.plugin.zones.len() {
                        pctx.plugin.zones.remove(zi);
                    }
                }

                ui.add_space(4.0);
                if ui
                    .add(
                        egui::Button::new("+ Nuova Inquadratura (Vista Attuale)")
                            .fill(theme::UE5_ADD_GREEN),
                    )
                    .clicked()
                {
                    let n = pctx.plugin.zones.len() + 1;
                    let zid = format!("cam{:02}_custom", n);
                    let mut nz = PreRenderedCameraZone {
                        id: zid.clone(),
                        room_name: pctx.level_name.to_string(),
                        display_title: format!("Inquadratura Fissa {:02}", n),
                        camera_pos: pctx.camera.position,
                        camera_target: pctx.camera.target,
                        fov_degrees: pctx.camera.fov_degrees,
                        trigger_min: pctx.camera.target - Vec3::new(3.0, 1.0, 3.0),
                        trigger_max: pctx.camera.target + Vec3::new(3.0, 4.0, 3.0),
                        ..Default::default()
                    };
                    if let Some(first) = pctx.plugin.zones.first() {
                        nz.background_plate_path = first.background_plate_path.clone();
                    }
                    let c = nz.center();
                    pctx.plugin.zones.push(nz);
                    spawn_ent = Some(
                        engine_core::world::Entity::new(format!(
                            "BP_PreRenderedCameraZone_{:02}_{}",
                            n, zid
                        ))
                        .with_class("BP_PreRenderedCameraZone")
                        .with_transform(engine_core::world::Transform::from_xyz(c.x, 1.5, c.z))
                        .with_tag("CameraZone"),
                    );
                    *pctx.status_toast = Some((
                        format!("✓ Aggiunta zona telecamera '{}'", zid),
                        std::time::Instant::now(),
                    ));
                }
                if ui.small_button("🧩 Apri Blueprint Graph").clicked() {
                    open_pre_bp = Some("BP_PreRenderedLevelManager".into());
                }
            });
    } else if ent_class == "BP_PreRenderedCameraZone"
        || ent_name.starts_with("BP_PreRenderedCameraZone")
    {
        let zone_idx = pctx
            .plugin
            .zones
            .iter()
            .position(|z| ent_name.ends_with(&z.id))
            .or_else(|| (!pctx.plugin.zones.is_empty()).then_some(0));
        if let Some(zi) = zone_idx {
            egui::CollapsingHeader::new("📷 Camera Fissa, Fondale, Maschere & Luci")
                .default_open(true)
                .show(ui, |ui| {
                    let z = &mut pctx.plugin.zones[zi];
                    ui.horizontal(|ui| {
                        ui.small("Titolo:");
                        ui.text_edit_singleline(&mut z.display_title);
                    });
                    ui.horizontal(|ui| {
                        ui.small("Priorità:");
                        ui.add(egui::DragValue::new(&mut z.priority).range(-100..=100));
                        ui.small("Tint:");
                        ui.color_edit_button_rgb(&mut z.ambient_tint);
                    });
                    ui.horizontal(|ui| {
                        ui.small("Fondale 2D:");
                        ui.add(
                            egui::TextEdit::singleline(&mut z.background_plate_path)
                                .desired_width(130.0),
                        );
                        if ui
                            .small_button("🖼")
                            .on_hover_text("Scegli immagine fondale (.png/.jpg)")
                            .clicked()
                        {
                            if let Some(p) = crate::packager::pick_icon_file_windows() {
                                z.background_plate_path = p;
                            }
                        }
                    });
                    let mut dpath = z.depth_mask_path.clone().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.small("Depth Mask:");
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut dpath)
                                    .desired_width(130.0)
                                    .hint_text("(opzionale)"),
                            )
                            .changed()
                        {
                            z.depth_mask_path = if dpath.trim().is_empty() {
                                None
                            } else {
                                Some(dpath.clone())
                            };
                        }
                        if ui
                            .small_button("🖼")
                            .on_hover_text("Scegli maschera Z-Depth")
                            .clicked()
                        {
                            if let Some(p) = crate::packager::pick_icon_file_windows() {
                                z.depth_mask_path = Some(p);
                            }
                        }
                    });

                    // Transition & Camera Pan Mode selectors
                    ui.horizontal(|ui| {
                        ui.small("Transizione:");
                        egui::ComboBox::from_id_salt(("pr_trans", zi))
                            .width(145.0)
                            .selected_text(z.transition.label())
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(
                                        matches!(z.transition, CameraCutTransition::InstantCut),
                                        "Instant Cut (Classic RE)",
                                    )
                                    .clicked()
                                {
                                    z.transition = CameraCutTransition::InstantCut;
                                }
                                if ui
                                    .selectable_label(
                                        matches!(
                                            z.transition,
                                            CameraCutTransition::FadeBlack { .. }
                                        ),
                                        "Fade Black (0.35s)",
                                    )
                                    .clicked()
                                {
                                    z.transition =
                                        CameraCutTransition::FadeBlack { duration: 0.35 };
                                }
                                if ui
                                    .selectable_label(
                                        matches!(
                                            z.transition,
                                            CameraCutTransition::CrossDissolve { .. }
                                        ),
                                        "Cross Dissolve (0.45s)",
                                    )
                                    .clicked()
                                {
                                    z.transition =
                                        CameraCutTransition::CrossDissolve { duration: 0.45 };
                                }
                                if ui
                                    .selectable_label(
                                        matches!(
                                            z.transition,
                                            CameraCutTransition::DoorTransition { .. }
                                        ),
                                        "Door Transition (1.2s)",
                                    )
                                    .clicked()
                                {
                                    z.transition =
                                        CameraCutTransition::DoorTransition { duration: 1.2 };
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.small("Tracking:");
                        let pan_lbl = match z.pan_mode {
                            CameraPanMode::StaticFixed => "Static Fixed",
                            CameraPanMode::SoftTrackTarget { .. } => "Soft Track Player",
                            CameraPanMode::RailFollow { .. } => "Rail Follow",
                        };
                        egui::ComboBox::from_id_salt(("pr_pan", zi))
                            .width(145.0)
                            .selected_text(pan_lbl)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(
                                        matches!(z.pan_mode, CameraPanMode::StaticFixed),
                                        "Static Fixed",
                                    )
                                    .clicked()
                                {
                                    z.pan_mode = CameraPanMode::StaticFixed;
                                }
                                if ui
                                    .selectable_label(
                                        matches!(z.pan_mode, CameraPanMode::SoftTrackTarget { .. }),
                                        "Soft Track Player (REmake)",
                                    )
                                    .clicked()
                                {
                                    z.pan_mode = CameraPanMode::SoftTrackTarget {
                                        max_pan_deg: 7.0,
                                        smoothing: 4.5,
                                    };
                                }
                                if ui
                                    .selectable_label(
                                        matches!(z.pan_mode, CameraPanMode::RailFollow { .. }),
                                        "Rail Follow",
                                    )
                                    .clicked()
                                {
                                    z.pan_mode = CameraPanMode::RailFollow {
                                        rail_end_pos: z.camera_pos + Vec3::new(0.0, 0.0, -3.5),
                                        smoothing: 3.5,
                                    };
                                }
                            });
                    });

                    ue5_panels::draw_ue5_vec3_row(ui, "CamPos", &mut z.camera_pos, 0.1);
                    ue5_panels::draw_ue5_vec3_row(ui, "CamTgt", &mut z.camera_target, 0.1);
                    ui.add(egui::Slider::new(&mut z.fov_degrees, 25.0..=85.0).text("FOV"));
                    ue5_panels::draw_ue5_vec3_row(ui, "TrigMin", &mut z.trigger_min, 0.1);
                    ue5_panels::draw_ue5_vec3_row(ui, "TrigMax", &mut z.trigger_max, 0.1);
                    ui.add(
                        egui::Slider::new(&mut z.shadow_catcher_opacity, 0.0..=1.0)
                            .text("Ombre 3D"),
                    );

                    // Foreground Occlusion Mask Layers
                    egui::CollapsingHeader::new(format!(
                        "🧱 Foreground Occlusion Layers ({})",
                        z.foreground_layers.len()
                    ))
                    .show(ui, |ui| {
                        if ui.small_button("+ Add Foreground Mask").clicked() {
                            z.foreground_layers.push(ForegroundMaskLayer::default());
                        }
                        let mut del_fg = None;
                        for (fi, fg) in z.foreground_layers.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut fg.enabled, "");
                                ui.add(
                                    egui::TextEdit::singleline(&mut fg.name).desired_width(105.0),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut fg.depth_z_m)
                                        .speed(0.1)
                                        .prefix("Z:"),
                                );
                                if ui.small_button("✕").clicked() {
                                    del_fg = Some(fi);
                                }
                            });
                        }
                        if let Some(fi) = del_fg {
                            z.foreground_layers.remove(fi);
                        }
                    });

                    // Dynamic Shadow Lights Editor
                    egui::CollapsingHeader::new(format!(
                        "💡 Dynamic Shadow Lights ({})",
                        z.dynamic_lights.len()
                    ))
                    .show(ui, |ui| {
                        if ui.small_button("+ Add Shadow Light").clicked() {
                            z.dynamic_lights.push(DynamicShadowLight {
                                name: format!("ZoneLight_{}", z.dynamic_lights.len() + 1),
                                position: z.center() + Vec3::new(0.0, 2.2, 0.0),
                                color: [1.0, 0.82, 0.55],
                                intensity: 4.0,
                                range: 9.0,
                                flicker_speed: 6.0,
                                flicker_amount: 0.15,
                            });
                        }
                        let mut del_l = None;
                        for (li, l) in z.dynamic_lights.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.color_edit_button_rgb(&mut l.color);
                                ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(95.0));
                                ui.add(
                                    egui::DragValue::new(&mut l.intensity)
                                        .speed(0.1)
                                        .range(0.0..=20.0)
                                        .prefix("Int:"),
                                );
                                if ui.small_button("✕").clicked() {
                                    del_l = Some(li);
                                }
                            });
                        }
                        if let Some(li) = del_l {
                            z.dynamic_lights.remove(li);
                        }
                    });

                    let mut do_preview = false;
                    ui.horizontal(|ui| {
                        if ui.small_button("📷 Usa Vista Viewport").clicked() {
                            z.camera_pos = pctx.camera.position;
                            z.camera_target = pctx.camera.target;
                            z.fov_degrees = pctx.camera.fov_degrees;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("👁 Testa Ora").small().color(Color32::WHITE),
                                )
                                .fill(theme::UE5_ACCENT),
                            )
                            .clicked()
                        {
                            do_preview = true;
                        }
                    });
                    if ui.small_button("🧩 Apri Blueprint Graph").clicked() {
                        open_pre_bp = Some("BP_PreRenderedCameraZone".into());
                    }

                    if do_preview {
                        let zsnap = pctx.plugin.zones[zi].clone();
                        pctx.apply_zone_preview(&zsnap);
                    }
                });
        }
    }

    if let Some(bp_to_open) = open_pre_bp {
        *pctx.active_blueprint_name = bp_to_open.clone();
        let tab = EditorTab::Blueprint(bp_to_open);
        if !pctx.open_tabs.contains(&tab) {
            pctx.open_tabs.push(tab.clone());
        }
        *pctx.active_tab = tab;
    }

    spawn_ent
}
