//! In-Editor Urban World Editor Panel.
//!
//! Allows inspecting, selecting, modifying, locking, selectively regenerating,
//! undoing/redoing, and saving/loading `UrbanWorldModel` directly in the Editor
//! without pressing Play.

use engine_core::EngineContext;
use engine_core::world::Entity;
use engine_world::arch_components_m65::{generate_urban_detail_m65, UrbanDetailKind};
use engine_world::building_m65::{BuildingArchetypeM65, InteriorAccessibility};
use engine_world::geometry_kernel::EditableMesh;
use engine_world::geometry_m65::{subdivide_with_creases, GlbPbrMaterial};
use engine_world::road_urban_m65::ParkingKind;
use engine_world::urban_model::{
    TrafficLightPhase, UrbanBalconyStyle, UrbanId, UrbanRoofStyle, UrbanWorldModel,
};
use engine_world::world_doc_m66::{EditableWorldDocument, SemanticPickTarget};
use glam::Vec3;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum UrbanSelectionKind {
    Building(UrbanId),
    Road(UrbanId),
    TrafficLight(UrbanId),
    TrafficSign(UrbanId),
    Prop(UrbanId),
}

#[derive(Debug, Clone)]
pub struct UrbanLayerToggles {
    pub show_buildings: bool,
    pub show_roads: bool,
    pub show_parking: bool,
    pub show_traffic_lights: bool,
    pub show_signs: bool,
    pub show_props: bool,
}

impl Default for UrbanLayerToggles {
    fn default() -> Self {
        Self {
            show_buildings: true,
            show_roads: true,
            show_parking: true,
            show_traffic_lights: true,
            show_signs: true,
            show_props: true,
        }
    }
}

pub struct UrbanWorldEditorState {
    pub open: bool,
    pub model: UrbanWorldModel,
    pub selection: Option<UrbanSelectionKind>,
    pub layers: UrbanLayerToggles,
    pub search_filter: String,
    pub undo_stack: Vec<UrbanWorldModel>,
    pub redo_stack: Vec<UrbanWorldModel>,
    pub status_message: String,
    pub storage_path: Option<PathBuf>,
    // M67-G: Canonical EditableWorldDocument authoring state (shared with PIE/Runtime/MCP/CLI)
    pub m66_path: Option<PathBuf>,
    pub m66_selection: Option<SemanticPickTarget>,
    pub component_pick_mode: bool,
    pub snap_grid_m: f32,
    pub unsaved_changes: bool,
    pub confirm_delete_id: Option<String>,
    pub terrain_brush_radius: f32,
    pub terrain_brush_delta_y: f32,
    pub place_asset_kind: UrbanDetailKind,
    pub active_tool_tab: u8, // 0=Inspector, 1=Terrain, 2=Assets, 3=NativeGeo
    pub geo_edit_mesh: Option<EditableMesh>,
    pub geo_edit_mode: u8, // 0=Face, 1=Edge, 2=Vertex
    pub geo_selected_elem: usize,
    pub last_conflicts: Vec<String>,
}

impl Default for UrbanWorldEditorState {
    fn default() -> Self {
        Self {
            open: false,
            model: UrbanWorldModel::new(),
            selection: None,
            layers: UrbanLayerToggles::default(),
            search_filter: String::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            status_message: "Urban World Editor ready (Edit Mode)".into(),
            storage_path: None,
            m66_path: None,
            m66_selection: None,
            component_pick_mode: false,
            snap_grid_m: 0.5,
            unsaved_changes: false,
            confirm_delete_id: None,
            terrain_brush_radius: 18.0,
            terrain_brush_delta_y: 0.25,
            place_asset_kind: UrbanDetailKind::PalermoHistoricLamp,
            active_tool_tab: 0,
            geo_edit_mesh: None,
            geo_edit_mode: 0,
            geo_selected_elem: 0,
            last_conflicts: Vec::new(),
        }
    }
}

