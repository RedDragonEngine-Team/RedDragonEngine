//! Project Lifecycle, Serialization (Save/Load), Templates & Batch Asset Importer.

use crate::{import_dialog, project_browser, EditorApp};
use engine_core::material::PhysicalSurfaceType;
use engine_core::mesh::MeshData;
use engine_core::project::ProjectManifest;
use engine_core::world::{Entity, Transform, World};
use engine_physics::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
use engine_render::particles::NiagaraSystem;
use engine_render::view_mode::RenderSettings;
use engine_scripting::BlueprintGraph;
use engine_ui::UiTree;
use engine_world::geo_lidar::{
    import_geojson_city_with_crs, import_las_laz_to_terrain_with_crs, import_lidar_xyz_to_terrain,
    GeoOrigin,
};
use glam::{Quat, Vec3};
use std::time::Instant;

#[derive(serde::Serialize, serde::Deserialize)]
struct PersistedEditorState {
    camera_pos: [f32; 3],
    camera_target: [f32; 3],
    selected_folder: String,
    #[serde(default)]
    niagara_emitters: Vec<engine_render::particles::ParticleEmitterConfig>,
}

/// Crash-safe atomic file write (writes to `<path>.tmp` then atomically renames over `<path>`).
fn write_atomic_str(path: &std::path::Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, content)?;
    if std::fs::rename(&tmp, path).is_err() {
        // Windows fallback if destination is briefly locked
        std::fs::copy(&tmp, path)?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    if !src.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else if p.is_file() {
            std::fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

pub(super) use engine_world::urban_scene::{
    register_streamed_surfaces, register_urban_detail_mesh,
};

pub(super) fn hydrate_runtime_vehicle_parts(
    ctx: &engine_core::EngineContext,
    vehicle_id: engine_core::world::EntityId,
    mut prefab: engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab,
    mesh_key: &str,
    material_key: &str,
) {
    // Auto-upgrade legacy saved `vehicle_001_automobile` instances that predate the open-cabin roof/pillars & racing cameras!
    if prefab.base.id == "vehicle_001_automobile"
        && !prefab.parts.iter().any(|part| part.id == "roof_panel")
    {
        let fresh = engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab::build_reference_automobile();
        prefab.coachwork_profile = fresh.coachwork_profile;
        prefab.cameras = fresh.cameras;
        prefab.parts = fresh.parts;
    }
    let has_hd_cockpit = matches!(
        prefab.base.spec.kind,
        engine_gameplay::vehicle::VehicleKind::Sedan
            | engine_gameplay::vehicle::VehicleKind::CompactCar
    ) && ctx.contains_mesh("mesh_racing_cockpit");
    let chassis = if has_hd_cockpit {
        crate::vehicle_editor::build_prefab_exterior_shell_mesh(&prefab)
    } else {
        crate::vehicle_editor::build_prefab_chassis_mesh(&prefab)
    };
    ctx.insert_mesh(mesh_key, chassis);
    let prefab_value = serde_json::to_value(&prefab).ok();
    {
        let mut world = ctx.world.write();
        if let Some(vehicle) = world.get_mut(vehicle_id) {
            vehicle.mesh = Some(mesh_key.into());
            if vehicle.material.is_none() {
                vehicle.material = Some(material_key.into());
            }
            if let Some(value) = prefab_value {
                vehicle
                    .components
                    .insert("VehiclePrefabState".into(), value);
            }
        }
    }

    if has_hd_cockpit {
        attach_hd_car_cockpit_children(ctx, vehicle_id);
    }

    for part in prefab
        .parts
        .iter()
        .filter(|part| part.attached && part.articulation.is_some())
    {
        let part_mesh = crate::vehicle_editor::build_articulated_vehicle_part_mesh(&prefab, part);
        let part_mesh_key = format!("{}_{}", part_mesh.name, vehicle_id);
        ctx.insert_mesh(part_mesh_key.clone(), part_mesh);
        let exists = ctx.world.read().entities.values().any(|entity| {
            entity.parent == Some(vehicle_id)
                && entity
                    .components
                    .get("VehiclePartId")
                    .and_then(serde_json::Value::as_str)
                    == Some(part.id.as_str())
        });
        if exists {
            continue;
        }
        let articulation = part
            .articulation
            .as_ref()
            .expect("filtered articulated part");
        let pivot = glam::Vec3::from_array(crate::vehicle_editor::articulation_pivot(part));
        let axis = glam::Vec3::from_array(articulation.axis).normalize_or_zero();
        if axis.length_squared() < 0.5 {
            continue;
        }
        let rotation = Quat::from_axis_angle(axis, articulation.current_deg.to_radians());
        let center = glam::Vec3::from_array(part.local_offset);
        let mut entity = Entity::new(format!("{}_{}", part.id, "RuntimePart"));
        entity.class_name = "StaticMeshActor".into();
        entity.parent = Some(vehicle_id);
        entity.persistent = false;
        entity.mesh = Some(part_mesh_key);
        entity.material = Some(material_key.into());
        entity.transform.position = center + pivot - rotation * pivot;
        entity.transform.rotation = rotation;
        entity
            .tags
            .extend(["VehiclePart".into(), "NoCollision".into(), "NoSave".into()]);
        entity
            .components
            .insert("VehiclePartId".into(), serde_json::json!(part.id));
        ctx.world.write().spawn(entity);
    }
}

fn restore_saved_vehicle_prefabs(ctx: &engine_core::EngineContext) {
    let saved = ctx
        .world
        .read()
        .entities
        .values()
        .filter_map(|entity| {
            let prefab = serde_json::from_value::<
                engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab,
            >(entity.components.get("VehiclePrefabState")?.clone())
            .ok()?;
            Some((entity.id, entity.material.clone(), prefab))
        })
        .collect::<Vec<_>>();
    for (id, material, prefab) in saved {
        let mesh_key = format!("SM_VehicleRuntime_{}", id);
        let material_key = material.unwrap_or_else(|| format!("MI_Paint_{}", prefab.base.id));
        if ctx.materials.read().get(&material_key).is_none() {
            let pbr = prefab.paint.evaluate_pbr(0.8);
            let mut mat = engine_core::material::Material::preset(
                &material_key,
                engine_core::material::PhysicalSurfaceType::Metal,
            );
            // Vertex colors already encode `pbr.base_color` on exterior panels and true colors on tires/lights/trim!
            mat.base_color = [1.0, 1.0, 1.0, 1.0];
            mat.metallic = pbr.metallic;
            mat.roughness = pbr.roughness;
            if pbr.clear_coat > 0.1 {
                mat.shading_model = engine_core::material::MaterialShadingModel::ClearCoat;
            }
            ctx.materials.write().insert(mat);
        }
        hydrate_runtime_vehicle_parts(ctx, id, prefab, &mesh_key, &material_key);
    }
}

fn attach_hd_car_cockpit_children(
    ctx: &engine_core::EngineContext,
    vehicle_id: engine_core::world::EntityId,
) {
    let mut world = ctx.world.write();
    let vname = world
        .get(vehicle_id)
        .map(|e| e.name.clone())
        .unwrap_or_else(|| "Car".into());
    let has_cockpit = world
        .entities
        .values()
        .any(|e| e.parent == Some(vehicle_id) && e.tags.contains("VehicleCockpit"));
    if !has_cockpit {
        let mut cockpit = Entity::new(format!("{vname}_CockpitInterior"));
        cockpit.class_name = "StaticMeshActor".into();
        cockpit.persistent = false;
        cockpit.parent = Some(vehicle_id);
        cockpit.mesh = Some("mesh_racing_cockpit".into());
        cockpit.material = Some("mat_vehicle_cockpit_pbr".into());
        cockpit.tags.extend([
            "VehicleCockpit".into(),
            "NoCollision".into(),
            "NoSave".into(),
        ]);
        world.spawn(cockpit);
    }
    let has_wheel = world
        .entities
        .values()
        .any(|e| e.parent == Some(vehicle_id) && e.tags.contains("VehicleSteeringWheel"));
    if !has_wheel {
        let mut sw = Entity::new(format!("{vname}_SteeringWheel"));
        sw.class_name = "StaticMeshActor".into();
        sw.persistent = false;
        sw.parent = Some(vehicle_id);
        sw.mesh = Some("mesh_racing_steering_wheel".into());
        sw.material = Some("mat_vehicle_cockpit_pbr".into());
        sw.transform.position = Vec3::new(-0.36, 0.90, 0.40);
        sw.transform.rotation = Quat::from_rotation_x(-0.32);
        sw.tags.extend([
            "VehicleSteeringWheel".into(),
            "NoCollision".into(),
            "NoSave".into(),
        ]);
        world.spawn(sw);
    }
}

impl EditorApp {
    fn save_entity_mesh_variants(&self) -> anyhow::Result<()> {
        let json = {
            let registry = self.ctx.asset_registry.read();
            let variants: std::collections::BTreeMap<_, _> =
                registry.entity_mesh_variants().collect();
            if variants.is_empty() {
                return Ok(());
            }
            serde_json::to_string(&variants)?
        };
        write_atomic_str(
            &self
                .current_project
                .saved_dir()
                .join("entity_mesh_variants.json"),
            &json,
        )?;
        Ok(())
    }

    /// Completely wipes ALL in-memory state from any previous project so zero files, classes,
    /// Blueprints, Widgets, or Actors can ever leak into a newly created or loaded project.
    pub(crate) fn reset_project_state(&mut self) {
        self.city_stream_worker = None;
        self.city_streamer = Default::default();
        let _ = self.ctx.clear_scene_and_release_assets();
        self.tiled_nav_mesh =
            engine_world::tiled_navmesh::TiledNavMesh::new(self.tiled_nav_mesh.config);
        *self.ctx.undo.write() = engine_core::world::UndoHistory::new(64);
        *self.ctx.classes.write() = engine_core::actor_class::ClassRegistry::with_builtin_classes();
        *self.ctx.materials.write() = engine_core::material::MaterialLibrary::with_defaults();
        *self.ctx.prefabs.write() = engine_core::prefab::PrefabLibrary::with_defaults();
        *self.ctx.enhanced_input.write() =
            engine_core::enhanced_input::EnhancedInputSubsystem::with_ue5_defaults();
        self.physics = PhysicsWorld::default();
        self.niagara = NiagaraSystem::new();
        {
            let mut bp_lib = self.blueprints.write();
            bp_lib.graphs.clear();
            bp_lib.enabled.clear();
        }
        self.active_blueprint_name.clear();
        self.active_level_path = None;
        self.universal_undo.clear_all();
        self.ui_widgets.clear();
        self.widget_graphs.clear();
        self.active_widget_name.clear();
        self.ui_designer_state.selected_widget = None;
        self.selected_entity = None;
        self.selected_asset_name = None;
        self.dragged_asset = None;
        self.show_ui_designer_window = false;
        self.show_blueprint_window = false;
        self.show_hud_overlay = false;
        self.open_tabs = vec![crate::app::editor_tabs::EditorTab::Level];
        self.active_tab = crate::app::editor_tabs::EditorTab::Level;
        self.re_fixed_camera_mode = false;
        self.horror_weapon_enabled = false;
        self.horror_ammo = 12;
        self.player_hp = 100.0;
        self.cached_obstacles.clear();
        self.cached_obstacles_entity_count = 0;
        self.shoot_anim_timer = 0.0;
        self.muzzle_flash_timer = 0.0;
        self.zombie_enemies.clear();
        self.action_rpg.reset();
        self.bt_editor = crate::behavior_tree_editor::BehaviorTreeEditorState::default();
        self.engine_settings = engine_core::settings::EngineSettings::default();
        self.atmosphere_director = Default::default();
        self.preview_biome_fog = false;
        self.apply_engine_settings_live();
        self.content_folders.clear();
        self.selected_folder = "All Content".into();
        *self.ctx.game_instance.write() = engine_core::game_instance::GlobalGameInstance::default();
        *self.ctx.level_streaming.write() =
            engine_core::level_streaming::LevelStreamingManager::default();
    }

    /// Computes a lightweight deterministic fingerprint of all project assets & world state
    /// so any created/edited/deleted actor, Blueprint, Material, Widget, Folder, MetaSound, or VFX
    /// automatically marks the project as unsaved (`project_dirty = true`).
    pub(crate) fn compute_project_fingerprint(&self) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut h = DefaultHasher::new();
        {
            let world = self.ctx.world.read();
            world.level_name.hash(&mut h);
            world.entities.len().hash(&mut h);
            for (id, e) in &world.entities {
                id.hash(&mut h);
                e.name.hash(&mut h);
                ((e.transform.position.x * 1000.0) as i64).hash(&mut h);
                ((e.transform.position.y * 1000.0) as i64).hash(&mut h);
                ((e.transform.position.z * 1000.0) as i64).hash(&mut h);
                ((e.transform.scale.x * 1000.0) as i64).hash(&mut h);
                ((e.transform.scale.y * 1000.0) as i64).hash(&mut h);
                ((e.transform.scale.z * 1000.0) as i64).hash(&mut h);
                ((e.transform.rotation.x * 1000.0) as i64).hash(&mut h);
                ((e.transform.rotation.y * 1000.0) as i64).hash(&mut h);
                ((e.transform.rotation.z * 1000.0) as i64).hash(&mut h);
                ((e.transform.rotation.w * 1000.0) as i64).hash(&mut h);
                e.material.hash(&mut h);
                e.mesh.hash(&mut h);
                e.tags.len().hash(&mut h);
                e.class_name.hash(&mut h);
                e.active.hash(&mut h);
            }
        }
        {
            let cls = self.ctx.classes.read();
            cls.classes.len().hash(&mut h);
            cls.interfaces.len().hash(&mut h);
        }
        {
            let bp = self.blueprints.read();
            bp.graphs.len().hash(&mut h);
            let mut bp_names: Vec<&String> = bp.graphs.keys().collect();
            bp_names.sort();
            for name in bp_names {
                if let Some(g) = bp.graphs.get(name) {
                    name.hash(&mut h);
                    g.nodes.len().hash(&mut h);
                    g.links.len().hash(&mut h);
                    g.variables.len().hash(&mut h);
                    g.functions.len().hash(&mut h);
                    g.macros.len().hash(&mut h);
                }
            }
        }
        self.ctx.materials.read().len().hash(&mut h);
        self.ui_widgets.len().hash(&mut h);
        for (name, tree) in &self.ui_widgets {
            name.hash(&mut h);
            tree.widgets.len().hash(&mut h);
        }
        self.content_folders.len().hash(&mut h);
        for f in &self.content_folders {
            f.hash(&mut h);
        }
        self.metasound_state.graph.patches.len().hash(&mut h);
        for p in &self.metasound_state.graph.patches {
            p.name.hash(&mut h);
            p.nodes.len().hash(&mut h);
            p.links.len().hash(&mut h);
            p.params.len().hash(&mut h);
        }
        self.niagara.emitters.len().hash(&mut h);
        self.bt_editor.trees.len().hash(&mut h);
        h.finish().max(1)
    }

    pub(crate) fn mark_project_clean(&mut self) {
        self.saved_fingerprint = self.compute_project_fingerprint();
        self.project_dirty = false;
    }

    pub(crate) fn refresh_project_dirty(&mut self) {
        if self.pie_active || self.project_dirty {
            return;
        }
        let cur = self.compute_project_fingerprint();
        if self.saved_fingerprint == 0 {
            self.saved_fingerprint = cur;
            self.project_dirty = false;
        } else if cur != self.saved_fingerprint {
            self.project_dirty = true;
        }
    }

    /// Saves the ENTIRE active project to `projects/<Name>/` atomically with rolling backups,
    /// full editor state (camera, folder, Niagara VFX), Blueprints, UI Widgets, Materials, MetaSound & Settings.
    pub(crate) fn save_current_project(&mut self) {
        let t0 = std::time::Instant::now();
        self.current_project.level_name = self.ctx.world.read().level_name.clone();
        if let Err(e) = self.current_project.init_on_disk() {
            self.show_toast(format!("Errore salvataggio: {}", e));
            return;
        }
        let saved = self.current_project.saved_dir();
        let scene_path = self.current_project.scene_path();
        if let Err(error) = self.save_entity_mesh_variants() {
            self.show_toast(format!("Errore salvataggio varianti mesh: {error}"));
            return;
        }

        // 1. Rolling Backup (keep last 5 snapshots in Saved/Backups/ before overwriting)
        if scene_path.exists() {
            let backup_dir = saved.join("Backups");
            let _ = std::fs::create_dir_all(&backup_dir);
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let bk_path = backup_dir.join(format!("main_{}.scene.json", ts));
            let _ = std::fs::copy(&scene_path, &bk_path);
            if let Ok(entries) = std::fs::read_dir(&backup_dir) {
                let mut bks: Vec<std::path::PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file())
                    .collect();
                bks.sort();
                while bks.len() > 5 {
                    if let Some(oldest) = bks.first().cloned() {
                        let _ = std::fs::remove_file(oldest);
                        bks.remove(0);
                    }
                }
            }
        }

        // 2. Crash-safe atomic save of active World scene
        let (scene_json_res, entity_count) = {
            let world = self.ctx.world.read();
            (serde_json::to_string_pretty(&*world), world.entities.len())
        };
        match scene_json_res {
            Ok(json) => {
                if let Err(e) = write_atomic_str(&scene_path, &json) {
                    self.show_toast(format!("Errore salvataggio scena: {}", e));
                    return;
                }
                // Also persist directly into the active `.scene.json` inside `Content/` so map edits NEVER vanish!
                self.persist_active_level_json(&json);
            }
            Err(e) => {
                self.show_toast(format!("Errore serializzazione scena: {}", e));
                return;
            }
        }

        if let Ok(cls_json) = serde_json::to_string_pretty(&*self.ctx.classes.read()) {
            let _ = write_atomic_str(&self.current_project.classes_path(), &cls_json);
        }

        // 3. Cleanly rewrite Saved/blueprints, Saved/ui, Saved/materials atomically
        let bp_dir = saved.join("blueprints");
        let _ = std::fs::remove_dir_all(&bp_dir);
        let _ = std::fs::create_dir_all(&bp_dir);
        let bp_count = {
            let bp = self.blueprints.read();
            for (name, g) in &bp.graphs {
                if let Ok(txt) = serde_json::to_string_pretty(g) {
                    let _ = write_atomic_str(&bp_dir.join(format!("{}.bp.json", name)), &txt);
                }
            }
            bp.graphs.len()
        };

        let ui_dir = saved.join("ui");
        let _ = std::fs::remove_dir_all(&ui_dir);
        let _ = std::fs::create_dir_all(&ui_dir);
        let content_ui_dir = self.current_project.content_dir().join("UI");
        let _ = std::fs::create_dir_all(&content_ui_dir);
        for (name, tree) in &self.ui_widgets {
            let _ = tree.save_to_file(&ui_dir.join(format!("{}.ui.json", name)));
            let _ = tree.save_to_file(&content_ui_dir.join(format!("{}.ui.json", name)));
        }
        for (name, wg) in &self.widget_graphs {
            if let Ok(txt) = serde_json::to_string_pretty(wg) {
                let _ = write_atomic_str(&ui_dir.join(format!("{}.wbp.bp.json", name)), &txt);
            }
        }

        let mat_dir = saved.join("materials");
        let _ = std::fs::remove_dir_all(&mat_dir);
        let _ = std::fs::create_dir_all(&mat_dir);
        let mat_count = {
            let mats = self.ctx.materials.read();
            let list = mats.list();
            let project_root = self.current_project.project_dir();
            for m in &list {
                if let Ok(txt) =
                    serde_json::to_string_pretty(&m.with_project_relative_textures(&project_root))
                {
                    let _ = write_atomic_str(&mat_dir.join(format!("{}.mat.json", m.name)), &txt);
                }
            }
            list.len()
        };

        // Physics material interactions are project data and live in Content, where users can edit them.
        let physics_assets = self.current_project.content_dir().join("Physics");
        if std::fs::create_dir_all(&physics_assets).is_ok() {
            if let Ok(txt) = self.physics.material_interactions.to_json() {
                let _ = write_atomic_str(
                    &physics_assets.join(
                        engine_physics::materials::MaterialInteractionMatrix::PROJECT_FILENAME,
                    ),
                    &txt,
                );
            }
        }

        // 4. Persist MetaSound Audio Middleware patches
        if let Ok(txt) = serde_json::to_string_pretty(&self.metasound_state.graph.patches) {
            let _ = write_atomic_str(&saved.join("metasound_patches.json"), &txt);
        }

        // 5. Persist Behavior Tree Assets (`Saved/behavior_trees/*.bt.json`)
        let bt_dir = saved.join("behavior_trees");
        let _ = std::fs::create_dir_all(&bt_dir);
        for (name, tree) in &self.bt_editor.trees {
            if let Ok(txt) = serde_json::to_string_pretty(tree) {
                let _ = write_atomic_str(&bt_dir.join(format!("{}.bt.json", name)), &txt);
            }
        }

        // 6. Persist Engine & Project Settings (`Saved/engine_settings.json`)
        let _ = self
            .engine_settings
            .save_to_file(&saved.join("engine_settings.json"));
        // 6b. Persist Global GameInstance Singleton & Level Streaming configuration
        let _ = self
            .ctx
            .game_instance
            .read()
            .save_to_file(&saved.join("global_game_instance.json"));
        let _ = self
            .ctx
            .level_streaming
            .read()
            .save_to_file(&saved.join("level_streaming.json"));
        let _ = self
            .ctx
            .enhanced_input
            .read()
            .rebindings
            .save_to_file(&saved.join("input_rebindings.json"));
        if let Ok(stream_state) = self.tiled_nav_mesh.stream_bridge.serialize_state() {
            let _ = write_atomic_str(&saved.join("navmesh_stream_state.json"), &stream_state);
        }

        // 7. Persist Editor Workspace State (Camera, Active Folder, Niagara VFX Emitters) + Asset Catalog
        let _ = self
            .ctx
            .asset_catalog
            .read()
            .save_to_file(&saved.join("asset_catalog.json"));
        let _ = self
            .urban_world_editor
            .model
            .save_to_file(&saved.join("urban_world_model.json"));
        let ed_state = PersistedEditorState {
            camera_pos: self.camera.position.to_array(),
            camera_target: self.camera.target.to_array(),
            selected_folder: self.selected_folder.clone(),
            niagara_emitters: self
                .niagara
                .emitters
                .iter()
                .map(|(cfg, _, _)| cfg.clone())
                .collect(),
        };
        if let Ok(txt) = serde_json::to_string_pretty(&ed_state) {
            let _ = write_atomic_str(&saved.join("editor_state.json"), &txt);
        }

        if let Err(e) = self.current_project.save_manifest() {
            self.show_toast(format!("Errore manifest: {}", e));
            return;
        }
        self.project_browser.refresh_existing();
        self.mark_project_clean();
        let ms = t0.elapsed().as_millis();
        self.show_toast(format!(
            "✓ Salvato '{}' in {} ms ({} attori · {} BP · {} mat · backup OK)",
            self.current_project.name, ms, entity_count, bp_count, mat_count
        ));
    }

    /// Saves a lightweight crash-recovery autosave snapshot into `Saved/Autosave/autosave.scene.json`.
    pub(crate) fn run_background_autosave(&mut self) {
        if let Err(error) = self.save_entity_mesh_variants() {
            self.ctx
                .logger
                .error("AutoSave", format!("Varianti mesh: {error}"));
            return;
        }
        let autosave_path = self
            .current_project
            .saved_dir()
            .join("Autosave")
            .join("autosave.scene.json");
        let json_res = serde_json::to_string_pretty(&*self.ctx.world.read());
        if let Ok(json) = json_res {
            if write_atomic_str(&autosave_path, &json).is_ok() {
                self.ctx.logger.info(
                    "AutoSave",
                    format!("Autosaved snapshot -> {}", autosave_path.display()),
                );
                self.show_toast("⟳ Auto-Save completato (Saved/Autosave/autosave.scene.json)");
            }
        }
    }

    /// Restores the most recent rolling backup from `Saved/Backups/` into the active World (undoable).
    pub(crate) fn restore_latest_backup(&mut self) {
        let backup_dir = self.current_project.saved_dir().join("Backups");
        let Ok(entries) = std::fs::read_dir(&backup_dir) else {
            self.show_toast("Nessun backup trovato in Saved/Backups/");
            return;
        };
        let mut bks: Vec<std::path::PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        bks.sort();
        let Some(latest) = bks.last() else {
            self.show_toast("Nessun backup trovato in Saved/Backups/");
            return;
        };
        match engine_core::world::World::load_from_file(latest) {
            Ok(world) => {
                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                *self.ctx.world.write() = world;
                self.selected_entity = None;
                let fname = latest
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("backup");
                self.show_toast(format!("✓ Ripristinato backup '{}'", fname));
            }
            Err(e) => self.show_toast(format!("✗ Errore ripristino backup: {}", e)),
        }
    }

    /// Clones and saves the entire active project (Content/ + Saved/ + live state) under a new name.
    pub(crate) fn save_project_as(&mut self, new_name: &str) {
        let clean_name = engine_core::project::sanitize_name(new_name);
        if clean_name.is_empty() {
            return;
        }
        let old_content = self.current_project.content_dir();
        let mut next_manifest = self.current_project.clone();
        next_manifest.name = clean_name.clone();
        next_manifest.custom_root_dir = None;
        let _ = next_manifest.init_on_disk();
        let _ = copy_dir_recursive(&old_content, &next_manifest.content_dir());
        self.project_name = clean_name;
        self.current_project = next_manifest;
        self.preview_biome_fog = false;
        self.content_folders = self.current_project.list_content_folders();
        self.save_current_project();
    }

    /// Reloads a saved project completely from `projects/<Name>/` with full isolation.
    pub(crate) fn load_project(&mut self, manifest: ProjectManifest) {
        self.reset_project_state();
        self.project_name = manifest.name.clone();
        self.current_project = manifest.clone();
        engine_render::niagara::interop::load_project_systems(
            &mut self.niagara.vfx,
            &manifest.content_dir(),
            &self.ctx.logger,
        );
        let variants_path = manifest.saved_dir().join("entity_mesh_variants.json");
        if variants_path.exists() {
            let variants = std::fs::read_to_string(&variants_path)
                .map_err(anyhow::Error::from)
                .and_then(|json| {
                    serde_json::from_str::<std::collections::BTreeMap<String, MeshData>>(&json)
                        .map_err(anyhow::Error::from)
                });
            match variants {
                Ok(variants) => {
                    let mut registry = self.ctx.asset_registry.write();
                    for (name, mesh) in variants {
                        registry.restore_entity_mesh_variant(name, mesh);
                    }
                }
                Err(error) => self
                    .ctx
                    .logger
                    .error("Assets", format!("{}: {error}", variants_path.display())),
            }
        }
        if let Some(r) = self.renderer.as_mut() {
            r.settings = RenderSettings::default();
        }

        let physics_dir = manifest.content_dir().join("Physics");
        if let Err(error) = self
            .physics
            .material_interactions
            .load_project_contacts(&physics_dir)
        {
            self.ctx.logger.error(
                "Physics",
                format!(
                    "Invalid contact material asset in {}: {error}",
                    physics_dir.display()
                ),
            );
        }

        // 1. Load 3D World
        if let Ok(loaded_world) = World::load_from_file(&manifest.scene_path()) {
            *self.ctx.world.write() = loaded_world;
        } else {
            self.ctx.world.write().level_name = manifest.level_name.clone();
        }
        // Migrate legacy project actor tags into engine-facing collision roles. The
        // physics/gameplay crates consume only these generic roles, never game names.
        {
            let mut world = self.ctx.world.write();
            for entity in world.entities.values_mut() {
                let legacy_character_visual =
                    entity.tags.contains("RemyPart") || entity.tags.contains("ZombiePart");
                if legacy_character_visual {
                    entity.tags.insert("CharacterVisual".into());
                } else if entity.tags.contains("Player")
                    || entity.tags.contains("Enemy")
                    || entity.class_name == "BP_ZombieEnemy"
                {
                    entity.tags.insert("CharacterRoot".into());
                }
            }
        }
        // Track the active `.scene.json` file inside this project's `Content/` (if present)
        let active_lvl_name = self.ctx.world.read().level_name.clone();
        self.active_level_path =
            engine_core::level_streaming::LevelStreamingManager::resolve_level_file(
                &manifest.content_dir(),
                &active_lvl_name,
            )
            .filter(|p| p.starts_with(manifest.content_dir()));
        let floor_id = self
            .ctx
            .world
            .read()
            .entities
            .values()
            .find(|e| e.name.contains("Floor"))
            .map(|e| e.id);
        if let Some(fid) = floor_id {
            self.physics.add_body(
                fid,
                Vec3::new(0.0, -0.5, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [30.0, 0.5, 30.0],
                    },
                    ..Default::default()
                },
            );
        }

        // 2. Load Custom Classes & Persistent Asset Catalog (`Saved/asset_catalog.json`)
        let catalog_path = manifest.saved_dir().join("asset_catalog.json");
        if catalog_path.exists() {
            if let Ok(cat) =
                engine_core::asset_governance::AssetCatalog::load_from_file(&catalog_path)
            {
                *self.ctx.asset_catalog.write() = cat;
            }
        }
        let urban_path = manifest.saved_dir().join("urban_world_model.json");
        if urban_path.exists() {
            if let Ok(model) =
                engine_world::urban_model::UrbanWorldModel::load_from_file(&urban_path)
            {
                self.urban_world_editor.model = model;
            }
        }
        // M67-G: Auto-load canonical EditableWorldDocument (same file as PIE & standalone runtime!)
        let proj_dir = manifest.project_dir();
        if let Some(doc) =
            engine_world::world_doc_m66::EditableWorldDocument::try_load_from_project(&proj_dir)
        {
            {
                let mut mats = self.ctx.materials.write();
                for pm in engine_world::geometry_m65::GlbPbrMaterial::default_palette() {
                    if mats.get(&pm.name).is_none() {
                        let mut m = engine_core::material::Material::preset(
                            &pm.name,
                            engine_core::material::PhysicalSurfaceType::Concrete,
                        );
                        m.base_color = pm.base_color;
                        m.metallic = pm.metallic;
                        m.roughness = pm.roughness;
                        mats.insert(m);
                    }
                }
            }
            let _dm_ed = engine_assets::dragon_material_pipeline::apply_project_material_libraries(
                &self.ctx,
                &proj_dir,
            );
            {
            }
            let dist = doc.materialize_around([0.0, 0.0], 220.0, 80, 35);
            for mb in &dist.buildings {
                let pos = glam::Vec3::from_array(mb.local_translation);
                for (pi, (mat, mesh)) in mb.parts.iter().enumerate() {
                    let mid = format!("Building_{}_p{}", mb.building_id, pi);
                    self.ctx.insert_mesh(&mid, mesh.clone());
                    let mut ent = engine_core::world::Entity::new(&mid).with_mesh(&mid, mat);
                    ent.transform.position = pos;
                    self.ctx.world.write().spawn(ent);
                }
            }
            for road in &dist.roads {
                for (pi, (mat, mesh)) in road.parts.iter().enumerate() {
                    let mid = format!("Road_{}_p{}", road.road_id, pi);
                    self.ctx.insert_mesh(&mid, mesh.clone());
                    let ent = engine_core::world::Entity::new(&mid).with_mesh(&mid, mat);
                    self.ctx.world.write().spawn(ent);
                }
            }
            self.urban_world_editor.m66_path = Some(
                proj_dir
                    .join("Content")
                    .join("Data")
                    .join("palermo_production_world.rde_world.json"),
            );
            self.urban_world_editor.unsaved_changes = false;
            self.m66_world = Some(doc);
        }
        // Check crash-recovery autosave timestamp vs main.scene.json (§5)
        let autosave_p = manifest
            .saved_dir()
            .join("Autosave")
            .join("autosave.scene.json");
        let main_scene_p = manifest.scene_path();
        if autosave_p.exists() && main_scene_p.exists() {
            let auto_m = std::fs::metadata(&autosave_p)
                .and_then(|m| m.modified())
                .ok();
            let main_m = std::fs::metadata(&main_scene_p)
                .and_then(|m| m.modified())
                .ok();
            if auto_m > main_m {
                self.pro_editor.pending_autosave_recovery = Some(autosave_p);
            }
        }
        if let Ok(cls_txt) = std::fs::read_to_string(manifest.classes_path()) {
            if let Ok(reg) = serde_json::from_str(&cls_txt) {
                *self.ctx.classes.write() = reg;
            }
        }

        // 3. Load Blueprints
        let bp_dir = manifest.saved_dir().join("blueprints");
        {
            let mut bp_lib = self.blueprints.write();
            if let Ok(entries) = std::fs::read_dir(&bp_dir) {
                for e in entries.flatten() {
                    if let Ok(txt) = std::fs::read_to_string(e.path()) {
                        if let Ok(g) = serde_json::from_str::<BlueprintGraph>(&txt) {
                            bp_lib.insert(g);
                        }
                    }
                }
            }
            self.active_blueprint_name = bp_lib.graphs.keys().next().cloned().unwrap_or_default();
        }

        // 4. Load UI Widgets + Embedded Widget Blueprint Graphs (Saved/ui + Content/UI)
        for ui_dir in [
            manifest.saved_dir().join("ui"),
            manifest.content_dir().join("UI"),
        ] {
            if let Ok(entries) = std::fs::read_dir(&ui_dir) {
                for e in entries.flatten() {
                    let p = e.path();
                    if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                        if let Some(stem) = fname.strip_suffix(".ui.json") {
                            if let Ok(t) = UiTree::load_from_file(&p) {
                                self.ui_widgets.insert(stem.to_string(), t);
                            }
                        } else if let Some(stem) = fname.strip_suffix(".wbp.bp.json") {
                            if let Ok(txt) = std::fs::read_to_string(&p) {
                                if let Ok(g) = serde_json::from_str::<BlueprintGraph>(&txt) {
                                    self.widget_graphs.insert(stem.to_string(), g);
                                }
                            }
                        }
                    }
                }
            }
        }
        for wn in self.ui_widgets.keys() {
            self.widget_graphs
                .entry(wn.clone())
                .or_insert_with(|| Self::make_default_widget_graph(wn));
        }
        self.active_widget_name = self.ui_widgets.keys().next().cloned().unwrap_or_default();

        // 5. Load Custom Materials & Re-Upload All Material Albedo Textures to Vulkan GPU
        let mat_dir = manifest.saved_dir().join("materials");
        let proj_dir = manifest.project_dir();
        if let Ok(entries) = std::fs::read_dir(&mat_dir) {
            for e in entries.flatten() {
                if let Ok(txt) = std::fs::read_to_string(e.path()) {
                    if let Ok(mut m) = serde_json::from_str::<engine_core::material::Material>(&txt)
                    {
                        // Resolve all project-relative PBR texture paths cleanly even when opened via OS .eproj double-click!
                        let resolve_tex = |opt: &mut Option<String>| {
                            if let Some(tex) = opt.clone() {
                                let p = std::path::Path::new(&tex);
                                if p.is_relative() && proj_dir.join(p).is_file() {
                                    *opt = Some(proj_dir.join(p).to_string_lossy().into_owned());
                                    return;
                                }
                                if !p.exists() {
                                    if let Some(resolved) =
                                        engine_core::material_packs::resolve_engine_texture(p)
                                    {
                                        *opt = Some(resolved.to_string_lossy().into_owned());
                                        return;
                                    }
                                    if let Some(fname) = p.file_name() {
                                        let cand =
                                            proj_dir.join("Content").join("Textures").join(fname);
                                        if cand.exists() {
                                            *opt = Some(cand.to_string_lossy().to_string());
                                        }
                                    }
                                }
                            }
                        };
                        resolve_tex(&mut m.albedo_texture);
                        resolve_tex(&mut m.normal_texture);
                        resolve_tex(&mut m.metallic_roughness_texture);
                        resolve_tex(&mut m.emissive_texture);
                        self.ctx.materials.write().insert(m);
                    }
                }
            }
        }

        // 5b. Re-hydrate Procedural / External Asset Meshes referenced by the loaded Scene
        let has_remy = self.ctx.world.read().find_by_name("Remy_Player").is_some();

        self.instrument_grip = None;
        self.player_limiters.clear();
        if has_remy {
            let (parts, rscale, skel, clips, sm) = Self::load_remy_or_fallback_rig_for_project(
                &self.ctx,
                manifest.content_dir().parent(),
            );
            let rig_config = std::fs::read(manifest.content_dir().join("Data/protagonist.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
            self.instrument_grip = rig_config.as_ref()
                .and_then(|cfg| serde_json::from_value(cfg.get("instrument_grip")?.clone()).ok());
            self.pie_attack_segments_s = rig_config
                .as_ref()
                .and_then(|cfg| {
                    serde_json::from_value(cfg.get("attack_segments_s")?.clone()).ok()
                })
                .unwrap_or_default();
            self.pie_stride_speeds.clear();
            self.pie_prev_player_pose = None;
            self.pie_smoothed_foot_ik_weight = 0.0;
            self.pie_landing_elapsed_s = 10.0;
            let limit_strain = rig_config.as_ref()
                .and_then(|cfg| cfg.get("limit_skin_strain")?.as_bool())
                .unwrap_or(false);
            if limit_strain {
                for (name, mesh, _) in &parts {
                    self.player_limiters.insert(
                        name.clone(),
                        engine_animation::player_skin::StrainLimiter::new(mesh),
                    );
                }
            }
            self.player_rig_parts = parts;
            self.player_rig_scale = rscale;
            let remy_root_id = { self.ctx.world.read().find_by_name("Remy_Player").map(|e| e.id) };
            if let Some(root_id) = remy_root_id {
                let mut w = self.ctx.world.write();
                if let Some(root) = w.get_mut(root_id) {
                    root.transform.scale = glam::Vec3::splat(rscale);
                }
                let expected_meshes: std::collections::HashSet<&str> = self
                    .player_rig_parts
                    .iter()
                    .map(|(k, _, _)| k.as_str())
                    .collect();
                let current_mismatch = w
                    .entities
                    .values()
                    .filter(|e| e.parent == Some(root_id) || e.tags.contains("RemyPart"))
                    .any(|e| !e.mesh.as_deref().is_some_and(|m| expected_meshes.contains(m)));
                if current_mismatch {
                    let old_children: Vec<engine_core::world::EntityId> = w
                        .entities
                        .values()
                        .filter(|e| e.parent == Some(root_id) || e.tags.contains("RemyPart"))
                        .map(|e| e.id)
                        .collect();
                    for cid in old_children {
                        w.despawn(cid);
                    }
                    for (idx, (mkey, _, mat_name)) in self.player_rig_parts.iter().enumerate() {
                        let mut child = engine_core::world::Entity::new(format!("Remy_Part_{idx}"))
                            .with_mesh(mkey.clone(), mat_name.clone());
                        child.parent = Some(root_id);
                        child.tags.insert("RemyPart".into());
                        w.spawn(child);
                    }
                }
            }
            self.set_mannequin_skeleton(skel);
            let _ = self
                .character_debug
                .load_project_movement_profile(&manifest.project_dir());
            self.mannequin_clips = clips;
            self.mannequin_sm = sm;

            // Load & retarget any Mixamo Binary FBX clips from `Content/Animations/Mixamo/` onto Remy's skeleton!
            let mixamo_dir = manifest.content_dir().join("Animations").join("Mixamo");
            if let Ok(entries) = std::fs::read_dir(&mixamo_dir) {
                for entry in entries.flatten() {
                    let fp = entry.path();
                    if !fp
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("fbx"))
                    {
                        continue;
                    }
                    let stem = fp
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Anim")
                        .replace('_', "");
                    let clip_key_owned = format!("{stem}_FBX_Raw");
                    let clip_key = clip_key_owned.as_str();
                    let looping = stem.to_lowercase().contains("playing")
                        || stem.to_lowercase().contains("idle");
                    if let Ok((_, mut clip, rep)) =
                        engine_assets::fbx_binary_anim::import_binary_fbx_animation(
                            &fp,
                            Some(clip_key),
                            Some(&self.mannequin_skel),
                        )
                    {
                        clip.looping = looping;
                        // M49 FBX Rig Safety: normalize centimeter/meter unit mismatches on Hips/Pelvis
                        // and lock all non-root child bone local translations & scales to bind pose!
                        for (bi, bone) in self.mannequin_skel.bones.iter().enumerate() {
                            let nl = bone.name.to_lowercase();
                            let bind_t = bone.local_bind_pose.translation;
                            let bind_s = bone.local_bind_pose.scale;
                            if let Some(kfs) = clip.tracks.get_mut(&bi) {
                                if bi == 0 || nl.contains("hips") || nl.contains("pelvis") {
                                    let a = bind_t.y * 0.90;
                                    let b = bind_t.y * 1.16;
                                    let (min_y, max_y) = if a <= b { (a, b) } else { (b, a) };
                                    let first_len = kfs.first().map_or(0.0, |k| k.transform.translation.length());
                                    let bind_len = bind_t.length().max(1e-4);
                                    let unit_scale = if first_len > bind_len * 4.0 {
                                        bind_len / first_len
                                    } else {
                                        1.0
                                    };
                                    for kf in kfs.iter_mut() {
                                        kf.transform.translation.x = bind_t.x;
                                        kf.transform.translation.z = bind_t.z;
                                        kf.transform.translation.y =
                                            (kf.transform.translation.y * unit_scale).clamp(min_y, max_y);
                                        kf.transform.scale = bind_s;
                                    }
                                } else {
                                    for kf in kfs.iter_mut() {
                                        kf.transform.translation = bind_t;
                                        kf.transform.scale = bind_s;
                                    }
                                }
                            }
                        }
                        let imported_tracks = if rep.retargeted_tracks > 0 {
                            rep.retargeted_tracks
                        } else {
                            rep.animated_tracks
                        };
                        self.ctx.logger.info(
                            "FBX-Anim",
                            format!(
                                "Imported '{}' (FBX v{}, {} tracks, {} kfs, {:.2}s @ {:.0} FPS) -> '{}'",
                                fp.display(), rep.fbx_version, imported_tracks, rep.total_keyframes, rep.duration_s, rep.estimated_fps, clip_key
                            ),
                        );
                        self.mannequin_sm
                            .state_clips
                            .insert(clip_key.to_string(), clip_key.to_string());
                        self.mannequin_clips.insert(clip_key.to_string(), clip);
                    }
                }
                for (state_key, clip_name) in [
                    ("JumpStart", "JumpStart"),
                    ("Jump", "Jump"),
                    ("JumpApex", "JumpApex"),
                    ("Fall", "Fall"),
                    ("LandLight", "LandLight"),
                    ("LandHeavy", "LandHeavy"),
                    ("Death", "DeathBackward"),
                    ("Knockdown", "Knockdown"),
                    ("GetUpSupine", "GetUpSupine"),
                    ("GetUpProne", "GetUpProne"),
                    ("GuitarCarryIdle", "GuitarCarryIdle"),
                ] {
                    if self.mannequin_clips.contains_key(clip_name) {
                        self.mannequin_sm
                            .state_clips
                            .insert(state_key.into(), clip_name.into());
                    }
                }
            }
            if let Some(r) = self.renderer.as_mut() {
                Self::load_remy_gpu_textures(&self.ctx, r);
                self.mannequin_sm.current_state = "Idle".into();
                self.mannequin_sm.current_time = 0.0;
                self.mannequin_sm.blend_from_state = None;
                self.mannequin_sm.blend_elapsed = 0.0;
                self.mannequin_sm.set_param("Speed", 0.0);
                let mut init_poses = self.mannequin_sm.update(
                    0.0,
                    &self.mannequin_clips,
                    &self.mannequin_skel,
                    None,
                );
                engine_animation::player_skin::preserve_limb_lengths(
                    &self.mannequin_skel,
                    &mut init_poses,
                );
                engine_animation::procedural_ik::apply_twist_and_anatomical_constraints(
                    &self.mannequin_skel,
                    &mut init_poses,
                );
                let init_mats = self.mannequin_skel.compute_skin_matrices(&init_poses);
                for (mesh_key, base_mesh, _) in &self.player_rig_parts {
                    r.queue_skin_pose(mesh_key, base_mesh, &init_mats);
                }
            }
            // If `Remy_Player` was created from a data-driven spec without child Mixamo parts,
            // attach all 7 real 67-bone Mixamo mesh parts directly onto `Remy_Player`!
            let remy_needs_parts = {
                let w = self.ctx.world.read();
                w.find_by_name("Remy_Player")
                    .map(|root| !w.entities.values().any(|c| c.parent == Some(root.id)))
                    .unwrap_or(false)
            };
            if remy_needs_parts && !self.player_rig_parts.is_empty() {
                let mut w = self.ctx.world.write();
                if let Some(root_id) = w.find_by_name("Remy_Player").map(|e| e.id) {
                    if let Some(root_e) = w.get_mut(root_id) {
                        root_e.mesh = None;
                        root_e.material = None;
                        root_e.transform.scale = Vec3::splat(self.player_rig_scale);
                    }
                    for (idx, (mesh_key, _, mat_name)) in self.player_rig_parts.iter().enumerate() {
                        let mut child = Entity::new(format!("Remy_Part_{}", idx))
                            .with_class("SkeletalMeshComponent")
                            .with_mesh(mesh_key.clone(), mat_name.clone())
                            .with_tag("PlayerPart");
                        child.parent = Some(root_id);
                        w.spawn(child);
                    }
                }
            }
            if manifest.template == "SurvivalHorror" {
                self.re_fixed_camera_mode = true;
                self.configure_survival_horror_anim_mode();
                self.bt_editor.install_zombie_behavior_tree();
                self.install_zombie_enemy_blueprint();
                #[cfg(feature = "plugin_survival_horror")]
                {
                    self.remake_inventory =
                        plugin_survival_horror::RemakeInventory::default_mansion_loadout();
                    crate::templates::hotel_room::register_hotel_room_assets(&self.ctx);
                    self.load_horror_saves_and_options();
                    let needs_re0_menu_upgrade = self
                        .ui_widgets
                        .get("WBP_MainMenu")
                        .map(|t| !t.widgets.values().any(|w| w.name == "RE0_OrganicBackdrop"))
                        .unwrap_or(true);
                    if needs_re0_menu_upgrade {
                        self.ui_widgets.insert(
                            "WBP_MainMenu".into(),
                            crate::app::horror_main_menu::build_horror_main_menu_widget_blueprint(
                                &manifest.name,
                            ),
                        );
                    }
                    let needs_re0_graph_upgrade = self
                        .widget_graphs
                        .get("WBP_MainMenu")
                        .map(|g| g.functions.len() < 8)
                        .unwrap_or(true);
                    if needs_re0_graph_upgrade {
                        let mg = crate::app::horror_main_menu::make_horror_main_menu_widget_graph();
                        self.widget_graphs.insert("WBP_MainMenu".into(), mg.clone());
                        let mut ctrl_menu = mg;
                        ctrl_menu.name = "BP_MainMenuController".into();
                        self.blueprints.write().insert(ctrl_menu);
                    }
                    if !self
                        .blueprints
                        .read()
                        .graphs
                        .contains_key("BP_MainMenuController")
                    {
                        let mut ctrl_menu =
                            crate::app::horror_main_menu::make_horror_main_menu_widget_graph();
                        ctrl_menu.name = "BP_MainMenuController".into();
                        self.blueprints.write().insert(ctrl_menu);
                    }
                }
                // Auto-provision the dark 3D Hotel Room (`HotelRoom_204`) locally inside `Horror_Game`
                // on first open (100% local inside the project's Content/SurvivalHorror/Maps/, never in Git!)
                if manifest.name.eq_ignore_ascii_case("Horror_Game") {
                    let hotel_map_path = manifest
                        .content_dir()
                        .join("SurvivalHorror")
                        .join("Maps")
                        .join("HotelRoom_204.scene.json");
                    if !hotel_map_path.exists() {
                        let hotel_json =
                            crate::templates::hotel_room::build_hotel_room_204_into_world(self);
                        if !hotel_json.is_empty() {
                            let _ = write_atomic_str(&hotel_map_path, &hotel_json);
                            let _ = write_atomic_str(
                                &manifest.saved_dir().join("main.scene.json"),
                                &hotel_json,
                            );
                            self.active_level_path = Some(hotel_map_path);
                        }
                        if let Some(gm) =
                            self.blueprints.write().graphs.get_mut("BP_HorrorGameMode")
                        {
                            gm.variables.insert(
                                "StartLevelName".into(),
                                serde_json::json!("HotelRoom_204"),
                            );
                            if let Some(v) =
                                gm.var_defs.iter_mut().find(|v| v.name == "StartLevelName")
                            {
                                v.default_value = serde_json::json!("HotelRoom_204");
                            } else {
                                let mut v = engine_scripting::BlueprintVariable::new(
                                    "StartLevelName",
                                    engine_scripting::PinType::String,
                                );
                                v.default_value = serde_json::json!("HotelRoom_204");
                                v.category = "Maps".into();
                                v.tooltip = "Mappa iniziale per Nuova Partita".into();
                                gm.add_variable(v);
                            }
                        }
                        #[cfg(feature = "plugin_survival_horror")]
                        {
                            self.remake_inventory =
                                plugin_survival_horror::RemakeInventory::hotel_intro_loadout();
                        }
                        self.horror_pistol_equipped = false;
                        self.horror_ammo = 0;
                    } else {
                        // If `HotelRoom_204` is already on disk but has no linked CameraActors yet,
                        // install the 4 atmospheric Hotel Room cameras + triggers cleanly once (preserving future edits!).
                        let needs_hotel_cams =
                            {
                                let w = self.ctx.world.read();
                                w.level_name.eq_ignore_ascii_case("HotelRoom_204")
                                    && (!w.entities.values().any(|e| {
                                        e.camera.is_some() || e.class_name == "CameraActor"
                                    }) || !w.entities.values().any(|e| {
                                        e.cutscene.is_some() || e.class_name == "CutsceneActor"
                                    }))
                            };
                        if needs_hotel_cams {
                            crate::templates::hotel_room::spawn_hotel_room_204_cameras_and_triggers(
                                &mut self.ctx.world.write(),
                            );
                            if let Ok(updated_json) =
                                serde_json::to_string_pretty(&*self.ctx.world.read())
                            {
                                let _ = write_atomic_str(&hotel_map_path, &updated_json);
                                let _ = write_atomic_str(
                                    &manifest.saved_dir().join("main.scene.json"),
                                    &updated_json,
                                );
                            }
                        }
                        let bp_dir = manifest.saved_dir().join("blueprints");
                        let _ = std::fs::create_dir_all(&bp_dir);
                        let persist_bp = |bp: &engine_scripting::BlueprintGraph| {
                            if let Ok(js) = serde_json::to_string_pretty(bp) {
                                let _ = write_atomic_str(
                                    &bp_dir.join(format!("{}.bp.json", bp.name)),
                                    &js,
                                );
                            }
                        };
                        if !self
                            .blueprints
                            .read()
                            .graphs
                            .contains_key("BP_Level_HotelRoom204")
                        {
                            let lb =
                                crate::templates::hotel_room::make_hotel_room_level_blueprint();
                            persist_bp(&lb);
                            self.blueprints.write().insert(lb);
                        }
                        #[cfg(feature = "plugin_survival_horror")]
                        if !self.blueprints.read().graphs.contains_key("BP_MainMenu") {
                            let mm_bp = crate::app::horror_main_menu::make_bp_main_menu_actor();
                            persist_bp(&mm_bp);
                            self.blueprints.write().insert(mm_bp);
                        }
                        if let Some(ctrl) =
                            self.blueprints.read().graphs.get("BP_MainMenuController")
                        {
                            if !bp_dir.join("BP_MainMenuController.bp.json").is_file() {
                                persist_bp(ctrl);
                            }
                        }
                        // Ensure `MainMenu.scene.json` exists in `Content/SurvivalHorror/Maps/` (right next to `HotelRoom_204.scene.json`!)
                        #[cfg(feature = "plugin_survival_horror")]
                        {
                            let sh_main_menu = manifest
                                .content_dir()
                                .join("SurvivalHorror")
                                .join("Maps")
                                .join("MainMenu.scene.json");
                            if !sh_main_menu.is_file() {
                                let mm_world =
                                    crate::app::horror_main_menu::build_main_menu_level_world();
                                if let Ok(mm_json) = serde_json::to_string_pretty(&mm_world) {
                                    let _ = write_atomic_str(&sh_main_menu, &mm_json);
                                }
                            }
                        }
                    }
                }
                // Auto-upgrade legacy `InventoryModal` saved in older Survival Horror projects
                // to the new Resident Evil Remake Widget Blueprint (`REmake_InventoryRoot`).
                #[cfg(feature = "plugin_survival_horror")]
                {
                    let needs_remake_upgrade = self
                        .ui_widgets
                        .get("WBP_Inventory")
                        .map(|t| !t.widgets.values().any(|w| w.name == "RollerBar_Divider"))
                        .unwrap_or(true);
                    if needs_remake_upgrade {
                        self.ui_widgets.insert(
                            "WBP_Inventory".into(),
                            crate::app::remake_inventory_ui::build_remake_inventory_widget_blueprint(),
                        );
                    }
                    // Upgrade `WBP_Inventory` Graph & expose `BP_REmakeInventoryController` in Blueprints folder!
                    let needs_graph_upgrade = self
                        .widget_graphs
                        .get("WBP_Inventory")
                        .map(|g| g.functions.len() < 8)
                        .unwrap_or(true);
                    if needs_graph_upgrade {
                        let g =
                            crate::app::remake_inventory_ui::make_remake_inventory_widget_graph();
                        self.widget_graphs.insert("WBP_Inventory".into(), g.clone());
                        let mut ctrl_bp = g;
                        ctrl_bp.name = "BP_REmakeInventoryController".into();
                        self.blueprints.write().insert(ctrl_bp);
                    }
                }
                // Register all saved Blueprint Interface assets into ClassRegistry so they appear in Class Settings -> Interfaces!
                {
                    let bps = self.blueprints.read();
                    let mut reg = self.ctx.classes.write();
                    for g in bps.graphs.values() {
                        if g.parent_class == "Interface" || g.parent_class == "BlueprintInterface" {
                            let methods = g
                                .functions
                                .iter()
                                .map(|f| {
                                    engine_core::actor_class::InterfaceMethodDef::new(
                                        &f.name,
                                        format!(
                                            "BPI method ({} in, {} out)",
                                            f.inputs.len(),
                                            f.outputs.len()
                                        ),
                                    )
                                })
                                .collect();
                            reg.register_interface(
                                engine_core::actor_class::BlueprintInterfaceDef {
                                    name: g.name.clone(),
                                    description: format!("Blueprint Interface {}", g.name),
                                    methods,
                                },
                            );
                        }
                    }
                }
                let zombie_roots: Vec<(engine_core::world::EntityId, Vec3)> = self
                    .ctx
                    .world
                    .read()
                    .entities
                    .values()
                    .filter(|e| {
                        e.class_name == "BP_ZombieEnemy"
                            || (e.tags.iter().any(|t| t == "Zombie")
                                && !e.tags.iter().any(|t| t == "ZombiePart"))
                    })
                    .map(|e| (e.id, e.transform.position))
                    .collect();
                for (idx, (zid, zpos)) in zombie_roots.into_iter().enumerate() {
                    if let Some(rig) = crate::app::zombie_enemy::ZombieEnemyRig::load_and_spawn(
                        &self.ctx,
                        self.renderer.as_mut(),
                        idx + 1,
                        zpos,
                        Some(zid),
                    ) {
                        self.zombie_enemies.push(rig);
                    }
                }
            }
            match manifest.template.as_str() {
                "ThirdPerson" => {
                    if !self
                        .blueprints
                        .read()
                        .graphs
                        .contains_key("BP_ThirdPersonCharacter")
                    {
                        self.install_third_person_full_blueprints();
                    }
                }
                "FirstPerson" => {
                    if !self
                        .blueprints
                        .read()
                        .graphs
                        .contains_key("BP_FirstPersonCharacter")
                    {
                        self.install_first_person_full_blueprints();
                    }
                }
                "SurvivalHorror" => {
                    // Bind `Remy_Player` in the scene directly to `BP_HorrorSurvivor`
                    {
                        let mut w = self.ctx.world.write();
                        if let Some(pid) = w.find_by_name("Remy_Player").map(|e| e.id) {
                            if let Some(pe) = w.get_mut(pid) {
                                if pe.class_name == "BP_ThirdPersonCharacter"
                                    || pe.class_name == "Character"
                                {
                                    pe.class_name = "BP_HorrorSurvivor".into();
                                }
                            }
                        }
                    }
                    let needs_survivor_upgrade = {
                        let bps = self.blueprints.read();
                        match bps.graphs.get("BP_HorrorSurvivor") {
                            None => true,
                            Some(g) => g.functions.is_empty() || g.parent_class != "Character",
                        }
                    };
                    if !self
                        .blueprints
                        .read()
                        .graphs
                        .contains_key("BP_HorrorSurvivor")
                    {
                        self.install_survival_horror_full_blueprints();
                    } else if needs_survivor_upgrade {
                        // Preserve any user-edited default variable values while upgrading the old 4-node stub
                        // to the full Character Blueprint with 3D Remy Viewport, Functions & Macro!
                        let saved_vars: Vec<(String, serde_json::Value)> = self
                            .blueprints
                            .read()
                            .graphs
                            .get("BP_HorrorSurvivor")
                            .map(|g| {
                                g.var_defs
                                    .iter()
                                    .map(|v| (v.name.clone(), v.default_value.clone()))
                                    .collect()
                            })
                            .unwrap_or_default();
                        self.install_horror_survivor_character_blueprint();
                        if !saved_vars.is_empty() {
                            if let Some(g) =
                                self.blueprints.write().graphs.get_mut("BP_HorrorSurvivor")
                            {
                                for (k, val) in saved_vars {
                                    g.variables.insert(k.clone(), val.clone());
                                    if let Some(vd) = g.var_defs.iter_mut().find(|v| v.name == k) {
                                        vd.default_value = val;
                                    }
                                }
                            }
                        }
                    } else if self.ctx.classes.read().get("BP_HorrorSurvivor").is_none() {
                        // Ensure ClassDef registration even when graph was loaded from Saved/blueprints.json
                        let mut cls = engine_core::actor_class::ClassDef::new(
                            "BP_HorrorSurvivor",
                            Some("Character"),
                            engine_core::actor_class::ClassCategory::Custom,
                            "Personaggio Giocabile Survival Horror (Remy): Tank Controls, Pistola 9mm, Pugnale Difensivo [V], Torcia [F], Inventario REmake e Telecamere Fisse.",
                        );
                        cls.icon = "HS".into();
                        cls.color = [56, 168, 250];
                        cls.blueprint_name = Some("BP_HorrorSurvivor".into());
                        cls.folder = "Blueprints".into();
                        self.ctx
                            .classes
                            .write()
                            .classes
                            .insert("BP_HorrorSurvivor".into(), cls);
                    }
                }
                "StarterBase" => {
                    if !self
                        .blueprints
                        .read()
                        .graphs
                        .contains_key("BP_StarterCharacter")
                    {
                        self.install_starter_base_blueprints();
                    }
                }
                _ => {}
            }
        }

        // Re-hydrate any user-imported 3D models & UE5 Enhanced Input assets (`.ia.json` / `.imc.json`) inside `projects/<Name>/Content/`
        let content_root = manifest.content_dir();
        {
            let mut ei_stack = vec![content_root.clone()];
            let mut ei_guard = self.ctx.enhanced_input.write();
            while let Some(dir) = ei_stack.pop() {
                if let Ok(rd) = std::fs::read_dir(&dir) {
                    for ent in rd.flatten() {
                        let p = ent.path();
                        if p.is_dir() {
                            ei_stack.push(p);
                        } else if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                            if fname.ends_with(".ia.json") {
                                if let Ok(txt) = std::fs::read_to_string(&p) {
                                    if let Ok(ia) = serde_json::from_str::<
                                        engine_core::enhanced_input::InputAction,
                                    >(&txt)
                                    {
                                        ei_guard.register_action(ia);
                                    }
                                }
                            } else if fname.ends_with(".imc.json") {
                                if let Ok(txt) = std::fs::read_to_string(&p) {
                                    if let Ok(imc) = serde_json::from_str::<
                                        engine_core::enhanced_input::InputMappingContext,
                                    >(&txt)
                                    {
                                        ei_guard.register_context(imc);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let rebind_path = manifest.saved_dir().join("input_rebindings.json");
            if rebind_path.is_file() {
                if let Ok(rb) =
                    engine_core::enhanced_input::InputRebindingProfile::load_from_file(&rebind_path)
                {
                    ei_guard.rebindings = rb;
                }
            }
        }
        if let Ok(folders) = std::fs::read_dir(&content_root) {
            for f_entry in folders.flatten() {
                if f_entry.path().is_dir() {
                    if let Ok(files) = std::fs::read_dir(f_entry.path()) {
                        for file in files.flatten() {
                            let fp = file.path();
                            if engine_assets::classify_asset_path(&fp)
                                == engine_assets::ImportedAssetKind::Model3D
                            {
                                match engine_assets::import_model(&fp) {
                                    Ok(bundle) => {
                                        // A copied/imported model can be referenced by a saved scene
                                        // before the project has an authored material override.
                                        let mut materials = self.ctx.materials.write();
                                        for material in bundle.materials {
                                            if materials.get(&material.name).is_none() {
                                                materials.insert(material);
                                            }
                                        }
                                        drop(materials);
                                        let mut reg = self.ctx.asset_registry.write();
                                        for md in bundle.meshes {
                                            if !reg.contains_mesh(&md.name) {
                                                reg.register_mesh(md.name.clone(), md, false);
                                            }
                                        }
                                    }
                                    Err(error) => self.ctx.logger.warn(
                                        "Assets",
                                        format!("Could not reload {}: {error:#}", fp.display()),
                                    ),
                                }
                            }
                        }
                    }
                }
            }
        }

        // 5c. Generic Urban LiDAR Tile & Action RPG Hydration (zero game hardcoding!)
        self.action_rpg
            .load_from_project_dir(&manifest.project_dir(), &manifest.name);
        for error in [
            self.action_rpg.unarmed_combo_load_error.as_ref(),
            self.action_rpg.weapon_combo_load_error.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            self.ctx.logger.error(
                "ComboAsset",
                format!("Failed to load combo graph; default is in use: {error}"),
            );
        }
        {
            let mut cockpit_mat = engine_core::material::Material::preset(
                "mat_vehicle_cockpit_pbr",
                engine_core::material::PhysicalSurfaceType::Plastic,
            );
            cockpit_mat.base_color = [1.0, 1.0, 1.0, 1.0];
            cockpit_mat.metallic = 0.16;
            cockpit_mat.roughness = 0.34;
            cockpit_mat.shading_model = engine_core::material::MaterialShadingModel::ClearCoat;
            self.ctx.materials.write().insert(cockpit_mat);

            let mut reg = self.ctx.asset_registry.write();
            for item in &self.action_rpg.item_catalog.items {
                if let Some(ref sock) = item.socket_attachment {
                    if let Some(ref mkey) = sock.mesh_key {
                        if !reg.contains_mesh(mkey) {
                            let part0_key = format!("{mkey}_p0");
                            let aliased = reg.peek_mesh_by_name(&part0_key).map(|arc| {
                                let mut md = (*arc).clone();
                                md.name = mkey.clone();
                                if let Some(ref mat) = sock.material_name {
                                    md.material_name = mat.clone();
                                }
                                md
                            });
                            if let Some(md) = aliased {
                                reg.register_mesh(mkey.clone(), md, false);
                            } else if let Some(ref rel_path) = sock.mesh_asset_path {
                                let full = manifest.project_dir().join(rel_path);
                                if let Ok(bundle) = engine_assets::import_model(&full) {
                                    if let Some(mut md) = bundle.meshes.into_iter().next() {
                                        md.name = mkey.clone();
                                        if let Some(ref mat) = sock.material_name {
                                            md.material_name = mat.clone();
                                        }
                                        reg.register_mesh(mkey.clone(), md, false);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let hd_cockpit = reg.peek_mesh_by_name("mesh_racing_cockpit_p0").map(|arc| {
                let mut md = (*arc).clone();
                md.name = "mesh_racing_cockpit".into();
                md.material_name = "mat_vehicle_cockpit_pbr".into();
                md
            });
            reg.register_mesh(
                "mesh_racing_cockpit",
                hd_cockpit.unwrap_or_else(
                    engine_world::urban_tile_importer::build_city_car_cockpit_fallback_mesh,
                ),
                false,
            );
            let hd_wheel = reg
                .peek_mesh_by_name("mesh_racing_steering_wheel_p0")
                .map(|arc| {
                    let mut md = (*arc).clone();
                    md.name = "mesh_racing_steering_wheel".into();
                    md.material_name = "mat_vehicle_cockpit_pbr".into();
                    md
                });
            reg.register_mesh(
                "mesh_racing_steering_wheel",
                hd_wheel.unwrap_or_else(
                    engine_world::urban_tile_importer::build_city_car_steering_wheel_fallback_mesh,
                ),
                false,
            );
            reg.register_mesh(
                "sky_dome",
                engine_world::urban_tile_importer::build_sky_dome_mesh(560.0),
                false,
            );
            reg.register_mesh(
                "mesh_city_car",
                engine_world::urban_tile_importer::build_city_car_mesh(),
                false,
            );
            reg.register_mesh(
                "mesh_city_car_wheel",
                engine_world::urban_tile_importer::build_city_car_wheel_mesh(),
                false,
            );
            reg.register_mesh(
                "mesh_city_scooter",
                engine_world::urban_tile_importer::build_scooter_mesh(),
                false,
            );
            reg.register_mesh(
                "mesh_city_scooter_wheel",
                engine_world::urban_tile_importer::build_city_scooter_wheel_mesh(),
                false,
            );
            reg.register_mesh(
                "mesh_sicilian_palm",
                engine_world::urban_tile_importer::build_palm_tree_mesh(),
                false,
            );
            reg.register_mesh(
                "mesh_urban_bench",
                engine_world::urban_tile_importer::build_urban_bench_mesh(),
                false,
            );
            reg.register_mesh(
                "mesh_bus_stop",
                engine_world::gis_fusion::build_bus_stop_mesh(),
                false,
            );
        }

        // Keep procedural urban vehicle wheels & untinted 3D racing cockpits independently transformable.
        // The source scene stores only the chassis, so hydrate children without changing project assets.
        let city_car_ids = {
            let mut world = self.ctx.world.write();
            let mut car_ids = Vec::new();
            let vehicles = world
                .entities
                .values()
                .filter_map(|entity| {
                    let is_car = entity.mesh.as_deref() == Some("mesh_city_car");
                    let (wheel_mesh, radius, centers) = match entity.mesh.as_deref()? {
                        "mesh_city_car" => (
                            "mesh_city_car_wheel",
                            0.34,
                            &engine_world::urban_tile_importer::CITY_CAR_WHEEL_CENTERS[..],
                        ),
                        "mesh_city_scooter" => (
                            "mesh_city_scooter_wheel",
                            0.125,
                            &engine_world::urban_tile_importer::CITY_SCOOTER_WHEEL_CENTERS[..],
                        ),
                        _ => return None,
                    };
                    if is_car {
                        car_ids.push(entity.id);
                    }
                    Some((entity.id, entity.name.clone(), wheel_mesh, radius, centers))
                })
                .collect::<Vec<_>>();
            for (parent, name, wheel_mesh, radius, centers) in vehicles {
                let existing = world.entities.values().any(|entity| {
                    entity.parent == Some(parent) && entity.tags.contains("VehicleWheel")
                });
                if existing {
                    continue;
                }
                for (index, center) in centers.iter().enumerate() {
                    let mut wheel =
                        engine_core::world::Entity::new(format!("{name}_Wheel_{index}"));
                    wheel.class_name = "StaticMeshActor".into();
                    wheel.persistent = false;
                    wheel.parent = Some(parent);
                    wheel.mesh = Some(wheel_mesh.into());
                    wheel.transform.position = glam::Vec3::from_array(*center);
                    wheel.tags.extend([
                        "VehicleWheel".into(),
                        "NoCollision".into(),
                        "NoSave".into(),
                    ]);
                    wheel.components.insert("VehicleWheel".into(), serde_json::json!({"index": index, "radius": radius, "phase": 0.0, "base_y": center[1]}));
                    world.spawn(wheel);
                }
            }
            car_ids
        };
        for car_id in city_car_ids {
            attach_hd_car_cockpit_children(&self.ctx, car_id);
        }

        // Hydrate multi-source GIS procedural urban details (Sidewalks & 3D Balconies) if `gis_fusion_config.json` exists
        let gis_cfg_path = manifest
            .content_dir()
            .join("Data")
            .join("gis_fusion_config.json");
        if let Ok(gis_txt) = std::fs::read_to_string(&gis_cfg_path) {
            if let Ok(gcfg) = serde_json::from_str::<serde_json::Value>(&gis_txt) {
                let lat = gcfg["origin_wgs84"][0].as_f64().unwrap_or(0.0);
                let lon = gcfg["origin_wgs84"][1].as_f64().unwrap_or(0.0);
                let elev = gcfg["origin_elevation_m"].as_f64().unwrap_or(0.0);
                let rad = gcfg["radius_m"].as_f64().unwrap_or(280.0) as f32;
                let mut gws = engine_world::gis_fusion::GisFusionWorkspace::new(
                    engine_world::gis_fusion::GeoOriginMetric::new(lat, lon, elev),
                    rad,
                );
                if let Some(rel) = gcfg["osm_source"]["file"].as_str() {
                    if let Ok(osm_txt) = std::fs::read_to_string(manifest.project_dir().join(rel)) {
                        let meta = engine_world::gis_fusion::GisSourceMetadata {
                            source_id: "osm_live".into(),
                            name: "OSM".into(),
                            url: "".into(),
                            license: "ODbL 1.0".into(),
                            share_alike_database: true,
                            publication_date: "2026".into(),
                            survey_date: "2026".into(),
                            crs: "EPSG:4326".into(),
                            status: "imported".into(),
                            features_imported: 0,
                        };
                        let _ = gws.ingest_osm_json(&osm_txt, meta);
                    }
                }
                let art = gws.build_urban_artifacts("ProjectGIS", 0, 0.0);
                // Keep sidewalks from OSM; `urban_balconies` is now generated strictly from the unified
                // single-source-of-truth `building_arch` facade anchors inside `urban_tile_importer` (zero floating objects!).
                self.ctx
                    .insert_mesh(art.sidewalks_mesh.name.clone(), art.sidewalks_mesh);
            }
        }

        let urban_cfg_path = manifest
            .content_dir()
            .join("Data")
            .join("urban_lidar_config.json");
        if let Ok(cfg_txt) = std::fs::read_to_string(&urban_cfg_path) {
            if let Ok(cfg) = serde_json::from_str::<serde_json::Value>(&cfg_txt) {
                if let Some(mut streamer) =
                    engine_world::urban_tile_importer::CityStreamingManager::from_config(
                        &cfg,
                        &manifest.project_dir(),
                    )
                {
                    let rad = streamer.stream_radius_m;
                    if streamer.enabled {
                        let total_indexed = streamer.indexed_tiles.len();
                        if let Ok(district) = streamer.stream_around([0.0, 0.0]) {
                            let mut reg = self.ctx.asset_registry.write();
                            reg.register_mesh(
                                district.terrain_mesh.name.clone(),
                                district.terrain_mesh,
                                false,
                            );
                            reg.register_mesh(
                                district.roofs_mesh.name.clone(),
                                district.roofs_mesh,
                                false,
                            );
                            reg.register_mesh(
                                district.roads_mesh.name.clone(),
                                district.roads_mesh,
                                false,
                            );
                            let has_arch_mesh = !district.arch_components_mesh.vertices.is_empty();
                            let arch_mesh_name = district.arch_components_mesh.name.clone();
                            reg.register_mesh(
                                district.arch_components_mesh.name.clone(),
                                district.arch_components_mesh,
                                false,
                            );
                            for (_, bm) in district.buildings_by_mat {
                                reg.register_mesh(bm.name.clone(), bm, false);
                            }
                            drop(reg);
                            register_streamed_surfaces(&self.ctx, district.surface_meshes);
                            register_urban_detail_mesh(
                                &self.ctx,
                                district.props_mesh,
                                "Urban_Tile_Props",
                            );
                            register_urban_detail_mesh(
                                &self.ctx,
                                district.fences_mesh,
                                "Urban_Tile_Fences",
                            );
                            if has_arch_mesh {
                                // Ensure a neutral white vertex-colored material & active scene entity exist for 3D architectural details!
                                let mut m = engine_core::material::Material::preset(
                                    "mat_urban_arch_vertex",
                                    engine_core::material::PhysicalSurfaceType::Rock,
                                );
                                m.base_color = [1.0, 1.0, 1.0, 1.0];
                                m.roughness = 0.72;
                                m.metallic = 0.08;
                                self.ctx.materials.write().insert(m);
                                let mut w = self.ctx.world.write();
                                let already = w
                                    .entities
                                    .values()
                                    .any(|e| e.mesh.as_deref() == Some(arch_mesh_name.as_str()));
                                if !already {
                                    w.spawn(
                                        engine_core::world::Entity::new(
                                            "Architettura_Urbana_Dettagli",
                                        )
                                        .with_mesh(arch_mesh_name, "mat_urban_arch_vertex"),
                                    );
                                }
                            }
                            self.action_rpg.minimap_roads = district.road_segments_2d;
                            self.action_rpg.minimap_buildings = district.building_footprints_2d;
                            // Load unified full-city 2D vector cartography + sync active 3D streamed buildings!
                            let gis_cfg_val = std::fs::read_to_string(
                                manifest
                                    .content_dir()
                                    .join("Data")
                                    .join("gis_fusion_config.json"),
                            )
                            .ok()
                            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
                            let origin_wgs84 = gis_cfg_val
                                .as_ref()
                                .and_then(|v| {
                                    Some([
                                        v["origin_wgs84"][0].as_f64()?,
                                        v["origin_wgs84"][1].as_f64()?,
                                    ])
                                })
                                .unwrap_or([0.0, 0.0]);
                            let city_name = gis_cfg_val
                                .as_ref()
                                .and_then(|v| {
                                    v["city_name"].as_str().or_else(|| {
                                        v["area_name"]
                                            .as_str()
                                            .and_then(|a| a.split_whitespace().next())
                                    })
                                })
                                .unwrap_or("World");
                            let mut carto = engine_world::cartography::CartographicMapData::load_from_project_gis(
                                city_name,
                                origin_wgs84,
                                &manifest.content_dir().join("Data"),
                                rad,
                            );
                            carto.sync_streamed_3d_district(
                                &self.action_rpg.minimap_buildings,
                                &self.action_rpg.minimap_roads,
                                [0.0, 0.0],
                                rad,
                            );
                            self.action_rpg.cartography = carto;
                            self.ctx.logger.info(
                                "CityStreaming",
                                format!(
                                    "Indexed {} city tiles; streamed {} active tiles ({} buildings, {} roads)",
                                    total_indexed, streamer.active_tiles_loaded, district.building_count, district.road_count
                                ),
                            );
                        }
                        match streamer.start_worker() {
                            Ok(worker) => self.city_stream_worker = Some(worker),
                            Err(error) => self.ctx.logger.warn(
                                "CityStreaming",
                                format!("Using synchronous streaming: {error}"),
                            ),
                        }
                        self.city_streamer = streamer;
                    }
                } else if let Some(tile_rel) = cfg["tile_file"].as_str() {
                    let cx = cfg["center_xz"][0].as_f64().unwrap_or(0.0) as f32;
                    let cz = cfg["center_xz"][1].as_f64().unwrap_or(0.0) as f32;
                    let rad = cfg["radius_m"].as_f64().unwrap_or(150.0) as f32;
                    let max_b = cfg["max_buildings"].as_u64().unwrap_or(220) as usize;
                    let tile_path = manifest.project_dir().join(tile_rel);
                    if let Ok(txt) = std::fs::read_to_string(&tile_path) {
                        if let Ok(district) =
                            engine_world::urban_tile_importer::import_urban_lidar_tile(
                                &txt,
                                [cx, cz],
                                rad,
                                max_b,
                            )
                        {
                            let mut reg = self.ctx.asset_registry.write();
                            reg.register_mesh(
                                district.terrain_mesh.name.clone(),
                                district.terrain_mesh,
                                false,
                            );
                            reg.register_mesh(
                                district.roofs_mesh.name.clone(),
                                district.roofs_mesh,
                                false,
                            );
                            reg.register_mesh(
                                district.roads_mesh.name.clone(),
                                district.roads_mesh,
                                false,
                            );
                            let has_arch_mesh = !district.arch_components_mesh.vertices.is_empty();
                            let arch_mesh_name = district.arch_components_mesh.name.clone();
                            reg.register_mesh(
                                district.arch_components_mesh.name.clone(),
                                district.arch_components_mesh,
                                false,
                            );
                            for (_, bm) in district.buildings_by_mat {
                                reg.register_mesh(bm.name.clone(), bm, false);
                            }
                            drop(reg);
                            register_urban_detail_mesh(
                                &self.ctx,
                                district.props_mesh,
                                "Urban_Tile_Props",
                            );
                            register_urban_detail_mesh(
                                &self.ctx,
                                district.fences_mesh,
                                "Urban_Tile_Fences",
                            );
                            if has_arch_mesh {
                                // Ensure a neutral white vertex-colored material & active scene entity exist for 3D architectural details!
                                let mut m = engine_core::material::Material::preset(
                                    "mat_urban_arch_vertex",
                                    engine_core::material::PhysicalSurfaceType::Rock,
                                );
                                m.base_color = [1.0, 1.0, 1.0, 1.0];
                                m.roughness = 0.72;
                                m.metallic = 0.08;
                                self.ctx.materials.write().insert(m);
                                let mut w = self.ctx.world.write();
                                let already = w
                                    .entities
                                    .values()
                                    .any(|e| e.mesh.as_deref() == Some(arch_mesh_name.as_str()));
                                if !already {
                                    w.spawn(
                                        engine_core::world::Entity::new(
                                            "Architettura_Urbana_Dettagli",
                                        )
                                        .with_mesh(arch_mesh_name, "mat_urban_arch_vertex"),
                                    );
                                }
                            }
                            self.action_rpg.minimap_roads = district.road_segments_2d;
                            self.action_rpg.minimap_buildings = district.building_footprints_2d;
                            // Load unified full-city 2D vector cartography + sync active 3D streamed buildings!
                            let gis_cfg_val = std::fs::read_to_string(
                                manifest
                                    .content_dir()
                                    .join("Data")
                                    .join("gis_fusion_config.json"),
                            )
                            .ok()
                            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
                            let origin_wgs84 = gis_cfg_val
                                .as_ref()
                                .and_then(|v| {
                                    Some([
                                        v["origin_wgs84"][0].as_f64()?,
                                        v["origin_wgs84"][1].as_f64()?,
                                    ])
                                })
                                .unwrap_or([0.0, 0.0]);
                            let city_name = gis_cfg_val
                                .as_ref()
                                .and_then(|v| {
                                    v["city_name"].as_str().or_else(|| {
                                        v["area_name"]
                                            .as_str()
                                            .and_then(|a| a.split_whitespace().next())
                                    })
                                })
                                .unwrap_or("World");
                            let mut carto = engine_world::cartography::CartographicMapData::load_from_project_gis(
                                city_name,
                                origin_wgs84,
                                &manifest.content_dir().join("Data"),
                                rad,
                            );
                            carto.sync_streamed_3d_district(
                                &self.action_rpg.minimap_buildings,
                                &self.action_rpg.minimap_roads,
                                [0.0, 0.0],
                                rad,
                            );
                            self.action_rpg.cartography = carto;
                        }
                    }
                }
            }
        }

        // Transient vehicle children and procedural meshes are not stored in the scene.
        restore_saved_vehicle_prefabs(&self.ctx);

        // Register all static world geometry while preserving loaded `material_interactions`!
        let preserved_interactions = std::mem::take(&mut self.physics.material_interactions);
        self.physics = engine_physics::PhysicsWorld::default();
        self.physics.material_interactions = preserved_interactions;
        // Ensure every loaded world entity has a deterministic PersistentId for v2 Quick Save/Load!
        {
            let mut w = self.ctx.world.write();
            let world_seed = manifest.name.clone();
            for e in w.entities.values_mut() {
                if e.persistent_id.is_none() {
                    e.persistent_id =
                        Some(engine_core::persistence_id::PersistentId::from_seed_key(
                            &world_seed,
                            &e.name,
                        ));
                }
            }
        }
        let col_rep = self.physics.sync_world_static_colliders_with_materials(
            &self.ctx.world.read(),
            &self.ctx.asset_registry.read(),
            &self.ctx.materials.read(),
        );
        self.ctx.logger.info(
            "Physics",
            format!(
                "Registered {} colliders ({} TriMesh tris, {} repaired) from {} solid entities",
                col_rep.colliders_active,
                col_rep.trimesh_triangles,
                col_rep.missing_colliders_repaired,
                col_rep.entities_checked
            ),
        );

        if self.action_rpg.enabled {
            self.player_hp = self.action_rpg.progression.max_hp;
            let p_start = self
                .ctx
                .world
                .read()
                .find_by_name("Remy_Player")
                .map(|e| e.transform.position)
                .unwrap_or(self.player_ctrl.position);
            self.action_rpg.world_item_bindings.clear();
            // Spawn or position all data-driven world item pickups authored in `Content/Data/items.json` (§5)!
            for wp in self.action_rpg.item_catalog.world_placements.clone() {
                let Some(item_def) = self.action_rpg.item_defs.get(&wp.item_def_id).cloned() else {
                    continue;
                };
                let world_pos = if wp.relative_to_player_start {
                    p_start + Vec3::from_array(wp.position)
                } else {
                    Vec3::from_array(wp.position)
                };
                let world_rot = Quat::from_euler(
                    glam::EulerRot::YXZ,
                    wp.euler_rad[1],
                    wp.euler_rad[0],
                    wp.euler_rad[2],
                );
                let existing_id = self
                    .ctx
                    .world
                    .read()
                    .find_by_name(&wp.entity_name)
                    .map(|e| e.id);
                let item_eid = if let Some(eid) = existing_id {
                    if let Some(ent) = self.ctx.world.write().get_mut(eid) {
                        ent.transform.position = world_pos;
                        ent.transform.rotation = world_rot;
                        if item_def.capabilities.interactable {
                            ent.tags.insert("Interactable".into());
                        }
                        if item_def.melee_weapon_profile.is_some()
                            || item_def.ranged_weapon_profile.is_some()
                        {
                            ent.tags.insert("WeaponPickup".into());
                        } else {
                            ent.tags.insert("ItemPickup".into());
                        }
                        ent.components.insert(
                            "ItemDefinitionId".into(),
                            serde_json::Value::String(wp.item_def_id.clone()),
                        );
                    }
                    eid
                } else {
                    let (mkey, mat_name, scale) = item_def
                        .socket_attachment
                        .as_ref()
                        .map(|s| {
                            (
                                s.mesh_key.clone().unwrap_or_else(|| "cube".into()),
                                s.material_name.clone().unwrap_or_else(|| "metal".into()),
                                Vec3::from_array(s.world_scale),
                            )
                        })
                        .unwrap_or_else(|| ("cube".into(), "metal".into(), Vec3::splat(0.35)));
                    let mut ent = Entity::new(&wp.entity_name)
                        .with_class("ItemActor")
                        .with_transform(Transform {
                            position: world_pos,
                            rotation: world_rot,
                            scale,
                        })
                        .with_mesh(&mkey, &mat_name)
                        .with_tag("Interactable");
                    if item_def.melee_weapon_profile.is_some()
                        || item_def.ranged_weapon_profile.is_some()
                    {
                        ent = ent.with_tag("WeaponPickup");
                    } else {
                        ent = ent.with_tag("ItemPickup");
                    }
                    ent.components.insert(
                        "ItemDefinitionId".into(),
                        serde_json::Value::String(wp.item_def_id.clone()),
                    );
                    self.ctx.world.write().spawn(ent)
                };
                self.action_rpg
                    .world_item_bindings
                    .insert(item_eid, wp.item_def_id);
            }
            if self
                .ctx
                .world
                .read()
                .find_by_name("BP_vehicle_001_automobile")
                .is_none()
            {
                let car_prefab = engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab::build_reference_automobile();
                let car_mesh = crate::vehicle_editor::build_prefab_exterior_shell_mesh(&car_prefab);
                let car_pbr = car_prefab.paint.evaluate_pbr(0.8);
                let mut car_mat = engine_core::material::Material::preset(
                    "MI_Paint_DemoCar",
                    engine_core::material::PhysicalSurfaceType::Metal,
                );
                // Vertex colors already store `car_pbr.base_color` on exterior panels!
                car_mat.base_color = [1.0, 1.0, 1.0, 1.0];
                car_mat.metallic = car_pbr.metallic;
                car_mat.roughness = car_pbr.roughness;
                car_mat.shading_model = engine_core::material::MaterialShadingModel::ClearCoat;
                self.ctx.insert_mesh("SM_DemoCar_HighPoly", car_mesh);
                self.ctx.materials.write().insert(car_mat);
                let car_pos = Vec3::new(p_start.x + 5.8, p_start.y, p_start.z + 3.2);
                self.ctx.world.write().spawn(
                    Entity::new("BP_vehicle_001_automobile")
                        .with_class("VehicleActor")
                        .with_transform(Transform::from_xyz(car_pos.x, car_pos.y, car_pos.z))
                        .with_mesh("SM_DemoCar_HighPoly", "MI_Paint_DemoCar")
                        .with_tag("Vehicle"),
                );
            }
            if let Some(m) = self.ctx.materials.write().get_mut("MI_Paint_DemoCar") {
                m.base_color = [1.0, 1.0, 1.0, 1.0];
            }
            let demo_car_id = {
                self.ctx
                    .world
                    .read()
                    .find_by_name("BP_vehicle_001_automobile")
                    .map(|entity| entity.id)
            };
            if let Some(car_id) = demo_car_id {
                let prefab = {
                    self.ctx.world.read().get(car_id)
                        .and_then(|entity| entity.components.get("VehiclePrefabState").cloned())
                        .and_then(|value| serde_json::from_value(value).ok())
                        .unwrap_or_else(engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab::build_reference_automobile)
                };
                hydrate_runtime_vehicle_parts(
                    &self.ctx,
                    car_id,
                    prefab,
                    "SM_DemoCar_HighPoly",
                    "MI_Paint_DemoCar",
                );
            }

            // Apply generic data-driven protagonist material styling from `Content/Data/protagonist.json`
            let protag_path = manifest.content_dir().join("Data").join("protagonist.json");
            let protag_json = std::fs::read_to_string(&protag_path)
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
            if let Some(ref pj) = protag_json {
                if let Some(ov_map) = pj["material_overrides"].as_object() {
                    let mut mats = self.ctx.materials.write();
                    let names: Vec<String> =
                        mats.list().into_iter().map(|m| m.name.clone()).collect();
                    for mname in names {
                        let low = mname.to_lowercase();
                        // Never overwrite enemy materials with protagonist slot overrides (e.g. "body" vs "Ch10_body").
                        if low.contains("ch10")
                            || low.contains("zombie")
                            || low.contains("parasite")
                            || low.contains("enemy")
                        {
                            continue;
                        }
                        for (slot_key, ov) in ov_map {
                            if low.contains(slot_key.as_str()) {
                                if let Some(m) = mats.get_mut(&mname) {
                                    if let Some(arr) = ov["base_color"].as_array() {
                                        if arr.len() >= 4 {
                                            m.base_color = [
                                                arr[0].as_f64().unwrap_or(1.0) as f32,
                                                arr[1].as_f64().unwrap_or(1.0) as f32,
                                                arr[2].as_f64().unwrap_or(1.0) as f32,
                                                arr[3].as_f64().unwrap_or(1.0) as f32,
                                            ];
                                        }
                                    }
                                    if let Some(v) = ov["metallic"].as_f64() {
                                        m.metallic = v as f32;
                                    }
                                    if let Some(v) = ov["roughness"].as_f64() {
                                        m.roughness = v as f32;
                                    }
                                    if let Some(arr) = ov["emissive"].as_array() {
                                        if arr.len() >= 3 {
                                            m.emissive = [
                                                arr[0].as_f64().unwrap_or(0.0) as f32,
                                                arr[1].as_f64().unwrap_or(0.0) as f32,
                                                arr[2].as_f64().unwrap_or(0.0) as f32,
                                            ];
                                        }
                                    }
                                    if let Some(v) = ov["emissive_strength"].as_f64() {
                                        m.emissive_strength = v as f32;
                                    }
                                    if ov["subsurface"].as_bool().unwrap_or(false) {
                                        m.shading_model =
                                            engine_core::material::MaterialShadingModel::Subsurface;
                                    } else if ov["stylized_anime"].as_bool().unwrap_or(false) {
                                        m.shading_model = engine_core::material::MaterialShadingModel::StylizedAnime;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let ai_content_dir = manifest.project_dir().join("Content/AI");
            let decision_bindings: std::collections::BTreeMap<String, String> =
                std::fs::read(ai_content_dir.join("decision_bindings.json"))
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                    .and_then(|value| serde_json::from_value(value.get("bindings")?.clone()).ok())
                    .unwrap_or_default();
            let enemy_roots: Vec<(
                engine_core::world::EntityId,
                String,
                Vec3,
                f32,
                Option<String>,
            )> = self
                .ctx
                .world
                .read()
                .entities
                .values()
                .filter(|e| e.tags.contains("Enemy") && !e.tags.contains("ZombiePart"))
                .map(|e| {
                    let hp = e
                        .components
                        .get("hp")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(100.0) as f32;
                    let dname = e
                        .components
                        .get("display_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&e.name)
                        .to_string();
                    let archetype = e
                        .components
                        .get("archetype")
                        .and_then(|value| value.as_str())
                        .map(str::to_owned);
                    (e.id, dname, e.transform.position, hp, archetype)
                })
                .collect();
            let uses_unified_session =
                engine_gameplay::m50_unified_session::UnifiedGameplaySession::project_uses_unified_session(
                    &manifest.project_dir(),
                );
            if !uses_unified_session {
                for (idx, (eid, ename, epos, ehp, archetype_id)) in
                    enemy_roots.into_iter().enumerate()
                {
                    if let Some(e) = self.ctx.world.write().get_mut(eid) {
                        e.mesh = None;
                        e.material = None;
                    }
                    if let Some(mut rig) = crate::app::zombie_enemy::ZombieEnemyRig::load_and_spawn(
                        &self.ctx,
                        self.renderer.as_mut(),
                        idx + 1,
                        epos,
                        Some(eid),
                    ) {
                        rig.display_name = ename.clone();
                        rig.hp = ehp;
                        rig.max_hp = ehp;
                        rig.universal_combatant.display_name = ename.clone();
                        rig.universal_combatant
                            .attributes
                            .set_base("MaxHealth", ehp);
                        rig.universal_combatant.attributes.set_base("Health", ehp);
                        rig.universal_combatant
                            .attributes
                            .set_base("MaxEnergy", 120.0);
                        rig.universal_combatant.attributes.set_base("Energy", 120.0);
                        if let Some(asset_rel_path) = archetype_id
                            .as_ref()
                            .and_then(|id| decision_bindings.get(id))
                        {
                            let relative = std::path::Path::new(asset_rel_path);
                            let is_safe_relative_path = relative
                                .components()
                                .all(|part| matches!(part, std::path::Component::Normal(_)));
                            if is_safe_relative_path {
                                let asset_path = ai_content_dir.join(relative);
                                if asset_path.is_file() {
                                    if let Ok(asset) =
                                        engine_gameplay::ai_framework::DecisionAsset::load(&asset_path)
                                    {
                                        rig.decision_asset = Some(asset);
                                    }
                                }
                            }
                        }
                        // Hydrate NPC with the EXACT SAME Universal GAS abilities from `abilities.json` (§4, §10)!
                        let matched_arch = self
                            .action_rpg
                            .npc_archetype_specs
                            .iter()
                            .find(|(aname, _, _, _, _)| {
                                ename.to_lowercase().contains(&aname.to_lowercase())
                            })
                            .or_else(|| {
                                (!self.action_rpg.npc_archetype_specs.is_empty()).then(|| {
                                    let len = self.action_rpg.npc_archetype_specs.len();
                                    &self.action_rpg.npc_archetype_specs[idx % len]
                                })
                            })
                            .cloned();
                        if let Some((_, _, aspd, admg, gabs)) = matched_arch {
                            rig.attack_damage = admg;
                            rig.ai.config.chase_speed = aspd;
                            rig.universal_combatant
                                .attributes
                                .set_base("Strength", admg);
                            rig.universal_combatant.attributes.set_base("Speed", aspd);
                            for ab_id in gabs {
                                if let Some(uab) = self
                                    .action_rpg
                                    .universal_abilities
                                    .iter()
                                    .find(|a| a.id == ab_id)
                                    .cloned()
                                {
                                    rig.universal_combatant
                                        .grant_ability(uab, &mut self.action_rpg.tag_registry);
                                    rig.granted_ability_ids.push(ab_id);
                                }
                            }
                        }
                        self.zombie_enemies.push(rig);
                    }
                }
            } else {
                // Remove legacy ZombiePart preview children when UnifiedGameplaySession owns the project NPCs
                let stale_zombie_parts: Vec<engine_core::world::EntityId> = self
                    .ctx
                    .world
                    .read()
                    .entities
                    .values()
                    .filter(|e| e.tags.contains("ZombiePart"))
                    .map(|e| e.id)
                    .collect();
                if !stale_zombie_parts.is_empty() {
                    let mut w = self.ctx.world.write();
                    for zid in stale_zombie_parts {
                        w.despawn(zid);
                    }
                }
            }

            // Apply optional data-driven enemy material tint (e.g. neon urban streetwear styling)
            if let Some(ref pj) = protag_json {
                if let Some(et) = pj.get("enemy_material_tint").filter(|v| v.is_object()) {
                    let mut mats = self.ctx.materials.write();
                    let names: Vec<String> =
                        mats.list().into_iter().map(|m| m.name.clone()).collect();
                    for mname in names {
                        let low = mname.to_lowercase();
                        if low.contains("zombie")
                            || low.contains("parasite")
                            || low.contains("enemy")
                            || low.contains("ch10")
                        {
                            if let Some(m) = mats.get_mut(&mname) {
                                if let Some(arr) = et["base_color"].as_array() {
                                    if arr.len() >= 4 {
                                        m.base_color = [
                                            arr[0].as_f64().unwrap_or(1.0) as f32,
                                            arr[1].as_f64().unwrap_or(1.0) as f32,
                                            arr[2].as_f64().unwrap_or(1.0) as f32,
                                            arr[3].as_f64().unwrap_or(1.0) as f32,
                                        ];
                                    }
                                }
                                if let Some(arr) = et["emissive"].as_array() {
                                    if arr.len() >= 3 {
                                        m.emissive = [
                                            arr[0].as_f64().unwrap_or(0.0) as f32,
                                            arr[1].as_f64().unwrap_or(0.0) as f32,
                                            arr[2].as_f64().unwrap_or(0.0) as f32,
                                        ];
                                    }
                                }
                                if let Some(v) = et["emissive_strength"].as_f64() {
                                    m.emissive_strength = v as f32;
                                }
                                if let Some(anime) = et["stylized_anime"].as_bool() {
                                    m.shading_model = if anime {
                                        engine_core::material::MaterialShadingModel::StylizedAnime
                                    } else {
                                        engine_core::material::MaterialShadingModel::DefaultLit
                                    };
                                }
                            }
                        }
                    }
                }
            }

            self.action_rpg.enemies_total = self.zombie_enemies.len();
            self.action_rpg
                .populate_minimap_from_world(&self.ctx.world.read());
            // Frame heroic third-person angle showing protagonist + guitar + rival squad + buildings + night sky & moon!
            self.camera.position = Vec3::new(-6.8, 3.3, -8.2);
            self.camera.target = Vec3::new(3.8, 2.7, 4.5);
        }

        // The renderer uploads saved PBR maps when a mesh using the material enters the scene.
        if let Some(r) = self.renderer.as_mut() {
            let batch = engine_render::vulkan_renderer::material_pbr_batch(
                self.ctx.materials.read().list(),
            );
            r.queue_scene_material_maps(batch, Some(&manifest.project_dir()));
        }

        // 5b. Load saved MetaSound Audio Middleware patches if present
        if let Some(gi) = engine_core::game_instance::GlobalGameInstance::load_from_file(
            &manifest.saved_dir().join("global_game_instance.json"),
        ) {
            *self.ctx.game_instance.write() = gi;
        }
        if let Some(ls) = engine_core::level_streaming::LevelStreamingManager::load_from_file(
            &manifest.saved_dir().join("level_streaming.json"),
        ) {
            *self.ctx.level_streaming.write() = ls;
        }
        let ms_path = manifest.saved_dir().join("metasound_patches.json");
        if let Ok(raw) = std::fs::read_to_string(&ms_path) {
            if let Ok(patches) = serde_json::from_str::<Vec<engine_audio::MetaSoundPatch>>(&raw) {
                if !patches.is_empty() {
                    self.metasound_state.graph.patches = patches;
                    self.metasound_state.graph.active_idx = 0;
                }
            }
        }

        // 5c. Load saved Behavior Tree Assets if present
        let bt_dir = manifest.saved_dir().join("behavior_trees");
        if let Ok(entries) = std::fs::read_dir(&bt_dir) {
            for e in entries.flatten() {
                if let Ok(raw) = std::fs::read_to_string(e.path()) {
                    if let Ok(tree) =
                        serde_json::from_str::<crate::behavior_tree_editor::BehaviorTreeAsset>(&raw)
                    {
                        self.bt_editor.active_tree = tree.name.clone();
                        self.bt_editor.trees.insert(tree.name.clone(), tree);
                    }
                }
            }
        }

        // 5d. Load persistent Engine & Project Settings (`Saved/engine_settings.json`)
        let settings_path = manifest.saved_dir().join("engine_settings.json");
        let saved_settings =
            engine_core::settings::EngineSettings::load_from_file(&settings_path).ok();
        let has_saved_settings = saved_settings.is_some();
        self.engine_settings = saved_settings.unwrap_or_else(|| {
            let mut settings = match manifest.template.as_str() {
                "SurvivalHorror" => engine_core::settings::EngineSettings::survival_horror_preset(),
                "FirstPerson" => engine_core::settings::EngineSettings::first_person_preset(),
                _ => engine_core::settings::EngineSettings::default(),
            };
            settings.video_effects = manifest.video_effects;
            settings
        });
        // Preserve the scene's own DirectionalLight / SkyLight / NightAtmosphere settings when no explicit
        // `engine_settings.json` overrides them (prevents default daytime sun_intensity=2.4 from clobbering night scenes!).
        {
            let w = self.ctx.world.read();
            let is_night = w.entities.values().any(|e| {
                e.tags.contains("NightAtmosphere")
                    || e.name.contains("Notte")
                    || e.name.contains("Night")
            });
            if is_night {
                self.atmosphere_director.current.time_of_day_hours = 22.0;
                self.atmosphere_director.current.sky_tint = [0.02, 0.025, 0.08];
                if !has_saved_settings {
                    self.engine_settings.sun_intensity = 0.26;
                    self.engine_settings.gi_intensity = 0.16;
                    self.engine_settings.exposure = 0.92;
                    self.engine_settings.fog_density = 0.0;
                    self.engine_settings.bloom_intensity = 0.34;
                }
            }
            if !has_saved_settings {
                for e in w.entities.values() {
                    if let Some(ref lc) = e.light {
                        match lc.kind {
                            engine_core::world::LightKind::Directional => {
                                self.engine_settings.sun_intensity = lc.intensity;
                            }
                            engine_core::world::LightKind::SkyLight => {
                                self.engine_settings.gi_intensity = lc.intensity;
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        #[cfg(feature = "plugin_survival_horror")]
        if self.current_project.template == "SurvivalHorror" {
            if !has_saved_settings {
                if let Some(options) = plugin_survival_horror::HorrorGameOptions::try_load_from_file(
                    &self.horror_options_path(),
                ) {
                    // Legacy horror projects saved video choices only in player options.
                    self.engine_settings.video_effects = options.video_effects;
                    self.engine_settings.gi_quality = options.quality_preset.into();
                    self.engine_settings.frame_pacing.vsync = options.vsync;
                    self.engine_settings.frame_pacing.fps_cap = options.fps_cap;
                    self.engine_settings.exposure = options.brightness.max(0.0);
                    self.engine_settings.vignette = options.vignette_intensity.clamp(0.0, 1.0);
                }
            }
            self.sync_horror_video_options();
        }
        self.apply_engine_settings_live();

        // 6. Load real dynamic Content/ folders from disk & restore persisted Editor Workspace State
        self.content_folders = manifest.list_content_folders();
        self.selected_folder = "All Content".into();
        let ed_state_path = manifest.saved_dir().join("editor_state.json");
        if let Ok(txt) = std::fs::read_to_string(&ed_state_path) {
            if let Ok(st) = serde_json::from_str::<PersistedEditorState>(&txt) {
                self.camera.position = glam::Vec3::from_array(st.camera_pos);
                self.camera.target = glam::Vec3::from_array(st.camera_target);
                if st.selected_folder == "All Content"
                    || self
                        .content_folders
                        .iter()
                        .any(|f| f == &st.selected_folder)
                {
                    self.selected_folder = st.selected_folder;
                }
                if !st.niagara_emitters.is_empty() {
                    self.niagara.emitters.clear();
                    for cfg in st.niagara_emitters {
                        self.niagara.add_emitter(cfg);
                    }
                }
            }
        }
        self.mark_project_clean();
        self.show_toast(format!("✓ Progetto '{}' caricato!", manifest.name));
    }

    /// Initializes a brand-new real project on disk (`projects/<Name>/`) from the selected template,
    /// completely isolated from any previous project.
    pub(crate) fn apply_project_template(
        &mut self,
        project_name: String,
        template: project_browser::ProjectTemplate,
    ) {
        self.reset_project_state();

        let mut manifest = ProjectManifest::new(&project_name, template.id_str());
        // Clean previous Content/ and Saved/ if creating fresh over same project name
        let _ = std::fs::remove_dir_all(manifest.content_dir());
        let _ = std::fs::remove_dir_all(manifest.saved_dir());
        let _ = manifest.init_on_disk();
        self.project_name = manifest.name.clone();
        self.current_project = manifest.clone();

        if let Some(r) = self.renderer.as_mut() {
            r.settings = RenderSettings::default();
        }
        crate::templates::apply_modular_template(self, template);
        // Persist the initial template map as a real `.scene.json` inside this project's `Content/<Template>/Maps/`
        {
            let maps_sub = match template {
                project_browser::ProjectTemplate::FirstPerson => "FirstPerson/Maps",
                project_browser::ProjectTemplate::ThirdPerson => "ThirdPerson/Maps",
                project_browser::ProjectTemplate::SurvivalHorror => "SurvivalHorror/Maps",
                project_browser::ProjectTemplate::StarterBase => "StarterBase/Maps",
                project_browser::ProjectTemplate::Blank => "Blank/Maps",
            };
            let maps_dir = self.current_project.content_dir().join(maps_sub);
            let _ = std::fs::create_dir_all(&maps_dir);
            let lvl_name = self.ctx.world.read().level_name.clone();
            let safe_lvl: String = lvl_name
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let init_map_path = maps_dir.join(format!(
                "{}.scene.json",
                if safe_lvl.is_empty() {
                    "MainLevel"
                } else {
                    &safe_lvl
                }
            ));
            if let Ok(json) = serde_json::to_string_pretty(&*self.ctx.world.read()) {
                let _ = write_atomic_str(&init_map_path, &json);
                self.active_level_path = Some(init_map_path);
            }
        }
        self.content_folders = self.current_project.list_content_folders();
        self.selected_folder = "All Content".into();
        self.save_current_project();
    }

    /// Writes the serialized active World JSON into `self.active_level_path` (strictly inside `Content/`).
    pub(crate) fn persist_active_level_json(&mut self, json: &str) {
        let content_dir = self.current_project.content_dir();
        if self.active_level_path.is_none() {
            let lvl_name = self.ctx.world.read().level_name.clone();
            self.active_level_path =
                engine_core::level_streaming::LevelStreamingManager::resolve_level_file(
                    &content_dir,
                    &lvl_name,
                )
                .filter(|p| p.starts_with(&content_dir));
        }
        if let Some(ref lp) = self.active_level_path {
            if lp.starts_with(&content_dir) {
                if let Some(parent) = lp.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = write_atomic_str(lp, json);
            }
        }
    }

    /// Saves the currently open level into its `.scene.json` file (if tracked in `Content/`) before switching maps.
    pub(crate) fn save_active_level_file(&mut self) {
        if self.pie_active {
            return;
        }
        if let Err(error) = self.save_entity_mesh_variants() {
            self.show_toast(format!("Errore salvataggio varianti mesh: {error}"));
            return;
        }
        let json_opt = {
            let world = self.ctx.world.read();
            serde_json::to_string_pretty(&*world).ok()
        };
        if let Some(json) = json_opt {
            self.persist_active_level_json(&json);
        }
    }

    /// Rebuild level-local collision bodies while retaining project-wide physics settings.
    pub(super) fn rebuild_level_physics(&mut self) {
        let mut physics = PhysicsWorld::new(self.physics.gravity);
        physics.time_scale = self.physics.time_scale;
        physics.water_level = self.physics.water_level;
        physics.material_interactions = std::mem::take(&mut self.physics.material_interactions);
        {
            let world = self.ctx.world.read();
            physics.sync_world_static_colliders_with_materials(
                &world,
                &self.ctx.asset_registry.read(),
                &self.ctx.materials.read(),
            );
            // Legacy maps can reference a floor actor without registered mesh geometry.
            if let Some(floor) = world.entities.values().find(|entity| {
                entity.active
                    && entity.light.is_none()
                    && !entity.tags.contains("NoCollision")
                    && entity.name.to_ascii_lowercase().contains("floor")
            }) {
                if !physics.has_body(floor.id) {
                    let scale = floor.transform.scale.abs() * 0.5;
                    physics.add_body(
                        floor.id,
                        floor.transform.position,
                        floor.transform.rotation,
                        &RigidBodyDesc {
                            kind: BodyKind::Static,
                            shape: ColliderShapeDesc::Box {
                                half_extents: [
                                    scale.x.max(20.0),
                                    scale.y.max(0.25),
                                    scale.z.max(20.0),
                                ],
                            },
                            ..Default::default()
                        },
                    );
                }
            }
        }
        self.physics = physics;
        self.invalidate_collision_cache();
    }

    /// Safely opens a `.scene.json` level that belongs STRICTLY to the active project's `Content/`.
    /// Auto-saves the previously open level first so user edits NEVER disappear when switching maps.
    pub(crate) fn open_project_level(&mut self, level_path: &std::path::Path) {
        let content_dir = self.current_project.content_dir();
        let in_project = match (
            std::fs::canonicalize(&content_dir),
            std::fs::canonicalize(level_path),
        ) {
            (Ok(c_root), Ok(c_lvl)) => c_lvl.starts_with(&c_root),
            _ => level_path.starts_with(&content_dir),
        };
        if !in_project {
            self.show_toast(
                "✗ Bloccato: impossibile aprire un livello di un altro progetto/template.",
            );
            return;
        }
        // Auto-save current level edits before switching to another map (NEVER during PIE so runtime state cannot clobber on-disk maps!)
        if !self.pie_active && self.active_level_path.as_deref() != Some(level_path) {
            self.save_active_level_file();
        }
        match World::load_from_file(level_path) {
            Ok(loaded) => {
                let display_name = loaded.level_name.clone();
                if !self.pie_active {
                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                }
                *self.ctx.world.write() = loaded;
                self.active_level_path = Some(level_path.to_path_buf());
                self.current_project.level_name = display_name.clone();
                self.selected_entity = None;
                self.active_tab = crate::app::editor_tabs::EditorTab::Level;

                self.rebuild_level_physics();
                self.scene_cam_director.reset();
                // Sync player controller, character motor & zombie list cleanly to the newly loaded map!
                let new_player_spawn = {
                    let w = self.ctx.world.read();
                    w.entities
                        .values()
                        .find(|e| {
                            e.class_name == "PlayerStart"
                                || e.tags.iter().any(|t| t == "PlayerStart")
                        })
                        .map(|e| {
                            (
                                Vec3::new(
                                    e.transform.position.x,
                                    e.transform.position.y - 0.9,
                                    e.transform.position.z,
                                ),
                                e.transform.rotation,
                            )
                        })
                        .or_else(|| {
                            w.find_by_name("Remy_Player")
                                .map(|e| (e.transform.position, e.transform.rotation))
                        })
                };
                if let Some((p_pos, p_rot)) = new_player_spawn {
                    let (p_yaw, _, _) = p_rot.to_euler(glam::EulerRot::YXZ);
                    self.player_ctrl.position = p_pos;
                    self.player_ctrl.yaw = p_yaw;
                    self.player_ctrl.velocity_y = 0.0;
                    self.player_ctrl.velocity_xz = Vec3::ZERO;
                    self.player_ctrl.grounded = true;
                    self.character_debug.reset_runtime_for_pie(p_pos);
                    self.character_debug.motor.yaw_rad = p_yaw;
                    self.character_debug.motor.grounded = true;
                }
                // Drop stale zombies from the previous map and retain only those belonging to the newly loaded world
                {
                    let w = self.ctx.world.read();
                    self.zombie_enemies.retain(|z| w.get(z.entity_id).is_some());
                }
                self.show_toast(format!("✓ Caricato livello '{}'", display_name));
            }
            Err(e) => {
                self.show_toast(format!("✗ Errore caricamento livello: {}", e));
            }
        }
    }

    /// Executes a batch UE5 Asset Import request (3D Models, PBR Textures, Audio, GeoJSON/LiDAR).
    pub(crate) fn execute_import_request(&mut self, req: import_dialog::ImportExecuteRequest) {
        use engine_assets::{
            classify_asset_path, copy_gltf_with_dependencies, import_model_with_texture_options,
            ImportedAssetKind,
        };
        let mut ok_count = 0usize;
        let mut last_summary = String::new();

        // Ensure destination Content/<folder> exists if copying into project
        let dest_dir = if req.options.copy_to_project_content {
            let _ = self
                .current_project
                .create_content_folder(&req.target_folder);
            self.content_folders = self.current_project.list_content_folders();
            let dir = self.current_project.content_dir().join(&req.target_folder);
            let _ = std::fs::create_dir_all(&dir);
            Some(dir)
        } else {
            None
        };

        for src_path in req.files {
            let fname = src_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("asset")
                .to_string();
            let stem = src_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported")
                .to_string();
            let is_gltf = src_path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("gltf") || ext.eq_ignore_ascii_case("glb")
                });
            let effective_path = if let Some(ref directory) = dest_dir {
                let target = directory.join(&fname);
                if target != src_path {
                    let result = if is_gltf {
                        copy_gltf_with_dependencies(&src_path, &target)
                    } else {
                        std::fs::copy(&src_path, &target)
                            .map(|_| ())
                            .map_err(Into::into)
                    };
                    if let Err(error) = result {
                        let message =
                            format!("Could not copy '{fname}' into the project: {error:#}");
                        self.ctx.logger.error("Import", &message);
                        self.import_dialog.history.push(message.clone());
                        last_summary = message;
                        continue;
                    }
                }
                target
            } else {
                src_path.clone()
            };

            match classify_asset_path(&effective_path) {
                ImportedAssetKind::Model3D => {
                    let texture_dir = dest_dir
                        .as_ref()
                        .map(|directory| directory.join("_gltf_maps"));
                    match import_model_with_texture_options(
                        &effective_path,
                        &req.options,
                        &self.ctx,
                        texture_dir.as_deref(),
                    ) {
                        Ok(bundle) => {
                            if let Some(renderer) = self.renderer.as_mut() {
                                let batch = engine_render::vulkan_renderer::material_pbr_batch(
                                    &bundle.materials,
                                );
                                if let Err(error) = renderer
                                    .load_material_pbr_maps_batch_with_project_root(
                                        &batch,
                                        Some(&self.current_project.project_dir()),
                                    )
                                {
                                    self.ctx.logger.error(
                                        "Import",
                                        format!("Texture upload for '{fname}': {error:#}"),
                                    );
                                }
                            }
                            for warning in &bundle.warnings {
                                self.ctx.logger.warn("Import", warning);
                            }
                            ok_count += 1;
                            if req.options.spawn_in_level && !bundle.meshes.is_empty() {
                                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                if req.options.combine_as_single_actor && bundle.meshes.len() > 1 {
                                    let root_id = self.ctx.world.write().spawn(
                                        Entity::new(stem.clone())
                                            .with_class("StaticMeshActor")
                                            .with_transform(Transform::from_xyz(0.0, 0.5, 0.0))
                                            .with_tag("Imported"),
                                    );
                                    for m in &bundle.meshes {
                                        let mut ch = Entity::new(m.name.clone())
                                            .with_class("StaticMeshComponent")
                                            .with_transform(Transform::default())
                                            .with_mesh(m.name.clone(), m.material_name.clone())
                                            .with_tag("ImportedPart");
                                        ch.parent = Some(root_id);
                                        self.ctx.world.write().spawn(ch);
                                    }
                                    if req.options.generate_collider {
                                        let aabb = bundle.meshes[0].aabb();
                                        self.physics.add_mesh_aabb_collider(
                                            root_id,
                                            Vec3::new(0.0, 0.5, 0.0),
                                            Quat::IDENTITY,
                                            Vec3::ONE,
                                            aabb,
                                            BodyKind::Static,
                                        );
                                    }
                                    self.selected_entity = Some(root_id);
                                } else {
                                    for m in &bundle.meshes {
                                        let aabb = m.aabb();
                                        let id = self.ctx.world.write().spawn(
                                            Entity::new(m.name.clone())
                                                .with_class("StaticMeshActor")
                                                .with_transform(Transform::from_xyz(0.0, 1.0, 0.0))
                                                .with_mesh(m.name.clone(), m.material_name.clone())
                                                .with_tag("Imported"),
                                        );
                                        if req.options.generate_collider {
                                            self.physics.add_mesh_aabb_collider(
                                                id,
                                                Vec3::new(0.0, 1.0, 0.0),
                                                Quat::IDENTITY,
                                                Vec3::ONE,
                                                aabb,
                                                BodyKind::Static,
                                            );
                                        }
                                        self.selected_entity = Some(id);
                                    }
                                }
                            }
                            let hash_hex = std::fs::read(&effective_path)
                                .map(|b| {
                                    engine_core::asset_registry::ContentHash::from_bytes(&b)
                                        .short_hex()
                                })
                                .unwrap_or_default();
                            {
                                let mut cat = self.ctx.asset_catalog.write();
                                let mut mat_guids = Vec::new();
                                for mat in &bundle.materials {
                                    let lp = format!(
                                        "/Game/{}/Materials/{}",
                                        req.target_folder, mat.name
                                    );
                                    let mg =
                                        engine_core::asset_governance::AssetGuid::deterministic(
                                            &self.project_name,
                                            &lp,
                                        );
                                    cat.register(engine_core::asset_governance::AssetRecord {
                                        guid: mg,
                                        logical_path: lp,
                                        source_path: Some(effective_path.display().to_string()),
                                        asset_type:
                                            engine_core::asset_governance::AssetTypeId::Material,
                                        content_hash_hex: hash_hex.clone(),
                                        version: 1,
                                        estimated_memory_bytes: 4096,
                                        tags: vec!["imported".into(), "material".into()],
                                        dependencies: Vec::new(),
                                        license:
                                            engine_core::asset_governance::LicenseInfo::default(),
                                        package_id: None,
                                    });
                                    mat_guids.push(mg);
                                }
                                for m in &bundle.meshes {
                                    let lp =
                                        format!("/Game/{}/Meshes/{}", req.target_folder, m.name);
                                    let guid =
                                        engine_core::asset_governance::AssetGuid::deterministic(
                                            &self.project_name,
                                            &lp,
                                        );
                                    cat.register(engine_core::asset_governance::AssetRecord {
                                        guid,
                                        logical_path: lp,
                                        source_path: Some(effective_path.display().to_string()),
                                        asset_type: engine_core::asset_governance::AssetTypeId::StaticMesh,
                                        content_hash_hex: hash_hex.clone(),
                                        version: 1,
                                        estimated_memory_bytes: engine_core::asset_registry::AssetRegistry::estimate_mesh_bytes(m) as u64,
                                        tags: vec!["imported".into(), "mesh".into()],
                                        dependencies: mat_guids.clone(),
                                        license: engine_core::asset_governance::LicenseInfo::default(),
                                        package_id: None,
                                    });
                                }
                            }
                            let msg = format!(
                                "✓ 3D '{}' ({} meshes, {} mats, {} anims, {} warnings)",
                                fname,
                                bundle.meshes.len(),
                                bundle.materials.len(),
                                bundle.animations.len(),
                                bundle.warnings.len(),
                            );
                            self.import_dialog.history.push(msg.clone());
                            last_summary = msg;
                        }
                        Err(e) => {
                            let msg = format!("✕ '{}': {}", fname, e);
                            self.ctx.logger.error("Import", &msg);
                            self.import_dialog.history.push(msg.clone());
                            last_summary = msg;
                        }
                    }
                }
                ImportedAssetKind::TexturePbr => {
                    let tex_sem = engine_assets::interchange::classify_texture_semantic(&fname);
                    let tex_path_str = effective_path.display().to_string();
                    let mat_name = if req.options.create_material_for_texture {
                        let mname = format!("M_{}", stem);
                        let mut m = engine_core::material::Material::preset(
                            &mname,
                            PhysicalSurfaceType::Custom,
                        );
                        match tex_sem.semantic {
                            engine_assets::interchange::TextureSemantic::Normal => {
                                m.normal_texture = Some(tex_path_str.clone())
                            }
                            engine_assets::interchange::TextureSemantic::Roughness
                            | engine_assets::interchange::TextureSemantic::Metallic
                            | engine_assets::interchange::TextureSemantic::PackedOrm => {
                                m.metallic_roughness_texture = Some(tex_path_str.clone());
                            }
                            engine_assets::interchange::TextureSemantic::Emissive => {
                                m.emissive_texture = Some(tex_path_str.clone())
                            }
                            _ => m.albedo_texture = Some(tex_path_str.clone()),
                        }
                        m.ensure_default_graph();
                        self.ctx.materials.write().insert(m);
                        Some(mname)
                    } else {
                        self.selected_entity.and_then(|id| {
                            self.ctx
                                .world
                                .read()
                                .get(id)
                                .and_then(|e| e.material.clone())
                        })
                    };
                    {
                        let hash_hex = std::fs::read(&effective_path)
                            .map(|b| {
                                engine_core::asset_registry::ContentHash::from_bytes(&b).short_hex()
                            })
                            .unwrap_or_default();
                        let lp = format!("/Game/{}/Textures/{}", req.target_folder, fname);
                        let guid = engine_core::asset_governance::AssetGuid::deterministic(
                            &self.project_name,
                            &lp,
                        );
                        self.ctx.asset_catalog.write().register(
                            engine_core::asset_governance::AssetRecord {
                                guid,
                                logical_path: lp,
                                source_path: Some(tex_path_str),
                                asset_type: engine_core::asset_governance::AssetTypeId::Texture,
                                content_hash_hex: hash_hex,
                                version: 1,
                                estimated_memory_bytes: std::fs::metadata(&effective_path)
                                    .map(|m| m.len())
                                    .unwrap_or(0),
                                tags: vec![
                                    "imported".into(),
                                    "texture".into(),
                                    format!("{:?}", tex_sem).to_lowercase(),
                                ],
                                dependencies: Vec::new(),
                                license: engine_core::asset_governance::LicenseInfo::default(),
                                package_id: None,
                            },
                        );
                    }
                    if let Some(r) = self.renderer.as_mut() {
                        let res = match &mat_name {
                            Some(mn) => r.load_material_texture(mn, &effective_path),
                            None => r.load_pbr_albedo_texture(&effective_path),
                        };
                        match res {
                            Ok(()) => {
                                ok_count += 1;
                                let msg = format!(
                                    "✓ Texture '{}' -> {}",
                                    fname,
                                    mat_name.as_deref().unwrap_or("global")
                                );
                                self.ctx.logger.info("Import", &msg);
                                self.import_dialog.history.push(msg.clone());
                                last_summary = msg;
                            }
                            Err(e) => {
                                let msg = format!("✕ Texture '{}': {}", fname, e);
                                self.ctx.logger.error("Import", &msg);
                                self.import_dialog.history.push(msg.clone());
                                last_summary = msg;
                            }
                        }
                    }
                }
                ImportedAssetKind::Audio => {
                    ok_count += 1;
                    let msg = format!(
                        "✓ Audio '{}' copiato in Content/{}",
                        fname, req.target_folder
                    );
                    self.ctx.logger.info("Import", &msg);
                    self.import_dialog.history.push(msg.clone());
                    last_summary = msg;
                }
                ImportedAssetKind::GeoLidar => {
                    let ext = effective_path
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if ext == "las" || ext == "laz" {
                        match import_las_laz_to_terrain_with_crs(
                            &stem,
                            &effective_path,
                            256,
                            GeoOrigin::palermo(),
                            req.geo_crs,
                        ) {
                            Ok((terrain, mesh)) => {
                                self.terrain = terrain;
                                self.ctx.insert_mutable_mesh("terrain", mesh);
                                if let Some(renderer) = self.renderer.as_mut() {
                                    renderer.invalidate_mesh("terrain");
                                }
                                ok_count += 1;
                                let msg =
                                    format!("LiDAR .{} '{}' importato nel Terreno", ext, fname);
                                self.ctx.logger.info("Import", &msg);
                                self.import_dialog.history.push(msg.clone());
                                last_summary = msg;
                            }
                            Err(error) => {
                                let msg = format!("LiDAR '{}': import fallito: {}", fname, error);
                                self.ctx.logger.error("Import", &msg);
                                self.import_dialog.history.push(msg.clone());
                                last_summary = msg;
                            }
                        }
                        continue;
                    }
                    match std::fs::read_to_string(&effective_path) {
                        Ok(text) if ext == "geojson" => {
                            match import_geojson_city_with_crs(
                                &text,
                                GeoOrigin::palermo(),
                                0.35,
                                req.geo_crs,
                                &self.ctx,
                            ) {
                                Ok(_) => {
                                    ok_count += 1;
                                    let msg = format!("GeoJSON '{}' importato in scena", fname);
                                    self.ctx.logger.info("Import", &msg);
                                    self.import_dialog.history.push(msg.clone());
                                    last_summary = msg;
                                }
                                Err(e) => {
                                    let msg = format!("GeoJSON '{}': import fallito: {}", fname, e);
                                    self.ctx.logger.error("Import", &msg);
                                    self.import_dialog.history.push(msg.clone());
                                    last_summary = msg;
                                }
                            }
                        }
                        Ok(text) => match import_lidar_xyz_to_terrain(&stem, &text, 256) {
                            Ok((t, lmesh)) => {
                                self.terrain = t;
                                self.ctx.insert_mutable_mesh("terrain", lmesh);
                                if let Some(r) = self.renderer.as_mut() {
                                    r.invalidate_mesh("terrain");
                                }
                                ok_count += 1;
                                let msg = format!("LiDAR '{}' applicato al Terreno", fname);
                                self.ctx.logger.info("Import", &msg);
                                self.import_dialog.history.push(msg.clone());
                                last_summary = msg;
                            }
                            Err(e) => {
                                let msg = format!("LiDAR '{}': import XYZ fallito: {}", fname, e);
                                self.ctx.logger.error("Import", &msg);
                                self.import_dialog.history.push(msg.clone());
                                last_summary = msg;
                            }
                        },
                        Err(e) => {
                            let msg = format!("GIS '{}': lettura file fallita: {}", fname, e);
                            self.ctx.logger.error("Import", &msg);
                            self.import_dialog.history.push(msg.clone());
                            last_summary = msg;
                        }
                    }
                }
                ImportedAssetKind::Unknown => {
                    let msg = format!("✕ Formato non supportato: '{}'", fname);
                    self.import_dialog.history.push(msg.clone());
                    last_summary = msg;
                }
            }
        }

        if ok_count > 0 {
            self.status_toast = Some((
                format!("Import completato ({}): {}", ok_count, last_summary),
                Instant::now(),
            ));
        } else if !last_summary.is_empty() {
            self.status_toast = Some((last_summary, Instant::now()));
        }
    }
}

#[cfg(test)]
mod urban_layer_tests {
    use super::*;

    #[test]
    fn streamed_layer_entity_is_created_when_geometry_arrives_late() {
        let ctx = engine_core::EngineContext::new();
        register_urban_detail_mesh(
            &ctx,
            MeshData::new("urban_lidar_props", Vec::new(), Vec::new()),
            "Urban_Tile_Props",
        );
        assert!(ctx.world.read().find_by_name("Urban_Tile_Props").is_none());

        let mut mesh = MeshData::cube(1.0);
        mesh.name = "urban_lidar_props".into();
        register_urban_detail_mesh(&ctx, mesh, "Urban_Tile_Props");
        let world = ctx.world.read();
        let entity = world
            .find_by_name("Urban_Tile_Props")
            .expect("streamed layer entity");
        assert_eq!(entity.mesh.as_deref(), Some("urban_lidar_props"));
    }

    #[test]
    fn runtime_vehicle_hydration_creates_transient_articulated_children() {
        let ctx = engine_core::EngineContext::new();
        let prefabs = [
            engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab::build_reference_automobile(),
            engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab::build_reference_urban_bus(),
            engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab::build_reference_motorcycle(),
            engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab::build_reference_electric_scooter(),
        ];
        let mut total_parts = 0;
        for prefab in prefabs {
            let asset_id = prefab.base.id.clone();
            let expected = prefab
                .parts
                .iter()
                .filter(|part| part.attached && part.articulation.is_some())
                .count();
            let mesh_key = format!("SM_Runtime_{asset_id}");
            let material_key = format!("MI_Runtime_{asset_id}");
            let vehicle_id = ctx.world.write().spawn(
                Entity::new(format!("BP_{asset_id}"))
                    .with_class("VehicleActor")
                    .with_tag("Vehicle"),
            );
            hydrate_runtime_vehicle_parts(&ctx, vehicle_id, prefab, &mesh_key, &material_key);
            let world = ctx.world.read();
            let vehicle = world.get(vehicle_id).unwrap();
            assert_eq!(vehicle.mesh.as_deref(), Some(mesh_key.as_str()));
            assert!(vehicle.components.contains_key("VehiclePrefabState"));
            let children = world
                .entities
                .values()
                .filter(|entity| {
                    entity.parent == Some(vehicle_id) && entity.tags.contains("VehiclePart")
                })
                .collect::<Vec<_>>();
            assert_eq!(children.len(), expected, "{asset_id}");
            assert!(children
                .iter()
                .all(|entity| !entity.persistent && entity.mesh.is_some()));
            total_parts += children.len();
        }
        assert_eq!(
            total_parts, 15,
            "all four prefab categories should hydrate their moving parts"
        );
    }

    #[test]
    fn saved_vehicle_state_restores_mesh_material_and_children() {
        let ctx = engine_core::EngineContext::new();
        let prefab = engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab::build_reference_urban_bus();
        let mut entity = Entity::new("saved bus")
            .with_class("VehicleActor")
            .with_mesh("saved_bus_mesh", "saved_bus_paint");
        entity.components.insert(
            "VehiclePrefabState".into(),
            serde_json::to_value(&prefab).unwrap(),
        );
        let id = ctx.world.write().spawn(entity);
        restore_saved_vehicle_prefabs(&ctx);
        restore_saved_vehicle_prefabs(&ctx);
        assert!(ctx.contains_mesh(&format!("SM_VehicleRuntime_{}", id)));
        assert!(ctx.materials.read().get("saved_bus_paint").is_some());
        let world = ctx.world.read();
        assert_eq!(
            world
                .entities
                .values()
                .filter(|e| e.parent == Some(id) && e.tags.contains("VehiclePart"))
                .count(),
            4
        );
    }

    #[test]
    fn restored_instances_do_not_share_mutable_geometry() {
        let ctx = engine_core::EngineContext::new();
        let original = engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab::build_reference_automobile();
        let mut modified = original.clone();
        modified
            .parts
            .iter_mut()
            .find(|p| p.id == "door_front_left")
            .unwrap()
            .dimensions[2] *= 0.5;
        let ids = [original, modified].map(|prefab| {
            let mut entity = Entity::new("car").with_mesh("shared_old_mesh", "paint");
            entity.components.insert(
                "VehiclePrefabState".into(),
                serde_json::to_value(prefab).unwrap(),
            );
            ctx.world.write().spawn(entity)
        });
        restore_saved_vehicle_prefabs(&ctx);
        let world = ctx.world.read();
        assert_ne!(
            world.get(ids[0]).unwrap().mesh,
            world.get(ids[1]).unwrap().mesh
        );
        let door_mesh = |id| {
            world
                .entities
                .values()
                .find(|e| {
                    e.parent == Some(id)
                        && e.components
                            .get("VehiclePartId")
                            .and_then(serde_json::Value::as_str)
                            == Some("door_front_left")
                })
                .unwrap()
                .mesh
                .clone()
        };
        assert_ne!(door_mesh(ids[0]), door_mesh(ids[1]));
    }
}
