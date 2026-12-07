//! Dedicated UE5 Details Inspector for `BP_PreRenderedLevelManager` and `BP_PreRenderedCameraZone`
//! (`prerendered_inspector.rs`), with unified 0-duplication zone preview & plate resolution.

use crate::app::editor_tabs::EditorTab;
use crate::{theme, ue5_panels};
use egui::Color32;
use engine_gameplay::camera::Camera;
use engine_render::vulkan_renderer::VulkanRenderer;
use glam::Vec3;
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
    /// Unified helper: activates a `PreRenderedCameraZone` in the Editor Viewport & Vulkan renderer.
    pub fn apply_zone_preview(&mut self, zone: &plugin_prerendered_bg::PreRenderedCameraZone) {
        self.plugin.enabled = true;
        self.plugin.active_zone_id = Some(zone.id.clone());
        self.camera.position = zone.camera_pos;
        self.camera.target = zone.camera_target;
        self.camera.fov_degrees = zone.fov_degrees;
        let ws = crate::packager::resolve_workspace_root();
        let plate = resolve_plate_path(&ws, &zone.background_plate_path);
        let depth = zone.depth_mask_path.as_deref().map(|d| resolve_plate_path(&ws, d));
        if let Some(r) = self.renderer.as_mut() {
            r.prerendered_mode = true;
            let _ = r.load_prerendered_plate(&plate, depth.as_deref());
        }
        *self.status_toast = Some((
            format!("👁 Inquadratura attiva: {}", zone.display_title),
            std::time::Instant::now(),
        ));
    }
}

/// Renders the dedicated Pre-Rendered Level Manager / Fixed Camera Zone inspector at the top of Details.
/// Returns an optional new `Entity` to spawn into the World (avoiding nested `world.write()` deadlocks!).
pub(crate) fn draw_prerendered_details_section(
    ui: &mut egui::Ui,
    ent_name: &str,
    ent_class: &str,
    pctx: &mut PreRenderedInspectorCtx<'_>,
) -> Option<engine_core::world::Entity> {
    let mut open_pre_bp: Option<String> = None;
    let mut spawn_ent: Option<engine_core::world::Entity> = None;

    if ent_class == "BP_PreRenderedLevelManager" || ent_name == "BP_PreRenderedLevelManager" {
        egui::CollapsingHeader::new("🎬 Pre-Rendered Level Manager")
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
                ui.separator();
                ui.small(format!(
                    "Inquadrature Fisse nel Livello ({}):",
                    pctx.plugin.zones.len()
                ));
                let mut preview_idx: Option<usize> = None;
                let mut remove_idx: Option<usize> = None;
                for (zi, z) in pctx.plugin.zones.iter().enumerate() {
                    let is_act = pctx.plugin.active_zone_id.as_deref() == Some(z.id.as_str());
                    ui.horizontal(|ui| {
                        let lbl = if is_act { format!("● {}", z.id) } else { z.id.clone() };
                        ui.label(
                            egui::RichText::new(lbl)
                                .small()
                                .strong()
                                .color(if is_act {
                                    Color32::from_rgb(125, 235, 160)
                                } else {
                                    Color32::from_rgb(205, 212, 224)
                                }),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("✕").on_hover_text("Rimuovi zona").clicked() {
                                remove_idx = Some(zi);
                            }
                            if ui
                                .small_button("👁 Anteprima")
                                .on_hover_text("Mostra questa inquadratura nella Viewport")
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
                    let mut nz = plugin_prerendered_bg::PreRenderedCameraZone {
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
                    let c = (nz.trigger_min + nz.trigger_max) * 0.5;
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
    } else if ent_class == "BP_PreRenderedCameraZone" || ent_name.starts_with("BP_PreRenderedCameraZone") {
        let zone_idx = pctx
            .plugin
            .zones
            .iter()
            .position(|z| ent_name.ends_with(&z.id))
            .or_else(|| (!pctx.plugin.zones.is_empty()).then_some(0));
        if let Some(zi) = zone_idx {
            egui::CollapsingHeader::new("📷 Impostazioni Camera Fissa & Fondale")
                .default_open(true)
                .show(ui, |ui| {
                    let z = &mut pctx.plugin.zones[zi];
                    ui.horizontal(|ui| {
                        ui.small("Titolo:");
                        ui.text_edit_singleline(&mut z.display_title);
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
                        if ui.small_button("🖼").on_hover_text("Scegli maschera Z-Depth").clicked() {
                            if let Some(p) = crate::packager::pick_icon_file_windows() {
                                z.depth_mask_path = Some(p);
                            }
                        }
                    });
                    ue5_panels::draw_ue5_vec3_row(ui, "CamPos", &mut z.camera_pos, 0.1);
                    ue5_panels::draw_ue5_vec3_row(ui, "CamTgt", &mut z.camera_target, 0.1);
                    ui.add(egui::Slider::new(&mut z.fov_degrees, 25.0..=85.0).text("FOV"));
                    ue5_panels::draw_ue5_vec3_row(ui, "TrigMin", &mut z.trigger_min, 0.1);
                    ue5_panels::draw_ue5_vec3_row(ui, "TrigMax", &mut z.trigger_max, 0.1);
                    ui.add(
                        egui::Slider::new(&mut z.shadow_catcher_opacity, 0.0..=1.0).text("Ombre"),
                    );

                    let mut do_preview = false;
                    ui.horizontal(|ui| {
                        if ui
                            .small_button("📷 Usa Vista Viewport")
                            .on_hover_text("Copia posizione, target e FOV della Viewport in questa zona")
                            .clicked()
                        {
                            z.camera_pos = pctx.camera.position;
                            z.camera_target = pctx.camera.target;
                            z.fov_degrees = pctx.camera.fov_degrees;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("👁 Testa Ora").small().color(Color32::WHITE),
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