impl UrbanWorldEditorState {
    pub fn push_undo(&mut self) {
        self.undo_stack.push(self.model.clone());
        if self.undo_stack.len() > 32 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.model.clone());
            self.model = prev;
            self.status_message = "Undo applied".into();
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.model.clone());
            self.model = next;
            self.status_message = "Redo applied".into();
        }
    }

    /// Re-materializes ONLY a single building's render entities in `ctx.world` after an edit (M67-G Activity 3 & 5).
    pub fn rematerialize_building_in_scene(
        doc: &EditableWorldDocument,
        building_id: &str,
        ctx: &EngineContext,
    ) {
        let prefix = format!("Building_{building_id}_p");
        {
            let mut w = ctx.world.write();
            let to_remove: Vec<_> = w
                .entities
                .iter()
                .filter(|(_, e)| e.name.starts_with(&prefix))
                .map(|(&id, _)| id)
                .collect();
            for id in to_remove {
                w.despawn(id);
            }
        }
        if doc.overrides.deleted_buildings.contains(building_id) {
            return;
        }
        if let Some(b) = doc.buildings.iter().find(|b| b.building_id == building_id) {
            let built = b.build();
            let pos = Vec3::from_array(b.local_translation);
            let rot = glam::Quat::from_rotation_y(b.local_yaw_rad);
            for (pi, (mat, mesh)) in built.material_parts.into_iter().enumerate() {
                let mid = format!("Building_{building_id}_p{pi}");
                ctx.insert_mesh(&mid, mesh);
                let mut ent = Entity::new(&mid).with_mesh(&mid, &mat);
                ent.transform.position = pos;
                ent.transform.rotation = rot;
                ctx.world.write().spawn(ent);
            }
        }
    }

    /// Re-materializes ONLY a single road's render entities in `ctx.world` after a spline/width edit (M67-G Activity 4–5).
    pub fn rematerialize_road_in_scene(
        doc: &EditableWorldDocument,
        road_id: &str,
        ctx: &EngineContext,
    ) {
        let prefix = format!("Road_{road_id}_p");
        {
            let mut w = ctx.world.write();
            let to_remove: Vec<_> = w
                .entities
                .iter()
                .filter(|(_, e)| e.name.starts_with(&prefix))
                .map(|(&id, _)| id)
                .collect();
            for id in to_remove {
                w.despawn(id);
            }
        }
        if let Some(r) = doc.roads.iter().find(|r| r.road_id == road_id) {
            let built = r.build();
            for (pi, (mat, mesh)) in built.parts.into_iter().enumerate() {
                let mid = format!("Road_{road_id}_p{pi}");
                ctx.insert_mesh(&mid, mesh);
                let ent = Entity::new(&mid).with_mesh(&mid, &mat);
                ctx.world.write().spawn(ent);
            }
        }
    }

    /// Main M67-G World Building Window driving the single canonical `EditableWorldDocument`
    /// shared across Editor, PIE, Runtime, CLI, and MCP (falls back to legacy `draw_window` if absent).
    pub fn draw_window_with_world(
        &mut self,
        ui_ctx: &egui::Context,
        m66_world: &mut Option<EditableWorldDocument>,
        ctx: &EngineContext,
        cam_target: &mut Vec3,
        cam_pos: &mut Vec3,
    ) {
        if !self.open {
            return;
        }
        let Some(doc) = m66_world.as_mut() else {
            self.draw_window(ui_ctx);
            return;
        };
        let mut open = self.open;
        let title = if self.unsaved_changes {
            "Urban World Editor (Palermo Production) *"
        } else {
            "Urban World Editor (Palermo Production)"
        };
        egui::Window::new(title)
            .open(&mut open)
            .default_size([520.0, 660.0])
            .show(ui_ctx, |ui| {
                // Toolbar: Undo / Redo / Save / Reload / Pick Mode / Snap
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Undo").clicked() {
                        if doc.undo() {
                            self.unsaved_changes = true;
                            self.status_message = format!("Undo OK (rev {})", doc.revision);
                            if let Some(SemanticPickTarget::Building { ref building_id } | SemanticPickTarget::Component { ref building_id, .. }) = self.m66_selection {
                                Self::rematerialize_building_in_scene(doc, building_id, ctx);
                            } else if let Some(SemanticPickTarget::Road { ref road_id } | SemanticPickTarget::SplinePoint { ref road_id, .. }) = self.m66_selection {
                                Self::rematerialize_road_in_scene(doc, road_id, ctx);
                            }
                        }
                    }
                    if ui.button("Redo").clicked() {
                        if doc.redo() {
                            self.unsaved_changes = true;
                            self.status_message = format!("Redo OK (rev {})", doc.revision);
                        }
                    }
                    if ui.button("Save World").clicked() {
                        if let Some(ref p) = self.m66_path {
                            match doc.save_to_disk(p) {
                                Ok(()) => {
                                    self.unsaved_changes = false;
                                    self.status_message = format!("Saved rev {} to {}", doc.revision, p.display());
                                }
                                Err(e) => self.status_message = format!("Save error: {e}"),
                            }
                        } else {
                            self.status_message = "No production world path configured".into();
                        }
                    }
                    if ui.button("Reload").clicked() {
                        if let Some(ref p) = self.m66_path {
                            match EditableWorldDocument::load_from_disk(p) {
                                Ok(loaded) => {
                                    *doc = loaded;
                                    self.unsaved_changes = false;
                                    self.status_message = format!("Reloaded rev {}", doc.revision);
                                }
                                Err(e) => self.status_message = format!("Reload error: {e}"),
                            }
                        }
                    }
                    ui.checkbox(&mut self.component_pick_mode, "Pick Component/Spline");
                    ui.label("Snap(m):");
                    ui.add(egui::DragValue::new(&mut self.snap_grid_m).speed(0.05).range(0.05..=5.0));
                });

                ui.label(format!(
                    "World: {} | {} buildings | {} roads | {} junctions | rev {}",
                    doc.world_name,
                    doc.active_building_count(),
                    doc.roads.len(),
                    doc.road_junctions.len(),
                    doc.revision
                ));
                ui.separator();

                // Tool mode tabs
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.active_tool_tab, 0, "Inspector & Hierarchy");
                    ui.selectable_value(&mut self.active_tool_tab, 1, "Terrain Brush");
                    ui.selectable_value(&mut self.active_tool_tab, 2, "Place Asset");
                    ui.selectable_value(&mut self.active_tool_tab, 3, "Native Geometry");
                });
                ui.separator();

                // Virtualized Search across ALL 4,079 buildings & 553 roads (including non-materialized!)
                ui.horizontal(|ui| {
                    ui.label("Search (ID/Street/Tile/Archetype):");
                    ui.text_edit_singleline(&mut self.search_filter);
                });
                let hits = doc.search(&self.search_filter, 40);
                egui::ScrollArea::vertical().id_salt("m67g_search_list").max_height(150.0).show(ui, |ui| {
                    for h in &hits {
                        let is_sel = match &self.m66_selection {
                            Some(SemanticPickTarget::Building { building_id }) => h.kind == "Building" && building_id == &h.id,
                            Some(SemanticPickTarget::Road { road_id }) => h.kind == "Road" && road_id == &h.id,
                            _ => false,
                        };
                        let label = format!("[{}] {} ({})", h.kind, h.name, h.tile_key);
                        if ui.selectable_label(is_sel, label).clicked() {
                            if h.kind == "Building" {
                                self.m66_selection = Some(SemanticPickTarget::Building { building_id: h.id.clone() });
                            } else {
                                self.m66_selection = Some(SemanticPickTarget::Road { road_id: h.id.clone() });
                            }
                            let target = Vec3::new(h.position_xz[0] as f32, 2.0, h.position_xz[1] as f32);
                            *cam_target = target;
                            *cam_pos = target + Vec3::new(0.0, 18.0, 26.0);
                        }
                    }
                });
                ui.separator();

                // Active tool panel
                match self.active_tool_tab {
                    0 => self.draw_m67g_inspector(ui, doc, ctx),
                    1 => {
                        ui.heading("Local Terrain Brush (m)");
                        ui.add(egui::Slider::new(&mut self.terrain_brush_radius, 4.0..=60.0).text("Radius (m)"));
                        ui.add(egui::Slider::new(&mut self.terrain_brush_delta_y, -2.0..=2.0).text("Delta Y (m)"));
                        if ui.button("Apply Sculpt at Camera Target").clicked() {
                            let (cells, ub, ur) = doc.sculpt_terrain_and_realign_local(
                                cam_target.x,
                                cam_target.z,
                                self.terrain_brush_radius,
                                self.terrain_brush_delta_y,
                            );
                            self.unsaved_changes = true;
                            self.status_message = format!("Terrain sculpted: {cells} cells, {ub} buildings, {ur} roads realigned");
                        }
                    }
                    2 => {
                        ui.heading("Place Urban Asset at Camera Target");
                        egui::ComboBox::from_label("Asset Kind")
                            .selected_text(format!("{:?}", self.place_asset_kind))
                            .show_ui(ui, |ui| {
                                for k in [
                                    UrbanDetailKind::PalermoHistoricLamp,
                                    UrbanDetailKind::CastIronBench,
                                    UrbanDetailKind::WasteBin,
                                    UrbanDetailKind::PlanterBox,
                                    UrbanDetailKind::BusShelter,
                                    UrbanDetailKind::SteelBollard,
                                    UrbanDetailKind::AcOutdoorUnit,
                                ] {
                                    ui.selectable_value(&mut self.place_asset_kind, k, format!("{k:?}"));
                                }
                            });
                        if ui.button("Place Object Here").clicked() {
                            let oid = format!("obj_{}_{}", doc.revision, doc.overrides.placed_objects.len() + 1);
                            let y = doc.terrain.sample_local_y(cam_target.x, cam_target.z);
                            let pos = [cam_target.x, y, cam_target.z];
                            doc.place_urban_object(&oid, self.place_asset_kind, pos, 0.0);
                            let gen = generate_urban_detail_m65(&oid, self.place_asset_kind);
                            for (pi, (mat, mesh)) in gen.parts.into_iter().enumerate() {
                                let mid = format!("PlacedObj_{oid}_p{pi}");
                                ctx.insert_mesh(&mid, mesh);
                                let mut ent = Entity::new(&mid).with_mesh(&mid, &mat);
                                ent.transform.position = Vec3::from_array(pos);
                                ctx.world.write().spawn(ent);
                            }
                            self.unsaved_changes = true;
                            self.m66_selection = Some(SemanticPickTarget::PlacedObject { object_id: oid.clone() });
                            self.status_message = format!("Placed {:?} ({oid}) at ({:.1}, {:.2}, {:.1})m", self.place_asset_kind, pos[0], pos[1], pos[2]);
                        }
                    }
                    _ => {
                        ui.heading("Native Geometry Editing (Manual vs Parametric)");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.geo_edit_mode, 0, "Face");
                            ui.selectable_value(&mut self.geo_edit_mode, 1, "Edge");
                            ui.selectable_value(&mut self.geo_edit_mode, 2, "Vertex");
                        });
                        if self.geo_edit_mesh.is_none() {
                            self.geo_edit_mesh = Some(EditableMesh::unit_cube("manual_edit_mesh", Vec3::splat(2.0)));
                        }
                        if let Some(ref mut em) = self.geo_edit_mesh {
                            ui.label(format!("EditableMesh: {} verts, {} faces (Manual Override Mode)", em.positions.len(), em.faces.len()));
                            let max_el = match self.geo_edit_mode {
                                0 => em.faces.len().saturating_sub(1),
                                2 => em.positions.len().saturating_sub(1),
                                _ => em.faces.len().saturating_sub(1),
                            };
                            self.geo_selected_elem = self.geo_selected_elem.min(max_el);
                            ui.add(egui::Slider::new(&mut self.geo_selected_elem, 0..=max_el).text("Selected Index"));
                            ui.horizontal(|ui| {
                                if ui.button("Subdivide (Crease 45°)").clicked() {
                                    *em = subdivide_with_creases(em, 45.0);
                                    self.status_message = format!("Subdivided manual mesh -> {} faces", em.faces.len());
                                }
                                if ui.button("Extrude Selected Face (+0.5m)").clicked() && self.geo_edit_mode == 0 {
                                    let fi = self.geo_selected_elem;
                                    em.extrude_face(fi, 0.5);
                                    self.status_message = format!("Extruded face {fi} by 0.50m -> {} faces", em.faces.len());
                                }
                                if ui.button("Reset Cube").clicked() {
                                    *em = EditableMesh::unit_cube("manual_edit_mesh", Vec3::splat(2.0));
                                    self.geo_selected_elem = 0;
                                }
                            });
                        }
                    }
                }

                // Confirmation dialog for destructive building delete (tombstone)
                if let Some(del_id) = self.confirm_delete_id.clone() {
                    ui.separator();
                    ui.colored_label(egui::Color32::YELLOW, format!("Confirm tombstone delete of Building '{del_id}'?"));
                    ui.horizontal(|ui| {
                        if ui.button("Confirm Delete").clicked() {
                            if doc.delete_building(&del_id) {
                                Self::rematerialize_building_in_scene(doc, &del_id, ctx);
                                self.m66_selection = None;
                                self.unsaved_changes = true;
                                self.status_message = format!("Deleted building {del_id} (tombstone saved)");
                            }
                            self.confirm_delete_id = None;
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm_delete_id = None;
                        }
                    });
                }

                if !self.last_conflicts.is_empty() {
                    ui.separator();
                    for c in &self.last_conflicts {
                        ui.colored_label(egui::Color32::LIGHT_RED, c);
                    }
                }
                ui.separator();
                ui.label(&self.status_message);
            });
        self.open = open;
    }

    fn draw_m67g_inspector(
        &mut self,
        ui: &mut egui::Ui,
        doc: &mut EditableWorldDocument,
        ctx: &EngineContext,
    ) {
        match self.m66_selection.clone() {
            Some(SemanticPickTarget::Building { building_id }) => {
                let Some(b) = doc.buildings.iter().find(|b| b.building_id == building_id).cloned() else {
                    ui.label("Selected building not found.");
                    return;
                };
                ui.heading(format!("Building {} ({:?})", b.building_id, b.archetype));
                ui.label(format!(
                    "Pos: ({:.2}, {:.2}, {:.2})m | Floors: {} | H: {:.2}m | LOD: {:?}",
                    b.local_translation[0], b.local_translation[1], b.local_translation[2],
                    b.floors, b.total_height(), b.lod_level
                ));
                let step = self.snap_grid_m;
                ui.horizontal(|ui| {
                    if ui.button(format!("Move +X ({step:.2}m)")).clicked() {
                        doc.move_building(&building_id, [step, 0.0, 0.0]);
                        Self::rematerialize_building_in_scene(doc, &building_id, ctx);
                        self.unsaved_changes = true;
                    }
                    if ui.button(format!("Move +Z ({step:.2}m)")).clicked() {
                        doc.move_building(&building_id, [0.0, 0.0, step]);
                        Self::rematerialize_building_in_scene(doc, &building_id, ctx);
                        self.unsaved_changes = true;
                    }
                    if ui.button("+ Floor").clicked() {
                        doc.add_building_floor(&building_id);
                        Self::rematerialize_building_in_scene(doc, &building_id, ctx);
                        self.unsaved_changes = true;
                    }
                    if ui.button("- Floor").clicked() {
                        if let Some((_, conf)) = doc.remove_building_floor(&building_id) {
                            self.last_conflicts = conf;
                            Self::rematerialize_building_in_scene(doc, &building_id, ctx);
                            self.unsaved_changes = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Duplicate (+14m X)").clicked() {
                        let new_id = format!("{}_copy_{}", building_id, doc.revision);
                        if doc.duplicate_building(&building_id, &new_id, [14.0, 0.0, 0.0]) {
                            Self::rematerialize_building_in_scene(doc, &new_id, ctx);
                            self.m66_selection = Some(SemanticPickTarget::Building { building_id: new_id.clone() });
                            self.unsaved_changes = true;
                            self.status_message = format!("Duplicated building -> {new_id}");
                        }
                    }
                    if ui.button("Delete Building").clicked() {
                        self.confirm_delete_id = Some(building_id.clone());
                    }
                });
                let mut arch = b.archetype;
                egui::ComboBox::from_label("Archetype")
                    .selected_text(format!("{arch:?}"))
                    .show_ui(ui, |ui| {
                        for opt in [
                            BuildingArchetypeM65::NoceCondominio,
                            BuildingArchetypeM65::PalermoNovecentoResidential,
                            BuildingArchetypeM65::CommercialCorner,
                            BuildingArchetypeM65::ModernOffice,
                            BuildingArchetypeM65::PalermoHistoricMediterranean,
                            BuildingArchetypeM65::PalermoLibertyVilla,
                            BuildingArchetypeM65::CasaBassa,
                            BuildingArchetypeM65::IndustrialWarehouse,
                        ] {
                            if ui.selectable_value(&mut arch, opt, format!("{opt:?}")).clicked() {
                                if let Some(conf) = doc.set_building_archetype(&building_id, arch) {
                                    self.last_conflicts = conf;
                                    Self::rematerialize_building_in_scene(doc, &building_id, ctx);
                                    self.unsaved_changes = true;
                                }
                            }
                        }
                    });
                let mut acc = b.accessibility;
                egui::ComboBox::from_label("Accessibility")
                    .selected_text(format!("{acc:?}"))
                    .show_ui(ui, |ui| {
                        for opt in [
                            InteriorAccessibility::ExteriorOnly,
                            InteriorAccessibility::LobbyAccessible,
                            InteriorAccessibility::PartialInterior,
                            InteriorAccessibility::FullInterior,
                        ] {
                            if ui.selectable_value(&mut acc, opt, format!("{opt:?}")).clicked() {
                                doc.set_building_accessibility(&building_id, acc);
                                Self::rematerialize_building_in_scene(doc, &building_id, ctx);
                                self.unsaved_changes = true;
                            }
                        }
                    });
                ui.collapsing(format!("Components ({})", b.components.len()), |ui| {
                    egui::ScrollArea::vertical().id_salt("m67g_comp_list").max_height(140.0).show(ui, |ui| {
                        for c in &b.components {
                            let lbl = format!("[F{}] {} ({})", c.floor_index, c.kind, c.preset_id);
                            if ui.selectable_label(false, lbl).clicked() {
                                self.m66_selection = Some(SemanticPickTarget::Component {
                                    building_id: building_id.clone(),
                                    component_id: c.component_id.clone(),
                                    kind: c.kind.clone(),
                                    floor_index: c.floor_index,
                                });
                            }
                        }
                    });
                });
            }
            Some(SemanticPickTarget::Component { building_id, component_id, kind, floor_index }) => {
                if ui.button("← Back to Building").clicked() {
                    self.m66_selection = Some(SemanticPickTarget::Building { building_id: building_id.clone() });
                    return;
                }
                let Some(c) = doc
                    .buildings
                    .iter()
                    .find(|b| b.building_id == building_id)
                    .and_then(|b| b.components.iter().find(|c| c.component_id == component_id))
                    .cloned()
                else {
                    return;
                };
                ui.heading(format!("{kind} (F{floor_index}): {component_id}"));
                let mut size = c.size;
                let mut open_s = c.open_state;
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label("Size (m):");
                    changed |= ui.add(egui::DragValue::new(&mut size[0]).speed(0.05).range(0.3..=8.0).prefix("W:")).changed();
                    changed |= ui.add(egui::DragValue::new(&mut size[1]).speed(0.05).range(0.3..=6.0).prefix("H:")).changed();
                    changed |= ui.add(egui::DragValue::new(&mut size[2]).speed(0.02).range(0.1..=3.0).prefix("D:")).changed();
                });
                changed |= ui.add(egui::Slider::new(&mut open_s, 0.0..=1.0).text("Open State")).changed();
                if changed {
                    doc.edit_building_component(&building_id, &component_id, None, Some(size), None, None, Some(open_s));
                    Self::rematerialize_building_in_scene(doc, &building_id, ctx);
                    self.unsaved_changes = true;
                }
                let cur_mat = c.material_override.clone().unwrap_or_else(|| "default".into());
                egui::ComboBox::from_label("Material Override")
                    .selected_text(&cur_mat)
                    .show_ui(ui, |ui| {
                        for pm in GlbPbrMaterial::default_palette() {
                            if ui.selectable_label(cur_mat == pm.name, &pm.name).clicked() {
                                doc.edit_building_component(&building_id, &component_id, None, None, None, Some(&pm.name), None);
                                Self::rematerialize_building_in_scene(doc, &building_id, ctx);
                                self.unsaved_changes = true;
                            }
                        }
                    });
            }
            Some(SemanticPickTarget::Road { road_id } | SemanticPickTarget::SplinePoint { road_id, .. }) => {
                let Some(r) = doc.roads.iter().find(|r| r.road_id == road_id).cloned() else {
                    return;
                };
                ui.heading(format!("Road: {} ({})", r.street_name, r.road_id));
                ui.label(format!(
                    "Points: {} | Connected: {} | Lanes: {} x {:.2}m",
                    r.control_points.len(), r.connected_roads.len(), r.cross_section.lane_count, r.cross_section.lane_width_m
                ));
                let mut lw = r.cross_section.lane_width_m;
                let mut lc = r.cross_section.lane_count;
                let mut dirty = false;
                dirty |= ui.add(egui::Slider::new(&mut lw, 2.2..=5.0).text("Lane Width (m)")).changed();
                dirty |= ui.add(egui::Slider::new(&mut lc, 1..=6).text("Lanes")).changed();
                if dirty {
                    doc.edit_road_spline_and_rebuild_local(&road_id, r.control_points.clone(), Some(lw), Some(lc));
                    Self::rematerialize_road_in_scene(doc, &road_id, ctx);
                    self.unsaved_changes = true;
                }
                if ui.button("Nudge Midpoint (+1.0m X)").clicked() && r.control_points.len() >= 2 {
                    let mut pts = r.control_points.clone();
                    let mid = pts.len() / 2;
                    pts[mid][0] += 1.0;
                    doc.edit_road_spline_and_rebuild_local(&road_id, pts, None, None);
                    Self::rematerialize_road_in_scene(doc, &road_id, ctx);
                    self.unsaved_changes = true;
                }
                let _ = ParkingKind::BluePaid;
            }
            Some(SemanticPickTarget::PlacedObject { object_id }) => {
                ui.heading(format!("Placed Urban Object: {object_id}"));
            }
            Some(SemanticPickTarget::Terrain { cell_x, cell_z }) => {
                ui.heading(format!("Terrain Cell ({cell_x}, {cell_z})"));
            }
            None => {
                ui.label("Select a building, component, or road from Search or click in the 3D Viewport.");
            }
        }
    }

    pub fn draw_window(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Urban World Editor")
            .open(&mut open)
            .default_size([460.0, 560.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Undo").clicked() {
                        self.undo();
                    }
                    if ui.button("Redo").clicked() {
                        self.redo();
                    }
                    if ui.button("Save Urban JSON").clicked() {
                        if let Some(path) = &self.storage_path {
                            match self.model.save_to_json(path) {
                                Ok(()) => self.status_message = format!("Saved to {}", path.display()),
                                Err(e) => self.status_message = format!("Save error: {e}"),
                            }
                        } else {
                            self.status_message = "No project urban_world.json path set".into();
                        }
                    }
                    if ui.button("Reload").clicked() {
                        if let Some(path) = &self.storage_path {
                            match UrbanWorldModel::load_from_json(path) {
                                Ok(m) => {
                                    self.model = m;
                                    self.status_message = "Reloaded urban_world.json".into();
                                }
                                Err(e) => self.status_message = format!("Reload error: {e}"),
                            }
                        }
                    }
                });

                ui.separator();
                ui.collapsing("Layers", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.layers.show_buildings, "Buildings");
                        ui.checkbox(&mut self.layers.show_roads, "Roads");
                        ui.checkbox(&mut self.layers.show_parking, "Parking");
                        ui.checkbox(&mut self.layers.show_traffic_lights, "Traffic Lights");
                        ui.checkbox(&mut self.layers.show_signs, "Signs");
                        ui.checkbox(&mut self.layers.show_props, "Props");
                    });
                });

                ui.horizontal(|ui| {
                    ui.label("Filter:");
                    ui.text_edit_singleline(&mut self.search_filter);
                });

                ui.separator();
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    if self.layers.show_buildings {
                        for b in &self.model.buildings {
                            if !self.search_filter.is_empty()
                                && !b.name.to_lowercase().contains(&self.search_filter.to_lowercase())
                            {
                                continue;
                            }
                            let selected = self.selection == Some(UrbanSelectionKind::Building(b.id));
                            let label = format!("[B#{}] {} ({}F)", b.id, b.name, b.floors);
                            if ui.selectable_label(selected, label).clicked() {
                                self.selection = Some(UrbanSelectionKind::Building(b.id));
                            }
                        }
                    }
                    if self.layers.show_roads {
                        for r in &self.model.roads {
                            let selected = self.selection == Some(UrbanSelectionKind::Road(r.id));
                            let label = format!("[R#{}] {} ({} lanes)", r.id, r.name, r.lanes);
                            if ui.selectable_label(selected, label).clicked() {
                                self.selection = Some(UrbanSelectionKind::Road(r.id));
                            }
                        }
                    }
                    if self.layers.show_traffic_lights {
                        for tl in &self.model.traffic_lights {
                            let selected = self.selection == Some(UrbanSelectionKind::TrafficLight(tl.id));
                            let label = format!("[TL#{}] Group {} ({:?})", tl.id, tl.group_id, tl.current_phase);
                            if ui.selectable_label(selected, label).clicked() {
                                self.selection = Some(UrbanSelectionKind::TrafficLight(tl.id));
                            }
                        }
                    }
                });

                ui.separator();
                self.draw_inspector(ui);
                ui.separator();
                ui.collapsing("Resource & Streaming Inspector", |ui| {
                    ui.label(format!(
                        "Urban Entities: {} buildings, {} roads, {} traffic lights, {} parking stalls",
                        self.model.buildings.len(),
                        self.model.roads.len(),
                        self.model.traffic_lights.len(),
                        self.model.parking_stalls.len()
                    ));
                    ui.label(format!(
                        "Active Manual Overrides: {} floor, {} color, {} roof, {} locked",
                        self.model.overrides.building_floors.len(),
                        self.model.overrides.building_wall_color.len(),
                        self.model.overrides.building_roof_style.len(),
                        self.model.overrides.locked_ids.len()
                    ));
                });
                ui.separator();
                ui.label(&self.status_message);
            });
        self.open = open;
    }

    fn draw_inspector(&mut self, ui: &mut egui::Ui) {
        match self.selection {
            Some(UrbanSelectionKind::Building(id)) => {
                let Some(idx) = self.model.buildings.iter().position(|b| b.id == id) else {
                    return;
                };
                let mut floors = self.model.buildings[idx].floors;
                let mut locked = self.model.buildings[idx].locked;
                let mut roof = self.model.buildings[idx].roof_style;
                let mut wall_color = self.model.buildings[idx].wall_color;

                ui.heading(format!("Building: {}", self.model.buildings[idx].name));
                if ui.checkbox(&mut locked, "Lock Building").changed() {
                    self.push_undo();
                    self.model.buildings[idx].locked = locked;
                    if locked {
                        self.model.overrides.locked_ids.insert(id);
                    } else {
                        self.model.overrides.locked_ids.remove(&id);
                    }
                }
                if ui
                    .add(egui::Slider::new(&mut floors, 1..=30).text("Floors"))
                    .changed()
                {
                    self.push_undo();
                    self.model.set_building_floors(id, floors);
                }
                ui.horizontal(|ui| {
                    ui.label("Wall Color:");
                    if ui
                        .color_edit_button_rgba_unmultiplied(&mut wall_color)
                        .changed()
                    {
                        self.push_undo();
                        self.model.set_building_wall_color(id, wall_color);
                    }
                });
                egui::ComboBox::from_label("Roof Style")
                    .selected_text(format!("{roof:?}"))
                    .show_ui(ui, |ui| {
                        for opt in [
                            UrbanRoofStyle::Flat,
                            UrbanRoofStyle::Gable,
                            UrbanRoofStyle::Hip,
                            UrbanRoofStyle::Terrace,
                            UrbanRoofStyle::Dome,
                        ] {
                            if ui
                                .selectable_value(&mut roof, opt, format!("{opt:?}"))
                                .clicked()
                            {
                                self.push_undo();
                                self.model.buildings[idx].roof_style = opt;
                                self.model.overrides.building_roof_style.insert(id, opt);
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    if ui.button("Add Balcony").clicked() {
                        self.push_undo();
                        self.model.add_balcony_to_building(
                            id,
                            1,
                            0,
                            UrbanBalconyStyle::WroughtIron,
                        );
                        self.status_message = format!("Added balcony to Building #{id}");
                    }
                    if ui.button("Regenerate Selected").clicked() {
                        self.push_undo();
                        self.model.regenerate_building(id);
                        self.status_message =
                            format!("Regenerated Building #{id} (overrides kept)");
                    }
                    if ui.button("Reset Procedural").clicked() {
                        self.push_undo();
                        self.model.reset_building_to_procedural(id);
                        self.status_message = format!("Reset Building #{id} to procedural");
                    }
                });
            }
            Some(UrbanSelectionKind::Road(id)) => {
                let Some(idx) = self.model.roads.iter().position(|r| r.id == id) else {
                    return;
                };
                let mut width = self.model.roads[idx].width;
                let mut lanes = self.model.roads[idx].lanes;
                let mut one_way = self.model.roads[idx].one_way;
                ui.heading(format!("Road: {}", self.model.roads[idx].name));
                if ui
                    .add(egui::Slider::new(&mut width, 3.0..=30.0).text("Width (m)"))
                    .changed()
                {
                    self.push_undo();
                    self.model.roads[idx].width = width;
                    self.model.overrides.road_width.insert(id, width);
                }
                if ui
                    .add(egui::Slider::new(&mut lanes, 1..=8).text("Lanes"))
                    .changed()
                {
                    self.push_undo();
                    self.model.roads[idx].lanes = lanes;
                    self.model.overrides.road_lanes.insert(id, lanes);
                }
                if ui.checkbox(&mut one_way, "One-Way").changed() {
                    self.push_undo();
                    self.model.roads[idx].one_way = one_way;
                    self.model.overrides.road_one_way.insert(id, one_way);
                }
            }
            Some(UrbanSelectionKind::TrafficLight(id)) => {
                let Some(_idx) = self.model.traffic_lights.iter().position(|t| t.id == id) else {
                    return;
                };
                ui.heading(format!("Traffic Light #{id}"));
                ui.horizontal(|ui| {
                    for phase in [
                        TrafficLightPhase::Red,
                        TrafficLightPhase::Yellow,
                        TrafficLightPhase::Green,
                    ] {
                        if ui.button(format!("{phase:?}")).clicked() {
                            self.push_undo();
                            self.model.set_traffic_light_phase(id, phase);
                        }
                    }
                });
            }
            _ => {
                ui.label("Select a building, road, or traffic light above to inspect & edit.");
            }
        }
    }
}

#[cfg(test)]
mod m67g_tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_m67g_editor_picking_edits_undo_reload_and_stream_persistence() {
        let proj_dir_buf = std::env::var_os("RDE_PROJECT_DIR")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::fs::read_dir("../../projects")
                    .ok()?
                    .flatten()
                    .map(|e| e.path())
                    .find(|p| p.join("Content/Data").is_dir())
            })
            .unwrap_or_else(|| std::path::PathBuf::from("../../projects"));
        let proj_dir = proj_dir_buf.as_path();
        let Some(mut doc) = EditableWorldDocument::try_load_from_project(proj_dir) else {
            return;
        };
        let ctx = EngineContext::new();

        // 1. Virtualized search finds far non-materialized buildings & roads across all 4,079 / 553
        let far_hits = doc.search("palermo_tile_", 25);
        assert!(!far_hits.is_empty(), "Virtualized search must find non-materialized elements");

        // 2. Semantic picking: Building, Component (Window), Road, and SplinePoint
        let b0 = doc.buildings.iter().find(|b| b.components.iter().any(|c| c.kind == "Window")).unwrap().clone();
        let w0 = b0.components.iter().find(|c| c.kind == "Window").unwrap().clone();
        let r0 = doc.roads.iter().find(|r| r.control_points.len() >= 3).unwrap().clone();

        let pick_b = doc.resolve_render_entity_pick(&format!("Building_{}_p0", b0.building_id), b0.local_translation, false);
        assert_eq!(pick_b, Some(SemanticPickTarget::Building { building_id: b0.building_id.clone() }));

        let win_world_pos = [
            b0.local_translation[0] + w0.local_pos[0],
            b0.local_translation[1] + w0.local_pos[1],
            b0.local_translation[2] + w0.local_pos[2],
        ];
        let pick_w = doc.resolve_render_entity_pick(&format!("Building_{}_p1", b0.building_id), win_world_pos, true);
        assert!(matches!(pick_w, Some(SemanticPickTarget::Component { ref component_id, .. }) if component_id == &w0.component_id));

        let pick_sp = doc.resolve_render_entity_pick(&format!("Road_{}_p0", r0.road_id), r0.control_points[1], true);
        assert!(matches!(pick_sp, Some(SemanticPickTarget::SplinePoint { ref road_id, point_index: 1 }) if road_id == &r0.road_id));

        // 3. Authoring edits + live local scene invalidation + undo/redo + tombstone + terrain + asset + native geo
        UrbanWorldEditorState::rematerialize_building_in_scene(&doc, &b0.building_id, &ctx);
        assert!(ctx.world.read().entities.values().any(|e| e.name.starts_with(&format!("Building_{}_p", b0.building_id))));

        // Edit single window
        assert!(doc.edit_building_component(&b0.building_id, &w0.component_id, None, Some([1.45, 1.85, 0.25]), None, Some("mat_wood_shutter_brown"), None));
        UrbanWorldEditorState::rematerialize_building_in_scene(&doc, &b0.building_id, &ctx);

        // Move building + undo + redo
        let orig_x = b0.local_translation[0];
        assert!(doc.move_building(&b0.building_id, [2.0, 0.0, 0.0]));
        assert!((doc.buildings.iter().find(|b| b.building_id == b0.building_id).unwrap().local_translation[0] - (orig_x + 2.0)).abs() < 1e-3);
        assert!(doc.undo());
        assert!((doc.buildings.iter().find(|b| b.building_id == b0.building_id).unwrap().local_translation[0] - orig_x).abs() < 1e-3);
        assert!(doc.redo());
        assert!((doc.buildings.iter().find(|b| b.building_id == b0.building_id).unwrap().local_translation[0] - (orig_x + 2.0)).abs() < 1e-3);

        // Duplicate building & delete another (tombstone)
        let dup_id = format!("{}_m67g_dup", b0.building_id);
        assert!(doc.duplicate_building(&b0.building_id, &dup_id, [16.0, 0.0, 0.0]));
        let del_id = doc.buildings[5].building_id.clone();
        assert!(doc.delete_building(&del_id));

        // Place urban object, edit road spline + width, sculpt local terrain
        doc.place_urban_object("m67g_lamp_01", UrbanDetailKind::PalermoHistoricLamp, [5.0, 0.0, 5.0], 0.0);
        let mut pts = r0.control_points.clone();
        pts[1][0] += 1.5;
        assert!(doc.edit_road_spline_and_rebuild_local(&r0.road_id, pts, Some(3.9), None).is_some());
        let (cells, _, _) = doc.sculpt_terrain_and_realign_local(20.0, 20.0, 15.0, 0.35);
        assert!(cells > 0);

        // Native geometry manual edit
        let mut em = EditableMesh::unit_cube("m67g_geo", Vec3::splat(2.0));
        em.extrude_face(0, 0.5);
        let em_sub = subdivide_with_creases(&em, 45.0);
        assert!(em_sub.faces.len() > em.faces.len());

        // 4. Save to temporary copy (production file untouched!), reload, simulate stream-out/stream-in (materialize_around)
        let tmp = std::env::temp_dir().join("rde_m67g_editor_verify.rde_world.json");
        doc.save_to_disk(&tmp).unwrap();
        let reloaded = EditableWorldDocument::load_from_disk(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert!(reloaded.overrides.deleted_buildings.contains(&del_id));
        assert!(reloaded.buildings.iter().any(|b| b.building_id == dup_id));
        assert!(reloaded.overrides.placed_objects.iter().any(|o| o.object_id == "m67g_lamp_01"));
        let rb0 = reloaded.buildings.iter().find(|b| b.building_id == b0.building_id).unwrap();
        assert!((rb0.local_translation[0] - (orig_x + 2.0)).abs() < 1e-3);
        let rw0 = rb0.components.iter().find(|c| c.component_id == w0.component_id).unwrap();
        assert_eq!(rw0.material_override.as_deref(), Some("mat_wood_shutter_brown"));
        let rr0 = reloaded.roads.iter().find(|r| r.road_id == r0.road_id).unwrap();
        assert!((rr0.cross_section.lane_width_m - 3.9).abs() < 1e-4);

        // Stream-out / stream-in parity check (same materialize_around used by PIE & Runtime!)
        let streamed = reloaded.materialize_around([rb0.local_translation[0], rb0.local_translation[2]], 120.0, 40, 15);
        assert!(streamed.buildings.iter().any(|b| b.building_id == b0.building_id));
        assert!(streamed.buildings.iter().any(|b| b.building_id == dup_id));
        assert!(!streamed.buildings.iter().any(|b| b.building_id == del_id));
        println!(
            "[M67-G] Editor picking, window/move/dup/delete/asset/road/terrain/native-geo, undo/redo, save/reload & stream-in parity PASSED (rev={})",
            reloaded.revision
        );
    }
}
