//! Play-In-Editor (PIE) & Live Simulation Tick Module (`app/pie_loop.rs`).
//! Extracted from `main.rs` for clean OOP modularity:
//! - PlayerController input, capsule wall sliding & stair step-up
//! - Single-pass obstacle gathering shared by Player + all `BP_ZombieEnemy` units
//! - Zombie AI attack damage feedback (camera shake + audio impact + BP Health sync)
//! - Multi-core `rayon` skeletal skinning with zero-stall in-place Vulkan vertex upload

use crate::EditorApp;
use crate::Entity;
use engine_animation::root_motion::RootMotionMode;
use engine_animation::{blend_layered_pose, sample_clip_normalized, upper_body_bone_mask};
use engine_gameplay::character_locomotion::{
    CharacterMoveIntent, MotionAuthorityMode, MovementDomain,
};
use engine_gameplay::collision::CharacterCollider;
use engine_gameplay::player_controller::PlayerInput;
use engine_render::niagara::VfxImpactEvent;
use glam::{Mat4, Quat, Vec3};
use std::collections::HashSet;
use winit::keyboard::KeyCode;

/// Resolve the gameplay character by its semantic tag first. Names are retained only as
/// compatibility fallbacks for older projects that predate the `Player` tag convention.
fn resolve_player_entity(world: &engine_core::world::World) -> Option<&Entity> {
    world
        .find_by_tag("Player")
        .into_iter()
        .find(|entity| entity.active)
        .or_else(|| world.find_by_name("Remy_Player"))
        .or_else(|| world.find_by_name("SK_Mannequin_01"))
}

fn camera_relative_wish(camera_forward: Vec3, forward: f32, right: f32) -> Vec3 {
    let mut cam_fwd = camera_forward.with_y(0.0).normalize_or_zero();
    if cam_fwd.length_squared() < 0.01 {
        cam_fwd = -Vec3::Z;
    }
    let cam_right = cam_fwd.cross(Vec3::Y).normalize_or_zero();
    cam_fwd * forward + cam_right * right
}

fn root_motion_mode_for_motor(
    graph: &engine_animation::runtime_graph::UnifiedAnimGraph,
    preview_active: bool,
) -> RootMotionMode {
    if preview_active {
        return RootMotionMode::InPlace;
    }
    graph
        .active_montage
        .as_ref()
        .filter(|montage| {
            montage.slot == engine_animation::runtime_graph::MontageLayerSlot::FullBody
        })
        .map(|montage| montage.root_motion_mode)
        .unwrap_or(RootMotionMode::InPlace)
}

#[cfg(test)]
fn preferred_articulated_vehicle_part(
    prefab: &engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab,
) -> Option<&str> {
    engine_gameplay::vehicle_hierarchy::preferred_articulated_vehicle_part(prefab)
}

fn vehicle_runtime_profile(
    prefab: &engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab,
) -> (
    engine_gameplay::vehicle::VehicleSpec,
    engine_gameplay::vehicle::VehicleAsset,
    Vec<engine_gameplay::vehicle_hierarchy::VehicleCameraSocket>,
) {
    let mut spec = prefab.base.spec.clone();
    spec.mass_kg = prefab.base.mass_kg;
    if let Some((min, max)) = crate::vehicle_editor::vehicle_local_bounds(prefab) {
        spec.collision_half_extents_m = ((max - min) * 0.5).to_array();
        spec.collision_center_local_m = Some(((max + min) * 0.5).to_array());
    }
    (spec, prefab.base.clone(), prefab.cameras.clone())
}

fn step_vehicle_prefab_entities(world: &mut engine_core::world::World, dt: f32) {
    engine_gameplay::vehicle_hierarchy::step_world_vehicle_prefabs(world, dt);
}

/// Pre-classified anatomical bone role cached once per skeleton so the hot per-frame
/// skinning loop performs zero heap `String::to_lowercase()` allocations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoneRole {
    Other,
    Hips,
    LeftUpLeg,
    RightUpLeg,
    LeftLeg,
    RightLeg,
    LeftArm,
    RightArm,
    LeftForeArm,
    RightForeArm,
    Spine,
    Neck,
    Head,
}

impl EditorApp {
    fn process_impact_vfx_events(&mut self) {
        let (spawns, cam_cues) = self
            .game_session
            .drain_impact_vfx(&self.ctx, &self.impact_vfx_queue);
        for spawn in spawns {
            let _ = self.niagara.vfx.trigger_surface_impact(&VfxImpactEvent {
                surface: spawn.surface,
                location: spawn.location,
                normal: spawn.normal,
                intensity: spawn.intensity,
            });
        }
        for cam_cue in cam_cues {
            self.camera.shake_intensity = self.camera.shake_intensity.max(cam_cue.trauma_01 * 0.35);
        }
    }

    pub(crate) fn build_mannequin_masks(
        skeleton: &engine_animation::Skeleton,
    ) -> (Vec<f32>, Vec<f32>) {
        let upper = upper_body_bone_mask(skeleton);
        let full = skeleton
            .bones
            .iter()
            .map(|b| if b.parent.is_none() { 0.65 } else { 1.0 })
            .collect();
        (upper, full)
    }

    pub(crate) fn build_mannequin_bone_roles(
        skeleton: &engine_animation::Skeleton,
    ) -> Vec<BoneRole> {
        skeleton
            .bones
            .iter()
            .map(|b| {
                let nl = b.name.to_lowercase();
                if nl.contains("hips") || nl.contains("pelvis") {
                    BoneRole::Hips
                } else if nl.contains("leftupleg") {
                    BoneRole::LeftUpLeg
                } else if nl.contains("rightupleg") {
                    BoneRole::RightUpLeg
                } else if nl.contains("leftleg") {
                    BoneRole::LeftLeg
                } else if nl.contains("rightleg") {
                    BoneRole::RightLeg
                } else if nl.contains("leftforearm") {
                    BoneRole::LeftForeArm
                } else if nl.contains("rightforearm") {
                    BoneRole::RightForeArm
                } else if nl.contains("leftarm") {
                    BoneRole::LeftArm
                } else if nl.contains("rightarm") {
                    BoneRole::RightArm
                } else if nl.contains("spine") {
                    BoneRole::Spine
                } else if nl.contains("neck") {
                    BoneRole::Neck
                } else if nl.contains("head") {
                    BoneRole::Head
                } else {
                    BoneRole::Other
                }
            })
            .collect()
    }

    pub(crate) fn set_mannequin_skeleton(&mut self, skeleton: engine_animation::Skeleton) {
        (
            self.mannequin_upper_body_mask,
            self.mannequin_full_body_mask,
        ) = Self::build_mannequin_masks(&skeleton);
        self.mannequin_bone_roles = Self::build_mannequin_bone_roles(&skeleton);
        self.mannequin_skel = skeleton;
        let mesh_min_y = self
            .player_rig_parts
            .iter()
            .map(|(_, mesh, _)| mesh.aabb().min.y)
            .filter(|y| y.is_finite())
            .reduce(f32::min);
        self.character_debug
            .rebind_skeleton_with_mesh_bounds(&self.mannequin_skel, mesh_min_y);
        self.pie_stride_speeds.clear();
        self.pie_prev_player_pose = None;
        self.action_rpg.socket_bone_globals.clear();
    }

    fn ensure_mesh_collider(&mut self, entity: engine_core::world::EntityId) -> bool {
        if self.physics.has_body(entity) {
            return true;
        }
        let collider = {
            let world = self.ctx.world.read();
            let Some(actor) = world.get(entity) else {
                return false;
            };
            if !actor.active || actor.tags.contains("NoCollision") {
                return false;
            }
            let Some(mesh_name) = actor.mesh.as_deref() else {
                return false;
            };
            let Some(mesh) = self
                .ctx
                .get_mesh_shared(mesh_name)
                .filter(|m| !m.vertices.is_empty())
            else {
                return false;
            };
            (actor.transform, mesh.aabb(), actor.material.clone())
        };
        let surface = collider
            .2
            .as_deref()
            .and_then(|name| self.ctx.materials.read().get(name).cloned());
        if let Some(material) = surface {
            self.physics.add_mesh_aabb_collider_with_material(
                entity,
                collider.0.position,
                collider.0.rotation,
                collider.0.scale,
                collider.1,
                engine_physics::BodyKind::Static,
                &material,
            );
        } else {
            self.physics.add_mesh_aabb_collider(
                entity,
                collider.0.position,
                collider.0.rotation,
                collider.0.scale,
                collider.1,
                engine_physics::BodyKind::Static,
            );
        }
        self.physics.has_body(entity)
    }

    fn restore_pickup_collider(
        &mut self,
        entity: engine_core::world::EntityId,
        position: Vec3,
        rotation: Quat,
    ) {
        if !self.physics.resume_body(entity, position, rotation) {
            if self.physics.has_body(entity) {
                self.physics.set_body_transform(entity, position, rotation);
            } else {
                self.ensure_mesh_collider(entity);
            }
        }
    }

    /// Forces `cached_obstacles` to rebuild on the next tick (call after any transform/rotation/scale edit!).
    pub(crate) fn invalidate_collision_cache(&mut self) {
        self.cached_obstacles.clear();
        self.cached_obstacles_entity_count = usize::MAX;
    }

    /// Single source of truth for sampling the active level's walkable ground height at `(x, z)`.
    pub(crate) fn sample_scene_floor_y(&self, x: f32, z: f32) -> f32 {
        let has_terrain = self
            .ctx
            .world
            .read()
            .find_by_name("Floor_Terrain")
            .is_some();
        if has_terrain {
            self.terrain.sample_height(x, z)
        } else {
            0.0
        }
    }

    /// Steps the entire per-frame PIE, Editor Camera, Physics, AI, Blueprints & Skeletal Skinning loop.
    pub(crate) fn step_pie_and_simulation(&mut self, raw_dt: f32) {
        let dt = if self.pie_active
            && self.m50_session.is_some()
            && self.action_rpg.melee.hitstop_remaining_s > 0.0
        {
            self.action_rpg.melee.hitstop_remaining_s =
                (self.action_rpg.melee.hitstop_remaining_s - raw_dt).max(0.0);
            raw_dt * 0.06
        } else {
            raw_dt
        };
        let remake_inv_paused = (self.pie_active
            && self.horror_weapon_enabled
            && self.active_widget_name == "WBP_Inventory")
            || self.horror_main_menu.is_open()
            || self.horror_intro_cutscene.active;

        // Drain UE5 UMG Blueprint commands (`AddToViewport`, `RemoveFromParent`, `SetShowMouseCursor`)
        if self.pie_active {
            self.process_pending_ui_bp_commands();
        }

        // Drain Level Blueprint `PlayCutscene` requests (only plays if the CutsceneActor exists in the scene!)
        if self.pie_active && !self.horror_intro_cutscene.active {
            let queued_cs: Vec<String> = {
                let mut q = self.pending_cutscene_triggers.lock();
                if q.is_empty() {
                    Vec::new()
                } else {
                    std::mem::take(&mut *q)
                }
            };
            if let Some(actor_name) = queued_cs.into_iter().next() {
                let cs_opt = self
                    .ctx
                    .world
                    .read()
                    .find_by_name(&actor_name)
                    .filter(|e| e.active)
                    .and_then(|e| e.cutscene.clone());
                if let Some(cs) = cs_opt {
                    if self.horror_intro_cutscene.start_from_component(
                        &cs,
                        self.player_ctrl.position,
                        self.player_ctrl.yaw,
                    ) {
                        self.re_fixed_camera_mode = false;
                        self.scene_cam_director.reset();
                        self.set_pie_mouse_capture(false);
                    }
                }
            }
        }

        // Step Opening Survival Horror Wake-Up Cutscene (`RE_WakeUpFromFloor` + Cinematic Camera + Fade)
        if self.pie_active
            && (self.horror_intro_cutscene.active
                || self.horror_intro_cutscene.post_fade_alpha > 0.0)
        {
            if self.horror_intro_cutscene.active {
                // Strictly prevent any menu or inventory from staying open during a cutscene
                if self.active_widget_name == "WBP_Inventory" {
                    self.active_widget_name = "WBP_MainHUD".into();
                    self.show_hud_overlay = false;
                }
                if self.horror_main_menu.is_open() {
                    self.horror_main_menu.close();
                }
            }
            let was_active = self.horror_intro_cutscene.active;
            let finished = self.horror_intro_cutscene.tick(dt);
            if self.horror_intro_cutscene.active {
                let (cpos, ctgt, cfov) = self.horror_intro_cutscene.sample_camera();
                self.camera.position = cpos;
                self.camera.target = ctgt;
                self.camera.fov_degrees = cfov;
                if self.mannequin_clips.contains_key("RE_WakeUpFromFloor") {
                    self.mannequin_sm
                        .state_clips
                        .insert("WakeUpFromFloor".into(), "RE_WakeUpFromFloor".into());
                    self.mannequin_sm.current_state = "WakeUpFromFloor".into();
                    self.mannequin_sm.current_time = self.horror_intro_cutscene.elapsed.min(4.58);
                    self.mannequin_sm.blend_from_state = None;
                }
            } else if finished && was_active {
                self.mannequin_sm.current_state = "Idle".into();
                self.mannequin_sm.current_time = 0.0;
                self.set_pie_mouse_capture(true);
            }
        }

        // Track Survival Horror session playtime + quick shortcuts: [F5] Typewriter Save, [M] Main Menu
        if self.pie_active
            && self.current_project.template == "SurvivalHorror"
            && !remake_inv_paused
        {
            self.horror_main_menu.session_playtime_secs += dt.clamp(0.0, 0.1);
            if self
                .action_rpg
                .edge_trigger(14, self.keys_held.contains(&KeyCode::F5))
            {
                self.horror_main_menu.open_typewriter_save();
                self.set_pie_mouse_capture(false);
            } else if self
                .action_rpg
                .edge_trigger(15, self.keys_held.contains(&KeyCode::KeyM))
            {
                self.horror_main_menu.open_title();
                self.set_pie_mouse_capture(false);
            }
        }

        // Action RPG Modern Runtime: WorldTimeState, Dynamic MusicStemDirector & [F5]/[F9] WorldSavePackage v2!
        if self.pie_active && self.action_rpg.enabled {
            self.action_rpg.world_time.tick(dt.clamp(0.0, 0.1), 12.0);
            let boss_near = self.zombie_enemies.iter().any(|z| {
                z.alive
                    && (z.display_name.to_lowercase().contains("boss")
                        || z.display_name.to_lowercase().contains("capo"))
                    && z.loco.position.distance(self.player_ctrl.position) < 28.0
            });
            let combat_active = self.action_rpg.combo.hit_count > 0
                || self
                    .zombie_enemies
                    .iter()
                    .any(|z| z.alive && z.loco.position.distance(self.player_ctrl.position) < 16.0);
            let target_music = if boss_near {
                engine_audio::middleware::MusicState::Boss
            } else if combat_active {
                engine_audio::middleware::MusicState::Combat
            } else {
                engine_audio::middleware::MusicState::Explore
            };
            self.action_rpg.music_director.set_state(target_music);
            self.action_rpg
                .music_director
                .update_and_mix(dt.clamp(0.0, 0.1), &self.audio_mixer);

            if self
                .action_rpg
                .edge_trigger(16, self.keys_held.contains(&KeyCode::F5))
            {
                let save_path = self
                    .current_project
                    .saved_dir()
                    .join("QuickSave")
                    .join("quicksave.sav");
                let mut pkg = engine_core::save_system::WorldSavePackage {
                    save_kind: engine_core::save_system::SaveKind::QuickSave,
                    preset: engine_core::save_system::WorldSavePreset::OpenWorld,
                    base_world_id: self.current_project.name.clone(),
                    world_clock_seconds: self.action_rpg.world_time.calendar.total_game_seconds,
                    ..Default::default()
                };
                pkg.global_state
                    .insert("player_hp".into(), serde_json::json!(self.player_hp));
                pkg.global_state.insert(
                    "player_energy".into(),
                    serde_json::json!(self.action_rpg.progression.energy),
                );
                pkg.global_state.insert(
                    "player_level".into(),
                    serde_json::json!(self.action_rpg.progression.level),
                );
                pkg.global_state.insert(
                    "player_xp".into(),
                    serde_json::json!(self.action_rpg.progression.xp),
                );
                pkg.global_state.insert(
                    "player_pos".into(),
                    serde_json::json!(self.player_ctrl.position.to_array()),
                );
                pkg.global_state.insert(
                    "enemies_defeated".into(),
                    serde_json::json!(self.action_rpg.enemies_defeated),
                );
                for z in &self.zombie_enemies {
                    let pid = engine_core::persistence_id::PersistentId::from_seed_key(
                        &self.current_project.name,
                        &z.display_name,
                    );
                    if z.alive {
                        let mut rec = engine_core::save_system::EntityDeltaRecord::from_transform(
                            pid,
                            "piazza_noce",
                            z.loco.position,
                            glam::Quat::IDENTITY,
                            Vec3::ONE,
                        );
                        rec.custom_state
                            .insert("hp".into(), serde_json::json!(z.hp));
                        pkg.entity_deltas.insert(pid, rec);
                    } else {
                        pkg.tombstones.insert(pid);
                    }
                }
                match pkg.save_atomic_verified(&save_path) {
                    Ok(_) => self.show_toast("Quick Save v2 salvato (Blake3 + .bak) [F5]"),
                    Err(e) => self.show_toast(format!("Errore Quick Save: {e}")),
                }
            } else if self
                .action_rpg
                .edge_trigger(17, self.keys_held.contains(&KeyCode::F9))
            {
                let save_path = self
                    .current_project
                    .saved_dir()
                    .join("QuickSave")
                    .join("quicksave.sav");
                match engine_core::save_system::WorldSavePackage::load_verified_with_recovery(
                    &save_path,
                ) {
                    Ok(outcome) => {
                        let pkg = outcome.package;
                        let recovered = outcome.recovered_from_backup;
                        self.action_rpg.world_time.calendar.total_game_seconds =
                            pkg.world_clock_seconds;
                        if let Some(hp) = pkg.global_state.get("player_hp").and_then(|v| v.as_f64())
                        {
                            self.player_hp = hp as f32;
                        }
                        if let Some(en) = pkg
                            .global_state
                            .get("player_energy")
                            .and_then(|v| v.as_f64())
                        {
                            self.action_rpg.progression.energy = en as f32;
                        }
                        if let Some(arr) = pkg
                            .global_state
                            .get("player_pos")
                            .and_then(|v| v.as_array())
                        {
                            if arr.len() >= 3 {
                                self.player_ctrl.position = Vec3::new(
                                    arr[0].as_f64().unwrap_or(0.0) as f32,
                                    arr[1].as_f64().unwrap_or(0.0) as f32,
                                    arr[2].as_f64().unwrap_or(0.0) as f32,
                                );
                            }
                        }
                        for z in &mut self.zombie_enemies {
                            let pid = engine_core::persistence_id::PersistentId::from_seed_key(
                                &self.current_project.name,
                                &z.display_name,
                            );
                            if pkg.tombstones.contains(&pid) {
                                z.alive = false;
                                z.hp = 0.0;
                            } else if let Some(d) = pkg.entity_deltas.get(&pid) {
                                z.alive = true;
                                z.loco.position = Vec3::from_array(d.position);
                                if let Some(hp) = d.custom_state.get("hp").and_then(|v| v.as_f64())
                                {
                                    z.hp = hp as f32;
                                }
                            }
                        }
                        let tag = if recovered {
                            " (recuperato da .bak)"
                        } else {
                            ""
                        };
                        self.show_toast(format!("Quick Load v2 ripristinato{tag} [F9]"));
                    }
                    Err(e) => self.show_toast(format!("Nessun Quick Save valido: {e}")),
                }
            }
        }

        // Dynamic City-Wide Tile Streaming (works in BOTH Edit Mode & Play Mode as you explore the entire city!)
        if self.city_streamer.enabled {
            let viewer_xz = if self.pie_active {
                resolve_player_entity(&self.ctx.world.read())
                    .map(|e| [e.transform.position.x, e.transform.position.z])
                    .unwrap_or([self.camera.position.x, self.camera.position.z])
            } else {
                [self.camera.position.x, self.camera.position.z]
            };
            let hysteresis = 220.0_f32.min((self.city_streamer.stream_radius_m * 0.5).max(1.0));
            let prepared = if let Some(worker) = self.city_stream_worker.as_mut() {
                worker.tick(&mut self.city_streamer, viewer_xz, dt, hysteresis)
            } else if self
                .city_streamer
                .needs_stream_update(viewer_xz, hysteresis)
            {
                self.city_streamer.stream_around(viewer_xz).map(Some)
            } else {
                Ok(None)
            };
            match prepared {
                Ok(Some(mut district)) => {
                    self.invalidate_collision_cache();
                    let center = self.city_streamer.last_stream_local_xz;
                    let building_count = district.building_count;
                    self.action_rpg.minimap_roads = std::mem::take(&mut district.road_segments_2d);
                    self.action_rpg.minimap_buildings =
                        std::mem::take(&mut district.building_footprints_2d);
                    let invalid_names =
                        engine_world::urban_scene::install_district(&self.ctx, district);
                    // Mandato 11C §13: Pre-warm WorldAccel indexes during streaming so queries never spike!
                    self.ctx.world.read().prepare_indexes();
                    if let Some(r) = self.renderer.as_mut() {
                        for n in &invalid_names {
                            r.invalidate_mesh(n);
                        }
                    }
                    self.action_rpg.cartography.sync_streamed_3d_district(
                        &self.action_rpg.minimap_buildings,
                        &self.action_rpg.minimap_roads,
                        center,
                        self.city_streamer.stream_radius_m,
                    );
                    // Immediately re-register streamed building/terrain/road TriMeshes in Rapier3D PhysicsWorld (zero collider gap!)
                    {
                        let world_r = self.ctx.world.read();
                        for ent in world_r.entities.values() {
                            if let Some(mn) = ent.mesh.as_deref() {
                                if invalid_names.iter().any(|x| x == mn) {
                                    self.physics.remove_body(ent.id);
                                }
                            }
                        }
                        self.physics.sync_world_static_colliders_with_materials(
                            &world_r,
                            &self.ctx.asset_registry.read(),
                            &self.ctx.materials.read(),
                        );
                    }
                    self.ctx.logger.info(
                        "CityStreaming",
                        format!(
                            "Streamed {} city tiles ({} buildings) at ({:.0}, {:.0})",
                            self.city_streamer.active_tiles_loaded,
                            building_count,
                            center[0],
                            center[1]
                        ),
                    );
                }
                Ok(None) => {}
                Err(error) => self
                    .ctx
                    .logger
                    .warn("CityStreaming", format!("District refresh failed: {error}")),
            }
            // The terrain collision mesh is a square with a 40 m border.
            // After a teleport, keep the player still until it covers the destination.
            let center = self.city_streamer.last_stream_local_xz;
            let terrain_half_extent = self.city_streamer.stream_radius_m + 40.0;
            if self.pie_active
                && ((viewer_xz[0] - center[0]).abs() > terrain_half_extent
                    || (viewer_xz[1] - center[1]).abs() > terrain_half_extent)
            {
                return;
            }
        }

        // Streamed meshes can change their bounds while keeping the same entities.
        if self.pie_active || (self.playing && !self.zombie_enemies.is_empty()) {
            let world = self.ctx.world.read();
            if self.cached_obstacles_entity_count != world.entities.len() {
                self.cached_obstacles = CharacterCollider::gather_world_obstacles(
                    &world,
                    &self.ctx.asset_registry.read(),
                );
                self.cached_obstacles_entity_count = world.entities.len();
            }
        }

        if self.pie_active && !remake_inv_paused {
            step_vehicle_prefab_entities(&mut self.ctx.world.write(), dt);
            let mut driving_active = false;
            {
                // Dedicated Vehicle Driving Loop when Player is Seated inside a Vehicle (§2.6)
                if let Some(vid) = self.action_rpg.active_vehicle_id {
                    driving_active = true;
                    let gas = (self.keys_held.contains(&KeyCode::KeyW) as i32) as f32;
                    let brk = (self.keys_held.contains(&KeyCode::KeyS) as i32) as f32;
                    let str_in = (self.keys_held.contains(&KeyCode::KeyA) as i32
                        - self.keys_held.contains(&KeyCode::KeyD) as i32)
                        as f32;
                    let engine_condition = self
                        .action_rpg
                        .active_vehicle_damage
                        .engine_health
                        .clamp(0.0, 1.0);
                    let wheel_condition = self
                        .action_rpg
                        .active_vehicle_damage
                        .average_wheel_health()
                        .clamp(0.0, 1.0);
                    let hbrk = self.keys_held.contains(&KeyCode::Space);
                    let mount_transitioning = self.character_debug.vehicle_ctrl.is_transitioning();
                    let v_input = engine_gameplay::vehicle::VehicleInput {
                        throttle: if mount_transitioning {
                            0.0
                        } else {
                            gas * (0.25 + 0.75 * engine_condition)
                        },
                        brake: if mount_transitioning { 1.0 } else { brk },
                        steer: if mount_transitioning {
                            0.0
                        } else {
                            str_in * (0.55 + 0.45 * wheel_condition)
                        },
                        handbrake: hbrk || mount_transitioning,
                        horn: !mount_transitioning && self.keys_held.contains(&KeyCode::KeyH),
                    };
                    // Interruptible vehicle approach / door-opening (§8): pressing Dodge cancels mount cleanly!
                    if self.character_debug.vehicle_ctrl.is_interruptible()
                        && (self.keys_held.contains(&KeyCode::ControlLeft)
                            || self.keys_held.contains(&KeyCode::AltLeft))
                    {
                        if let Some(close_door) = self.character_debug.vehicle_ctrl.interrupt() {
                            let _ = engine_gameplay::vehicle_hierarchy::set_world_vehicle_driver_door_open(
                                &mut self.ctx.world.write(),
                                vid,
                                close_door,
                            );
                        }
                        self.character_debug.last_vehicle_pose_targets = None;
                        self.physics.end_kinematic_control(vid, Vec3::ZERO);
                        self.action_rpg.active_vehicle_id = None;
                        self.action_rpg.hud_mode = engine_ui::contextual_ui::HudContextMode::OnFoot;
                        driving_active = false;
                    }
                    if self.action_rpg.edge_trigger(12, v_input.horn) {
                        if let Some(sfx) = self.action_rpg.skill_sfx.get("vehicle.horn") {
                            self.audio_mixer.play_stereo_buffer(
                                sfx,
                                engine_audio::AudioBus::Sfx,
                                0.88,
                                0.88,
                            );
                        } else {
                            engine_audio::domain_systems::VehicleAudioRig::default()
                                .play_horn(&self.audio_mixer);
                        }
                    }
                    let prev_vpos = Vec3::from_array(self.action_rpg.active_vehicle_state.position);
                    engine_gameplay::vehicle::step_vehicle_physics(
                        &self.action_rpg.active_vehicle_spec,
                        &mut self.action_rpg.active_vehicle_state,
                        &v_input,
                        dt,
                    );
                    let impact_speed_mps = self.action_rpg.active_vehicle_state.forward_speed.abs();
                    let mut next_vpos =
                        Vec3::from_array(self.action_rpg.active_vehicle_state.position);
                    if let Some((target_pitch, target_roll)) =
                        engine_gameplay::vehicle::sample_vehicle_ground_attitude(
                            &self.action_rpg.active_vehicle_asset,
                            self.action_rpg.active_vehicle_state.yaw,
                            |local_x, local_z| {
                                self.sample_scene_floor_y(
                                    next_vpos.x + local_x,
                                    next_vpos.z + local_z,
                                )
                            },
                        )
                    {
                        let response = (dt.max(0.0) * 7.5).clamp(0.0, 1.0);
                        self.action_rpg.active_vehicle_state.pitch +=
                            (target_pitch - self.action_rpg.active_vehicle_state.pitch) * response;
                        if let Some(target_roll) = target_roll {
                            self.action_rpg.active_vehicle_state.roll += (target_roll
                                - self.action_rpg.active_vehicle_state.roll)
                                * response;
                        }
                    }
                    let v_rot = Quat::from_euler(
                        glam::EulerRot::YXZ,
                        self.action_rpg.active_vehicle_state.yaw,
                        self.action_rpg.active_vehicle_state.pitch,
                        self.action_rpg.active_vehicle_state.roll,
                    );
                    let requested_motion = next_vpos - prev_vpos;
                    let requested_distance = requested_motion.length();
                    let mut character_candidates = Vec::new();
                    let zombie_ids: HashSet<_> = self
                        .zombie_enemies
                        .iter()
                        .map(|enemy| enemy.entity_id)
                        .collect();
                    let other_character_proxies: Vec<_> = self
                        .ctx
                        .world
                        .read()
                        .entities
                        .values()
                        .filter(|entity| {
                            entity.id != vid
                                && entity.active
                                && !zombie_ids.contains(&entity.id)
                                && !entity.tags.contains("Player")
                                && !entity.tags.contains("Dead")
                                && (entity.tags.contains("Character")
                                    || entity.class_name == "Character"
                                    || entity.class_name.ends_with("Character"))
                        })
                        .map(|entity| {
                            let radius = entity
                                .components
                                .get("CharacterCapsuleRadius")
                                .and_then(|value| value.as_f64())
                                .unwrap_or(0.36) as f32;
                            let height = entity
                                .components
                                .get("CharacterCapsuleHeight")
                                .and_then(|value| value.as_f64())
                                .unwrap_or(1.82) as f32;
                            (
                                entity.id,
                                entity.transform.position,
                                radius.clamp(0.1, 1.5),
                                height.clamp(0.5, 4.0),
                            )
                        })
                        .collect();
                    let mut other_character_candidates = Vec::new();
                    if requested_distance > 1e-4 {
                        for (idx, enemy) in self.zombie_enemies.iter().enumerate() {
                            if !enemy.alive {
                                continue;
                            }
                            if let Some(distance) =
                                engine_gameplay::vehicle::vehicle_capsule_sweep_toi(
                                    &self.action_rpg.active_vehicle_spec,
                                    prev_vpos,
                                    requested_motion,
                                    v_rot,
                                    enemy.loco.position,
                                    0.36,
                                    1.82,
                                )
                            {
                                character_candidates.push((
                                    distance,
                                    idx,
                                    enemy.entity_id,
                                    enemy.loco.position,
                                ));
                            }
                        }
                        for (entity_id, position, radius, height) in &other_character_proxies {
                            if let Some(distance) =
                                engine_gameplay::vehicle::vehicle_capsule_sweep_toi(
                                    &self.action_rpg.active_vehicle_spec,
                                    prev_vpos,
                                    requested_motion,
                                    v_rot,
                                    *position,
                                    *radius,
                                    *height,
                                )
                            {
                                other_character_candidates.push((distance, *entity_id, *position));
                            }
                        }
                    }
                    let nearest_character = character_candidates
                        .iter()
                        .map(|c| c.0)
                        .chain(other_character_candidates.iter().map(|c| c.0))
                        .fold(f32::INFINITY, f32::min);
                    let character_limited_distance = if nearest_character.is_finite() {
                        (nearest_character - 0.06).clamp(0.0, requested_distance)
                    } else {
                        requested_distance
                    };
                    let sweep_motion = if requested_distance > 1e-4 {
                        requested_motion / requested_distance * character_limited_distance
                    } else {
                        Vec3::ZERO
                    };
                    let requested_forward_speed =
                        self.action_rpg.active_vehicle_state.forward_speed;
                    let requested_velocity = self.action_rpg.active_vehicle_state.velocity;
                    if self.physics.metrics().total_colliders > 0 {
                        let (resolved_position, hit) =
                            engine_gameplay::vehicle::resolve_vehicle_motion_limited(
                                &mut self.physics,
                                vid,
                                &self.action_rpg.active_vehicle_spec,
                                &mut self.action_rpg.active_vehicle_state,
                                prev_vpos,
                                sweep_motion,
                                v_rot,
                                requested_distance,
                            );
                        next_vpos = resolved_position;
                        self.action_rpg.active_vehicle_state.forward_speed =
                            requested_forward_speed;
                        self.action_rpg.active_vehicle_state.velocity = requested_velocity;
                        self.action_rpg
                            .active_vehicle_state
                            .reconcile_blocked_motion(requested_motion, next_vpos - prev_vpos);
                        let contact = hit.and_then(|h| h.entity);
                        if contact.is_some() && contact != self.action_rpg.previous_vehicle_contact
                        {
                            self.action_rpg
                                .active_vehicle_damage
                                .apply_impact(impact_speed_mps);
                            self.action_rpg.vehicle_hud.integrity_norm =
                                self.action_rpg.active_vehicle_damage.body_health;
                            let surface = contact
                                .and_then(|id| {
                                    self.ctx
                                        .world
                                        .read()
                                        .get(id)
                                        .and_then(|e| e.material.clone())
                                })
                                .and_then(|name| {
                                    self.ctx
                                        .materials
                                        .read()
                                        .get(&name)
                                        .map(|m| m.physical.surface_type)
                                })
                                .unwrap_or(engine_core::material::PhysicalSurfaceType::Metal);
                            self.audio_mixer
                                .play_surface_impact_scaled(surface, impact_speed_mps / 22.0);
                            self.camera.shake_intensity = self
                                .camera
                                .shake_intensity
                                .max((impact_speed_mps * 0.006).clamp(0.025, 0.16));
                            if let Ok(value) =
                                serde_json::to_value(&self.action_rpg.active_vehicle_damage)
                            {
                                if let Some(vehicle) = self.ctx.world.write().get_mut(vid) {
                                    vehicle
                                        .components
                                        .insert("VehicleDamageState".into(), value);
                                }
                            }
                        }
                        self.action_rpg.previous_vehicle_contact = contact;
                    } else {
                        next_vpos = prev_vpos + sweep_motion;
                        self.action_rpg.previous_vehicle_contact = None;
                        self.action_rpg.active_vehicle_state.forward_speed =
                            requested_forward_speed;
                        self.action_rpg.active_vehicle_state.velocity = requested_velocity;
                        self.action_rpg
                            .active_vehicle_state
                            .reconcile_blocked_motion(requested_motion, next_vpos - prev_vpos);
                    }
                    let resolved_distance = (next_vpos - prev_vpos).length();
                    let mut current_character_contacts = HashSet::new();
                    for (distance, idx, character_id, character_pos) in character_candidates {
                        if distance > resolved_distance + 0.08 {
                            continue;
                        }
                        current_character_contacts.insert(character_id);
                        if !self
                            .action_rpg
                            .vehicle_contacted_characters
                            .contains(&character_id)
                            && impact_speed_mps >= 2.5
                        {
                            let damage = (self.action_rpg.active_vehicle_spec.effective_mass_kg()
                                * impact_speed_mps
                                / 350.0)
                                .clamp(5.0, 120.0);
                            let mut push =
                                (character_pos - prev_vpos).with_y(0.0).normalize_or_zero();
                            if push.length_squared() < 1e-6 {
                                push = requested_motion.with_y(0.0).normalize_or_zero();
                            }
                            let attacker_pos = prev_vpos + push * distance;
                            let (_, died) = self.zombie_enemies[idx].take_damage(
                                &self.ctx,
                                damage,
                                push * impact_speed_mps,
                                attacker_pos,
                                &mut self.combat_coordinator,
                            );
                            self.action_rpg.spawn_fct(
                                character_pos + Vec3::Y * 1.9,
                                if died {
                                    format!("KO -{:.0}!", damage)
                                } else {
                                    format!("IMPATTO -{:.0}", damage)
                                },
                                if died {
                                    crate::action_rpg_pie::CombatTextKind::Critical
                                } else {
                                    crate::action_rpg_pie::CombatTextKind::Heavy
                                },
                                if died { 1.25 } else { 1.05 },
                            );
                            self.camera.shake_intensity = self
                                .camera
                                .shake_intensity
                                .max((impact_speed_mps * 0.009).clamp(0.04, 0.18));
                            let sfx_key = if damage >= 40.0 {
                                "melee.hit_heavy"
                            } else {
                                "melee.hit_light"
                            };
                            if let Some(sfx) = self.action_rpg.skill_sfx.get(sfx_key) {
                                self.audio_mixer.play_stereo_buffer(
                                    sfx,
                                    engine_audio::AudioBus::Sfx,
                                    0.9,
                                    0.9,
                                );
                            }
                            self.action_rpg
                                .active_vehicle_damage
                                .apply_impact(impact_speed_mps);
                            self.action_rpg.vehicle_hud.integrity_norm =
                                self.action_rpg.active_vehicle_damage.body_health;
                            if let Ok(value) =
                                serde_json::to_value(&self.action_rpg.active_vehicle_damage)
                            {
                                if let Some(vehicle) = self.ctx.world.write().get_mut(vid) {
                                    vehicle
                                        .components
                                        .insert("VehicleDamageState".into(), value);
                                }
                            }
                        }
                    }
                    for (distance, character_id, character_pos) in other_character_candidates {
                        if distance > resolved_distance + 0.08 {
                            continue;
                        }
                        current_character_contacts.insert(character_id);
                        if !self
                            .action_rpg
                            .vehicle_contacted_characters
                            .contains(&character_id)
                            && impact_speed_mps >= 2.5
                        {
                            let damage = (self.action_rpg.active_vehicle_spec.effective_mass_kg()
                                * impact_speed_mps
                                / 350.0)
                                .clamp(5.0, 120.0);
                            let mut push =
                                (character_pos - prev_vpos).with_y(0.0).normalize_or_zero();
                            if push.length_squared() < 1e-6 {
                                push = requested_motion.with_y(0.0).normalize_or_zero();
                            }
                            let knockback = push * (damage * 0.16).clamp(2.5, 10.5);
                            let mut world = self.ctx.world.write();
                            if let Some(entity) = world.get_mut(character_id) {
                                if let Some(health) = entity
                                    .components
                                    .get("Health")
                                    .and_then(|value| value.as_f64())
                                {
                                    let remaining_health = (health as f32 - damage).max(0.0);
                                    entity.components.insert(
                                        "Health".into(),
                                        serde_json::json!(remaining_health),
                                    );
                                    if remaining_health <= 0.0 {
                                        entity.tags.insert("Dead".into());
                                    }
                                }
                            }
                            drop(world);
                            self.physics.apply_impulse(character_id, knockback);
                            self.ctx.hooks.do_action(
                                "gameplay.vehicle_character_impact",
                                "engine_gameplay",
                                &serde_json::json!({
                                    "vehicle_entity": vid.to_string(),
                                    "character_entity": character_id.to_string(),
                                    "damage": damage,
                                    "impact_speed_m_s": impact_speed_mps,
                                    "knockback_impulse_n_s": knockback.to_array(),
                                    "impact_point_m": (prev_vpos + requested_motion.normalize_or_zero() * distance).to_array(),
                                }),
                            );
                            self.audio_mixer.play_surface_impact_scaled(
                                engine_core::material::PhysicalSurfaceType::Flesh,
                                impact_speed_mps / 22.0,
                            );
                            self.camera.shake_intensity = self
                                .camera
                                .shake_intensity
                                .max((impact_speed_mps * 0.009).clamp(0.04, 0.18));
                            self.action_rpg
                                .active_vehicle_damage
                                .apply_impact(impact_speed_mps);
                            self.action_rpg.vehicle_hud.integrity_norm =
                                self.action_rpg.active_vehicle_damage.body_health;
                            if let Ok(value) =
                                serde_json::to_value(&self.action_rpg.active_vehicle_damage)
                            {
                                if let Some(vehicle) = self.ctx.world.write().get_mut(vid) {
                                    vehicle
                                        .components
                                        .insert("VehicleDamageState".into(), value);
                                }
                            }
                        }
                    }
                    self.action_rpg.vehicle_contacted_characters = current_character_contacts;
                    let suspension_compression =
                        engine_gameplay::vehicle::sample_vehicle_suspension_from_physics(
                            &self.action_rpg.active_vehicle_asset,
                            vid,
                            next_vpos,
                            v_rot,
                            &mut self.physics,
                        );
                    engine_gameplay::vehicle::apply_vehicle_suspension_forces(
                        &self.action_rpg.active_vehicle_asset,
                        &mut self.action_rpg.active_vehicle_state,
                        &suspension_compression,
                        dt,
                    );
                    next_vpos.y = self.action_rpg.active_vehicle_state.position[1];
                    self.action_rpg.active_vehicle_state.position = next_vpos.to_array();
                    if !self.physics.set_kinematic_target(vid, next_vpos, v_rot) {
                        self.action_rpg.active_vehicle_id = None;
                        self.action_rpg.active_vehicle_cameras.clear();
                        self.action_rpg.vehicle_cam_idx = 0;
                        self.action_rpg.hud_mode = engine_ui::contextual_ui::HudContextMode::OnFoot;
                        driving_active = false;
                        self.ctx.logger.warn(
                            "Vehicle",
                            "Controlled vehicle body disappeared; returning control to the player",
                        );
                    }
                    {
                        let mut w = self.ctx.world.write();
                        if let Some(ve) = w.get_mut(vid) {
                            ve.transform.position = next_vpos;
                            ve.transform.rotation = v_rot;
                        }
                        let wheel_ids = w
                            .entities
                            .values()
                            .filter(|entity| {
                                entity.parent == Some(vid) && entity.tags.contains("VehicleWheel")
                            })
                            .map(|entity| entity.id)
                            .collect::<Vec<_>>();
                        let wheel_speed = self.action_rpg.active_vehicle_state.forward_speed;
                        let wheel_steer = self
                            .action_rpg
                            .active_vehicle_state
                            .steer_angle
                            .clamp(-0.65, 0.65);
                        for wheel_id in wheel_ids {
                            if let Some(wheel) = w.get_mut(wheel_id) {
                                let Some(data) = wheel.components.get_mut("VehicleWheel") else {
                                    continue;
                                };
                                let index = data["index"].as_u64().unwrap_or(0) as usize;
                                let radius =
                                    data["radius"].as_f64().unwrap_or(0.34).max(0.05) as f32;
                                let mut phase = data["phase"].as_f64().unwrap_or(0.0) as f32;
                                phase = (phase - wheel_speed * dt.clamp(0.0, 0.05) / radius)
                                    % std::f32::consts::TAU;
                                data["phase"] = serde_json::json!(phase);
                                let steer = self
                                    .action_rpg
                                    .active_vehicle_asset
                                    .wheels
                                    .get(index)
                                    .filter(|spec| spec.steerable)
                                    .map(|_| wheel_steer)
                                    .unwrap_or(0.0);
                                wheel.transform.rotation =
                                    Quat::from_rotation_y(steer) * Quat::from_rotation_x(phase);
                                if let (Some(compression), Some(spec)) = (
                                    suspension_compression.get(index),
                                    self.action_rpg.active_vehicle_asset.wheels.get(index),
                                ) {
                                    let count =
                                        self.action_rpg.active_vehicle_asset.wheels.len().max(1)
                                            as f32;
                                    let nominal =
                                        (self.action_rpg.active_vehicle_asset.mass_kg.max(0.0)
                                            * 9.80665
                                            / count
                                            / spec.suspension_stiffness.max(1.0))
                                        .clamp(0.0, spec.suspension_rest.max(0.0));
                                    let base_y = data["base_y"].as_f64().unwrap_or(0.34) as f32;
                                    wheel.transform.position.y = base_y + (compression - nominal);
                                }
                            }
                        }
                        // Live 3D Sport Steering Wheel Rotation (`VehicleSteeringWheel`) synchronized with `steer_angle`!
                        let steer_wheel_ids = w
                            .entities
                            .values()
                            .filter(|entity| {
                                entity.parent == Some(vid)
                                    && entity.tags.contains("VehicleSteeringWheel")
                            })
                            .map(|entity| entity.id)
                            .collect::<Vec<_>>();
                        let sw_rot = Quat::from_rotation_x(-0.32)
                            * Quat::from_rotation_z(-wheel_steer * 2.35);
                        for sw_id in steer_wheel_ids {
                            if let Some(sw) = w.get_mut(sw_id) {
                                sw.transform.rotation = sw_rot;
                            }
                        }
                    }
                    // Step Contextual Vehicle Approach -> Door Articulation -> Seat Entry -> Steering Wheel Hand IK & Pedal Foot IK (§8)
                    let v_pose = self.character_debug.vehicle_ctrl.tick(
                        next_vpos,
                        v_rot,
                        self.action_rpg
                            .active_vehicle_state
                            .steer_angle
                            .clamp(-0.65, 0.65)
                            * 2.35,
                        v_input.throttle,
                        (v_input.brake + if hbrk { 1.0 } else { 0.0 }).clamp(0.0, 1.0),
                        dt,
                    );
                    self.character_debug.last_vehicle_pose_targets = Some(v_pose);
                    self.character_debug.authority_mode =
                        engine_gameplay::character_locomotion::MotionAuthorityMode::VehicleSeated;
                    {
                        let mut w = self.ctx.world.write();
                        if let Some(open_door) = v_pose.request_door_open {
                            let _ = engine_gameplay::vehicle_hierarchy::set_world_vehicle_driver_door_open(
                                &mut w,
                                vid,
                                open_door,
                            );
                        }
                        let player_id = if self.action_rpg.player_entity_name.is_empty() {
                            w.entities
                                .values()
                                .find(|entity| entity.tags.contains("Player"))
                                .map(|entity| entity.id)
                        } else {
                            w.find_by_name(&self.action_rpg.player_entity_name)
                                .map(|entity| entity.id)
                        };
                        if let Some(pid) = player_id {
                            if let Some(pe) = w.get_mut(pid) {
                                pe.transform.position = v_pose.character_world_pos;
                                pe.transform.rotation = v_pose.character_world_rot;
                            }
                        }
                    }
                    // Immediately stop walking/running locomotion while seated in a vehicle!
                    self.mannequin_speed = 0.0;
                    self.mannequin_sm.set_param("Speed", 0.0);
                    if self.mannequin_sm.current_state != "Idle" {
                        self.mannequin_sm.blend_from_state =
                            Some(self.mannequin_sm.current_state.clone());
                        self.mannequin_sm.blend_elapsed = 0.0;
                        self.mannequin_sm.blend_duration = 0.10;
                        self.mannequin_sm.current_state = "Idle".into();
                        self.mannequin_sm.current_time = 0.0;
                    }
                    self.player_ctrl.position = next_vpos;
                    self.player_ctrl.yaw = self.action_rpg.active_vehicle_state.yaw;
                    self.action_rpg.vehicle_hud.speed_kmh =
                        self.action_rpg.active_vehicle_state.speed_kmh();
                    self.action_rpg.vehicle_hud.gear =
                        if self.action_rpg.active_vehicle_state.forward_speed < -0.3 {
                            -1
                        } else {
                            ((self.action_rpg.vehicle_hud.speed_kmh / 28.0) as i8 + 1).clamp(1, 6)
                        };

                    // Data-driven Vehicle Exhaust & Braking/Drift Tire Smoke VFX (§6.7, §27)
                    self.action_rpg.vehicle_vfx_accum_s += dt;
                    if self.action_rpg.vehicle_vfx_accum_s >= 0.14 {
                        self.action_rpg.vehicle_vfx_accum_s = 0.0;
                        let v_back = next_vpos - (v_rot * Vec3::Z) * 2.15 + Vec3::Y * 0.35;
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            &self.action_rpg.vfx_bindings.vehicle_exhaust_vfx,
                            v_back,
                            0.55,
                            "VehicleExhaust",
                            None,
                        );
                        let braking_or_drifting = (self.keys_held.contains(&KeyCode::Space)
                            || self.action_rpg.active_vehicle_state.steer_angle.abs() > 0.32)
                            && self.action_rpg.vehicle_hud.speed_kmh > 22.0;
                        if braking_or_drifting {
                            for side in [-0.78f32, 0.78] {
                                let wheel_p = next_vpos - (v_rot * Vec3::Z) * 1.45
                                    + (v_rot * Vec3::X) * side
                                    + Vec3::Y * 0.12;
                                let _ = self.niagara.vfx.spawn_system_at_location(
                                    &self.action_rpg.vfx_bindings.vehicle_drift_vfx,
                                    wheel_p,
                                    0.75,
                                    "VehicleDriftSmoke",
                                    None,
                                );
                            }
                        }
                    }

                    // Cycle the camera sockets authored by the selected vehicle prefab.
                    let camera_count = self.action_rpg.active_vehicle_cameras.len();
                    if camera_count > 0
                        && self
                            .action_rpg
                            .edge_trigger(11, self.keys_held.contains(&KeyCode::KeyV))
                    {
                        self.action_rpg.cycle_active_vehicle_camera();
                        if let Some(cam) = self.action_rpg.active_vehicle_camera() {
                            let label = match cam.id.as_str() {
                                "DriverFirstPerson" | "DriverCockpit" => {
                                    "Abitacolo Interno (1ª Persona Racing)"
                                }
                                "CloseChase" | "DynamicChase" | "FarChase" => {
                                    "Esterna Dinamica (Inseguimento)"
                                }
                                "TopDownChase" => "Esterna Dall'Alto (Panoramica)",
                                "HoodCam" => "Cofano Racing",
                                "PassengerFirstPerson" | "PassengerCabinCenter" => {
                                    "Interno Passeggero"
                                }
                                "ReverseCam" => "Posteriore / Retromarcia",
                                other => other,
                            };
                            self.action_rpg.notifications.push(
                                "vehicle_cam_mode",
                                engine_ui::contextual_ui::NotificationKind::Info,
                                format!("Visuale Veicolo: {label}"),
                                "Premi [V] per cambiare inquadratura",
                                3,
                                1.9,
                            );
                        }
                    }
                    let v_fwd = (v_rot * Vec3::Z).normalize_or_zero();
                    if let Some(socket) = self.action_rpg.active_vehicle_camera().cloned() {
                        let eye = next_vpos + v_rot * Vec3::from_array(socket.local_pos);
                        let local_look = Vec3::from_array(socket.look_dir).normalize_or_zero();
                        let look = (v_rot
                            * if local_look.length_squared() > 0.5 {
                                local_look
                            } else {
                                Vec3::Z
                            })
                        .normalize_or_zero();
                        let focus = next_vpos + v_rot * Vec3::new(0.0, 1.35, 0.0);
                        let safe_eye = if !socket.interior_view
                            && self.physics.metrics().total_colliders > 0
                        {
                            self.physics
                                .resolve_camera_spring_arm(focus, eye, 0.25, Some(vid))
                        } else {
                            eye
                        };
                        if socket.id.to_ascii_lowercase().contains("chase")
                            || socket.id == "FallbackChase"
                        {
                            self.camera.position = self
                                .camera
                                .position
                                .lerp(safe_eye, (dt * 10.0).clamp(0.0, 1.0));
                        } else {
                            self.camera.position = safe_eye;
                        }
                        self.camera.target = eye + look * 14.0;
                        self.camera.fov_degrees = socket.fov_deg.clamp(30.0, 120.0);
                    } else {
                        // Preserve the collision-aware chase camera when no prefab socket is available.
                        let focus = next_vpos + Vec3::Y * 1.35;
                        let desired = focus - v_fwd * 5.8 + Vec3::Y * 1.95;
                        let safe = if self.physics.metrics().total_colliders > 0 {
                            self.physics
                                .resolve_camera_spring_arm(focus, desired, 0.25, Some(vid))
                        } else {
                            desired
                        };
                        self.camera.position =
                            self.camera.position.lerp(safe, (dt * 10.0).clamp(0.0, 1.0));
                        self.camera.target = focus + v_fwd * 2.2;
                    }

                    // Press [E] (slot 6) to exit only after stopping and checking both sides.
                    if self
                        .action_rpg
                        .edge_trigger(6, self.keys_held.contains(&KeyCode::KeyE))
                    {
                        let left_exit = next_vpos + v_rot * Vec3::new(-1.65, 0.05, 0.15);
                        let right_exit = next_vpos + v_rot * Vec3::new(1.65, 0.05, 0.15);
                        let candidates = [left_exit, right_exit]
                            .map(|p| Vec3::new(p.x, self.sample_scene_floor_y(p.x, p.z), p.z));
                        if self.action_rpg.active_vehicle_state.forward_speed.abs() <= 0.5 {
                            self.physics.flush_kinematic_target(vid);
                        }
                        match engine_gameplay::vehicle::find_vehicle_exit(
                            &mut self.physics,
                            vid,
                            next_vpos,
                            self.action_rpg.active_vehicle_state.forward_speed,
                            &candidates,
                            dt,
                        ) {
                            Ok(exit_pos) => {
                                self.physics.end_kinematic_control(
                                    vid,
                                    Vec3::from_array(self.action_rpg.active_vehicle_state.velocity),
                                );
                                let _ = engine_gameplay::vehicle_hierarchy::set_world_vehicle_driver_door_open(
                                    &mut self.ctx.world.write(),
                                    vid,
                                    false,
                                );
                                self.character_debug.vehicle_ctrl.force_reset();
                                self.character_debug.last_vehicle_pose_targets = None;
                                self.character_debug.authority_mode =
                                    engine_gameplay::character_locomotion::MotionAuthorityMode::PhysicsDrivenInPlace;
                                self.player_ctrl.position = exit_pos;
                                self.action_rpg.active_vehicle_id = None;
                                self.action_rpg.active_vehicle_cameras.clear();
                                self.action_rpg.vehicle_cam_idx = 0;
                                self.action_rpg.hud_mode =
                                    engine_ui::contextual_ui::HudContextMode::OnFoot;
                                driving_active = false;
                                self.action_rpg.notifications.push(
                                    "vehicle_exit",
                                    engine_ui::contextual_ui::NotificationKind::Info,
                                    "Sei sceso dal veicolo",
                                    "Veicolo parcheggiato — Modalità combattimento attiva",
                                    5,
                                    2.4,
                                );
                            }
                            Err(reason) => {
                                let message = match reason {
                                    engine_gameplay::vehicle::VehicleExitError::Moving => {
                                        "Ferma il veicolo prima di scendere"
                                    }
                                    engine_gameplay::vehicle::VehicleExitError::Obstructed => {
                                        "Non c'è spazio libero per scendere"
                                    }
                                };
                                self.action_rpg.notifications.push(
                                    "vehicle_exit_blocked",
                                    engine_ui::contextual_ui::NotificationKind::Info,
                                    "Uscita non disponibile",
                                    message,
                                    5,
                                    2.4,
                                );
                            }
                        }
                    }
                }

                if !driving_active {
                    if self.action_rpg.enabled && self.m50_session.is_none() {
                        self.step_action_rpg_combat(dt);
                    }
                    // Generic World-Space Contextual Interaction Detection (Weapons, Vehicles, NPCs, Doors, Objects)
                    let p_pos = self.player_ctrl.position;
                    let best_found = {
                        let w = self.ctx.world.read();
                        let mut best: Option<(
                            f32,
                            engine_core::world::EntityId,
                            engine_ui::contextual_ui::ContextualPromptModel,
                        )> = None;
                        for ent in w.entities.values() {
                            if !ent.active {
                                continue;
                            }
                            let is_held_weapon = self.action_rpg.equipped_item_entity_id
                                == Some(ent.id)
                                && self.action_rpg.combat_ctrl.weapon_in_inventory.is_some();
                            let (cat, act_lbl, max_dist) = if !is_held_weapon
                                && (ent.tags.contains("WeaponPickup")
                                    || ent.class_name == "WeaponActor"
                                    || ent.tags.contains("Weapon"))
                            {
                                ("WeaponPickup", "Raccogli ed Equipaggia", 3.6_f32)
                            } else if !is_held_weapon && ent.tags.contains("ItemPickup") {
                                ("ItemPickup", "Raccogli Oggetto", 3.4_f32)
                            } else if ent.class_name == "VehicleActor"
                                || ent.tags.contains("Vehicle")
                            {
                                ("Vehicle", "Entra nel veicolo", 4.6_f32)
                            } else if ent.class_name == "NpcActor" || ent.tags.contains("NPC") {
                                ("NPC", "Parla", 3.6_f32)
                            } else if ent.tags.contains("HorrorPickup") {
                                ("HorrorPickup", "Raccogli Oggetto", 2.9_f32)
                            } else if ent.tags.contains("SaveTypewriter") {
                                ("SaveTypewriter", "Salva alla Macchina da Scrivere", 2.9_f32)
                            } else if ent.tags.contains("HorrorNote") {
                                ("HorrorNote", "Leggi Diario del Custode", 2.9_f32)
                            } else if ent.tags.contains("LockedMansionDoor") {
                                ("LockedMansionDoor", "Apri Porta Principale", 3.2_f32)
                            } else if ent.class_name == "DoorActor" || ent.tags.contains("Door") {
                                ("Door", "Apri / Chiudi", 3.4_f32)
                            } else if ent.tags.contains("Interactable") {
                                ("Object", "Interagisci", 3.4_f32)
                            } else {
                                continue;
                            };
                            let available = matches!(
                                cat,
                                "WeaponPickup"
                                    | "ItemPickup"
                                    | "Vehicle"
                                    | "NPC"
                                    | "Door"
                                    | "HorrorPickup"
                                    | "SaveTypewriter"
                                    | "HorrorNote"
                                    | "LockedMansionDoor"
                            );
                            let secondary_actions = if cat == "Vehicle"
                                && ent.components.contains_key("VehiclePrefabState")
                            {
                                vec![engine_ui::contextual_ui::ContextualActionItem {
                                    action_id: "toggle_movable_vehicle_part".into(),
                                    label: "Apri / chiudi parte mobile".into(),
                                    input_glyph: "T".into(),
                                    availability:
                                        engine_ui::contextual_ui::PromptAvailability::Available,
                                    failure_reason: None,
                                    hold_duration_s: 0.0,
                                }]
                            } else {
                                Vec::new()
                            };
                            let d = ent.transform.position.distance(p_pos);
                            if d <= max_dist && best.as_ref().map_or(true, |(bd, _, _)| d < *bd) {
                                best = Some((
                                    d,
                                    ent.id,
                                    engine_ui::contextual_ui::ContextualPromptModel {
                                        entity_name: ent.name.clone(),
                                        category: cat.into(),
                                        world_pos: (ent.transform.position + Vec3::Y * 1.35)
                                            .to_array(),
                                        distance_m: d,
                                        primary_action:
                                            engine_ui::contextual_ui::ContextualActionItem {
                                                action_id: format!(
                                                    "interact_{}",
                                                    cat.to_lowercase()
                                                ),
                                                label: act_lbl.into(),
                                                input_glyph: "E".into(),
                                                availability: if available {
                                                    engine_ui::contextual_ui::PromptAvailability::Available
                                                } else {
                                                    engine_ui::contextual_ui::PromptAvailability::Unavailable
                                                },
                                                failure_reason: (!available).then(|| {
                                                    "Interazione non ancora disponibile".into()
                                                }),
                                                hold_duration_s: 0.0,
                                            },
                                        secondary_actions,
                                        hold_progress: 0.0,
                                    },
                                ));
                            }
                        }
                        best
                    };
                    self.action_rpg.active_prompt_entity =
                        best_found.as_ref().map(|(_, eid, _)| *eid);
                    self.action_rpg.active_prompt = best_found.map(|(_, _, m)| m);

                    if self
                        .action_rpg
                        .edge_trigger(12, self.keys_held.contains(&KeyCode::KeyT))
                        && self.action_rpg.combat_ctrl.life_state.can_act()
                    {
                        if let (Some(prompt), Some(vehicle_id)) = (
                            self.action_rpg.active_prompt.as_ref(),
                            self.action_rpg.active_prompt_entity,
                        ) {
                            if prompt.category == "Vehicle" {
                                let toggled =
                                    engine_gameplay::vehicle_hierarchy::toggle_world_vehicle_part(
                                        &mut self.ctx.world.write(),
                                        vehicle_id,
                                    );
                                if let Some((part_id, open)) = toggled {
                                    self.action_rpg.notifications.push(
                                        "vehicle_part_toggled",
                                        engine_ui::contextual_ui::NotificationKind::Info,
                                        "Parte del veicolo",
                                        if open {
                                            format!("Apertura avviata: {part_id}")
                                        } else {
                                            format!("Chiusura avviata: {part_id}")
                                        },
                                        4,
                                        1.8,
                                    );
                                }
                            }
                        }
                    }

                    // Press [E] (dedicated slot 6!) to Pick Up Guitar/Weapon, Enter Vehicle, or Interact
                    if self
                        .action_rpg
                        .edge_trigger(6, self.keys_held.contains(&KeyCode::KeyE))
                        && self.action_rpg.combat_ctrl.life_state.can_act()
                    {
                        if let (Some(prompt), Some(target_eid)) = (
                            self.action_rpg.active_prompt.clone(),
                            self.action_rpg.active_prompt_entity,
                        ) {
                            match prompt.category.as_str() {
                                "WeaponPickup"
                                    if self.action_rpg.combat_ctrl.active_node_id.is_some()
                                        || self.action_rpg.melee.is_swinging() =>
                                {
                                    self.action_rpg.notifications.push(
                                        "pickup_attack_active",
                                        engine_ui::contextual_ui::NotificationKind::Info,
                                        "Attacco in corso",
                                        "Attendi la fine dell'attacco per raccogliere un oggetto",
                                        4,
                                        1.8,
                                    );
                                }
                                "WeaponPickup" => {
                                    let target_transform =
                                        self.ctx.world.read().get(target_eid).map(|e| e.transform);
                                    let can_pick_up = target_transform.is_some_and(|t| {
                                        !self.physics.has_body(target_eid)
                                            || self
                                                .physics
                                                .suspend_body(target_eid, t.position, t.rotation)
                                    });
                                    if !can_pick_up {
                                        self.action_rpg.notifications.push(
                                            "pickup_unavailable",
                                            engine_ui::contextual_ui::NotificationKind::Info,
                                            "Oggetto non disponibile",
                                            "Impossibile acquisire il corpo fisico",
                                            5,
                                            2.4,
                                        );
                                    } else {
                                        if let Some(prev_gid) =
                                            self.action_rpg.equipped_item_entity_id
                                        {
                                            if prev_gid != target_eid
                                                && self
                                                    .action_rpg
                                                    .combat_ctrl
                                                    .weapon_in_inventory
                                                    .is_some()
                                            {
                                                let dropped = {
                                                    let mut world = self.ctx.world.write();
                                                    world.get_mut(prev_gid).map(|e| {
                                                        e.transform.position =
                                                            p_pos + Vec3::new(-0.5, 0.45, 0.5);
                                                        e.tags.insert("WeaponPickup".into());
                                                        e.tags.insert("Interactable".into());
                                                        e.transform
                                                    })
                                                };
                                                if let Some(t) = dropped {
                                                    self.restore_pickup_collider(
                                                        prev_gid, t.position, t.rotation,
                                                    );
                                                }
                                            }
                                        }
                                        let bound_def_id = self
                                            .action_rpg
                                            .world_item_bindings
                                            .get(&target_eid)
                                            .cloned()
                                            .or_else(|| {
                                                self.ctx
                                                    .world
                                                    .read()
                                                    .get(target_eid)
                                                    .and_then(|e| {
                                                        e.components.get("ItemDefinitionId")
                                                    })
                                                    .and_then(|v| v.as_str())
                                                    .map(String::from)
                                            });
                                        let item_def_opt = bound_def_id
                                            .as_ref()
                                            .and_then(|id| self.action_rpg.item_defs.get(id))
                                            .cloned();
                                        if let Some(we) = self.ctx.world.write().get_mut(target_eid)
                                        {
                                            we.tags.remove("WeaponPickup");
                                            we.tags.remove("Interactable");
                                        }
                                        let wpn_asset = if let Some(ref idef) = item_def_opt {
                                            let _ = self.action_rpg.player_inventory.add_item(
                                                idef,
                                                1,
                                                &self.action_rpg.item_defs,
                                            );
                                            let mut dummy_asc = engine_gameplay::gas::AbilitySystemComponent::default();
                                            let _ = self.action_rpg.player_equipment.equip(
                                                idef,
                                                &mut self.action_rpg.player_combatant.attributes,
                                                &mut dummy_asc,
                                            );
                                            for ab_id in &idef.granted_universal_ability_ids {
                                                if let Some(uab) = self
                                                    .action_rpg
                                                    .universal_abilities
                                                    .iter()
                                                    .find(|a| &a.id == ab_id)
                                                    .cloned()
                                                {
                                                    self.action_rpg.player_combatant.grant_ability(
                                                        uab,
                                                        &mut self.action_rpg.tag_registry,
                                                    );
                                                }
                                            }
                                            self.action_rpg.equipped_item_def_id =
                                                Some(idef.id.clone());
                                            idef.melee_weapon_profile.clone().unwrap_or_else(|| {
                                                engine_gameplay::advanced_combat::MeleeWeaponAsset::preset_two_handed_instrument_weapon(
                                                    &idef.id,
                                                    &idef.name,
                                                )
                                            })
                                        } else {
                                            self.action_rpg.equipped_item_def_id = None;
                                            engine_gameplay::advanced_combat::MeleeWeaponAsset::preset_two_handed_instrument_weapon(
                                                &prompt.entity_name,
                                                &prompt.entity_name,
                                            )
                                        };
                                        let display_lbl = wpn_asset.display_name.clone();
                                        self.action_rpg.equipped_item_entity_id = Some(target_eid);
                                        self.action_rpg.combat_ctrl.weapon_in_inventory =
                                            Some(wpn_asset.clone());
                                        self.action_rpg.combat_ctrl.weapon_drawn_in_hand = true;
                                        self.action_rpg
                                            .player_combatant
                                            .equip_melee_weapon(wpn_asset);
                                        self.action_rpg.weapon_equipped = true;
                                        self.action_rpg.event_tracer.record(
                                            self.action_rpg.interaction_system.sim_time_s,
                                            "Inventory",
                                            "Player",
                                            format!("Picked up & equipped '{}'", display_lbl),
                                        );
                                        self.action_rpg.notifications.push(
                                            "pickup_wpn",
                                            engine_ui::contextual_ui::NotificationKind::Success,
                                            format!("Equipaggiato: {}", display_lbl),
                                            "LMB/RMB: Attacca • [R]: Riponi • [G]: Lascia cadere",
                                            6,
                                            3.2,
                                        );
                                    }
                                }
                                "ItemPickup" => {
                                    let bound_def_id = self
                                        .action_rpg
                                        .world_item_bindings
                                        .get(&target_eid)
                                        .cloned()
                                        .or_else(|| {
                                            self.ctx
                                                .world
                                                .read()
                                                .get(target_eid)
                                                .and_then(|e| e.components.get("ItemDefinitionId"))
                                                .and_then(|v| v.as_str())
                                                .map(String::from)
                                        });
                                    if let Some(idef) = bound_def_id
                                        .as_ref()
                                        .and_then(|id| self.action_rpg.item_defs.get(id))
                                        .cloned()
                                    {
                                        if self
                                            .action_rpg
                                            .player_inventory
                                            .add_item(&idef, 1, &self.action_rpg.item_defs)
                                            .is_ok()
                                        {
                                            if let Some(pe) =
                                                self.ctx.world.write().get_mut(target_eid)
                                            {
                                                pe.active = false;
                                                pe.tags.remove("Interactable");
                                                pe.tags.remove("ItemPickup");
                                            }
                                            if idef.capabilities.usable {
                                                let _ = self
                                                    .action_rpg
                                                    .player_inventory
                                                    .use_consumable(
                                                        &idef.id,
                                                        &self.action_rpg.item_defs,
                                                        &mut self.action_rpg.tag_registry,
                                                        &mut self.action_rpg.player_combatant.tags,
                                                        &mut self
                                                            .action_rpg
                                                            .player_combatant
                                                            .attributes,
                                                        &mut self
                                                            .action_rpg
                                                            .player_combatant
                                                            .effects,
                                                    );
                                                self.player_hp = self
                                                    .action_rpg
                                                    .player_combatant
                                                    .health()
                                                    .min(self.action_rpg.progression.max_hp);
                                            }
                                            self.action_rpg.event_tracer.record(
                                                self.action_rpg.interaction_system.sim_time_s,
                                                "Inventory",
                                                "Player",
                                                format!("Collected item '{}'", idef.name),
                                            );
                                            self.action_rpg.notifications.push(
                                                "pickup_item",
                                                engine_ui::contextual_ui::NotificationKind::Success,
                                                format!("Raccolto: {}", idef.name),
                                                format!("Categoria: {}", idef.category),
                                                5,
                                                2.6,
                                            );
                                        }
                                    }
                                }
                                "Vehicle" => {
                                    let (vpos, vrot, vyaw, vname_low) = {
                                        let w = self.ctx.world.read();
                                        w.get(target_eid)
                                            .map(|e| {
                                                let fwd = e.transform.rotation * Vec3::Z;
                                                (
                                                    e.transform.position,
                                                    e.transform.rotation,
                                                    fwd.x.atan2(fwd.z),
                                                    e.name.to_lowercase(),
                                                )
                                            })
                                            .unwrap_or((p_pos, Quat::IDENTITY, 0.0, String::new()))
                                    };
                                    if !self.ensure_mesh_collider(target_eid)
                                        || !self
                                            .physics
                                            .begin_kinematic_control(target_eid, vpos, vrot)
                                    {
                                        self.action_rpg.notifications.push(
                                            "vehicle_unavailable",
                                            engine_ui::contextual_ui::NotificationKind::Info,
                                            "Veicolo non disponibile",
                                            "Il corpo fisico del veicolo non è disponibile",
                                            5,
                                            2.4,
                                        );
                                    } else {
                                        let runtime_prefab = self.ctx.world.read().get(target_eid)
                                            .and_then(|entity| entity.components.get("VehiclePrefabState").cloned())
                                            .and_then(|value| serde_json::from_value::<engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab>(value).ok());
                                        let vkind = runtime_prefab.as_ref().map(|prefab| prefab.base.spec.kind)
                                            .unwrap_or_else(|| if vname_low.contains("bus") {
                                            engine_gameplay::vehicle::VehicleKind::UrbanBus
                                        } else if vname_low.contains("scooter") {
                                            engine_gameplay::vehicle::VehicleKind::ElectricScooter
                                        } else if vname_low.contains("vespa") {
                                            engine_gameplay::vehicle::VehicleKind::ElectricScooter
                                        } else if vname_low.contains("moto") {
                                            engine_gameplay::vehicle::VehicleKind::Motorcycle
                                        } else {
                                            engine_gameplay::vehicle::VehicleKind::Sedan
                                        });
                                        if let Some(prefab) = runtime_prefab.as_ref() {
                                            let (spec, asset, cameras) =
                                                vehicle_runtime_profile(prefab);
                                            self.action_rpg.active_vehicle_spec = spec;
                                            self.action_rpg.active_vehicle_asset = asset;
                                            self.action_rpg.set_active_vehicle_cameras(cameras);
                                        } else {
                                            self.action_rpg.active_vehicle_spec =
                                                engine_gameplay::vehicle::VehicleSpec::preset(
                                                    vkind,
                                                );
                                            self.action_rpg.active_vehicle_asset =
                                                engine_gameplay::vehicle::VehicleAsset::from_preset(
                                                    format!("pie_{vname_low}"),
                                                    vkind,
                                                );
                                            self.action_rpg.set_active_vehicle_camera_preset(vkind);
                                        }
                                        self.action_rpg.active_vehicle_state =
                                            engine_gameplay::vehicle::VehicleState {
                                                position: vpos.to_array(),
                                                yaw: vyaw,
                                                occupied: true,
                                                ..Default::default()
                                            };
                                        self.action_rpg.active_vehicle_id = Some(target_eid);
                                        let enter_seat_local = self
                                            .action_rpg
                                            .active_vehicle_asset
                                            .driver_seat()
                                            .map(|seat| Vec3::from_array(seat.local_pos))
                                            .unwrap_or(Vec3::new(-0.36, 0.62, 0.12));
                                        self.character_debug.vehicle_ctrl.begin_enter(
                                            target_eid,
                                            vkind,
                                            enter_seat_local,
                                            p_pos,
                                            self.player_ctrl.yaw,
                                            vpos,
                                            vrot,
                                        );
                                        self.action_rpg.vehicle_cam_idx = 0;
                                        self.action_rpg.hud_mode =
                                            engine_ui::contextual_ui::HudContextMode::InVehicle;
                                        self.action_rpg.vehicle_hud.vehicle_name =
                                            prompt.entity_name.clone();
                                        self.action_rpg.vehicle_hud.integrity_norm = 1.0;
                                        self.action_rpg.active_vehicle_damage = self.ctx.world.read()
                                            .get(target_eid)
                                            .and_then(|vehicle| vehicle.components.get("VehicleDamageState"))
                                            .and_then(|value| serde_json::from_value(value.clone()).ok())
                                            .unwrap_or_else(|| engine_gameplay::vehicle::VehicleDamageState::healthy(
                                                self.action_rpg.active_vehicle_spec.wheel_count(),
                                            ));
                                        self.action_rpg.vehicle_hud.integrity_norm =
                                            self.action_rpg.active_vehicle_damage.body_health;
                                        self.action_rpg.previous_vehicle_contact = None;
                                        self.action_rpg.vehicle_contacted_characters.clear();
                                        self.action_rpg.vehicle_hud.gear = 1;
                                        driving_active = true;
                                        // Hide carried weapon while seated inside a vehicle so it never clips through the cabin/wheel!
                                        if self.action_rpg.combat_ctrl.weapon_in_inventory.is_some()
                                        {
                                            if let Some(gid) =
                                                self.action_rpg.equipped_item_entity_id
                                            {
                                                if let Some(ge) =
                                                    self.ctx.world.write().get_mut(gid)
                                                {
                                                    ge.active = false;
                                                }
                                            }
                                        }
                                        self.audio_mixer.play_surface_impact(
                                            engine_core::material::PhysicalSurfaceType::Metal,
                                        );
                                        self.action_rpg.notifications.push(
                                            "vehicle_enter",
                                            engine_ui::contextual_ui::NotificationKind::Success,
                                            format!("Alla guida: {}", prompt.entity_name),
                                            "WASD: Guida • Spazio: Freno • [V]: Visuale • [E]: Scendi",
                                            6,
                                            3.2,
                                        );
                                    }
                                }
                                "NPC" => {
                                    let (greeting, line) = {
                                        let w = self.ctx.world.read();
                                        let ent = w.get(target_eid);
                                        let g = ent
                                            .and_then(|e| e.components.get("DialogueGreeting"))
                                            .and_then(serde_json::Value::as_str)
                                            .unwrap_or("Salve!")
                                            .to_string();
                                        let l = ent
                                            .and_then(|e| e.components.get("DialogueLine"))
                                            .and_then(serde_json::Value::as_str)
                                            .unwrap_or(
                                                "Esplora l'area o consulta gli obiettivi attivi.",
                                            )
                                            .to_string();
                                        (g, l)
                                    };
                                    self.ctx.hooks.do_action(
                                        engine_core::hooks::core_hooks::DIALOGUE_STARTED,
                                        "pie_interaction",
                                        &serde_json::json!({ "npc": prompt.entity_name, "line": line }),
                                    );
                                    self.action_rpg.notifications.push(
                                        "npc_talk",
                                        engine_ui::contextual_ui::NotificationKind::Info,
                                        format!("{}: «{}»", prompt.entity_name, greeting),
                                        format!("«{}»", line),
                                        5,
                                        3.8,
                                    );
                                    self.show_toast(format!("{}: {}", prompt.entity_name, line));
                                }
                                #[cfg(feature = "plugin_survival_horror")]
                                "HorrorPickup" => {
                                    let (kind, qty) = {
                                        let w = self.ctx.world.read();
                                        let tags = w
                                            .get(target_eid)
                                            .map(|e| e.tags.clone())
                                            .unwrap_or_default();
                                        if tags.contains("Item:MansionKey") {
                                            (plugin_survival_horror::RemakeItemKind::MansionKey, 1)
                                        } else if tags.contains("Item:HandgunAmmo") {
                                            (
                                                plugin_survival_horror::RemakeItemKind::HandgunAmmo,
                                                10,
                                            )
                                        } else if tags.contains("Item:InkRibbon") {
                                            (plugin_survival_horror::RemakeItemKind::InkRibbon, 2)
                                        } else if tags.contains("Item:RedHerb") {
                                            (plugin_survival_horror::RemakeItemKind::RedHerb, 1)
                                        } else {
                                            (plugin_survival_horror::RemakeItemKind::GreenHerb, 1)
                                        }
                                    };
                                    if self.remake_inventory.add_pickup(kind, qty) {
                                        if let Some(pe) = self.ctx.world.write().get_mut(target_eid)
                                        {
                                            pe.active = false;
                                            pe.tags.remove("Interactable");
                                        }
                                        self.audio_mixer.play_surface_impact(
                                            engine_core::material::PhysicalSurfaceType::Glass,
                                        );
                                        self.action_rpg.notifications.push(
                                            "horror_pickup",
                                            engine_ui::contextual_ui::NotificationKind::Info,
                                            format!("Raccolto: {} (x{})", kind.display_name(), qty),
                                            "Premi [TAB] per aprire l'Inventario REmake",
                                            6,
                                            3.2,
                                        );
                                    } else {
                                        self.action_rpg.notifications.push(
                                            "horror_inv_full",
                                            engine_ui::contextual_ui::NotificationKind::Warning,
                                            "Inventario pieno (8/8 slot)",
                                            "Premi [TAB] per combinare o usare un oggetto",
                                            6,
                                            3.0,
                                        );
                                    }
                                }
                                "SaveTypewriter" => {
                                    self.ctx.hooks.do_action(
                                        engine_core::hooks::core_hooks::PERSISTENCE_SAVE,
                                        "save_station",
                                        &serde_json::json!({ "ui": "typewriter_menu" }),
                                    );
                                    self.audio_mixer.play_surface_impact(
                                        engine_core::material::PhysicalSurfaceType::Metal,
                                    );
                                    self.horror_main_menu.open_typewriter_save();
                                    self.set_pie_mouse_capture(false);
                                }
                                #[cfg(feature = "plugin_survival_horror")]
                                "HorrorNote" => {
                                    self.remake_inventory.active_tab =
                                        plugin_survival_horror::RemakeTab::Files;
                                    self.remake_inventory.focus_zone =
                                        plugin_survival_horror::RemakeFocusZone::Files;
                                    self.remake_inventory.selected_file = 0;
                                    self.remake_inventory.selected_file_page = 0;
                                    self.active_widget_name = "WBP_Inventory".into();
                                    self.show_hud_overlay = true;
                                    self.set_pie_mouse_capture(false);
                                    self.audio_mixer.play_surface_impact(
                                        engine_core::material::PhysicalSurfaceType::Wood,
                                    );
                                }
                                #[cfg(feature = "plugin_survival_horror")]
                                "LockedMansionDoor" => {
                                    let already_open = self
                                        .ctx
                                        .world
                                        .read()
                                        .get(target_eid)
                                        .map(|e| e.tags.contains("DoorOpen"))
                                        .unwrap_or(false);
                                    if already_open {
                                        self.egui_ctx.data_mut(|d| {
                                            d.insert_temp(
                                                egui::Id::new("ue5_horror_escaped"),
                                                true,
                                            );
                                        });
                                    } else if self.remake_inventory.consume_one(
                                        plugin_survival_horror::RemakeItemKind::MansionKey,
                                    ) {
                                        if let Some(de) = self.ctx.world.write().get_mut(target_eid)
                                        {
                                            de.tags.insert("DoorOpen".into());
                                            de.transform.rotation *=
                                                Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
                                            de.transform.position.x += 0.85;
                                        }
                                        self.audio_mixer.play_surface_impact(
                                            engine_core::material::PhysicalSurfaceType::Wood,
                                        );
                                        self.egui_ctx.data_mut(|d| {
                                            d.insert_temp(
                                                egui::Id::new("ue5_horror_escaped"),
                                                true,
                                            );
                                        });
                                        self.action_rpg.notifications.push(
                                            "horror_door_unlocked",
                                            engine_ui::contextual_ui::NotificationKind::Info,
                                            "🔓 Porta della Magione Sbloccata con la Sword Key!",
                                            "Sei riuscito a fuggire dal corridoio della Spencer Mansion!",
                                            8,
                                            4.5,
                                        );
                                    } else {
                                        self.audio_mixer.play_surface_impact(
                                            engine_core::material::PhysicalSurfaceType::Metal,
                                        );
                                        self.action_rpg.notifications.push(
                                            "horror_door_locked",
                                            engine_ui::contextual_ui::NotificationKind::Warning,
                                            "🔒 La porta è chiusa a chiave",
                                            "Cerca la Sword Key dorata sul piedistallo in fondo al corridoio!",
                                            6,
                                            3.5,
                                        );
                                    }
                                }
                                "Door" => {
                                    let opened = {
                                        let mut w = self.ctx.world.write();
                                        if let Some(de) = w.get_mut(target_eid) {
                                            let is_open = de.tags.contains("DoorOpen");
                                            if is_open {
                                                de.tags.remove("DoorOpen");
                                                de.transform.rotation = de.transform.rotation
                                                    * Quat::from_rotation_y(
                                                        -std::f32::consts::FRAC_PI_2,
                                                    );
                                                false
                                            } else {
                                                de.tags.insert("DoorOpen".into());
                                                de.transform.rotation = de.transform.rotation
                                                    * Quat::from_rotation_y(
                                                        std::f32::consts::FRAC_PI_2,
                                                    );
                                                true
                                            }
                                        } else {
                                            false
                                        }
                                    };
                                    self.audio_mixer.play_surface_impact(
                                        engine_core::material::PhysicalSurfaceType::Wood,
                                    );
                                    self.action_rpg.notifications.push(
                                        "door_toggle",
                                        engine_ui::contextual_ui::NotificationKind::Info,
                                        if opened {
                                            format!("Aperta: {}", prompt.entity_name)
                                        } else {
                                            format!("Chiusa: {}", prompt.entity_name)
                                        },
                                        "Premi [E] per aprire o chiudere",
                                        4,
                                        2.0,
                                    );
                                }
                                _ => {
                                    self.action_rpg.notifications.push(
                                        "interact_unavailable",
                                        engine_ui::contextual_ui::NotificationKind::Info,
                                        format!(
                                            "Interazione non disponibile: {}",
                                            prompt.entity_name
                                        ),
                                        "L'azione non è ancora collegata a un comportamento",
                                        5,
                                        2.5,
                                    );
                                }
                            }
                        }
                    }

                    // Press [R] (dedicated slot 7!) to Sheathe / Draw Weapon in RightHand (§15)
                    if self
                        .action_rpg
                        .edge_trigger(7, self.keys_held.contains(&KeyCode::KeyR))
                        && self.action_rpg.combat_ctrl.weapon_in_inventory.is_some()
                        && self.action_rpg.combat_ctrl.life_state.can_act()
                        && self.action_rpg.combat_ctrl.active_node_id.is_none()
                        && !self.action_rpg.melee.is_swinging()
                    {
                        self.action_rpg.combat_ctrl.weapon_drawn_in_hand =
                            !self.action_rpg.combat_ctrl.weapon_drawn_in_hand;
                        self.action_rpg.weapon_equipped =
                            self.action_rpg.combat_ctrl.weapon_drawn_in_hand;
                        let msg = if self.action_rpg.weapon_equipped {
                            "Arma impugnata in mano"
                        } else {
                            "Arma riposta sulla schiena (Mani nude attive)"
                        };
                        self.action_rpg.notifications.push(
                            "sheathe_wpn",
                            engine_ui::contextual_ui::NotificationKind::Info,
                            msg,
                            "Premi [R] per impugnare/riporre • [G] per posare a terra",
                            4,
                            2.2,
                        );
                    }

                    // Press [G] (dedicated slot 8!) to Drop Weapon persistently onto the 3D ground (§2.2)
                    if self
                        .action_rpg
                        .edge_trigger(8, self.keys_held.contains(&KeyCode::KeyG))
                        && self.action_rpg.combat_ctrl.weapon_in_inventory.is_some()
                        && self.action_rpg.combat_ctrl.life_state.can_act()
                        && self.action_rpg.combat_ctrl.active_node_id.is_none()
                        && !self.action_rpg.melee.is_swinging()
                    {
                        let dropped = self.action_rpg.combat_ctrl.weapon_in_inventory.take();
                        self.action_rpg.combat_ctrl.weapon_drawn_in_hand = false;
                        self.action_rpg.player_combatant.melee.weapon_in_inventory = None;
                        self.action_rpg.player_combatant.melee.weapon_drawn_in_hand = false;
                        self.action_rpg.weapon_equipped = false;
                        if let Some(ref def_id) = self.action_rpg.equipped_item_def_id.take() {
                            let mut dummy_asc =
                                engine_gameplay::gas::AbilitySystemComponent::default();
                            let _ = self.action_rpg.player_equipment.unequip(
                                "MainHand",
                                &self.action_rpg.item_defs,
                                &mut self.action_rpg.player_combatant.attributes,
                                &mut dummy_asc,
                            );
                            let _ = self.action_rpg.player_inventory.remove_item(def_id, 1);
                        }
                        if let Some(gid) = self.action_rpg.equipped_item_entity_id {
                            let drop_pos = p_pos + (self.player_ctrl.rotation() * Vec3::Z) * 0.85;
                            let fy = self.sample_scene_floor_y(drop_pos.x, drop_pos.z);
                            let dropped_transform = {
                                let mut world = self.ctx.world.write();
                                world.get_mut(gid).map(|ge| {
                                    ge.transform.position =
                                        Vec3::new(drop_pos.x, fy + 0.48, drop_pos.z);
                                    ge.transform.rotation = Quat::from_euler(
                                        glam::EulerRot::YXZ,
                                        self.player_ctrl.yaw,
                                        -0.25,
                                        0.22,
                                    );
                                    ge.tags.insert("WeaponPickup".into());
                                    ge.tags.insert("Interactable".into());
                                    ge.transform
                                })
                            };
                            if let Some(t) = dropped_transform {
                                self.restore_pickup_collider(gid, t.position, t.rotation);
                            }
                        }
                        self.action_rpg.notifications.push(
                            "drop_wpn",
                            engine_ui::contextual_ui::NotificationKind::Info,
                            format!(
                                "Lasciato a terra: {}",
                                dropped.map(|w| w.display_name).unwrap_or_default()
                            ),
                            "Avvicinati e premi [E] per raccoglierlo nuovamente",
                            5,
                            2.6,
                        );
                    }
                }
            }

            if !driving_active {
                let m50_blocks_move = self
                    .m50_session
                    .as_ref()
                    .is_some_and(|s| s.player_hit_reaction.blocks_movement());
                let player_can_act = !m50_blocks_move
                    && (!self.action_rpg.enabled
                        || (self.action_rpg.combat_ctrl.life_state.can_act()
                            && !self.action_rpg.protagonist_hit_reaction.blocks_movement()));
                self.sync_character_blueprint_to_controller();
                let raw_fwd = if player_can_act {
                    (self.keys_held.contains(&KeyCode::KeyW) as i32
                        - self.keys_held.contains(&KeyCode::KeyS) as i32) as f32
                } else {
                    0.0
                };
                let raw_right = if player_can_act {
                    (self.keys_held.contains(&KeyCode::KeyD) as i32
                        - self.keys_held.contains(&KeyCode::KeyA) as i32) as f32
                } else {
                    0.0
                };
                let sprint_held = player_can_act
                    && (self.keys_held.contains(&KeyCode::ShiftLeft)
                        || self.keys_held.contains(&KeyCode::ShiftRight));

                let aiming_horror = self.horror_weapon_enabled
                    && self.horror_pistol_equipped
                    && self.right_mouse_down
                    && self.quick_turn_remaining <= 0.01;

                // Classic Resident Evil Remake 180-degree Quick-Turn (`Q`)
                let is_tank_input =
                    self.player_ctrl.movement_mode == engine_core::settings::MovementMode::Tank;
                let can_sprint_input = if is_tank_input {
                    raw_fwd > 0.0
                } else {
                    raw_fwd.abs() > 0.05 || raw_right.abs() > 0.05
                };
                let mut input = PlayerInput {
                    forward: if aiming_horror || self.quick_turn_remaining > 0.01 {
                        0.0
                    } else {
                        raw_fwd
                    },
                    right: if self.quick_turn_remaining > 0.01 {
                        0.0
                    } else {
                        raw_right
                    },
                    jump: player_can_act
                        && !self.horror_weapon_enabled
                        && self.keys_held.contains(&KeyCode::Space),
                    sprint: sprint_held && can_sprint_input,
                };
                if self.quick_turn_remaining > 0.0 {
                    let step = (std::f32::consts::PI / 0.36 * dt).min(self.quick_turn_remaining);
                    self.character_debug.motor.yaw_rad += step;
                    self.quick_turn_remaining = (self.quick_turn_remaining - step).max(0.0);
                    input.forward = 0.0;
                    input.right = 0.0;
                }
                // Authentic REmake 3-level Aim Pitch while holding Right-Click (W = Aim Up, S = Aim Down)
                let target_pitch = if aiming_horror { raw_fwd * 0.42 } else { 0.0 };
                self.horror_aim_pitch +=
                    (target_pitch - self.horror_aim_pitch) * (dt * 12.0).clamp(0.0, 1.0);

                // Sample true floor height under player (sculpted Terrain if present)
                self.player_ctrl.ground_y = self
                    .sample_scene_floor_y(self.player_ctrl.position.x, self.player_ctrl.position.z);
                let has_rapier_colliders = self.physics.metrics().total_colliders > 0;
                // Never clamp position.y to 0.0 inside PlayerController::update when Rapier colliders exist (e.g. LiDAR streets with y < 0!)
                self.player_ctrl.use_flat_ground_clamp = !has_rapier_colliders;

                // Lock-On Multidirectional Strafing (§1): face locked enemy when not sprinting!
                self.player_ctrl.strafe_lock_yaw = if self.action_rpg.enabled && !input.sprint {
                    self.action_rpg.targeting.locked_target.and_then(|tid| {
                        let w = self.ctx.world.read();
                        w.entities
                            .values()
                            .find(|e| {
                                (e.id.as_u128() as u64) == tid
                                    && e.active
                                    && !e.tags.contains("Dead")
                            })
                            .and_then(|e| {
                                let d = e.transform.position - self.player_ctrl.position;
                                let flat = Vec3::new(d.x, 0.0, d.z);
                                (flat.length_squared() > 0.04 && flat.length_squared() < 289.0)
                                    .then(|| flat.x.atan2(flat.z))
                            })
                    })
                } else {
                    None
                };

                let player_entity_id = {
                    let w = self.ctx.world.read();
                    resolve_player_entity(&w).map(|e| e.id)
                };

                // Crouch (with ceiling clearance check) & Sprint -> Power-Slide (§1)
                let wants_crouch = player_can_act
                    && !self.horror_weapon_enabled
                    && self.keys_held.contains(&KeyCode::KeyC);
                if wants_crouch && self.player_ctrl.grounded {
                    if !self.character_debug.crouched
                        && self.character_debug.slide_timer_s <= 0.0
                        && self.player_ctrl.velocity_xz.length() > 5.4
                    {
                        self.character_debug.slide_timer_s = 0.52;
                        self.character_debug.action_dir_world =
                            self.player_ctrl.velocity_xz.normalize_or_zero();
                    }
                    self.character_debug.crouched = true;
                } else if self.character_debug.crouched && self.character_debug.slide_timer_s <= 0.0
                {
                    let can_uncrouch = !has_rapier_colliders
                        || self.physics.has_ceiling_clearance(
                            self.player_ctrl.position,
                            self.character_debug.profile.capsule_radius_m,
                            self.character_debug.profile.standing_height_m,
                            player_entity_id,
                        );
                    if can_uncrouch {
                        self.character_debug.crouched = false;
                    }
                }
                if self.character_debug.slide_timer_s > 0.0 {
                    self.character_debug.slide_timer_s =
                        (self.character_debug.slide_timer_s - dt).max(0.0);
                }
                let low_capsule = self.character_debug.crouched
                    || self.character_debug.slide_timer_s > 0.0
                    || (self.action_rpg.enabled
                        && self.action_rpg.combat_ctrl.dodge_timer_s > 0.05);
                self.character_debug.current_capsule_height_m = if low_capsule {
                    self.character_debug.profile.crouched_height_m
                } else {
                    self.character_debug.profile.standing_height_m
                };

                let prev_pos = self.player_ctrl.position;
                let was_grounded = self.player_ctrl.grounded;
                let pre_update_vy = self.player_ctrl.velocity_y;
                let trace_jump = std::env::var_os("RED_DRAGON_TRACE_JUMP").is_some()
                    && (input.jump || !self.player_ctrl.grounded);

                // The persistent UniversalCharacterMotor is the sole movement and capsule-sweep writer.
                let is_tank_mode =
                    self.player_ctrl.movement_mode == engine_core::settings::MovementMode::Tank;
                let mut forced_facing_yaw: Option<f32> = None;
                let mut wish = if is_tank_mode {
                    // Tank controls (REmake / Survival Horror): always rotate motor.yaw_rad directly so turning
                    // works seamlessly in Idle, while Aiming, walking forward, or stepping backward!
                    self.character_debug.motor.yaw_rad -=
                        input.right * self.player_ctrl.tank_turn_speed * dt;
                    self.player_ctrl.yaw = self.character_debug.motor.yaw_rad;
                    let tank_yaw = self.character_debug.motor.yaw_rad;
                    forced_facing_yaw = Some(tank_yaw);
                    Vec3::new(tank_yaw.sin(), 0.0, tank_yaw.cos()) * input.forward
                } else if aiming_horror {
                    // Modern mode while aiming weapon: allow smooth in-place turning with A/D (Left/Right)
                    self.character_debug.motor.yaw_rad -=
                        input.right * self.player_ctrl.tank_turn_speed * dt;
                    self.player_ctrl.yaw = self.character_debug.motor.yaw_rad;
                    forced_facing_yaw = Some(self.character_debug.motor.yaw_rad);
                    Vec3::ZERO
                } else {
                    camera_relative_wish(
                        self.camera.target - self.camera.position,
                        input.forward,
                        input.right,
                    )
                };
                if self.action_rpg.enabled && self.action_rpg.combat_ctrl.dodge_timer_s > 0.05 {
                    wish = self
                        .action_rpg
                        .combat_ctrl
                        .dodge_dir
                        .with_y(0.0)
                        .normalize_or_zero();
                }
                let aim_dir_world = forced_facing_yaw
                    .map(|yaw| Vec3::new(yaw.sin(), 0.0, yaw.cos()))
                    .or_else(|| {
                        self.player_ctrl
                            .strafe_lock_yaw
                            .map(|yaw| Vec3::new(yaw.sin(), 0.0, yaw.cos()))
                    })
                    .or_else(|| {
                        (self.player_ctrl.camera_mode
                            == engine_core::settings::GameplayCameraMode::FirstPerson)
                            .then(|| {
                                (self.camera.target - self.camera.position)
                                    .with_y(0.0)
                                    .normalize_or_zero()
                            })
                    });
                let root_authority = match self.character_debug.pending_root_motion_mode {
                    RootMotionMode::ExtractHorizontal => {
                        Some(MotionAuthorityMode::HybridRootHorizontalPhysicsVertical)
                    }
                    RootMotionMode::ExtractFull3D => Some(MotionAuthorityMode::RootMotionFull),
                    RootMotionMode::InPlace => None,
                };
                let motor_authority = if self.character_debug.ragdoll.state
                    == engine_physics::ragdoll::RagdollState::FullRagdoll
                {
                    MotionAuthorityMode::RagdollDriven
                } else if self.character_debug.authority_mode == MotionAuthorityMode::VehicleSeated
                {
                    MotionAuthorityMode::VehicleSeated
                } else if let Some(authority) = root_authority {
                    authority
                } else {
                    MotionAuthorityMode::PhysicsDrivenInPlace
                };
                let kb_disp = if self.action_rpg.enabled {
                    self.action_rpg.protagonist_hit_reaction.tick(dt)
                } else {
                    Vec3::ZERO
                };
                let pending_root_motion = self.character_debug.pending_root_motion_delta;
                let ext_kb = self.player_ctrl.external_velocity;
                let motor_ext_vel = if dt > 1e-5 {
                    kb_disp / dt + ext_kb
                } else {
                    ext_kb
                };
                let ext_fric = if self.character_debug.motor.grounded { 7.5 } else { 2.2 };
                self.player_ctrl.external_velocity *= (1.0 - dt * ext_fric).max(0.0);
                if self.player_ctrl.external_velocity.length_squared() < 0.0025 {
                    self.player_ctrl.external_velocity = Vec3::ZERO;
                }
                {
                    // Single source of truth for character speeds so motor.profile can never desync
                    // from `player_ctrl.walk_speed` / `sprint_multiplier` across map loads or PIE restarts!
                    let auth_walk = self.player_ctrl.walk_speed.clamp(0.5, 30.0);
                    let auth_sprint = (auth_walk
                        * self.player_ctrl.sprint_multiplier.clamp(1.0, 5.0))
                    .max(auth_walk);
                    self.character_debug.profile.run_speed_m_s = auth_walk;
                    self.character_debug.profile.sprint_speed_m_s = auth_sprint;
                    self.character_debug.profile.walk_speed_m_s = (auth_walk * 0.65).max(0.4);
                    let profile = self.character_debug.profile.clone();
                    let motor = &mut self.character_debug.motor;
                    motor.profile = profile;
                    if motor_authority == MotionAuthorityMode::VehicleSeated
                        || motor.authority == MotionAuthorityMode::VehicleSeated
                    {
                        // Vehicle owns the transform while seated; rebase without integrating a capsule.
                        motor.position = self.player_ctrl.position;
                        motor.yaw_rad = self.player_ctrl.yaw;
                        motor.velocity = Vec3::new(
                            self.player_ctrl.velocity_xz.x,
                            self.player_ctrl.velocity_y,
                            self.player_ctrl.velocity_xz.z,
                        );
                        motor.grounded = self.player_ctrl.grounded;
                    }
                    motor.authority = motor_authority;
                    let intent = CharacterMoveIntent {
                        wish_dir_world: wish,
                        aim_dir_world,
                        sprint: input.sprint,
                        jump_held: input.jump,
                        crouch_held: wants_crouch,
                        root_motion_delta: pending_root_motion.world_translation,
                        root_yaw_delta_rad: pending_root_motion.yaw_delta_rad,
                        dodge_pressed: self.action_rpg.enabled
                            && self.action_rpg.combat_ctrl.dodge_timer_s > 0.05
                            && motor.domain != MovementDomain::Dodging,
                        external_knockback_velocity: motor_ext_vel,
                        ..Default::default()
                    };
                    motor.step_with_obstacles(
                        intent,
                        Some(&mut self.physics),
                        Some(self.player_ctrl.ground_y),
                        player_entity_id,
                        &self.cached_obstacles,
                        dt,
                    );
                    // Carry a grounded character with moving platforms using the same motor authority.
                    let support_xform = motor.platform.entity.and_then(|sid| {
                        self.ctx
                            .world
                            .read()
                            .get(sid)
                            .map(|e| (e.transform.position, e.transform.rotation))
                    });
                    let (carry_delta, carry_yaw) =
                        crate::character_debug::compute_moving_platform_carry(
                            &mut self.character_debug.platform_tracker,
                            motor.platform.entity,
                            support_xform,
                            motor.position,
                            dt,
                        );
                    motor.position += carry_delta;
                    if let Some(target_yaw) = forced_facing_yaw {
                        motor.yaw_rad = target_yaw + carry_yaw;
                    } else {
                        motor.yaw_rad += carry_yaw;
                    }
                }
                let motor = &self.character_debug.motor;
                self.character_debug
                    .sync_controller_from_motor(&mut self.player_ctrl);
                self.character_debug.current_capsule_height_m = motor.current_capsule_height_m;
                self.character_debug.last_ground_normal = motor.ground_normal;
                self.character_debug.last_slope_deg = motor.slope_angle_deg;
                self.character_debug.last_hit_ceiling = motor.hit_ceiling;
                self.character_debug.last_landing_impact_speed =
                    motor.last_landing_impact_speed_m_s;
                self.character_debug.crouched = motor.domain == MovementDomain::Crouching;
                self.character_debug.slide_timer_s = if motor.domain == MovementDomain::Sliding {
                    0.52
                } else {
                    0.0
                };
                self.character_debug.domain = motor.domain;
                self.character_debug.jump_phase = motor.jump_phase;
                self.character_debug.authority_mode = motor.authority;
                self.character_debug.contact_points.clear();
                if motor.grounded {
                    self.character_debug
                        .contact_points
                        .push((motor.position, motor.ground_normal));
                }
                if motor.hit_wall {
                    self.character_debug
                        .contact_points
                        .push((motor.position + Vec3::Y * 0.85, motor.wall_normal));
                }
                if trace_jump {
                    eprintln!("PIE Jump input={} dt={dt:.4} start={:.4} end={:.4} vy={:.4} grounded={} phase={:?}",
                    input.jump, prev_pos.y, motor.position.y, motor.velocity.y, motor.grounded, motor.jump_phase);
                }
                if !was_grounded && motor.grounded {
                    self.character_debug.last_landing_impact_speed = (-pre_update_vy).max(0.0);
                }
                let fixed_scene_cam_owns_camera = self.horror_intro_cutscene.active
                    || self.re_fixed_camera_mode
                    || self
                        .scene_cam_director
                        .active_camera_name
                        .as_deref()
                        .is_some_and(|name| {
                            active_scene_camera(&self.ctx.world.read(), name).is_some()
                        });
                if !fixed_scene_cam_owns_camera {
                    self.player_ctrl.update_camera(&mut self.camera, dt);
                    if has_rapier_colliders {
                        self.camera.position = self.physics.resolve_camera_spring_arm(
                            self.player_ctrl.position + Vec3::Y * 1.48,
                            self.camera.position,
                            0.24,
                            player_entity_id,
                        );
                    } else {
                        self.player_ctrl.resolve_camera_collision(
                            &mut self.camera,
                            &self.cached_obstacles,
                            dt,
                        );
                    }
                }

                // Animation follows resolved horizontal displacement, including collision
                // and dodge movement, rather than the controller's requested speed.
                let resolved_velocity = if dt.is_finite() && dt > 1e-5 {
                    (self.player_ctrl.position - prev_pos).with_y(0.0) / dt
                } else {
                    Vec3::ZERO
                };
                let speed = resolved_velocity.length();
                if self.player_ctrl.last_fall_damage > 0.5 && self.action_rpg.enabled {
                    let fdmg = self.player_ctrl.last_fall_damage;
                    self.player_hp = (self.player_hp - fdmg).max(0.0);
                    self.action_rpg.spawn_fct(
                        self.player_ctrl.position + Vec3::Y * 1.8,
                        format!("-{:.0} CADUTA", fdmg),
                        crate::action_rpg_pie::CombatTextKind::Heavy,
                        1.1,
                    );
                    if let Some(bp) = self
                        .blueprints
                        .write()
                        .graphs
                        .get_mut("BP_ThirdPersonCharacter")
                    {
                        bp.execute_event("TakeDamage", dt, &self.ctx);
                    }
                    if self
                        .action_rpg
                        .combat_ctrl
                        .begin_death_if_out_of_health(self.player_hp)
                    {
                        self.action_rpg.cancel_pending_ability();
                        self.show_toast(
                            "SEI CADUTO! Riproduzione morte — Respawn tra pochi istanti...",
                        );
                    }
                }
                self.mannequin_speed = speed;
                self.mannequin_sm.set_param("Speed", speed);

                // Step shared Heavy Survival Horror Locomotion solver (zero-alloc slice + weighted footstep micro-shake!)
                self.hero_loco.position = self.player_ctrl.position;
                let fwd_vec = self.player_ctrl.rotation() * Vec3::Z;
                let ground_y = self.player_ctrl.ground_y;
                let mut max_step_shake = 0.0_f32;
                for ev in self.hero_loco.tick(
                    engine_animation::horror_locomotion::LocomotionInput {
                        move_input: if speed > 0.1 { fwd_vec } else { Vec3::ZERO },
                        desired_facing_yaw_deg: self.player_ctrl.yaw.to_degrees(),
                        wants_run: sprint_held,
                    },
                    &engine_animation::horror_locomotion::FlatGround {
                        floor_y: ground_y,
                        surface: engine_core::material::PhysicalSurfaceType::Rock,
                    },
                    dt,
                ) {
                    if let engine_animation::horror_locomotion::LocomotionEvent::Footstep {
                        camera_shake,
                        ..
                    } = *ev
                    {
                        max_step_shake = max_step_shake.max(camera_shake);
                    }
                }
                if max_step_shake > 0.0 {
                    self.camera.shake_intensity = self.camera.shake_intensity.max(max_step_shake);
                }

                // Live Player Character Blueprint Component Sync (Flashlight + any custom SpotLight/PointLight components!)
                // Reads the exact Location, Rotation°, Color, Intensity, Radius, Cone Angle & Visibility edited inside
                // `BP_HorrorSurvivor` (or `BP_ThirdPersonCharacter` / `BP_FirstPersonCharacter` / `BP_StarterCharacter`)
                // so any rotation or tweak made in the Blueprint Editor Viewport/Details takes effect 1:1 in-game!
                {
                    let fl_id = egui::Id::new("ue5_horror_flashlight_on");
                    let mut fl_on = self
                        .egui_ctx
                        .data(|d| d.get_temp::<bool>(fl_id).unwrap_or(true));
                    if self.horror_weapon_enabled
                        && self
                            .action_rpg
                            .edge_trigger(12, self.keys_held.contains(&KeyCode::KeyF))
                    {
                        fl_on = !fl_on;
                        self.egui_ctx.data_mut(|d| d.insert_temp(fl_id, fl_on));
                        self.audio_mixer
                            .play_surface_impact(engine_core::material::PhysicalSurfaceType::Metal);
                    }

                    let player_bp_lights: Vec<engine_scripting::BlueprintComponent> = {
                        let bps = self.blueprints.read();
                        let player_bp = match self.current_project.template.as_str() {
                            "SurvivalHorror" => bps.graphs.get("BP_HorrorSurvivor"),
                            "FirstPerson" => bps.graphs.get("BP_FirstPersonCharacter"),
                            "ThirdPerson" => bps.graphs.get("BP_ThirdPersonCharacter"),
                            "StarterBase" => bps.graphs.get("BP_StarterCharacter"),
                            _ => None,
                        }
                        .or_else(|| bps.graphs.get("BP_HorrorSurvivor"))
                        .or_else(|| bps.graphs.get("BP_FirstPersonCharacter"))
                        .or_else(|| bps.graphs.get("BP_ThirdPersonCharacter"))
                        .or_else(|| bps.graphs.get("BP_StarterCharacter"));

                        player_bp
                            .map(|bp| {
                                bp.components
                                    .iter()
                                    .filter(|c| {
                                        matches!(
                                        c.kind,
                                        engine_scripting::BlueprintComponentKind::SpotLight
                                            | engine_scripting::BlueprintComponentKind::PointLight
                                    )
                                    })
                                    .cloned()
                                    .collect()
                            })
                            .unwrap_or_default()
                    };

                    let player_pos = self.player_ctrl.position;
                    let player_rot = self.player_ctrl.rotation();
                    let comp_world_xform =
                        |c: &engine_scripting::BlueprintComponent| -> (Vec3, Quat) {
                            let local_pos = Vec3::from_array(c.location);
                            let local_rot = Quat::from_euler(
                                glam::EulerRot::YXZ,
                                c.rotation_deg[1].to_radians(),
                                c.rotation_deg[0].to_radians(),
                                c.rotation_deg[2].to_radians(),
                            );
                            (player_pos + player_rot * local_pos, player_rot * local_rot)
                        };

                    let mut w = self.ctx.world.write();
                    let mut primary_flashlight_comp_id: Option<u64> = None;

                    // 1) Sync `SpotLight_Flashlight` in Survival Horror directly from the Blueprint's primary SpotLight component
                    if self.horror_weapon_enabled {
                        let fl_comp = player_bp_lights
                            .iter()
                            .find(|c| {
                                c.kind == engine_scripting::BlueprintComponentKind::SpotLight
                                    && c.name.to_lowercase().contains("flashlight")
                            })
                            .or_else(|| {
                                player_bp_lights.iter().find(|c| {
                                    c.kind == engine_scripting::BlueprintComponentKind::SpotLight
                                })
                            });
                        if let Some(fc) = fl_comp {
                            primary_flashlight_comp_id = Some(fc.id);
                        }
                        if let Some(fl_ent) = w
                            .entities
                            .values_mut()
                            .find(|e| e.name == "SpotLight_Flashlight")
                        {
                            if let Some(fc) = fl_comp {
                                let (wp, wr) = comp_world_xform(fc);
                                fl_ent.transform.position = wp;
                                fl_ent.transform.rotation = wr;
                                fl_ent.active = fc.visible;
                                if let Some(lc) = fl_ent.light.as_mut() {
                                    lc.color = fc.color;
                                    lc.radius = fc.radius.max(1.0);
                                    let outer = (fc.fov_degrees * 0.5).clamp(5.0, 85.0);
                                    lc.outer_cone_deg = outer;
                                    lc.inner_cone_deg = (outer * 0.55).clamp(2.0, outer - 1.0);
                                    lc.intensity = if fl_on && fc.visible {
                                        fc.intensity
                                    } else {
                                        0.0
                                    };
                                }
                            } else {
                                // Fallback if user deleted the SpotLight component from the Blueprint
                                fl_ent.transform.position =
                                    player_pos + Vec3::Y * 1.38 + fwd_vec * 0.28;
                                fl_ent.transform.rotation =
                                    player_rot * Quat::from_rotation_y(std::f32::consts::PI);
                                if let Some(lc) = fl_ent.light.as_mut() {
                                    lc.intensity = if fl_on { 9.5 } else { 0.0 };
                                }
                            }
                        }
                    }

                    // 2) Sync ANY additional SpotLight / PointLight components added to the player Blueprint
                    let mut active_extra_names: Vec<String> = Vec::new();
                    for c in &player_bp_lights {
                        if primary_flashlight_comp_id == Some(c.id) {
                            continue;
                        }
                        let ename = format!("BP_PlayerLight_{}", c.id);
                        active_extra_names.push(ename.clone());
                        let (wp, wr) = comp_world_xform(c);
                        let outer = (c.fov_degrees * 0.5).clamp(5.0, 85.0);
                        let inner = (outer * 0.55).clamp(2.0, outer - 1.0);
                        let light_comp = match c.kind {
                            engine_scripting::BlueprintComponentKind::SpotLight => {
                                engine_core::world::LightComponent::spot(
                                    c.color,
                                    c.intensity,
                                    c.radius.max(1.0),
                                    inner,
                                    outer,
                                )
                            }
                            _ => engine_core::world::LightComponent::point(
                                c.color,
                                c.intensity,
                                c.radius.max(1.0),
                            ),
                        };
                        if let Some(ent) = w.entities.values_mut().find(|e| e.name == ename) {
                            ent.transform.position = wp;
                            ent.transform.rotation = wr;
                            ent.active = c.visible;
                            ent.light = Some(light_comp);
                        } else {
                            let mut ent = engine_core::world::Entity::new(ename)
                                .with_class("SpotLightActor")
                                .with_transform(engine_core::world::Transform {
                                    position: wp,
                                    rotation: wr,
                                    scale: Vec3::ONE,
                                })
                                .with_light(light_comp)
                                .with_tag("BP_PlayerComponentLight");
                            ent.active = c.visible;
                            w.spawn(ent);
                        }
                    }
                    // Deactivate any previously spawned extra player component lights that were removed
                    for ent in w.entities.values_mut() {
                        if ent.tags.contains("BP_PlayerComponentLight")
                            && !active_extra_names.contains(&ent.name)
                        {
                            ent.active = false;
                        }
                    }
                }

                // Sync live gameplay state into `BPI_AnimationData` (`LocomotionData`) & Thread-Safe `AnimationBlueprint`!
                self.abp_locomotion_data.velocity = resolved_velocity;
                self.abp_locomotion_data.actor_rotation = self.player_ctrl.rotation();
                self.abp_locomotion_data.is_accelerating = speed > 0.15;
                self.abp_locomotion_data.is_in_air = !self.player_ctrl.grounded;
                self.abp_locomotion_data.stance = if aiming_horror {
                    engine_animation::abp::CharacterStance::Aiming
                } else {
                    engine_animation::abp::CharacterStance::Standing
                };
                let desired_layer = if self.horror_pistol_equipped {
                    "ABP_Layer_Pistol"
                } else {
                    "ABP_Layer_Unarmed"
                };
                if self.abp.active_layer.layer_name != desired_layer {
                    let next_layer = if self.horror_pistol_equipped {
                        engine_animation::abp::AnimLayerSet::preset_pistol()
                    } else {
                        engine_animation::abp::AnimLayerSet::preset_unarmed()
                    };
                    self.abp.link_anim_class_layers(next_layer, 0.16);
                }

                // Resident Evil Remake Locomotion State Machine (supports both Tank & Modern movement!)
                if self.horror_weapon_enabled
                    && self.shoot_anim_timer <= 0.0
                    && self.defensive_stab_timer <= 0.0
                {
                    let is_tank =
                        self.player_ctrl.movement_mode == engine_core::settings::MovementMode::Tank;
                    let moving_modern = !is_tank && (raw_fwd.abs() > 0.1 || raw_right.abs() > 0.1);
                    let desired_state = if self.quick_turn_remaining > 0.01 {
                        "TurnRight"
                    } else if aiming_horror && self.mannequin_sm.state_clips.contains_key("Aim") {
                        "Aim"
                    } else if is_tank
                        && raw_fwd < -0.1
                        && self.mannequin_sm.state_clips.contains_key("WalkBack")
                    {
                        "WalkBack"
                    } else if (raw_fwd > 0.1 || moving_modern)
                        && sprint_held
                        && self.mannequin_sm.state_clips.contains_key("Run")
                    {
                        "Run"
                    } else if raw_fwd > 0.1 || moving_modern {
                        "Walk"
                    } else if is_tank
                        && raw_right < -0.1
                        && self.mannequin_sm.state_clips.contains_key("TurnLeft")
                    {
                        "TurnLeft"
                    } else if is_tank
                        && raw_right > 0.1
                        && self.mannequin_sm.state_clips.contains_key("TurnRight")
                    {
                        "TurnRight"
                    } else {
                        "Idle"
                    };
                    if self.mannequin_sm.current_state != desired_state {
                        let blend_dur =
                            match (self.mannequin_sm.current_state.as_str(), desired_state) {
                                (_, "Aim") | ("Aim", _) => 0.11,
                                (_, "TurnLeft") | (_, "TurnRight") => 0.12,
                                _ => 0.16,
                            };
                        self.mannequin_sm
                            .transition_to(desired_state, blend_dur, 0.0);
                    }
                } else if !self.horror_weapon_enabled {
                    // Physics-synchronized 7-phase Jump, Apex, Fall, Light/Heavy Landing & Death State Machine (§3, §4)!
                    let is_dead = self.action_rpg.enabled
                        && self.action_rpg.combat_ctrl.life_state.is_dead_or_dying();
                    let airborne = !self.player_ctrl.grounded;
                    let cur_state = self.mannequin_sm.current_state.clone();
                    if is_dead {
                        if cur_state != "Death"
                            && self.mannequin_sm.state_clips.contains_key("Death")
                        {
                            self.mannequin_sm.transition_to("Death", 0.10, 0.0);
                        }
                    } else if airborne {
                        let vy = self.player_ctrl.velocity_y;
                        let apex_t = self.character_debug.profile.apex_velocity_threshold_m_s;
                        let target_air = if vy > apex_t {
                            if cur_state == "JumpStart" && self.mannequin_sm.current_time < 0.08 {
                                "JumpStart"
                            } else if self.mannequin_sm.state_clips.contains_key("Jump") {
                                "Jump"
                            } else {
                                cur_state.as_str()
                            }
                        } else if vy.abs() <= apex_t
                            && self.mannequin_sm.state_clips.contains_key("JumpApex")
                        {
                            "JumpApex"
                        } else if self.mannequin_sm.state_clips.contains_key("Fall") {
                            "Fall"
                        } else {
                            cur_state.as_str()
                        };
                        if cur_state != target_air {
                            self.mannequin_sm.transition_to(target_air, 0.09, 0.0);
                        }
                    } else if matches!(
                        cur_state.as_str(),
                        "JumpStart" | "Jump" | "JumpApex" | "Fall" | "Death"
                    ) {
                        let impact = self.character_debug.last_landing_impact_speed;
                        let land_target = if speed < 0.8
                            && impact >= self.character_debug.profile.heavy_landing_min_speed_m_s
                            && self.mannequin_sm.state_clips.contains_key("LandHeavy")
                        {
                            "LandHeavy"
                        } else if speed < 1.8
                            && impact >= self.character_debug.profile.light_landing_min_speed_m_s
                            && self.mannequin_sm.state_clips.contains_key("LandLight")
                        {
                            "LandLight"
                        } else if speed > 5.8 {
                            "Run"
                        } else if speed > 0.25 {
                            "Walk"
                        } else {
                            "Idle"
                        };
                        self.mannequin_sm.transition_to(land_target, 0.10, 0.0);
                    } else if matches!(cur_state.as_str(), "LandLight" | "LandHeavy") {
                        let clip_dur = self
                            .mannequin_clips
                            .get(&cur_state)
                            .map(|c| c.duration)
                            .unwrap_or(0.24);
                        if speed > 1.2 || self.mannequin_sm.current_time >= clip_dur * 0.88 {
                            let next_gait = if speed > 5.8 {
                                "Run"
                            } else if speed > 0.25 {
                                "Walk"
                            } else {
                                "Idle"
                            };
                            self.mannequin_sm.transition_to(next_gait, 0.12, 0.0);
                        }
                    }
                }
                let mut w = self.ctx.world.write();
                let player_id = resolve_player_entity(&w).map(|e| e.id);
                if let Some(pid) = player_id {
                    if let Some(e) = w.get_mut(pid) {
                        e.transform.position = self.player_ctrl.position;
                        e.transform.rotation = self.player_ctrl.rotation();
                    }
                }
            } // end if !driving_active
        } else if self.right_mouse_down {
            let f = (self.keys_held.contains(&KeyCode::KeyW) as i32
                - self.keys_held.contains(&KeyCode::KeyS) as i32) as f32;
            let r = (self.keys_held.contains(&KeyCode::KeyD) as i32
                - self.keys_held.contains(&KeyCode::KeyA) as i32) as f32;
            let u = (self.keys_held.contains(&KeyCode::KeyE) as i32
                - self.keys_held.contains(&KeyCode::KeyQ) as i32) as f32;
            if f != 0.0 || r != 0.0 || u != 0.0 {
                self.camera.fly_move(f, r, u, self.camera_fly_speed * dt);
            }
        }

        let _ = self.chunk_streamer.update(self.camera.position);

        // Step autonomous NavMesh NPC along A* path (only during PIE!)
        if self.pie_active && self.playing {
            let npc_id = self
                .ctx
                .world
                .read()
                .find_by_name(&self.npc_agent.entity_name)
                .map(|e| e.id);
            if let Some(nid) = npc_id {
                let cur = self
                    .ctx
                    .world
                    .read()
                    .get(nid)
                    .map(|e| e.transform.position)
                    .unwrap_or(Vec3::ZERO);
                let (new_pos, yaw, moving) = self.npc_agent.step(cur, dt);
                if moving {
                    if let Some(e) = self.ctx.world.write().get_mut(nid) {
                        e.transform.position = new_pos;
                        e.transform.rotation = Quat::from_rotation_y(yaw);
                    }
                }
            }
        }

        // Note: `self.ctx.profiler.begin_frame()` is invoked at the very start of
        // `WindowEvent::RedrawRequested` in `events.rs` so the entire simulation + UI + render
        // cycle is measured without discarding pre-render simulation scopes (Mandato 11 P3).
        self.process_ai_editor_actions();
        self.sync_niagara_actors();

        if self.playing {
            if self.shoot_anim_timer > 0.0 {
                self.shoot_anim_timer = (self.shoot_anim_timer - dt).max(0.0);
                if self.shoot_anim_timer <= 0.0 && self.mannequin_sm.current_state == "Shooting" {
                    let next_state = if self.pie_active
                        && self.right_mouse_down
                        && self.mannequin_speed < 0.25
                        && self.mannequin_sm.state_clips.contains_key("Aim")
                    {
                        "Aim"
                    } else if self.mannequin_speed >= 0.25 {
                        "Walk"
                    } else {
                        "Idle"
                    };
                    self.mannequin_sm.blend_from_state = Some("Shooting".into());
                    self.mannequin_sm.blend_elapsed = 0.0;
                    self.mannequin_sm.blend_duration = 0.14;
                    self.mannequin_sm.current_state = next_state.into();
                    self.mannequin_sm.current_time = 0.0;
                }
            }

            // Step Resident Evil Remake Defensive Dagger Counter-Stab (`RE_DefensiveStab`, 1.05s)
            if self.defensive_stab_timer > 0.0 {
                self.defensive_stab_timer = (self.defensive_stab_timer - dt).max(0.0);
                let elapsed = (1.05 - self.defensive_stab_timer).clamp(0.0, 1.05);

                // Keep target zombie pinned right in front of Remy during grapple & blade plunge (0.0..0.42s)
                if let Some(zi) = self.defensive_stab_target {
                    if let Some(z) = self.zombie_enemies.get_mut(zi) {
                        if z.alive && elapsed < 0.40 {
                            let to_z = z.loco.position - self.player_ctrl.position;
                            let flat = Vec3::new(to_z.x, 0.0, to_z.z);
                            let dir = if flat.length_squared() > 1e-4 {
                                flat.normalize()
                            } else {
                                (self.player_ctrl.rotation() * Vec3::Z).normalize_or_zero()
                            };
                            self.player_ctrl.yaw = dir.x.atan2(dir.z);
                            z.loco.position = self.player_ctrl.position + dir * 1.02;
                            z.loco.turn_solver.root_yaw_deg = (-dir.x).atan2(-dir.z).to_degrees();
                        }
                    }

                    // Peak blade plunge impact at 0.38s: blood Niagara burst, flesh stab SFX, 65 critical dmg & shove knockback!
                    if !self.defensive_stab_impact_done && elapsed >= 0.38 {
                        self.defensive_stab_impact_done = true;
                        self.camera.shake_intensity = 0.22;
                        let fwd = (self.player_ctrl.rotation() * Vec3::Z).normalize_or_zero();
                        let stab_sfx = engine_audio::MetaSoundPatch::preset_surface_impact(
                            engine_core::material::PhysicalSurfaceType::Flesh,
                        );
                        let _ = self.audio_mixer.play_patch_pitched(
                            &stab_sfx,
                            &std::collections::HashMap::new(),
                            0.95,
                            1.12,
                            0.45,
                        );
                        if zi < self.zombie_enemies.len() && self.zombie_enemies[zi].alive {
                            let z_pos = self.zombie_enemies[zi].loco.position;
                            let attacker_name = self.zombie_enemies[zi].display_name.clone();
                            let _ = self.niagara.vfx.trigger_surface_impact(
                                &engine_render::niagara::VfxImpactEvent {
                                    location: z_pos + Vec3::Y * 1.46,
                                    normal: -fwd,
                                    surface: engine_core::material::PhysicalSurfaceType::Flesh,
                                    intensity: 1.35,
                                },
                            );
                            let (rem_hp, died) = self.zombie_enemies[zi].take_damage(
                                &self.ctx,
                                65.0,
                                fwd,
                                self.player_ctrl.position,
                                &mut self.combat_coordinator,
                            );
                            self.action_rpg.spawn_fct(
                                z_pos + Vec3::Y * 1.85,
                                if died {
                                    "🗡 ACCOLTELLATO! (ELIMINATO)".to_string()
                                } else {
                                    "🗡 CONTRATTACCO PUGNALE! (-65)".to_string()
                                },
                                crate::action_rpg_pie::CombatTextKind::Critical,
                                1.25,
                            );
                            if died {
                                self.show_toast(format!(
                                    "🗡 Pugnale Difensivo — {} ELIMINATO!",
                                    attacker_name
                                ));
                            } else {
                                self.show_toast(format!(
                                    "🗡 Pugnale Difensivo! {} respinto ({:.0} HP)",
                                    attacker_name, rem_hp
                                ));
                            }
                        }
                    }
                }

                if self.defensive_stab_timer <= 0.0 {
                    self.defensive_stab_target = None;
                    self.defensive_stab_impact_done = false;
                    if self.mannequin_sm.current_state == "DefensiveStab" {
                        self.mannequin_sm.blend_from_state = Some("DefensiveStab".into());
                        self.mannequin_sm.blend_elapsed = 0.0;
                        self.mannequin_sm.blend_duration = 0.16;
                        self.mannequin_sm.current_state = "Idle".into();
                        self.mannequin_sm.current_time = 0.0;
                    }
                }
            }
            if self.muzzle_flash_timer > 0.0 {
                self.muzzle_flash_timer = (self.muzzle_flash_timer - dt).max(0.0);
                if self.muzzle_flash_timer <= 0.0 {
                    let mut w = self.ctx.world.write();
                    if let Some(fid) = w.find_by_name("MuzzleFlash_FX").map(|e| e.id) {
                        if let Some(e) = w.get_mut(fid) {
                            e.active = false;
                        }
                    }
                }
            }

            if self.pie_active {
                self.physics.step(&self.ctx, dt);
                self.process_impact_vfx_events();
                self.game_session.step_after_physics(
                    &self.ctx,
                    &mut self.physics,
                    &self.fracture_queue,
                    dt,
                );
                // UE5 Enhanced Input per-frame evaluation & Blueprint EventEnhancedInput dispatch
                {
                    let cam_fwd = (self.camera.target - self.camera.position).normalize_or_zero();
                    let cam_yaw = cam_fwd.x.atan2(cam_fwd.z);
                    let mod_ctx = engine_core::enhanced_input::InputModifierContext {
                        dt,
                        camera_yaw_rad: cam_yaw,
                        camera_fov_deg: self.camera.fov_degrees,
                    };
                    let is_paused = self.horror_main_menu.is_open();
                    let fired = self
                        .ctx
                        .enhanced_input
                        .write()
                        .evaluate(dt, is_paused, mod_ctx);
                    if !fired.is_empty() {
                        let mut bps = self.blueprints.write();
                        let enabled_map = bps.enabled.clone();
                        for (bp_name, graph) in &mut bps.graphs {
                            if !*enabled_map.get(bp_name).unwrap_or(&true) {
                                continue;
                            }
                            for ev in &fired {
                                graph.execute_enhanced_input(ev, dt, &self.ctx);
                            }
                        }
                        bps.flush_pending_messages(&self.ctx);
                    }
                }
                self.blueprints.write().tick_all(dt, &self.ctx);
            }
            self.niagara
                .vfx
                .sync_entity_attachments(&self.ctx.world.read(), |entity, socket| {
                    if !entity.tags.contains("Player") {
                        return None;
                    }
                    let index = self.mannequin_skel.find_socket_bone(socket)?;
                    let matrix = *self.action_rpg.socket_bone_globals.get(index)?;
                    let transform = entity.transform;
                    Some(
                        engine_gameplay::advanced_combat::compute_bone_socket_transform(
                            transform.position,
                            transform.rotation,
                            transform.scale.x,
                            Some(matrix),
                            [0.0; 3],
                            [0.0; 3],
                        )
                        .0,
                    )
                });
            self.niagara.update_with_camera(raw_dt, self.camera.position);
            if !self.niagara.vfx.cinematic_cues.is_empty() {
                let cues = std::mem::take(&mut self.niagara.vfx.cinematic_cues);
                for cue in cues {
                    match cue {
                        engine_render::niagara::VfxCinematicCue::CameraShake { intensity } => {
                            self.camera.shake_intensity =
                                self.camera.shake_intensity.max(intensity);
                        }
                        engine_render::niagara::VfxCinematicCue::Hitstop { duration_s } => {
                            self.action_rpg.melee.hitstop_remaining_s =
                                self.action_rpg.melee.hitstop_remaining_s.max(duration_s);
                        }
                        engine_render::niagara::VfxCinematicCue::Audio { sound_tag, .. } => {
                            let surf = if sound_tag.contains("electric") {
                                engine_core::material::PhysicalSurfaceType::Metal
                            } else {
                                engine_core::material::PhysicalSurfaceType::Rock
                            };
                            self.audio_mixer.play_surface_impact_scaled(surf, 0.7);
                        }
                        engine_render::niagara::VfxCinematicCue::ScreenFlash { .. }
                        | engine_render::niagara::VfxCinematicCue::SlowMotion { .. } => {}
                    }
                }
            }
            if !self.niagara.vfx.finished_instance_ids.is_empty() {
                let finished = std::mem::take(&mut self.niagara.vfx.finished_instance_ids);
                let mut bp_lib = self.blueprints.write();
                for (_id, tag) in finished {
                    bp_lib.dispatch_vfx_finished(&tag, dt, &self.ctx);
                }
            }
            if !self.niagara.vfx.exported_events.is_empty() {
                let events = std::mem::take(&mut self.niagara.vfx.exported_events);
                let mut bp_lib = self.blueprints.write();
                for ev in events {
                    bp_lib.dispatch_vfx_collision(
                        &ev.system_name,
                        &ev.hook_name,
                        ev.position,
                        ev.velocity,
                        dt,
                        &self.ctx,
                    );
                }
            }
            self.plugins.update_all(&self.ctx, dt);

            // Update all BP_ZombieEnemy instances with reused scratch buffers (zero per-frame Vec reallocations!)
            if self.pie_active && !remake_inv_paused && self.engine_settings.ai_enabled {
                let player_eid = resolve_player_entity(&self.ctx.world.read()).map(|e| e.id);
                self.zombie_pos_scratch.clear();
                {
                    let w = self.ctx.world.read();
                    for z in &self.zombie_enemies {
                        if z.alive {
                            if let Some(e) = w.get(z.entity_id) {
                                self.zombie_pos_scratch
                                    .push((z.entity_id, e.transform.position));
                            }
                        }
                    }
                }
                let mut attacker_hit: Option<(usize, String, f32)> = None;
                static ENEMY_COMBAT_GRAPH: std::sync::OnceLock<
                    engine_gameplay::advanced_combat::ComboGraphAsset,
                > = std::sync::OnceLock::new();
                let enemy_combo_graph = ENEMY_COMBAT_GRAPH.get_or_init(
                    engine_gameplay::advanced_combat::ComboGraphAsset::preset_unarmed_brawler,
                );
                let player_combatant_id = player_eid.map(|id| id.as_u128() as u64).unwrap_or(1);
                for (zi, z) in self.zombie_enemies.iter_mut().enumerate() {
                    self.zombie_allies_scratch.clear();
                    for &(id, p) in &self.zombie_pos_scratch {
                        if id != z.entity_id {
                            self.zombie_allies_scratch.push(p);
                        }
                    }
                    let attack_requested = z.update(
                        &self.ctx,
                        self.renderer.as_mut(),
                        player_eid,
                        self.player_ctrl.position,
                        &self.zombie_allies_scratch,
                        &self.cached_obstacles,
                        &mut self.combat_coordinator,
                        dt,
                    );
                    if attack_requested && z.combat_ctrl.active_node_id.is_none() {
                        z.request_melee_attack(
                            engine_gameplay::advanced_combat::ComboInputKind::LightAttack,
                            &enemy_combo_graph,
                        );
                    }

                    let active_node_id = z.combat_ctrl.active_node_id.clone();
                    let elapsed_before_tick = z.combat_ctrl.node_elapsed_s;
                    let _ = z.combat_ctrl.tick(dt, &enemy_combo_graph);

                    // NPC Shared Universal GAS Ability Execution (§4, §10):
                    // NPCs cast and tick the EXACT SAME Universal GAS abilities from `abilities.json` as the Player!
                    if z.alive {
                        z.universal_combatant.position = z.loco.position;
                        z.universal_combatant.forward =
                            (z.loco.root_rotation() * Vec3::Z).normalize_or_zero();
                        z.ability_cast_cooldown_s = (z.ability_cast_cooldown_s - dt).max(0.0);
                        let dist_to_p = z.loco.position.distance(self.player_ctrl.position);
                        if !z.granted_ability_ids.is_empty()
                            && z.ability_cast_cooldown_s <= 0.0
                            && dist_to_p <= 5.8
                            && self.action_rpg.active_vehicle_id.is_none()
                            && self.player_hp > 0.0
                        {
                            let chosen_ab =
                                z.granted_ability_ids[zi % z.granted_ability_ids.len()].clone();
                            let mut cast_ev = Vec::new();
                            if z.universal_combatant
                                .try_cast_ability(
                                    &chosen_ab,
                                    &self.action_rpg.tag_registry,
                                    &mut cast_ev,
                                )
                                .is_ok()
                            {
                                z.ability_cast_cooldown_s = 4.2;
                                self.action_rpg.event_tracer.record(
                                    self.action_rpg.interaction_system.sim_time_s,
                                    "NPC_GAS",
                                    z.display_name.clone(),
                                    format!("Activated shared GAS ability '{}'", chosen_ab),
                                );
                                let _ = self.niagara.vfx.spawn_system_at_location(
                                    "NS_Anime_EnergyWave",
                                    z.loco.position + Vec3::Y * 1.05,
                                    1.0,
                                    "NpcGasAbilityVfx",
                                    None,
                                );
                            }
                        }
                        let mut npc_attr_ev = Vec::new();
                        let mut npc_ab_ev = Vec::new();
                        z.universal_combatant.tick_into(
                            dt,
                            false,
                            &enemy_combo_graph,
                            &self.action_rpg.tag_registry,
                            &mut self.action_rpg.projectile_pool,
                            &mut npc_attr_ev,
                            &mut npc_ab_ev,
                        );
                        for ev in npc_ab_ev {
                            if let engine_gameplay::universal_gas::AbilityExecutionEvent::DeliverPayload {
                                payload:
                                    engine_gameplay::universal_gas::AbilityDeliveryPayload::AreaOfEffect {
                                        shape,
                                        forward_offset_m,
                                        base_damage,
                                        ..
                                    },
                                magnitude_multiplier,
                                ..
                            } = ev
                            {
                                let origin = z.loco.position + z.universal_combatant.forward * forward_offset_m;
                                if self.action_rpg.active_vehicle_id.is_none()
                                    && self.player_hp > 0.0
                                    && shape
                                        .test_hit(origin, z.universal_combatant.forward, self.player_ctrl.position, 0.0)
                                        .is_some()
                                {
                                    let scaled = (base_damage * magnitude_multiplier * 0.45).clamp(6.0, 38.0);
                                    attacker_hit = Some((zi, z.display_name.clone(), scaled));
                                }
                            }
                        }
                    }
                    if let Some(node_id) = active_node_id {
                        if let Some(node) = enemy_combo_graph.nodes.get(&node_id) {
                            let elapsed_after_tick =
                                if z.combat_ctrl.active_node_id.as_deref() == Some(&node_id) {
                                    z.combat_ctrl.node_elapsed_s
                                } else {
                                    node.total_duration_s
                                };
                            let crossed_active_window = elapsed_before_tick <= node.hitbox_end_s
                                && elapsed_after_tick >= node.hitbox_start_s;
                            let mut to_player = self.player_ctrl.position - z.loco.position;
                            to_player.y = 0.0;
                            let reach = match node.target_zone {
                                engine_gameplay::advanced_combat::HurtboxZone::Head => 1.45,
                                engine_gameplay::advanced_combat::HurtboxZone::Torso => 1.35,
                                engine_gameplay::advanced_combat::HurtboxZone::Legs => 1.15,
                            };
                            let facing = (z.loco.root_rotation() * Vec3::Z).normalize_or_zero();
                            let inside_strike = to_player.length() <= reach
                                && (to_player.length_squared() <= 1e-4
                                    || facing.dot(to_player.normalize_or_zero()) >= 0.15);
                            if crossed_active_window
                                && inside_strike
                                && self.action_rpg.active_vehicle_id.is_none()
                                && self.player_hp > 0.0
                                && z.combat_ctrl
                                    .hit_targets_this_swing
                                    .insert(player_combatant_id)
                            {
                                z.combat_ctrl.hit_confirmed = true;
                                let damage =
                                    node.base_damage * (z.attack_damage / 15.0).clamp(0.25, 4.0);
                                attacker_hit = Some((zi, z.display_name.clone(), damage));
                            }
                        }
                    }
                }
                #[allow(unused_variables)]
                if let Some((zi, attacker, combat_damage)) = attacker_hit {
                    // Invulnerable while already executing a Defensive Dagger counter-stab!
                    #[cfg(feature = "plugin_survival_horror")]
                    let def_counter = self
                        .horror_weapon_enabled
                        .then(|| self.remake_inventory.trigger_defensive_counter())
                        .flatten();
                    #[cfg(not(feature = "plugin_survival_horror"))]
                    let def_counter: Option<()> = None;
                    if self.defensive_stab_timer > 0.0 {
                        // Ignore incoming hit during counter-stab i-frames
                    } else if let Some(_def_item) = def_counter {
                        #[cfg(feature = "plugin_survival_horror")]
                        {
                            let def_item = _def_item;
                            if def_item == plugin_survival_horror::RemakeItemKind::DefenseDagger {
                                // Launch full 67-bone `RE_DefensiveStab` counter-stab animation + 3D Defense Dagger!
                                self.start_defensive_dagger_stab(zi);
                            } else {
                                // Flash Grenade counter
                                self.camera.shake_intensity = 0.18;
                                let fwd =
                                    (self.player_ctrl.rotation() * Vec3::Z).normalize_or_zero();
                                let (rem_hp, died) = self.zombie_enemies[zi].take_damage(
                                    &self.ctx,
                                    55.0,
                                    fwd,
                                    self.player_ctrl.position,
                                    &mut self.combat_coordinator,
                                );
                                if died {
                                    self.show_toast(format!(
                                        "DEFENSIVE COUNTER ({}) — {} ELIMINATED!",
                                        def_item.display_name(),
                                        attacker
                                    ));
                                } else {
                                    self.show_toast(format!(
                                        "DEFENSIVE COUNTER ({})! {} pushed back ({:.0} HP)",
                                        def_item.display_name(),
                                        attacker,
                                        rem_hp
                                    ));
                                }
                            }
                        }
                    } else if self.action_rpg.active_vehicle_id.is_none()
                        && !self.action_rpg.combat_ctrl.life_state.is_dead_or_dying()
                    {
                        let base_dmg = combat_damage;
                        #[cfg(feature = "plugin_survival_horror")]
                        let raw_dmg = if self.remake_inventory.defense_boost_timer > 0.0 {
                            (base_dmg * 0.55).max(1.0)
                        } else {
                            base_dmg
                        };
                        #[cfg(not(feature = "plugin_survival_horror"))]
                        let raw_dmg = base_dmg;
                        let (def_outcome, dmg) = if self.action_rpg.enabled {
                            self.action_rpg.combat_ctrl.resolve_incoming_hit(raw_dmg)
                        } else {
                            (
                                engine_gameplay::advanced_combat::DefenseOutcome::DirectHit,
                                raw_dmg,
                            )
                        };
                        match def_outcome {
                            engine_gameplay::advanced_combat::DefenseOutcome::PerfectDodgeEvaded => {
                                if let Some(sfx) = self.action_rpg.skill_sfx.get("locomotion.dodge") {
                                    self.audio_mixer.play_stereo_buffer(sfx, engine_audio::AudioBus::Sfx, 0.85, 0.85);
                                }
                                let _ = self.niagara.vfx.spawn_system_at_location(
                                    &self.action_rpg.vfx_bindings.dodge_vfx,
                                    self.player_ctrl.position + Vec3::Y * 0.9,
                                    1.1,
                                    "DodgeVfx",
                                    None,
                                );
                                self.action_rpg.spawn_fct(
                                    self.player_ctrl.position + Vec3::Y * 1.9,
                                    "SCHIVATA PERFETTA!",
                                    crate::action_rpg_pie::CombatTextKind::EnergyGain,
                                    1.15,
                                );
                            }
                            engine_gameplay::advanced_combat::DefenseOutcome::PerfectParryCounter => {
                                self.camera.shake_intensity = 0.16;
                                if let Some(sfx) = self.action_rpg.skill_sfx.get("combat.parry") {
                                    self.audio_mixer.play_stereo_buffer(sfx, engine_audio::AudioBus::Sfx, 0.95, 0.95);
                                }
                                let _ = self.niagara.vfx.spawn_system_at_location(
                                    &self.action_rpg.vfx_bindings.parry_vfx,
                                    self.player_ctrl.position + Vec3::Y * 1.15,
                                    1.35,
                                    "ParryVfx",
                                    None,
                                );
                                let fwd = (self.player_ctrl.rotation() * Vec3::Z).normalize_or_zero();
                                let _ = self.zombie_enemies[zi].take_damage(
                                    &self.ctx,
                                    28.0,
                                    fwd,
                                    self.player_ctrl.position,
                                    &mut self.combat_coordinator,
                                );
                                self.action_rpg.spawn_fct(
                                    self.player_ctrl.position + Vec3::Y * 1.95,
                                    "PARRY PERFETTO! (+28)",
                                    crate::action_rpg_pie::CombatTextKind::Critical,
                                    1.25,
                                );
                            }
                            other => {
                                if other == engine_gameplay::advanced_combat::DefenseOutcome::BlockedReduced {
                                    let _ = self.niagara.vfx.spawn_system_at_location(
                                        &self.action_rpg.vfx_bindings.block_vfx,
                                        self.player_ctrl.position + Vec3::Y * 1.05,
                                        1.0,
                                        "BlockShieldVfx",
                                        None,
                                    );
                                }
                                self.camera.shake_intensity = if other == engine_gameplay::advanced_combat::DefenseOutcome::BlockedReduced {
                                    0.08
                                } else {
                                    0.22
                                };
                                let impact = engine_audio::MetaSoundPatch::preset_surface_impact(
                                    engine_core::material::PhysicalSurfaceType::Rock,
                                );
                                let _ = self
                                    .audio_mixer
                                    .play_patch_pitched(&impact, &std::collections::HashMap::new(), 0.85, 0.85, 0.55);
                                self.player_hp = (self.player_hp - dmg).max(0.0);
                                let attacker_pos = self.zombie_enemies[zi].loco.position;
                                let _ = self.action_rpg.protagonist_hit_reaction.apply_hit(
                                    self.player_ctrl.position,
                                    self.player_ctrl.yaw,
                                    &engine_animation::combat_reactions::HitInfo {
                                        origin_world: attacker_pos,
                                        damage: dmg,
                                        posture_damage: dmg * 1.2,
                                        knockback_force: if other == engine_gameplay::advanced_combat::DefenseOutcome::BlockedReduced { 1.2 } else { 4.2 },
                                        is_critical: other == engine_gameplay::advanced_combat::DefenseOutcome::GuardBroken,
                                        is_lethal: self.player_hp <= 0.0,
                                    },
                                );
                                if self.character_debug.ragdoll_reactions_enabled {
                                    let hit_vec = (self.player_ctrl.position - attacker_pos)
                                        .with_y(0.15)
                                        .normalize_or_zero();
                                    if self.player_hp <= 0.0 {
                                        self.character_debug.ragdoll.activate_full_ragdoll(
                                            engine_physics::ragdoll::RagdollNodeId::Spine,
                                            hit_vec * 85.0,
                                            false,
                                            1.0 / 60.0,
                                        );
                                    } else if other != engine_gameplay::advanced_combat::DefenseOutcome::BlockedReduced {
                                        self.character_debug.ragdoll.activate_partial_limb_impact(
                                            engine_physics::ragdoll::RagdollNodeId::RightShoulder,
                                            hit_vec * (dmg * 1.4).clamp(18.0, 60.0),
                                            0.55,
                                            1.0 / 60.0,
                                        );
                                    }
                                }
                                let lbl = match other {
                                    engine_gameplay::advanced_combat::DefenseOutcome::BlockedReduced => format!("-{:.0} PARATO", dmg),
                                    engine_gameplay::advanced_combat::DefenseOutcome::GuardBroken => format!("-{:.0} GUARDIA ROTTA!", dmg),
                                    _ => format!("-{:.0}", dmg),
                                };
                                self.action_rpg.spawn_fct(
                                    self.player_ctrl.position + Vec3::Y * 1.9,
                                    lbl,
                                    if other == engine_gameplay::advanced_combat::DefenseOutcome::BlockedReduced {
                                        crate::action_rpg_pie::CombatTextKind::Blocked
                                    } else {
                                        crate::action_rpg_pie::CombatTextKind::Heavy
                                    },
                                    1.08,
                                );
                                if let Some(bp) = self.blueprints.write().graphs.get_mut("BP_ThirdPersonCharacter") {
                                    bp.execute_event("TakeDamage", dt, &self.ctx);
                                }
                                if self.player_hp <= 0.0 {
                                    if self.action_rpg.enabled {
                                        // Enter real Dying -> Dead lifecycle playing `DeathBackward` (§2.3)!
                                        if self.action_rpg.combat_ctrl.begin_death_if_out_of_health(self.player_hp) {
                                            self.action_rpg.cancel_pending_ability();
                                            self.show_toast("SEI CADUTO! Riproduzione morte — Respawn tra pochi istanti...");
                                        }
                                    } else {
                                        self.player_hp = 100.0;
                                        self.horror_ammo = 12;
                                        #[cfg(feature = "plugin_survival_horror")]
                                        self.remake_inventory.sync_ammo_from_game(12);
                                        self.enter_pie_at_player_start();
                                        self.show_toast("YOU DIED — Respawned at PlayerStart! (HP: 100)");
                                    }
                                }
                            }
                        }
                    }
                }
            } else if !self.pie_active {
                for z in &mut self.zombie_enemies {
                    z.tick_editor_idle(&self.ctx, self.renderer.as_mut(), self.camera.position, dt);
                }
            }

            // Update physics-synced JumpPhaseMachine + Protagonist HitReaction knockback (resolved via PhysicsWorld!)
            if self.action_rpg.enabled {
                let prev_jp = self.action_rpg.jump_phase.phase;
                let jp = self.action_rpg.jump_phase.tick(
                    self.player_ctrl.position.y,
                    self.player_ctrl.velocity_y,
                    self.player_ctrl.grounded,
                    dt,
                );
                if prev_jp != jp {
                    match jp {
                        engine_animation::combat_reactions::JumpPhase::JumpStart => {
                            if let Some(sfx) = self.action_rpg.skill_sfx.get("locomotion.jump") {
                                self.audio_mixer.play_stereo_buffer(
                                    sfx,
                                    engine_audio::AudioBus::Sfx,
                                    0.72,
                                    0.72,
                                );
                            }
                        }
                        engine_animation::combat_reactions::JumpPhase::Landing => {
                            self.camera.shake_intensity = self.camera.shake_intensity.max(0.035);
                            if let Some(sfx) = self.action_rpg.skill_sfx.get("locomotion.land") {
                                self.audio_mixer.play_stereo_buffer(
                                    sfx,
                                    engine_audio::AudioBus::Sfx,
                                    0.75,
                                    0.75,
                                );
                            } else {
                                self.audio_mixer.play_surface_impact(
                                    engine_core::material::PhysicalSurfaceType::Dirt,
                                );
                            }
                            let _ = self.niagara.vfx.spawn_system_at_location(
                                &self.action_rpg.vfx_bindings.landing_vfx,
                                self.player_ctrl.position + Vec3::Y * 0.08,
                                0.85,
                                "JumpLandingDust",
                                None,
                            );
                        }
                        engine_animation::combat_reactions::JumpPhase::HardLanding => {
                            self.camera.shake_intensity = self.camera.shake_intensity.max(0.14);
                            if let Some(sfx) = self.action_rpg.skill_sfx.get("locomotion.land") {
                                self.audio_mixer.play_stereo_buffer(
                                    sfx,
                                    engine_audio::AudioBus::Sfx,
                                    0.98,
                                    0.98,
                                );
                            } else {
                                self.audio_mixer.play_surface_impact(
                                    engine_core::material::PhysicalSurfaceType::Rock,
                                );
                            }
                            let _ = self.niagara.vfx.spawn_system_at_location(
                                &self.action_rpg.vfx_bindings.landing_vfx,
                                self.player_ctrl.position + Vec3::Y * 0.08,
                                1.45,
                                "HardLandingDust",
                                None,
                            );
                        }
                        _ => {}
                    }
                }
            }

            // ─── Authoritative UnifiedAnimGraph + Foot IK + Two-Handed Grip IK + Vehicle IK + Ragdoll (§4–§10) ───
            let (actor_pos, actor_rot) = {
                let w = self.ctx.world.read();
                resolve_player_entity(&w)
                    .map(|e| (e.transform.position, e.transform.rotation))
                    .unwrap_or((self.player_ctrl.position, self.player_ctrl.rotation()))
            };
            let local_vel_3 = actor_rot.inverse() * self.player_ctrl.velocity_xz;
            self.character_debug.anim_graph.locomotion_profile.walk_speed_m_s =
                self.character_debug.profile.walk_speed_m_s.max(0.4);
            self.character_debug.anim_graph.locomotion_profile.run_speed_m_s =
                self.character_debug.profile.run_speed_m_s.max(1.2);
            self.character_debug.anim_graph.locomotion_profile.sprint_speed_m_s =
                self.character_debug.profile.sprint_speed_m_s.max(2.0);
            self.character_debug.anim_graph.use_2d_locomotion_blend = self.use_blendspace
                && !self.horror_weapon_enabled
                && self.action_rpg.active_vehicle_id.is_none();

            let evaluated_root_motion_mode = root_motion_mode_for_motor(
                &self.character_debug.anim_graph,
                self.character_debug.preview_active,
            );
            let use_runtime_parity_loco = self.m50_session.is_some()
                && !self.character_debug.preview_active
                && !self.horror_weapon_enabled
                && !self.horror_intro_cutscene.active
                && self.action_rpg.active_vehicle_id.is_none();

            let (mut poses, rm_delta) = if use_runtime_parity_loco {
                // MARCO-A02-RECOVERY (WS09): Exact 100% parity with engine_runtime MARCO-A01/A02/A02-BIS pipeline!
                let skel = &self.mannequin_skel;
                let rig_scl = self.player_rig_scale.max(0.01);
                let speed = self.mannequin_speed;
                let prof = &self.character_debug.profile;
                let run_threshold = (prof.walk_speed_m_s + prof.run_speed_m_s) * 0.5;
                let sprint_threshold = (prof.run_speed_m_s + prof.sprint_speed_m_s) * 0.5;
                let sprint_held = self.keys_held.contains(&KeyCode::ShiftLeft)
                    || self.keys_held.contains(&KeyCode::ShiftRight);
                let move_f = self.keys_held.contains(&KeyCode::KeyW);
                let move_b = self.keys_held.contains(&KeyCode::KeyS);
                let move_l = self.keys_held.contains(&KeyCode::KeyA);
                let move_r = self.keys_held.contains(&KeyCode::KeyD);
                let fwd_in = (move_f as i32 - move_b as i32) as f32;
                let right_in = (move_r as i32 - move_l as i32) as f32;

                if self.player_ctrl.grounded {
                    self.pie_landing_elapsed_s = (self.pie_landing_elapsed_s + dt).min(10.0);
                } else {
                    self.pie_landing_elapsed_s = 0.0;
                }

                let (attack, dodge_now, weapon_anim_override, blocking_now, dialogue_active, strafe_locked, react_clip) =
                    if let Some(ref sess) = self.m50_session {
                        let atk = sess.attack_animation.as_ref().and_then(|(tag, duration)| {
                            let rem = sess.active_attack_remaining_s;
                            let dur = (*duration).max(0.05);
                            (rem > 0.0 && self.mannequin_clips.contains_key(tag))
                                .then(|| (tag.as_str(), (1.0 - rem / dur).clamp(0.0, 1.0)))
                        });
                        let ddg = (sess.dodge_remaining_s > 0.0
                            && self.mannequin_clips.contains_key(&sess.dodge_clip_tag))
                        .then_some(sess.dodge_clip_tag.as_str());
                        let wov = sess
                            .weapons
                            .get(sess.active_weapon_idx)
                            .and_then(|wsm| wsm.active_override_animation())
                            .filter(|(tag, _)| self.mannequin_clips.contains_key(*tag));
                        let rc: Option<&str> = if self.player_hp <= 0.0 {
                            Some("Death")
                        } else {
                            use engine_animation::combat_reactions::ReactionPhase;
                            use engine_gameplay::unified_combat::LocalizedHitZone;
                            match sess.player_hit_reaction.phase {
                                ReactionPhase::Defeated => Some("Death"),
                                ReactionPhase::KnockdownFall | ReactionPhase::GroundedDown => {
                                    Some("KnockdownFall")
                                }
                                ReactionPhase::GetUpSupine | ReactionPhase::GetUpProne => {
                                    Some("GetUpFloor")
                                }
                                ReactionPhase::Stagger => Some(
                                    if sess.player_last_hit_zone == LocalizedHitZone::Head
                                        && self.mannequin_clips.contains_key("HitHeadHeavy")
                                    {
                                        "HitHeadHeavy"
                                    } else if self.mannequin_clips.contains_key("HitStaggerBack") {
                                        "HitStaggerBack"
                                    } else {
                                        "HitHeadLight"
                                    },
                                ),
                                ReactionPhase::Flinch => Some(
                                    if sess.player_last_hit_zone == LocalizedHitZone::Head
                                        && self.mannequin_clips.contains_key("HitHeadLight")
                                    {
                                        "HitHeadLight"
                                    } else if self.mannequin_clips.contains_key("HitBody") {
                                        "HitBody"
                                    } else {
                                        "HitHeadLight"
                                    },
                                ),
                                ReactionPhase::None => {
                                    if sess.player_flinch_remaining_s > 0.0 {
                                        Some("HitBody")
                                    } else {
                                        None
                                    }
                                }
                            }
                        }
                        .filter(|rc| self.mannequin_clips.contains_key(*rc));
                        (
                            atk,
                            ddg,
                            wov,
                            sess.blocking_active,
                            sess.dialogues.blocks_player_locomotion(),
                            self.player_ctrl.strafe_lock_yaw.is_some()
                                || sess.targeting.hard_locked_target.is_some(),
                            rc,
                        )
                    } else {
                        (None, None, None, false, false, false, None)
                    };

                let flinch = react_clip.is_some() && !dialogue_active;
                let jump_decision = engine_animation::runtime_graph::resolve_jump_landing_state(
                    self.player_ctrl.grounded,
                    self.player_ctrl.velocity_y,
                    self.character_debug.last_landing_impact_speed,
                    self.pie_landing_elapsed_s,
                    speed,
                    &self.mannequin_clips,
                    engine_animation::runtime_graph::JumpLandingProfile::default(),
                );

                let target_state: &str = if self.player_hp <= 0.0
                    && self.mannequin_clips.contains_key("Death")
                {
                    "Death"
                } else if let Some((tag, _)) = attack {
                    tag
                } else if let Some(dtag) = dodge_now {
                    dtag
                } else if let Some((wtag, _)) = weapon_anim_override {
                    wtag
                } else if blocking_now && self.mannequin_clips.contains_key("BlockCenter") {
                    "BlockCenter"
                } else if let Some(rc) =
                    react_clip.filter(|_| self.player_ctrl.grounded && !dialogue_active)
                {
                    rc
                } else if let Some(jd) = jump_decision
                    .filter(|d| self.mannequin_clips.contains_key(d.clip_tag))
                {
                    jd.clip_tag
                } else if !self.player_ctrl.grounded
                    && self.player_ctrl.velocity_y < -2.2
                    && self.mannequin_clips.contains_key("JumpDown")
                {
                    "JumpDown"
                } else if !self.player_ctrl.grounded && self.mannequin_clips.contains_key("Jump") {
                    "Jump"
                } else if dialogue_active && self.mannequin_clips.contains_key("DialogueGesture") {
                    "DialogueGesture"
                } else if self.character_debug.crouched {
                    if speed > 0.20 && self.mannequin_clips.contains_key("CrouchWalk") {
                        "CrouchWalk"
                    } else if self.mannequin_clips.contains_key("CrouchIdle") {
                        "CrouchIdle"
                    } else {
                        "Idle"
                    }
                } else {
                    // Speed hysteresis (WS05) prevents Walk/Run/Sprint/Idle chatter
                    let cur_l = self.mannequin_sm.current_state.to_ascii_lowercase();
                    let was_sprinting = cur_l == "sprint";
                    let was_running = was_sprinting || cur_l.starts_with("run");
                    let was_moving = was_running || cur_l.starts_with("walk");
                    let walk_enter = if was_moving { 0.12 } else { 0.22 };
                    let run_enter = if was_running {
                        (run_threshold - 0.25).max(0.6)
                    } else {
                        run_threshold + 0.15
                    };
                    let sprint_enter = if was_sprinting {
                        (sprint_threshold - 0.30).max(run_threshold + 0.4)
                    } else {
                        sprint_threshold + 0.15
                    };
                    if speed > run_enter {
                        if strafe_locked
                            && right_in < -0.5
                            && self.mannequin_clips.contains_key("RunStrafeL")
                        {
                            "RunStrafeL"
                        } else if strafe_locked
                            && right_in > 0.5
                            && self.mannequin_clips.contains_key("RunStrafeR")
                        {
                            "RunStrafeR"
                        } else if strafe_locked
                            && fwd_in < -0.5
                            && self.mannequin_clips.contains_key("RunBack")
                        {
                            "RunBack"
                        } else if sprint_held
                            && speed > sprint_enter
                            && self.mannequin_clips.contains_key("Sprint")
                        {
                            "Sprint"
                        } else if self.mannequin_clips.contains_key("Run") {
                            "Run"
                        } else {
                            "Walk"
                        }
                    } else if speed > walk_enter {
                        if strafe_locked
                            && right_in < -0.5
                            && self.mannequin_clips.contains_key("WalkStrafeL")
                        {
                            "WalkStrafeL"
                        } else if strafe_locked
                            && right_in > 0.5
                            && self.mannequin_clips.contains_key("WalkStrafeR")
                        {
                            "WalkStrafeR"
                        } else if strafe_locked
                            && fwd_in < -0.5
                            && self.mannequin_clips.contains_key("WalkBack")
                        {
                            "WalkBack"
                        } else {
                            "Walk"
                        }
                    } else if self.m50_session.as_ref().is_some_and(|s| {
                        s.npcs.active_npcs.values().any(|n| {
                            n.alive
                                && matches!(
                                    n.def.role,
                                    engine_gameplay::dragon_npc::NpcRole::Hostile
                                        | engine_gameplay::dragon_npc::NpcRole::Boss
                                )
                                && n.position.distance(actor_pos) <= 8.5
                        })
                    }) && self.mannequin_clips.contains_key("CombatIdle")
                    {
                        "CombatIdle"
                    } else {
                        "Idle"
                    }
                };

                let target_owned = target_state.to_string();
                self.mannequin_sm
                    .state_clips
                    .entry(target_owned.clone())
                    .or_insert_with(|| target_owned.clone());
                let xfade = if attack.is_some() {
                    0.10
                } else if react_clip.is_some() {
                    0.06
                } else if let Some(jd) = jump_decision {
                    jd.blend_duration_s
                } else {
                    0.16
                };
                self.mannequin_sm.transition_to_phase_matched(
                    &target_owned,
                    xfade,
                    &self.mannequin_clips,
                    self.pie_prev_player_pose.as_deref(),
                );

                let mut pose = Vec::with_capacity(skel.bones.len());
                if let Some(clip) = self
                    .mannequin_clips
                    .get(&self.mannequin_sm.current_state)
                    .or_else(|| self.mannequin_clips.values().next())
                {
                    let sl = self.mannequin_sm.current_state.to_ascii_lowercase();
                    let is_loco = sl.contains("walk")
                        || sl.contains("run")
                        || sl.contains("sprint")
                        || sl.contains("strafe");
                    let (loco_rate, computed_stride_scale, nat_speed) = if is_loco {
                        let nat = *self
                            .pie_stride_speeds
                            .entry(self.mannequin_sm.current_state.clone())
                            .or_insert_with(|| {
                                engine_animation::root_motion::compute_clip_natural_stride_speed(
                                    skel, clip, rig_scl,
                                )
                                .unwrap_or(if sl.contains("sprint") {
                                    6.40
                                } else if sl.contains("run") {
                                    4.35
                                } else {
                                    1.52
                                })
                            });
                        let (r, s) = engine_animation::procedural_ik::compute_stride_and_play_rate(
                            speed,
                            nat,
                            engine_animation::procedural_ik::StrideWarpConfig::default(),
                        );
                        (r, s, nat)
                    } else {
                        (1.0, 1.0, 0.0)
                    };
                    self.mannequin_sm.current_time += dt * loco_rate;
                    if let Some((tag, progress)) = attack {
                        let [start, end] = self
                            .pie_attack_segments_s
                            .get(tag)
                            .copied()
                            .filter(|[a, b]| *a >= 0.0 && *a < *b && *b <= clip.duration)
                            .unwrap_or([0.06 * clip.duration, 0.88 * clip.duration]);
                        self.mannequin_sm.current_time = start + (end - start) * progress;
                    } else if let Some((_, prog)) = weapon_anim_override {
                        if prog >= 0.0 {
                            self.mannequin_sm.current_time = prog * clip.duration;
                        }
                    }
                    let sample_t = if clip.looping && clip.duration > 0.0 {
                        self.mannequin_sm.current_time % clip.duration
                    } else {
                        self.mannequin_sm.current_time.min(clip.duration.max(0.0))
                    };
                    clip.sample_pose_cyclic_into(sample_t, skel, &mut pose, 0.08);
                    let outgoing = self
                        .mannequin_sm
                        .blend_from_state
                        .as_ref()
                        .and_then(|s| self.mannequin_clips.get(s));
                    let _ = engine_animation::root_motion::blend_locomotion_pose(
                        skel,
                        &mut pose,
                        &mut self.mannequin_sm,
                        outgoing,
                        self.pie_prev_player_pose.as_deref(),
                        !self.player_ctrl.grounded || jump_decision.is_some(),
                        dt,
                    );
                    self.pie_prev_player_pose = Some(pose.clone());
                    engine_animation::player_skin::preserve_limb_lengths(skel, &mut pose);

                    // Stride Warping + Orientation / Directional Turn Warping (A01/A02)
                    let mut yaw_delta_frame = self.player_ctrl.yaw - self.pie_prev_player_yaw;
                    while yaw_delta_frame > std::f32::consts::PI {
                        yaw_delta_frame -= std::f32::consts::TAU;
                    }
                    while yaw_delta_frame < -std::f32::consts::PI {
                        yaw_delta_frame += std::f32::consts::TAU;
                    }
                    self.pie_prev_player_yaw = self.player_ctrl.yaw;
                    if self.player_ctrl.grounded && attack.is_none() && is_loco {
                        let local_travel = (actor_rot.inverse() * self.player_ctrl.velocity_xz)
                            .try_normalize()
                            .unwrap_or(Vec3::Z);
                        engine_animation::procedural_ik::apply_stride_warping_directional(
                            skel,
                            &mut pose,
                            computed_stride_scale,
                            local_travel,
                        );
                        if strafe_locked {
                            let diag_yaw = match (move_f, move_b, move_l, move_r) {
                                (true, false, true, false) => 0.35_f32,
                                (true, false, false, true) => -0.35_f32,
                                (false, true, true, false) => -0.30_f32,
                                (false, true, false, true) => 0.30_f32,
                                _ => 0.0_f32,
                            };
                            if diag_yaw.abs() > 0.01 {
                                engine_animation::procedural_ik::apply_orientation_warping(
                                    skel, &mut pose, diag_yaw,
                                );
                            }
                        } else if yaw_delta_frame.abs() > 0.015 {
                            let lead_yaw = (yaw_delta_frame * 2.5).clamp(-0.55, 0.55);
                            engine_animation::procedural_ik::apply_directional_turn_warping(
                                skel,
                                &mut pose,
                                lead_yaw,
                                engine_animation::procedural_ik::DirectionalTurnWarpConfig::default(),
                            );
                        }
                    }

                    // A01/A02/A02-BIS Ground-Adaptive Foot IK with detect_stance_contacts
                    if self.character_debug.foot_ik_enabled
                        && !self.character_debug.foot_ik.legs.is_empty()
                    {
                        let suppress_ik = !self.player_ctrl.grounded
                            || attack.is_some()
                            || dodge_now.is_some()
                            || flinch
                            || sl.contains("kick")
                            || sl.contains("jump")
                            || sl.contains("dodge")
                            || sl.contains("hit")
                            || sl.contains("knockdown")
                            || sl.contains("death")
                            || sl.contains("getup");
                        let has_col = self.physics.metrics().total_colliders > 0;
                        let target_ik_w = if !suppress_ik { 0.92 } else { 0.0 };
                        if self.player_ctrl.grounded && jump_decision.is_some() {
                            self.pie_smoothed_foot_ik_weight = target_ik_w;
                        } else {
                            self.pie_smoothed_foot_ik_weight +=
                                (target_ik_w - self.pie_smoothed_foot_ik_weight)
                                    * (dt * 10.0).clamp(0.0, 1.0);
                        }
                        if !suppress_ik && self.pie_smoothed_foot_ik_weight > 0.01 {
                            let actor_world = glam::Mat4::from_scale_rotation_translation(
                                Vec3::splat(rig_scl),
                                actor_rot,
                                actor_pos,
                            );
                            let wm = engine_animation::procedural_ik::compute_world_bone_matrices(
                                skel,
                                &pose,
                                actor_world,
                            );
                            let exclude_eid =
                                resolve_player_entity(&self.ctx.world.read()).map(|e| e.id);
                            let mut ground_samples =
                                Vec::with_capacity(self.character_debug.foot_ik.legs.len());
                            for (li, leg) in self.character_debug.foot_ik.legs.iter().enumerate() {
                                let f_world = wm[leg.chain.end_idx].transform_point3(Vec3::ZERO);
                                let [qx, qz] =
                                    self.character_debug.foot_ik.ground_query_xz(li, f_world);
                                let ray_orig = Vec3::new(qx, actor_pos.y + 0.85, qz);
                                let (gy, gn) = if has_col {
                                    self.physics
                                        .probe_ground_surface(ray_orig, 0.06, 1.45, exclude_eid)
                                        .filter(|h| {
                                            h.normal.y >= 0.6
                                                && (h.point.y - actor_pos.y).abs() <= 0.32
                                        })
                                        .map(|h| (h.point.y, h.normal))
                                        .unwrap_or((actor_pos.y, Vec3::Y))
                                } else {
                                    (actor_pos.y, Vec3::Y)
                                };
                                ground_samples.push((gy, gn));
                            }
                            let travel_delta = Vec3::new(
                                self.player_ctrl.velocity_xz.x * dt,
                                0.0,
                                self.player_ctrl.velocity_xz.z * dt,
                            );
                            let contacts = self.character_debug.foot_ik.detect_stance_contacts(
                                skel,
                                &pose,
                                actor_pos,
                                actor_rot,
                                rig_scl,
                                speed,
                                travel_delta,
                                &ground_samples,
                            );
                            let fik_w = self.pie_smoothed_foot_ik_weight;
                            self.character_debug.foot_ik.solve_onto_poses(
                                skel,
                                &mut pose,
                                actor_pos,
                                actor_rot,
                                rig_scl,
                                true,
                                &contacts,
                                fik_w,
                                dt,
                            );
                        } else {
                            self.character_debug.foot_ik.solve_onto_poses(
                                skel, &mut pose, actor_pos, actor_rot, rig_scl, false, &[], 0.0,
                                dt,
                            );
                        }
                    }

                    // WS11: Live telemetry snapshot in Character Debug panel
                    let dbg = &mut self.character_debug.anim_graph.debug;
                    dbg.active_state = self.mannequin_sm.current_state.clone();
                    dbg.blend_from_state = self.mannequin_sm.blend_from_state.clone();
                    dbg.state_time_s = sample_t;
                    dbg.blend_weights.clear();
                    dbg.blend_weights.push((
                        format!(
                            "{} ({:.2}x, stride {:.2}, spd {:.2}/{:.2}m/s, ikW {:.2})",
                            clip.name, loco_rate, computed_stride_scale, speed, nat_speed, self.pie_smoothed_foot_ik_weight
                        ),
                        1.0,
                    ));
                } else {
                    pose = skel.bones.iter().map(|b| b.local_bind_pose).collect();
                }
                (pose, engine_animation::root_motion::RootMotionDelta::default())
            } else if self.character_debug.preview_active {
                if let Some(pclip) = self
                    .mannequin_clips
                    .get(&self.character_debug.preview_clip_name)
                {
                    if self.character_debug.preview_speed > 0.0 {
                        self.character_debug.preview_time_s = (self.character_debug.preview_time_s
                            + dt * self.character_debug.preview_speed)
                            % pclip.duration.max(0.05);
                    }
                    let mut p = Vec::with_capacity(self.mannequin_skel.bones.len());
                    pclip.sample_pose_into(
                        self.character_debug.preview_time_s,
                        &self.mannequin_skel,
                        &mut p,
                    );
                    (p, engine_animation::root_motion::RootMotionDelta::default())
                } else {
                    self.character_debug.anim_graph.evaluate(
                        &mut self.mannequin_sm,
                        &self.mannequin_skel,
                        &self.mannequin_clips,
                        [local_vel_3.x, local_vel_3.z],
                        self.player_ctrl.grounded,
                        self.player_rig_scale,
                        actor_rot,
                        engine_animation::lod_scheduler::AnimLodTier::Lod0Full60Hz,
                        dt,
                        Some(&self.ctx),
                    )
                }
            } else {
                let eval_dt = if self.horror_intro_cutscene.active {
                    0.0
                } else {
                    dt
                };
                self.character_debug.anim_graph.evaluate(
                    &mut self.mannequin_sm,
                    &self.mannequin_skel,
                    &self.mannequin_clips,
                    [local_vel_3.x, local_vel_3.z],
                    self.player_ctrl.grounded,
                    self.player_rig_scale,
                    actor_rot,
                    engine_animation::lod_scheduler::AnimLodTier::Lod0Full60Hz,
                    eval_dt,
                    Some(&self.ctx),
                )
            };
            self.character_debug.last_root_motion_delta = rm_delta.world_translation;

            // M50 UnifiedGameplaySession combat, dodge, block, weapon & hit-reaction animation overlay in PIE
            // (mirrors `engine_runtime/src/main.rs` so MetallariVsTruzzi attacks/dodges/blocks animate identically in Editor!)
            let mut m50_active_anim_state: Option<String> = None;
            let mut m50_suppresses_foot_ik = false;
            if !use_runtime_parity_loco {
            if let Some(ref session) = self.m50_session {
                let m50_attack = session.attack_animation.as_ref().and_then(|(tag, duration)| {
                    let remaining = session.active_attack_remaining_s;
                    let dur = (*duration).max(0.05);
                    (remaining > 0.0 && self.mannequin_clips.contains_key(tag))
                        .then(|| (tag.as_str(), (1.0 - remaining / dur).clamp(0.0, 0.999)))
                });
                let m50_dodge = (session.dodge_remaining_s > 0.0
                    && self.mannequin_clips.contains_key(&session.dodge_clip_tag))
                .then(|| {
                    let dur = self
                        .mannequin_clips
                        .get(&session.dodge_clip_tag)
                        .map(|c| c.duration.max(0.25))
                        .unwrap_or(0.45);
                    (
                        session.dodge_clip_tag.as_str(),
                        (1.0 - session.dodge_remaining_s / dur).clamp(0.0, 0.999),
                    )
                });
                let m50_weapon_override = session
                    .weapons
                    .get(session.active_weapon_idx)
                    .and_then(|wsm| wsm.active_override_animation())
                    .filter(|(tag, _)| self.mannequin_clips.contains_key(*tag));
                let m50_react: Option<&str> = if self.player_hp <= 0.0 {
                    Some("Death")
                } else {
                    use engine_animation::combat_reactions::ReactionPhase;
                    use engine_gameplay::unified_combat::LocalizedHitZone;
                    match session.player_hit_reaction.phase {
                        ReactionPhase::Defeated => Some("Death"),
                        ReactionPhase::KnockdownFall | ReactionPhase::GroundedDown => {
                            Some("KnockdownFall")
                        }
                        ReactionPhase::GetUpSupine | ReactionPhase::GetUpProne => {
                            Some("GetUpFloor")
                        }
                        ReactionPhase::Stagger => Some(
                            if session.player_last_hit_zone == LocalizedHitZone::Head
                                && self.mannequin_clips.contains_key("HitHeadHeavy")
                            {
                                "HitHeadHeavy"
                            } else if self.mannequin_clips.contains_key("HitStaggerBack") {
                                "HitStaggerBack"
                            } else {
                                "HitHeadLight"
                            },
                        ),
                        ReactionPhase::Flinch => Some(
                            if session.player_last_hit_zone == LocalizedHitZone::Head
                                && self.mannequin_clips.contains_key("HitHeadLight")
                            {
                                "HitHeadLight"
                            } else if self.mannequin_clips.contains_key("HitBody") {
                                "HitBody"
                            } else {
                                "HitHeadLight"
                            },
                        ),
                        ReactionPhase::None => {
                            if session.player_flinch_remaining_s > 0.0 {
                                Some("HitBody")
                            } else {
                                None
                            }
                        }
                    }
                }
                .filter(|rc| self.mannequin_clips.contains_key(*rc));

                let chosen_action: Option<(&str, f32, bool)> = if let Some((tag, prog)) = m50_attack
                {
                    let tl = tag.to_ascii_lowercase();
                    let full_body = self.mannequin_speed <= 0.65
                        || tl.contains("kick")
                        || tl.contains("heavy")
                        || tl.contains("smash")
                        || tl.contains("spin")
                        || tl.contains("takedown")
                        || tl.contains("mutant");
                    Some((tag, prog, full_body))
                } else if let Some((tag, prog)) = m50_dodge {
                    Some((tag, prog, true))
                } else if let Some((tag, prog)) = m50_weapon_override {
                    Some((tag, prog, false))
                } else if session.blocking_active && self.mannequin_clips.contains_key("BlockCenter")
                {
                    let t_norm = (self.mannequin_sm.current_time
                        / self.mannequin_clips["BlockCenter"].duration.max(0.1))
                    .fract();
                    Some(("BlockCenter", t_norm, false))
                } else if let Some(rc) = m50_react {
                    let dur = self.mannequin_clips[rc].duration.max(0.2);
                    let t_norm = (self.mannequin_sm.current_time / dur).fract();
                    Some((rc, t_norm, true))
                } else {
                    None
                };

                if let Some((clip_tag, t_norm, full_body)) = chosen_action {
                    if let Some(mc) = self.mannequin_clips.get(clip_tag) {
                        let ov = sample_clip_normalized(Some(mc), t_norm, &self.mannequin_skel);
                        let mask = if full_body {
                            &self.mannequin_full_body_mask
                        } else {
                            &self.mannequin_upper_body_mask
                        };
                        let env = if clip_tag == "BlockCenter" {
                            0.92
                        } else {
                            let fade_in = (t_norm / 0.10).clamp(0.0, 1.0);
                            let fade_out = ((1.0 - t_norm) / 0.14).clamp(0.0, 1.0);
                            0.96 * fade_in.min(fade_out).max(0.25)
                        };
                        poses = blend_layered_pose(&poses, &ov, mask, env);
                        m50_active_anim_state = Some(clip_tag.to_string());
                        m50_suppresses_foot_ik = full_body;
                    }
                }
            }
            }

            if let Some(session) = self.m50_session.as_mut() {
                let strike_state = m50_active_anim_state
                    .as_deref()
                    .unwrap_or(self.mannequin_sm.current_state.as_str());
                session.update_rendered_strike_from_pose(
                    &self.mannequin_skel,
                    &poses,
                    self.player_ctrl.position,
                    actor_rot,
                    self.player_rig_scale,
                    strike_state,
                );
            }
            self.character_debug.pending_root_motion_mode = evaluated_root_motion_mode;
            self.character_debug.pending_root_motion_delta =
                if evaluated_root_motion_mode == RootMotionMode::InPlace {
                    engine_animation::root_motion::RootMotionDelta::default()
                } else {
                    rm_delta
                };

            let is_dead_or_dying = self.action_rpg.enabled
                && self.action_rpg.combat_ctrl.life_state.is_dead_or_dying();
            let in_vehicle = self.action_rpg.enabled && self.action_rpg.active_vehicle_id.is_some();
            let gameplay_pose_locked = is_dead_or_dying || in_vehicle;

            // Check if currently carrying a Two-Handed weapon (e.g. Explorer Electric Guitar / Heavy Bat)
            let equipped_socket_spec = self
                .action_rpg
                .equipped_item_def_id
                .as_ref()
                .and_then(|id| self.action_rpg.item_defs.get(id))
                .and_then(|d| d.socket_attachment.clone());
            let holding_two_handed_drawn = self.action_rpg.enabled
                && !gameplay_pose_locked
                && self.action_rpg.combat_ctrl.weapon_drawn_in_hand
                && self.action_rpg.combat_ctrl.weapon_in_inventory.is_some()
                && equipped_socket_spec.as_ref().is_some_and(|s| {
                    s.grip_mode == engine_gameplay::equipment_attach::EquipmentGripMode::TwoHanded
                });

            if let Some(layer_clip) = self
                .upper_body_layer
                .as_deref()
                .filter(|_| !gameplay_pose_locked)
            {
                let ov = sample_clip_normalized(
                    self.mannequin_clips.get(layer_clip),
                    self.mannequin_sm.current_time * 1.4,
                    &self.mannequin_skel,
                );
                poses = blend_layered_pose(
                    &poses,
                    &ov,
                    &self.mannequin_upper_body_mask,
                    self.upper_body_weight,
                );
            } else if self.action_rpg.enabled
                && !gameplay_pose_locked
                && self.action_rpg.cinematic.active
            {
                let cin_clip_name = match self.action_rpg.cinematic.ability_slot {
                    1 => "UppercutRight",
                    2 => "GuitarSlashRight",
                    3 => "GuitarOverheadSlam",
                    _ => self.action_rpg.cinematic_pose_clip.as_str(),
                };
                let clip_ref = self.mannequin_clips.get(cin_clip_name).or_else(|| {
                    self.mannequin_clips
                        .get(&self.action_rpg.cinematic_pose_clip)
                });
                if let Some(gc) = clip_ref {
                    let dur = self.action_rpg.cinematic.total_duration_s.max(0.45);
                    let elapsed = (dur - self.action_rpg.cinematic.remaining_s).clamp(0.0, dur);
                    let t_norm = (elapsed / dur).clamp(0.0, 0.999);
                    let env =
                        (t_norm / 0.14).clamp(0.0, 1.0) * ((1.0 - t_norm) / 0.18).clamp(0.0, 1.0);
                    let ov = sample_clip_normalized(Some(gc), t_norm, &self.mannequin_skel);
                    let mask = if self.mannequin_speed > 0.8 {
                        &self.mannequin_upper_body_mask
                    } else {
                        &self.mannequin_full_body_mask
                    };
                    poses = blend_layered_pose(&poses, &ov, mask, 0.92 * env);
                }
            } else if self.action_rpg.enabled
                && !gameplay_pose_locked
                && (self.action_rpg.combat_ctrl.active_node_id.is_some()
                    || self.action_rpg.melee.is_swinging())
            {
                let attack = if self.action_rpg.combat_ctrl.active_node_id.is_some() {
                    let graph = if self.action_rpg.combat_ctrl.weapon_drawn_in_hand
                        && self.action_rpg.combat_ctrl.weapon_in_inventory.is_some()
                    {
                        &self.action_rpg.weapon_combo
                    } else {
                        &self.action_rpg.unarmed_combo
                    };
                    self.action_rpg
                        .combat_ctrl
                        .active_attack_node(graph)
                        .map(|node| {
                            (
                                node.animation_clip.as_str(),
                                (self.action_rpg.combat_ctrl.node_elapsed_s
                                    / node.total_duration_s.max(0.1))
                                .clamp(0.0, 0.999_999),
                                0.94,
                                node.socket_bone.to_ascii_lowercase().contains("foot"),
                            )
                        })
                } else {
                    Some((
                        "MeleeHorizontal",
                        (self.action_rpg.melee.elapsed_s
                            / self.action_rpg.melee.duration_s.max(0.1))
                        .clamp(0.0, 0.999_999),
                        0.90,
                        false,
                    ))
                };
                if let Some((mc, t_norm, base_weight, uses_legs)) =
                    attack.and_then(|(clip, t, w, legs)| {
                        self.mannequin_clips
                            .get(clip)
                            .map(|clip| (clip, t, w, legs))
                    })
                {
                    // Smooth blend-in (first 15%) and blend-out (last 22%) eliminates harsh 1-frame snapping!
                    let env =
                        (t_norm / 0.15).clamp(0.0, 1.0) * ((1.0 - t_norm) / 0.22).clamp(0.0, 1.0);
                    let weight = base_weight * env;
                    let ov = sample_clip_normalized(Some(mc), t_norm, &self.mannequin_skel);
                    let mask = if self.mannequin_speed > 0.65 && !uses_legs {
                        &self.mannequin_upper_body_mask
                    } else {
                        &self.mannequin_full_body_mask
                    };
                    poses = blend_layered_pose(&poses, &ov, mask, weight);
                }
            } else if holding_two_handed_drawn {
                // Blend natural two-handed instrument/weapon carry posture on upper body before Off-Hand IK!
                if let Some(gclip) = self.mannequin_clips.get("GuitarCarryIdle") {
                    let t_norm = (self.mannequin_sm.current_time / gclip.duration.max(0.1)).fract();
                    let ov = sample_clip_normalized(Some(gclip), t_norm, &self.mannequin_skel);
                    let carry_w = if self.mannequin_speed > 4.5 {
                        0.55
                    } else {
                        0.78
                    };
                    poses =
                        blend_layered_pose(&poses, &ov, &self.mannequin_upper_body_mask, carry_w);
                }
            }

            self.character_debug.left_hand_ik_target = None;
            self.character_debug.right_hand_ik_target = None;
            self.character_debug.primary_socket_pose = None;
            self.character_debug.held_collider_world = None;

            // Contextual Vehicle Seated Pose + Steering Wheel Hand IK + Pedal Foot IK (§8)
            if in_vehicle {
                let steer = self
                    .action_rpg
                    .active_vehicle_state
                    .steer_angle
                    .clamp(-0.65, 0.65);
                let seat_w = self
                    .character_debug
                    .last_vehicle_pose_targets
                    .map(|vt| vt.seated_blend_01)
                    .unwrap_or(1.0);
                let hide_head_cockpit = self
                    .action_rpg
                    .active_vehicle_camera()
                    .is_some_and(|camera| camera.interior_view);
                for (bi, &role) in self.mannequin_bone_roles.iter().enumerate() {
                    let Some(p) = poses.get_mut(bi) else { continue };
                    match role {
                        BoneRole::Hips => p.translation.y *= 1.0 - 0.28 * seat_w,
                        BoneRole::LeftUpLeg | BoneRole::RightUpLeg => {
                            p.rotation = p.rotation.slerp(
                                (p.rotation * Quat::from_rotation_x(-1.35)).normalize(),
                                seat_w,
                            );
                        }
                        BoneRole::LeftLeg | BoneRole::RightLeg => {
                            p.rotation = p.rotation.slerp(
                                (p.rotation * Quat::from_rotation_x(1.32)).normalize(),
                                seat_w,
                            );
                        }
                        BoneRole::LeftArm => {
                            let r = (p.rotation
                                * Quat::from_euler(
                                    glam::EulerRot::XYZ,
                                    -0.82 + steer * 0.30,
                                    0.22,
                                    -0.15,
                                ))
                            .normalize();
                            p.rotation = p.rotation.slerp(r, seat_w);
                        }
                        BoneRole::RightArm => {
                            let r = (p.rotation
                                * Quat::from_euler(
                                    glam::EulerRot::XYZ,
                                    -0.82 - steer * 0.30,
                                    -0.22,
                                    0.15,
                                ))
                            .normalize();
                            p.rotation = p.rotation.slerp(r, seat_w);
                        }
                        BoneRole::Head | BoneRole::Neck if hide_head_cockpit => {
                            p.scale = Vec3::ZERO;
                        }
                        _ => {}
                    }
                }
                if let Some(vt) = self.character_debug.last_vehicle_pose_targets {
                    if self.character_debug.hand_ik_enabled {
                        if let Some((lh_pos, lh_rot, lh_w)) = vt.left_hand_ik {
                            let _ = engine_animation::procedural_ik::apply_hand_ik(
                                &self.mannequin_skel,
                                &mut poses,
                                actor_pos,
                                actor_rot,
                                self.player_rig_scale,
                                true,
                                lh_pos,
                                Some(lh_rot),
                                Vec3::new(-0.34, -0.22, -0.20),
                                lh_w,
                            );
                            self.character_debug.left_hand_ik_target = Some(lh_pos);
                        }
                        if let Some((rh_pos, rh_rot, rh_w)) = vt.right_hand_ik {
                            let _ = engine_animation::procedural_ik::apply_hand_ik(
                                &self.mannequin_skel,
                                &mut poses,
                                actor_pos,
                                actor_rot,
                                self.player_rig_scale,
                                false,
                                rh_pos,
                                Some(rh_rot),
                                Vec3::new(0.34, -0.22, -0.20),
                                rh_w,
                            );
                            self.character_debug.right_hand_ik_target = Some(rh_pos);
                        }
                    }
                    if let Some((lf_p, _)) = vt.left_foot_ik {
                        self.character_debug.left_foot_target = Some((lf_p, true));
                    }
                    if let Some((rf_p, _)) = vt.right_foot_ik {
                        self.character_debug.right_foot_target = Some((rf_p, true));
                    }
                }
            } else if !gameplay_pose_locked
                && !self.horror_weapon_enabled
                && self.player_ctrl.grounded
                && (self.character_debug.crouched || self.character_debug.slide_timer_s > 0.0)
            {
                // Procedural crouch / power-slide pose ([C])
                let slide_lean = if self.character_debug.slide_timer_s > 0.0 {
                    -0.14
                } else {
                    0.08
                };
                for (bi, &role) in self.mannequin_bone_roles.iter().enumerate() {
                    let Some(p) = poses.get_mut(bi) else { continue };
                    match role {
                        BoneRole::Hips => p.translation.y *= 0.76,
                        BoneRole::LeftUpLeg | BoneRole::RightUpLeg => {
                            p.rotation = (p.rotation * Quat::from_rotation_x(-0.65)).normalize();
                        }
                        BoneRole::LeftLeg | BoneRole::RightLeg => {
                            p.rotation = (p.rotation * Quat::from_rotation_x(1.12)).normalize();
                        }
                        BoneRole::Spine => {
                            p.rotation =
                                (p.rotation * Quat::from_rotation_x(slide_lean)).normalize();
                        }
                        _ => {}
                    }
                }
            }

            // Ground-Adaptive Foot IK + Pelvis Lowering + Slope Ankle Alignment + Stance Anti-Slide Lock (§5)
            // Disabled in Survival Horror (`horror_weapon_enabled`) where Remy uses handcrafted REmake clips +
            // damped sole alignment so 2-bone Foot IK never twists Mixamo's legs/hips on indoor furniture!
            if !use_runtime_parity_loco
                && self.character_debug.foot_ik_enabled
                && !self.horror_weapon_enabled
                && !gameplay_pose_locked
                && !self.character_debug.preview_active
                && !self.character_debug.foot_ik.legs.is_empty()
            {
                let actor_world = glam::Mat4::from_scale_rotation_translation(
                    Vec3::splat(self.player_rig_scale),
                    actor_rot,
                    actor_pos,
                );
                let pre_foot_mats = engine_animation::procedural_ik::compute_world_bone_matrices(
                    &self.mannequin_skel,
                    &poses,
                    actor_world,
                );
                let has_colliders = self.physics.metrics().total_colliders > 0;
                let foot_ik_exclude = resolve_player_entity(&self.ctx.world.read()).map(|e| e.id);
                let mut contacts = Vec::with_capacity(self.character_debug.foot_ik.legs.len());
                for leg in &self.character_debug.foot_ik.legs {
                    let foot_w = pre_foot_mats[leg.chain.end_idx].transform_point3(Vec3::ZERO);
                    let probe_origin = Vec3::new(foot_w.x, actor_pos.y + 0.65, foot_w.z);
                    let (gy, gn) = if has_colliders {
                        self.physics
                            .probe_ground_surface(probe_origin, 0.06, 1.25, foot_ik_exclude)
                            .map(|hit| (hit.point.y, hit.normal))
                            .unwrap_or((actor_pos.y, self.character_debug.last_ground_normal))
                    } else {
                        (actor_pos.y, Vec3::Y)
                    };
                    // Only lock world XZ when nearly stationary so moving feet never lag & snap behind!
                    let stance = self.player_ctrl.grounded && self.mannequin_speed < 0.25;
                    contacts.push(engine_animation::procedural_ik::FootGroundContact {
                        ground_y: gy,
                        ground_normal: gn,
                        stance_phase: stance,
                    });
                }
                let foot_ik_w = if self.player_ctrl.grounded
                    && self.action_rpg.combat_ctrl.active_node_id.is_none()
                    && !self.action_rpg.cinematic.active
                    && !m50_suppresses_foot_ik
                {
                    if self.mannequin_speed < 0.35 {
                        0.85
                    } else {
                        0.45
                    }
                } else {
                    0.0
                };
                self.character_debug.foot_ik.solve_onto_poses(
                    &self.mannequin_skel,
                    &mut poses,
                    actor_pos,
                    actor_rot,
                    self.player_rig_scale,
                    self.player_ctrl.grounded,
                    &contacts,
                    foot_ik_w,
                    dt,
                );
            }

            // Directional Hit Recoil & Articulated Ragdoll / Pose-Matched Get-Up (§7)
            if !in_vehicle {
                if let Some(ref sess) = self.m50_session {
                    if sess.player_hit_reaction.spring_pitch_rad.abs()
                        + sess.player_hit_reaction.spring_roll_rad.abs()
                        > 0.004
                    {
                        let mut recoil_bones = Vec::new();
                        for (bi, &role) in self.mannequin_bone_roles.iter().enumerate() {
                            match role {
                                BoneRole::Spine => recoil_bones.push((bi, 0.35_f32)),
                                BoneRole::Neck | BoneRole::Head => recoil_bones.push((bi, 0.45_f32)),
                                _ => {}
                            }
                        }
                        sess.player_hit_reaction.apply_actor_space_recoil(
                            &self.mannequin_skel,
                            &mut poses,
                            &recoil_bones,
                        );
                    }
                } else if self.action_rpg.enabled {
                    let recoil_q = self.action_rpg.protagonist_hit_reaction.spine_recoil_quat();
                    if recoil_q.angle_between(Quat::IDENTITY) > 0.002 {
                        let spine_q = Quat::IDENTITY.slerp(recoil_q, 0.35);
                        let head_q = Quat::IDENTITY.slerp(recoil_q, 0.45);
                        for (bi, &role) in self.mannequin_bone_roles.iter().enumerate() {
                            let q = match role {
                                BoneRole::Spine => Some(spine_q),
                                BoneRole::Neck | BoneRole::Head => Some(head_q),
                                _ => None,
                            };
                            if let Some(rot_delta) = q {
                                if let Some(p) = poses.get_mut(bi) {
                                    p.rotation = (p.rotation * rot_delta).normalize();
                                }
                            }
                        }
                    }
                }
            }
            if self.character_debug.ragdoll.state != engine_physics::ragdoll::RagdollState::Inactive
            {
                let prev_rag_state = self.character_debug.ragdoll.state;
                let anim_targets =
                    crate::character_debug::CharacterDebugState::extract_ragdoll_targets_from_pose(
                        &self.mannequin_skel,
                        &poses,
                        actor_pos,
                        actor_rot,
                        self.player_rig_scale,
                    );
                let sim_nodes = self.character_debug.ragdoll.step(
                    &anim_targets,
                    actor_pos.y,
                    Some(&mut self.physics),
                    None,
                    dt,
                );
                if self.character_debug.ragdoll.state
                    == engine_physics::ragdoll::RagdollState::FullRagdoll
                {
                    // The articulated pelvis owns the root during full ragdoll; keep the motor's
                    // suspended capsule state aligned for the get-up handoff.
                    self.character_debug.motor.position =
                        sim_nodes[engine_physics::ragdoll::RagdollNodeId::Pelvis as usize];
                    self.player_ctrl.position = self.character_debug.motor.position;
                }
                // Trigger pose-matched GetUpSupine / GetUpProne clip when ragdoll begins auto-recovery!
                if prev_rag_state == engine_physics::ragdoll::RagdollState::FullRagdoll {
                    match self.character_debug.ragdoll.state {
                        engine_physics::ragdoll::RagdollState::RecoveringSupine => {
                            self.player_ctrl.position =
                                self.character_debug.ragdoll.recovery_root_pos;
                            self.player_ctrl.yaw = self.character_debug.ragdoll.recovery_root_yaw;
                            self.character_debug.motor.position = self.player_ctrl.position;
                            self.character_debug.motor.yaw_rad = self.player_ctrl.yaw;
                            self.character_debug.motor.velocity = Vec3::ZERO;
                            self.mannequin_sm.transition_to("GetUpSupine", 0.12, 0.0);
                        }
                        engine_physics::ragdoll::RagdollState::RecoveringProne => {
                            self.player_ctrl.position =
                                self.character_debug.ragdoll.recovery_root_pos;
                            self.player_ctrl.yaw = self.character_debug.ragdoll.recovery_root_yaw;
                            self.character_debug.motor.position = self.player_ctrl.position;
                            self.character_debug.motor.yaw_rad = self.player_ctrl.yaw;
                            self.character_debug.motor.velocity = Vec3::ZERO;
                            self.mannequin_sm.transition_to("GetUpProne", 0.12, 0.0);
                        }
                        _ => {}
                    }
                }
                let blend = self.character_debug.ragdoll.global_blend;
                if blend > 0.02 {
                    if self.character_debug.hand_ik_enabled {
                        let _ = engine_animation::procedural_ik::apply_hand_ik(
                            &self.mannequin_skel,
                            &mut poses,
                            actor_pos,
                            actor_rot,
                            self.player_rig_scale,
                            true,
                            sim_nodes[engine_physics::ragdoll::RagdollNodeId::LeftHand as usize],
                            None,
                            Vec3::new(-0.35, -0.15, -0.25),
                            blend * 0.85,
                        );
                        let _ = engine_animation::procedural_ik::apply_hand_ik(
                            &self.mannequin_skel,
                            &mut poses,
                            actor_pos,
                            actor_rot,
                            self.player_rig_scale,
                            false,
                            sim_nodes[engine_physics::ragdoll::RagdollNodeId::RightHand as usize],
                            None,
                            Vec3::new(0.35, -0.15, -0.25),
                            blend * 0.85,
                        );
                    }
                }
            }

            // Head / Spine Look-At & Aim Offset toward locked enemy or nearby interactable (§5)
            if self.character_debug.aim_look_at_enabled
                && !gameplay_pose_locked
                && !self.horror_weapon_enabled
            {
                let look_target = self
                    .action_rpg
                    .targeting
                    .locked_target
                    .and_then(|tid| {
                        self.ctx
                            .world
                            .read()
                            .entities
                            .values()
                            .find(|e| (e.id.as_u128() as u64) == tid)
                            .map(|e| e.transform.position + Vec3::Y * 1.45)
                    })
                    .or_else(|| {
                        self.action_rpg
                            .active_prompt
                            .as_ref()
                            .map(|pr| Vec3::from_array(pr.world_pos))
                    });
                if let Some(lt) = look_target {
                    if lt.distance(actor_pos) < 15.0 {
                        engine_animation::procedural_ik::apply_aim_offset_and_look_at(
                            &self.mannequin_skel,
                            &mut poses,
                            actor_pos,
                            actor_rot,
                            self.player_rig_scale,
                            0.0,
                            0.0,
                            Some(lt),
                            0.55,
                        );
                    }
                }
            }
            if self.horror_weapon_enabled && self.horror_aim_pitch.abs() > 1e-4 {
                crate::app::survival_horror_anims::apply_aim_pitch_to_poses(
                    &self.mannequin_skel,
                    &mut poses,
                    self.horror_aim_pitch,
                );
            }

            // Same-Frame Skeletal Socket Attachment + Two-Handed Off-Hand Guitar Neck IK + Wall Deflection (§6)!
            if self.action_rpg.enabled && !in_vehicle {
                if let (Some(gid), Some(spec)) = (
                    self.action_rpg.equipped_item_entity_id,
                    equipped_socket_spec.as_ref(),
                ) {
                    if self.action_rpg.combat_ctrl.weapon_in_inventory.is_some() {
                        let desired_stance =
                            if let Some(ref manual) = self.character_debug.manual_stance_override {
                                manual.clone()
                            } else if !self.action_rpg.combat_ctrl.weapon_drawn_in_hand {
                                engine_gameplay::equipment_attach::EquipmentStance::Holstered
                            } else if self.action_rpg.cinematic.active
                                && self
                                    .action_rpg
                                    .cinematic_pose_clip
                                    .to_lowercase()
                                    .contains("playing")
                            {
                                engine_gameplay::equipment_attach::EquipmentStance::Alternate(
                                    "Playing".into(),
                                )
                            } else if self.action_rpg.combat_ctrl.active_node_id.is_some()
                                || self.action_rpg.melee.is_swinging()
                            {
                                engine_gameplay::equipment_attach::EquipmentStance::ActiveUse
                            } else if self.action_rpg.targeting.locked_target.is_some() {
                                engine_gameplay::equipment_attach::EquipmentStance::CombatReady
                            } else {
                                engine_gameplay::equipment_attach::EquipmentStance::RestCarry
                            };
                        self.character_debug
                            .attach_ctrl
                            .set_stance(desired_stance, spec.transition_duration_s);

                        let pre_hand_globals =
                            self.mannequin_skel.compute_global_bone_matrices(&poses);
                        let skel_ref = &self.mannequin_skel;
                        let mut eval_attach = self.character_debug.attach_ctrl.evaluate(
                            spec,
                            actor_pos,
                            actor_rot,
                            self.player_rig_scale,
                            |bname| {
                                skel_ref
                                    .find_socket_bone(bname)
                                    .and_then(|i| pre_hand_globals.get(i).copied())
                            },
                            Some(&mut self.physics),
                            Some(gid),
                            dt,
                        );
                        if self.character_debug.hand_ik_enabled {
                            if let Some((grip_pos, grip_rot, local_pole, ik_w)) =
                                eval_attach.off_hand_world_target
                            {
                                let _ = engine_animation::procedural_ik::apply_hand_ik(
                                    &self.mannequin_skel,
                                    &mut poses,
                                    actor_pos,
                                    actor_rot,
                                    self.player_rig_scale,
                                    true,
                                    grip_pos,
                                    Some(grip_rot),
                                    local_pole,
                                    ik_w,
                                );
                                self.character_debug.left_hand_ik_target = Some(grip_pos);
                            }
                        }
                        if let Some(profile) = self.instrument_grip.as_ref().filter(|profile| {
                            spec.mesh_key.as_deref() == Some(profile.mesh.as_str())
                        }) {
                            use engine_gameplay::equipment_attach::EquipmentStance;
                            let ctrl = &self.character_debug.attach_ctrl;
                            let alpha = ctrl.transition_alpha();
                            let held = match (&ctrl.previous_stance, &ctrl.current_stance) {
                                (EquipmentStance::Holstered, EquipmentStance::Holstered) => 0.0,
                                (_, EquipmentStance::Holstered) => 1.0 - alpha,
                                (EquipmentStance::Holstered, _) => alpha,
                                _ => 1.0,
                            };
                            let actor = glam::Mat4::from_scale_rotation_translation(
                                glam::Vec3::splat(self.player_rig_scale), actor_rot, actor_pos,
                            );
                            if let Some(palms) = profile.palms(skel_ref, &poses, actor) {
                                let original = (eval_attach.world_pos, eval_attach.world_rot);
                                let playing = matches!(&ctrl.current_stance, EquipmentStance::Alternate(s) if s == "Playing");
                                let (pos, rot) = profile.fit(
                                    palms, original, spec.world_scale[1],
                                    held * (1.0 - eval_attach.wall_deflection_01),
                                    if eval_attach.off_hand_world_target.is_some() { 1.0 } else { 0.0 },
                                    playing,
                                );
                                let move_point = |point: glam::Vec3| pos + rot * (original.1.inverse() * (point - original.0));
                                eval_attach.collision_base_world = move_point(eval_attach.collision_base_world);
                                eval_attach.collision_tip_world = move_point(eval_attach.collision_tip_world);
                                eval_attach.world_pos = pos;
                                eval_attach.world_rot = rot;
                            }
                        }
                        self.action_rpg.melee.current_weapon_pos = eval_attach.world_pos;
                        self.action_rpg.melee.current_weapon_rot = eval_attach.world_rot;
                        self.action_rpg.melee.initialized_weapon_pose = true;
                        self.character_debug.primary_socket_pose =
                            Some((eval_attach.world_pos, eval_attach.world_rot));
                        self.character_debug.held_collider_world = Some((
                            eval_attach.collision_base_world,
                            eval_attach.collision_tip_world,
                            eval_attach.collision_radius_m,
                            eval_attach.wall_deflection_01,
                        ));
                        if let Some(ge) = self.ctx.world.write().get_mut(gid) {
                            ge.transform.position = eval_attach.world_pos;
                            ge.transform.rotation = eval_attach.world_rot;
                            ge.active = true;
                        }
                    }
                }
            }

            if !use_runtime_parity_loco {
                engine_animation::player_skin::preserve_limb_lengths(&self.mannequin_skel, &mut poses);
            }
            engine_animation::procedural_ik::apply_twist_and_anatomical_constraints(
                &self.mannequin_skel,
                &mut poses,
            );
            let skin_mats = self.mannequin_skel.compute_skin_matrices(&poses);
            if self.action_rpg.enabled {
                self.action_rpg.socket_bone_globals =
                    self.mannequin_skel.compute_global_bone_matrices(&poses);
            }
            let mut min_skinned_y = f32::INFINITY;
            if let Some(r) = self.renderer.as_mut() {
                for (mesh_key, base_mesh, _) in &self.player_rig_parts {
                    let track_sole = mesh_key.to_lowercase().contains("shoe")
                        || self.player_rig_parts.len() == 1;
                    let morphs = self
                        .character_debug
                        .preview_morph_weights
                        .get(mesh_key)
                        .filter(|weights| weights.len() == base_mesh.morph_targets.len())
                        .map_or(base_mesh.default_morph_weights.as_slice(), Vec::as_slice);
                    let queued = r.queue_character_pose(
                        mesh_key, base_mesh, &skin_mats, morphs,
                        self.player_limiters.get_mut(mesh_key),
                    );
                    if track_sole {
                        // Sole alignment remains a CPU query; nothing is read back from Vulkan.
                        let height = if let Some(vertices) = queued
                            .then(|| r.queued_cpu_skin_vertices(mesh_key))
                            .flatten()
                        {
                            vertices
                                .iter()
                                .map(|v| v.position[1])
                                .fold(f32::INFINITY, f32::min)
                        } else if morphs.iter().any(|&weight| weight != 0.0) {
                            let mut vertices = base_mesh.vertices.clone();
                            engine_animation::skin_morphed_vertices_into(
                                base_mesh,
                                &skin_mats,
                                morphs,
                                &mut vertices,
                            );
                            vertices
                                .iter()
                                .map(|v| v.position[1])
                                .fold(f32::INFINITY, f32::min)
                        } else {
                            engine_animation::min_skinned_vertex_height(base_mesh, &skin_mats)
                        };
                        min_skinned_y = min_skinned_y.min(height);
                    }
                }
            }
            // Damped ground-contact sole alignment (disabled when FootPlacementIkSolver owns ground height
            // so the two systems never fight each other!)
            let target_foot_align = if (!self.character_debug.foot_ik_enabled
                || self.horror_weapon_enabled)
                && self.player_ctrl.grounded
                && matches!(
                    self.mannequin_sm.current_state.as_str(),
                    "Idle" | "Walk" | "Run" | "WalkBack" | "LandLight" | "LandHeavy"
                )
                && self.action_rpg.combat_ctrl.active_node_id.is_none()
                && !in_vehicle
                && min_skinned_y.is_finite()
            {
                -min_skinned_y.clamp(-0.08, 0.08)
            } else {
                0.0
            };
            self.character_debug.smoothed_foot_align_y += (target_foot_align
                - self.character_debug.smoothed_foot_align_y)
                * (dt * 18.0).clamp(0.0, 1.0);
            let foot_alignment = self.character_debug.smoothed_foot_align_y;
            {
                let hide_player_cockpit = self.pie_active
                    && in_vehicle
                    && self
                        .action_rpg
                        .active_vehicle_camera()
                        .is_some_and(|cam| cam.interior_view);
                let mut world = self.ctx.world.write();
                if let Some(root_id) = resolve_player_entity(&world).map(|e| e.id) {
                    for child_id in world.child_ids(root_id) {
                        let needs_update = world.get(child_id).is_some_and(|part| {
                            (part.tags.contains("CharacterVisual")
                                || part.tags.contains("PlayerPart"))
                                && (part.transform.position.y != foot_alignment
                                    || part.active == hide_player_cockpit)
                        });
                        if needs_update {
                            if let Some(part) = world.get_mut(child_id) {
                                part.transform.position.y = foot_alignment;
                                part.active = !hide_player_cockpit;
                            }
                        }
                    }
                }
            }

            // Capture 3D Debug Geometry & Crowd Animation LOD Telemetry (§9, §10)
            self.character_debug.crowd_total_npcs = self.zombie_enemies.len();
            self.character_debug.crowd_lod_counts = [0; 4];
            self.character_debug.crowd_evaluated_this_frame = 0;
            for z in &self.zombie_enemies {
                self.character_debug.crowd_lod_counts[z.anim_lod_cache.tier as usize] += 1;
                if z.anim_lod_cache.evaluated_this_frame {
                    self.character_debug.crowd_evaluated_this_frame += 1;
                }
            }
            self.character_debug.capture_3d_debug_snapshot(
                &self.mannequin_skel,
                &poses,
                actor_pos,
                actor_rot,
                self.player_rig_scale,
                dt,
            );

            // Update 3D Pistol (`Remy_Pistol`) attached to Remy's `RightHand` bone socket + exact barrel muzzle tip
            if self.horror_weapon_enabled {
                self.update_attached_pistol_socket(&poses);
            }
        }

        // ─── Live UE5 Trigger Overlap Detection (`EventOnOverlap` on Blueprint Actors in PIE) ───
        {
            use engine_core::world::EntityId;
            use std::cell::RefCell;
            use std::collections::HashSet;
            thread_local! {
                static ACTIVE_BP_OVERLAPS: RefCell<HashSet<EntityId>> = RefCell::new(HashSet::new());
            }

            if self.pie_active {
                let player_p = self.player_ctrl.position + Vec3::new(0.0, 0.9, 0.0);
                let trigger_candidates: Vec<(EntityId, String, String, Vec3, Vec3)> = {
                    let bps = self.blueprints.read();
                    let w = self.ctx.world.read();
                    let mut out = Vec::new();
                    for ent in w.entities.values() {
                        if !ent.active {
                            continue;
                        }
                        let bp_key = if bps.graphs.contains_key(&ent.class_name) {
                            Some(ent.class_name.as_str())
                        } else if bps.graphs.contains_key(&ent.name) {
                            Some(ent.name.as_str())
                        } else {
                            None
                        };
                        let Some(bp_name) = bp_key else { continue };
                        let Some(bp) = bps.graphs.get(bp_name) else {
                            continue;
                        };
                        let has_overlap = bp.nodes.values().any(|n| {
                            matches!(
                                n.kind,
                                engine_scripting::BlueprintNodeKind::EventOnOverlap { .. }
                            )
                        });
                        if !has_overlap {
                            continue;
                        }
                        let (local_off, base_half) = bp
                            .components
                            .iter()
                            .find_map(|c| match c.kind {
                                engine_scripting::BlueprintComponentKind::BoxTrigger => Some((
                                    Vec3::from_array(c.location),
                                    Vec3::from_array(c.extents) * Vec3::from_array(c.scale).abs(),
                                )),
                                engine_scripting::BlueprintComponentKind::SphereTrigger => Some((
                                    Vec3::from_array(c.location),
                                    Vec3::splat(c.radius.max(0.5)),
                                )),
                                _ => None,
                            })
                            .unwrap_or((Vec3::ZERO, Vec3::splat(1.1)));
                        let scale = ent.transform.scale.abs().max(Vec3::splat(0.25));
                        let center = ent.transform.position + local_off * scale;
                        let half = (base_half * scale) + Vec3::splat(0.65);
                        out.push((ent.id, ent.name.clone(), bp_name.to_string(), center, half));
                    }
                    out
                };

                let mut to_fire: Vec<(String, String)> = Vec::new();
                ACTIVE_BP_OVERLAPS.with(|cell| {
                    let mut active = cell.borrow_mut();
                    for (eid, ename, bp_name, pos, half) in &trigger_candidates {
                        let d = (player_p - *pos).abs();
                        let inside = d.x <= half.x && d.y <= half.y && d.z <= half.z;
                        if inside {
                            if active.insert(*eid) {
                                to_fire.push((ename.clone(), bp_name.clone()));
                            }
                        } else {
                            active.remove(eid);
                        }
                    }
                });

                for (ename, bp_name) in to_fire {
                    self.ctx.logger.info(
                        "Trigger",
                        format!(
                            "OnOverlap attivato su '{}' (Blueprint '{}')",
                            ename, bp_name
                        ),
                    );
                    if let Some(bp) = self.blueprints.write().graphs.get_mut(&bp_name) {
                        bp.execute_event("OnOverlap", dt, &self.ctx);
                    }
                    self.ctx.hooks.do_action(
                        "blueprint.on_overlap",
                        &ename,
                        &serde_json::json!({ "actor": ename, "blueprint": bp_name, "other": "Player" }),
                    );
                }
            } else {
                ACTIVE_BP_OVERLAPS.with(|cell| cell.borrow_mut().clear());
            }
        }

        self.tick_level_travel_and_streaming(dt);

        #[cfg(feature = "plugin_prerendered_bg")]
        if self.prerendered_bg.enabled && self.pie_active {
            let _fade_alpha = self.prerendered_bg.transition_state.tick(dt);
            if let Some((zone, switched)) = self
                .prerendered_bg
                .evaluate_player_position(self.player_ctrl.position, &self.ctx)
            {
                let (cam_pos, cam_tgt) = if switched {
                    (zone.camera_pos, zone.camera_target)
                } else {
                    zone.evaluate_camera_pose(
                        self.player_ctrl.position,
                        self.camera.position,
                        self.camera.target,
                        dt,
                    )
                };
                self.camera.position = cam_pos;
                self.camera.target = cam_tgt;
                self.camera.fov_degrees = zone.fov_degrees;
                let zone_id = zone.id.clone();
                let plate_rel = zone.background_plate_path.clone();
                let depth_rel = zone.depth_mask_path.clone();
                let title = zone.display_title.clone();
                let lights_snap = zone.dynamic_lights.clone();

                if switched {
                    let ws = crate::packager::resolve_workspace_root();
                    let preload_list = if self.prerendered_bg.preload_adjacent_plates {
                        self.prerendered_bg.adjacent_preload_plates(&zone_id)
                    } else {
                        Vec::new()
                    };
                    if let Some(r) = self.renderer.as_mut() {
                        r.prerendered_mode = true;
                        for (ac, ad) in preload_list {
                            let cp = ws.join(&ac);
                            let dp = ad.as_deref().map(|d| ws.join(d));
                            let _ = r.load_prerendered_plate(&cp, dp.as_deref());
                        }
                        let plate_path = ws.join(&plate_rel);
                        let depth_path = depth_rel.as_ref().map(|d| ws.join(d));
                        let _ = r.load_prerendered_plate(&plate_path, depth_path.as_deref());
                    }
                    self.show_toast(format!("🎬 {}", title));
                }

                // Animate flickering dynamic shadow lights (oil lantern / fireplace embers)
                let t_now = self
                    .renderer
                    .as_ref()
                    .map(|r| r.elapsed_time)
                    .unwrap_or(0.0);
                let mut w = self.ctx.world.write();
                for dl in &lights_snap {
                    if dl.flicker_amount > 0.001 {
                        let target_name = if dl.name.contains("Lantern") {
                            "PointLight_Lantern"
                        } else if dl.name.contains("Fireplace") {
                            "PointLight_Fireplace"
                        } else {
                            dl.name.as_str()
                        };
                        if let Some(eid) = w.find_by_name(target_name).map(|e| e.id) {
                            if let Some(e) = w.get_mut(eid) {
                                if let Some(ref mut lc) = e.light {
                                    lc.intensity = dl.sampled_intensity(t_now);
                                }
                            }
                        }
                    }
                }
            }
        } else if self.pie_active
            && !self.horror_intro_cutscene.active
            && !self.horror_main_menu.is_open()
            && self.step_scene_camera_director(dt)
        {
            // Driven live by placed `TriggerVolume` -> `CameraActor` links (Fixed / Semi-Movente / Pre-Rendered + Depth Map!)
        } else if self.re_fixed_camera_mode && self.pie_active && !self.horror_intro_cutscene.active
        {
            // Dynamic 3-Zone Resident Evil Fixed Security Cameras along the Mansion Hallway
            let pz = self.player_ctrl.position.z;
            let (cam_pos, cam_fov) = if pz > 1.0 {
                (Vec3::new(3.8, 3.1, 6.0), 46.0)
            } else if pz > -2.6 {
                (Vec3::new(-4.1, 2.9, 2.4), 48.0)
            } else {
                (Vec3::new(4.0, 2.8, -1.6), 46.0)
            };
            self.camera.position = cam_pos;
            self.camera.target = self.player_ctrl.position + Vec3::new(0.0, 1.15, 0.0);
            self.camera.fov_degrees = cam_fov;
        } else {
            self.sequencer.update(dt, &mut self.camera, &self.ctx);
        }
        self.camera.update_shake(raw_dt);

        // Optional Survival Horror Atmosphere flicker (runs ONLY during PIE when genre.survival_horror is active,
        // using O(1) indexed light lookups instead of locking & iterating all scene entities every frame!)
        if self.pie_active && self.plugins.is_enabled("genre.survival_horror") {
            let t_id = egui::Id::new("ue5_vic_horror_clock");
            let t = self
                .egui_ctx
                .data(|d| d.get_temp::<f32>(t_id).unwrap_or(0.0))
                + dt;
            self.egui_ctx.data_mut(|d| d.insert_temp(t_id, t));
            let phase = t % 16.5;
            let lightning = if (phase > 14.0 && phase < 14.09) || (phase > 14.18 && phase < 14.34) {
                1.0_f32
            } else {
                0.0_f32
            };
            let fire_flicker =
                1.0 + 0.16 * (t * 7.3).sin() + 0.10 * (t * 15.7).cos() + 0.06 * (t * 23.1).sin();
            let candle_flicker = 1.0 + 0.08 * (t * 5.9).sin() + 0.05 * (t * 13.3).cos();
            let targets = [
                ("PointLight_Fireplace", 4.8 * fire_flicker),
                ("PointLight_Chandelier_1", 2.4 * candle_flicker),
                ("PointLight_Chandelier_2", 1.8 * (2.0 - candle_flicker)),
                ("PointLight_Lantern", 2.8 * (0.94 + 0.06 * (t * 9.1).sin())),
                ("SpotLight_MoonWindow", 5.2 + lightning * 14.0),
                ("DirectionalLight_Moon", 0.42 + lightning * 2.4),
            ];
            let found_ids: Vec<(engine_core::world::EntityId, f32)> = {
                let w = self.ctx.world.read();
                targets
                    .iter()
                    .filter_map(|&(lname, val)| w.find_by_name(lname).map(|e| (e.id, val)))
                    .collect()
            };
            if !found_ids.is_empty() {
                let mut w = self.ctx.world.write();
                for (lid, intensity) in found_ids {
                    if let Some(lc) = w.get_mut(lid).and_then(|e| e.light.as_mut()) {
                        lc.intensity = intensity;
                    }
                }
            }
        }

        let ent_count = self.ctx.world.read().entities.len();
        self.ctx.profiler.set_world_stats(
            ent_count,
            self.physics.body_count(),
            self.niagara.total_particles(),
        );
    }

    /// Computes Remy's exact Right Palm socket (midpoint of `RightHand` wrist + `RightHandMiddle1` knuckle),
    /// places the 3D `Remy_Pistol` squarely in his hand (pointing outward along the fingers in Idle, never
    /// clipping into the forearm!), hides it when unarmed, and caches exact barrel muzzle tip + direction.
    fn update_attached_pistol_socket(&mut self, poses: &[engine_animation::BoneTransform]) {
        let stabbing = self.defensive_stab_timer > 0.0;
        if !self.horror_pistol_equipped && !stabbing {
            let mut w = self.ctx.world.write();
            if let Some(pid) = w.find_by_name("Remy_Pistol").map(|e| e.id) {
                if let Some(pe) = w.get_mut(pid) {
                    pe.active = false;
                }
            }
            if let Some(did) = w.find_by_name("Remy_DefenseDagger").map(|e| e.id) {
                if let Some(de) = w.get_mut(did) {
                    de.active = false;
                }
            }
            self.pistol_muzzle_pos = None;
            self.pistol_muzzle_dir = None;
            return;
        }
        let rh_idx = self.mannequin_skel.bones.iter().position(|b| {
            let n = b.name.to_lowercase();
            n.contains("righthand")
                && !n.contains("thumb")
                && !n.contains("index")
                && !n.contains("middle")
                && !n.contains("ring")
                && !n.contains("pinky")
        });
        let rh_mid_idx = self
            .mannequin_skel
            .bones
            .iter()
            .position(|b| b.name.to_lowercase().contains("righthandmiddle1"));
        let global_bones = self.mannequin_skel.compute_global_bone_matrices(poses);
        let mut w = self.ctx.world.write();
        let Some((player_tf, player_active)) =
            resolve_player_entity(&w).map(|e| (e.transform, e.active))
        else {
            return;
        };
        let player_world = Mat4::from_scale_rotation_translation(
            player_tf.scale,
            player_tf.rotation,
            player_tf.position,
        );
        let aiming_or_shooting = self.mannequin_sm.current_state == "Aim"
            || self.mannequin_sm.current_state == "Shooting"
            || self.shoot_anim_timer > 0.0;

        let (pistol_pos, pistol_rot) = if let Some(idx) = rh_idx {
            let hand_world = player_world * global_bones[idx];
            let wrist_pos = hand_world.transform_point3(Vec3::ZERO);
            let (_, hand_rot, _) = hand_world.to_scale_rotation_translation();
            // Compute exact palm center using RightHandMiddle1 knuckle (avoids clipping into wrist/forearm!)
            let palm_pos = if let Some(mid_i) = rh_mid_idx {
                let mid_pos = (player_world * global_bones[mid_i]).transform_point3(Vec3::ZERO);
                wrist_pos.lerp(mid_pos, 0.72)
            } else {
                wrist_pos + (hand_rot * Vec3::Y) * 0.075
            };
            let rot = if aiming_or_shooting {
                // While aiming or firing, align the barrel cleanly along Remy's forward aim + Up/Down pitch
                player_tf.rotation * Quat::from_rotation_x(-self.horror_aim_pitch)
            } else {
                // Relaxed Idle / Walk / Turn: -90 deg X maps pistol barrel (+Z) along Mixamo finger axis (+Y),
                // pointing cleanly downward & forward out of Remy's palm (NEVER up into his forearm!)
                hand_rot * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
            };
            let pos = if aiming_or_shooting {
                palm_pos + rot * Vec3::new(0.0, 0.01, 0.02)
            } else {
                palm_pos + rot * Vec3::new(0.0, -0.02, 0.03)
            };
            (pos, rot)
        } else {
            let rot = player_tf.rotation;
            let pos = player_tf.position + rot * Vec3::new(0.22, 1.25, 0.35);
            (pos, rot)
        };

        #[cfg(feature = "plugin_survival_horror")]
        let muzzle_local = plugin_survival_horror::weapons::TACTICAL_PISTOL_MUZZLE_LOCAL;
        #[cfg(not(feature = "plugin_survival_horror"))]
        let muzzle_local = Vec3::new(0.0, 0.05, 0.22);
        let muzzle_pos = pistol_pos + pistol_rot * muzzle_local;
        let muzzle_dir = (pistol_rot * Vec3::Z).normalize_or_zero();
        self.pistol_muzzle_pos = Some(muzzle_pos);
        self.pistol_muzzle_dir = Some(muzzle_dir);

        if let Some(pid) = w.find_by_name("Remy_Pistol").map(|e| e.id) {
            if let Some(pe) = w.get_mut(pid) {
                pe.transform.position = pistol_pos;
                pe.transform.rotation = pistol_rot;
                pe.transform.scale = Vec3::ONE;
                pe.active = player_active && self.horror_pistol_equipped && !stabbing;
            }
        }
        if let Some(did) = w.find_by_name("Remy_DefenseDagger").map(|e| e.id) {
            if let Some(de) = w.get_mut(did) {
                // Align dagger blade (+Z) cleanly along Mixamo RightHand thrust axis during counter-stab!
                let dagger_rot = if let Some(idx) = rh_idx {
                    let (_, hand_rot, _) =
                        (player_world * global_bones[idx]).to_scale_rotation_translation();
                    hand_rot * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
                } else {
                    player_tf.rotation
                };
                de.transform.position = pistol_pos;
                de.transform.rotation = dagger_rot;
                de.transform.scale = Vec3::splat(1.15);
                de.active = player_active && stabbing;
            }
        }
    }

    /// Starts the synchronized 67-bone `RE_DefensiveStab` counter-attack animation on `zombie_enemies[zi]`.
    pub(crate) fn start_defensive_dagger_stab(&mut self, zi: usize) {
        self.ensure_player_pistol_attached();
        if !self.mannequin_sm.state_clips.contains_key("DefensiveStab")
            && self.mannequin_clips.contains_key("RE_DefensiveStab")
        {
            self.mannequin_sm
                .state_clips
                .insert("DefensiveStab".into(), "RE_DefensiveStab".into());
        }
        if let Some(z) = self.zombie_enemies.get_mut(zi) {
            let to_z = z.loco.position - self.player_ctrl.position;
            let flat = Vec3::new(to_z.x, 0.0, to_z.z);
            if flat.length_squared() > 1e-4 {
                let dir = flat.normalize();
                self.player_ctrl.yaw = dir.x.atan2(dir.z);
                z.loco.turn_solver.root_yaw_deg = (-dir.x).atan2(-dir.z).to_degrees();
            }
            z.combat_ctrl.active_node_id = None;
            z.combat_ctrl.node_elapsed_s = 0.0;
        }
        self.shoot_anim_timer = 0.0;
        self.defensive_stab_timer = 1.05;
        self.defensive_stab_target = Some(zi);
        self.defensive_stab_impact_done = false;
        self.mannequin_sm.blend_from_state = Some(self.mannequin_sm.current_state.clone());
        self.mannequin_sm.blend_elapsed = 0.0;
        self.mannequin_sm.blend_duration = 0.08;
        self.mannequin_sm.current_state = "DefensiveStab".into();
        self.mannequin_sm.current_time = 0.0;
    }

    /// Manual Defensive Dagger / Knife counter-stab (`[V]` key in Survival Horror PIE when a zombie is within 2.5m).
    pub(crate) fn try_manual_defensive_dagger_stab(&mut self) {
        if self.defensive_stab_timer > 0.0 {
            return;
        }
        // Find nearest alive zombie within 2.5m grapple range
        let mut nearest: Option<(usize, f32)> = None;
        for (zi, z) in self.zombie_enemies.iter().enumerate() {
            if !z.alive {
                continue;
            }
            let d = (z.loco.position - self.player_ctrl.position).length();
            if d <= 2.5 && nearest.map(|(_, best)| d < best).unwrap_or(true) {
                nearest = Some((zi, d));
            }
        }
        let Some((zi, _)) = nearest else {
            self.show_toast(
                "🗡 Avvicinati a uno Zombie (< 2.5m) per accoltellarlo con l'Arma Difensiva [V]!",
            );
            return;
        };
        // Consume 1 DefenseDagger if equipped/available (or allow free stab if CombatKnife is carried)
        #[cfg(feature = "plugin_survival_horror")]
        {
            let has_knife = self
                .remake_inventory
                .slots
                .iter()
                .flatten()
                .any(|it| it.kind == plugin_survival_horror::RemakeItemKind::CombatKnife);
            let consumed_dagger = {
                let mut used = false;
                for (si, slot) in self.remake_inventory.slots.iter_mut().enumerate() {
                    if let Some(it) = slot {
                        if it.kind == plugin_survival_horror::RemakeItemKind::DefenseDagger
                            && it.quantity > 0
                        {
                            it.quantity -= 1;
                            used = true;
                            if it.quantity == 0 {
                                *slot = None;
                                if self.remake_inventory.equipped_defensive_slot == Some(si) {
                                    self.remake_inventory.equipped_defensive_slot = None;
                                }
                            }
                            break;
                        }
                    }
                }
                used
            };
            if !consumed_dagger && !has_knife {
                self.show_toast("✕ Nessun Pugnale Difensivo (Dagger) nell'inventario!");
                return;
            }
        }
        self.start_defensive_dagger_stab(zi);
    }

    /// Steps generic data-driven Action RPG combat, skills (`[1]..[4]`, `J/Q/E/R`), Lock-On (`F`),
    /// real-time VFX bursts, Mixamo enemy damage/knockback/death, and Quest XP progression!
    fn step_action_rpg_combat(&mut self, dt: f32) {
        self.action_rpg.tick_timers(dt);
        if !self.action_rpg.combat_ctrl.life_state.can_act()
            || self.action_rpg.protagonist_hit_reaction.blocks_movement()
        {
            self.action_rpg.cancel_pending_ability();
        }

        // Step Dying -> Dead -> Respawn sequence (§2.3)
        if self.action_rpg.combat_ctrl.life_state.is_dead_or_dying() {
            let _ = self
                .action_rpg
                .combat_ctrl
                .tick(dt, &self.action_rpg.weapon_combo);
            if self.action_rpg.combat_ctrl.life_state
                == engine_gameplay::advanced_combat::CharacterLifeState::Dead
            {
                self.player_hp = self.action_rpg.progression.max_hp;
                self.action_rpg.combat_ctrl.life_state =
                    engine_gameplay::advanced_combat::CharacterLifeState::Alive;
                self.action_rpg.combat_ctrl.stamina = self.action_rpg.combat_ctrl.max_stamina;
                self.action_rpg.cancel_pending_ability();
                self.action_rpg.protagonist_hit_reaction =
                    engine_animation::combat_reactions::HitReactionController::default();
                self.enter_pie_at_player_start();
                self.show_toast("RESPAWN — Tornato in piedi a PlayerStart!");
            }
            return;
        }

        let (player_pos, mut player_rot, player_scale) = {
            let w = self.ctx.world.read();
            resolve_player_entity(&w)
                .map(|e| {
                    (
                        e.transform.position,
                        e.transform.rotation,
                        e.transform.scale.x,
                    )
                })
                .unwrap_or((
                    self.player_ctrl.position,
                    Quat::IDENTITY,
                    self.player_rig_scale,
                ))
        };
        let mut player_fwd = (player_rot * Vec3::Z).normalize_or_zero();
        self.action_rpg.interaction_system.tick_active(dt);
        self.action_rpg.player_combatant.position = player_pos;
        self.action_rpg.player_combatant.forward = player_fwd;

        // Real Hitstop Freeze (§4): pauses active combat swing & ability timers during heavy impact frames!
        if self.action_rpg.melee.hitstop_remaining_s > 0.0 {
            self.action_rpg.melee.hitstop_remaining_s =
                (self.action_rpg.melee.hitstop_remaining_s - dt).max(0.0);
            return;
        }
        let mut p_attr_ev = Vec::new();
        self.action_rpg
            .player_combatant
            .attributes
            .tick_into(dt, &mut p_attr_ev);
        self.action_rpg.active_swept_capsule_viz = None;

        // Gather live enemies for Lock-On, Assisted Rotation & Swept Hurtbox evaluation
        let enemy_candidates: Vec<(u64, Vec3, bool)> = self
            .zombie_enemies
            .iter()
            .enumerate()
            .map(|(i, z)| (1000 + i as u64, z.loco.position, z.alive))
            .collect();
        let lock_list: Vec<(u64, Vec3, bool, bool)> = enemy_candidates
            .iter()
            .map(|&(id, pos, alive)| (id, pos, alive, true))
            .collect();

        // [Q] / [Tab] (dedicated slot 5): Lock-On toggle & target cycling (§12, §15)
        let q_down =
            self.keys_held.contains(&KeyCode::KeyQ) || self.keys_held.contains(&KeyCode::Tab);
        if self.action_rpg.edge_trigger(5, q_down) {
            self.action_rpg
                .targeting
                .acquire_or_switch(player_pos, player_fwd, &lock_list, true);
        } else {
            self.action_rpg
                .targeting
                .validate_or_reacquire(player_pos, player_fwd, &lock_list);
        }

        // [F] held: Guard Block & Perfect Parry (first 0.18s) (§8, §15)
        let reaction_blocks_actions = self.action_rpg.protagonist_hit_reaction.blocks_movement();
        let ability_blocks_actions = self.action_rpg.has_pending_ability();
        let combat_actions_locked = reaction_blocks_actions || ability_blocks_actions;
        if reaction_blocks_actions {
            self.action_rpg.combat_ctrl.interrupt_attack();
        }
        let block_held = self.keys_held.contains(&KeyCode::KeyF) && !combat_actions_locked;
        self.action_rpg.combat_ctrl.update_block(block_held, dt);

        // Select active Combo Graph without deep-cloning HashMap<String, ComboAttackNode> every frame!
        let is_armed = self.action_rpg.combat_ctrl.weapon_drawn_in_hand
            && self.action_rpg.combat_ctrl.weapon_in_inventory.is_some();

        // [Ctrl] (dedicated slot 10): Directional Dodge / Roll with i-frames & attack cancel (§8, §15)
        let ctrl_down = self.keys_held.contains(&KeyCode::ControlLeft)
            || self.keys_held.contains(&KeyCode::ControlRight);
        let dodge_edge = self.action_rpg.edge_trigger(10, ctrl_down);
        if dodge_edge && !combat_actions_locked {
            let wish_x = (self.keys_held.contains(&KeyCode::KeyD) as i32
                - self.keys_held.contains(&KeyCode::KeyA) as i32) as f32;
            let wish_z = (self.keys_held.contains(&KeyCode::KeyW) as i32
                - self.keys_held.contains(&KeyCode::KeyS) as i32) as f32;
            let cam_f = Vec3::new(
                self.camera.target.x - self.camera.position.x,
                0.0,
                self.camera.target.z - self.camera.position.z,
            )
            .normalize_or_zero();
            let cam_r = cam_f.cross(Vec3::Y).normalize_or_zero();
            let move_dir = cam_f * wish_z + cam_r * wish_x;
            let dodged = {
                let graph_ref = if is_armed {
                    &self.action_rpg.weapon_combo
                } else {
                    &self.action_rpg.unarmed_combo
                };
                self.action_rpg
                    .combat_ctrl
                    .try_dodge(move_dir, player_fwd, graph_ref)
            };
            if dodged {
                self.action_rpg.melee.prev_weapon_base = None;
                self.action_rpg.melee.prev_weapon_tip = None;
            }
        }

        // LMB / [J] (slot 0 -> Primary/Light Attack) and [K] (slot 9 -> Heavy Attack).
        // Right Mouse Button (RMB) is reserved strictly for camera rotation and NEVER triggers attacks!
        // Note: when PIE mouse capture is active, the hidden cursor may still sit over the top "Play"
        // toolbar button (`pointer_in_3d_viewport == false`), so captured LMB must ALWAYS trigger attacks!
        let queued_lmb = std::mem::take(&mut self.pie_lmb_attack_queued);
        let lmb_edge = queued_lmb
            || self.action_rpg.edge_trigger(
                0,
                self.keys_held.contains(&KeyCode::KeyJ)
                    || (self.left_mouse_down
                        && (self.pointer_in_3d_viewport || self.pie_mouse_captured)),
            );
        let rmb_edge = self
            .action_rpg
            .edge_trigger(9, self.keys_held.contains(&KeyCode::KeyK));
        let active_graph = if is_armed {
            &self.action_rpg.weapon_combo
        } else {
            &self.action_rpg.unarmed_combo
        };
        let started_node = if !combat_actions_locked && lmb_edge {
            self.action_rpg.combat_ctrl.request_attack(
                engine_gameplay::advanced_combat::ComboInputKind::LightAttack,
                active_graph,
            )
        } else if !combat_actions_locked && rmb_edge {
            self.action_rpg.combat_ctrl.request_attack(
                engine_gameplay::advanced_combat::ComboInputKind::HeavyAttack,
                active_graph,
            )
        } else {
            None
        };
        let auto_chained = self.action_rpg.combat_ctrl.tick(dt, active_graph);

        if let Some(started_id) = started_node.or(auto_chained) {
            if let Some(node) = active_graph.nodes.get(&started_id) {
                if !self.mannequin_clips.contains_key(&node.animation_clip) {
                    self.ctx.logger.warn(
                        "CombatAnimation",
                        format!(
                            "Attack '{}' requires unloaded animation clip '{}'",
                            started_id, node.animation_clip
                        ),
                    );
                }
                let socket_name = if is_armed {
                    self.action_rpg
                        .combat_ctrl
                        .weapon_in_inventory
                        .as_ref()
                        .map(|w| w.socket_bone_hint.as_str())
                        .unwrap_or(&node.socket_bone)
                } else {
                    &node.socket_bone
                };
                if self.mannequin_skel.find_socket_bone(socket_name).is_none() {
                    self.ctx.logger.warn(
                        "CombatAnimation",
                        format!(
                            "Attack '{}' requires missing socket bone '{}'",
                            started_id, socket_name,
                        ),
                    );
                }
            }
            self.action_rpg.melee.prev_weapon_base = None;
            self.action_rpg.melee.prev_weapon_tip = None;
            if let Some(sfx) = self.action_rpg.skill_sfx.get("melee.whoosh") {
                self.audio_mixer
                    .play_stereo_buffer(sfx, engine_audio::AudioBus::Sfx, 0.78, 0.78);
            }
            // Soft attack magnetism / assisted rotation toward locked or nearest enemy within 7m (§12)
            let aim_target = self
                .action_rpg
                .targeting
                .locked_target
                .and_then(|tid| enemy_candidates.iter().find(|e| e.0 == tid && e.2))
                .or_else(|| {
                    enemy_candidates
                        .iter()
                        .filter(|e| e.2 && e.1.distance(player_pos) < 7.0)
                        .min_by(|a, b| {
                            a.1.distance(player_pos)
                                .partial_cmp(&b.1.distance(player_pos))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                });
            if let Some(&(_, tpos, _)) = aim_target {
                let to_t = Vec3::new(tpos.x - player_pos.x, 0.0, tpos.z - player_pos.z)
                    .normalize_or_zero();
                if to_t.length_squared() > 0.01 {
                    let yaw = to_t.x.atan2(to_t.z);
                    self.player_ctrl.yaw = yaw;
                    player_rot = Quat::from_rotation_y(yaw);
                    player_fwd = to_t;
                    let pid_opt = self
                        .ctx
                        .world
                        .read()
                        .find_by_name(&self.action_rpg.player_entity_name)
                        .map(|e| e.id);
                    if let Some(pid) = pid_opt {
                        if let Some(pe) = self.ctx.world.write().get_mut(pid) {
                            pe.transform.rotation = player_rot;
                        }
                    }
                }
            }
        }

        // Compute True Bone-Socket Weapon Transform (`RightHand` when drawn, slung on back when sheathed, untouched when dropped in world!)
        let active_wpn = self.action_rpg.combat_ctrl.active_weapon_or_unarmed();
        let active_node = self
            .action_rpg
            .combat_ctrl
            .active_node_id
            .as_ref()
            .and_then(|nid| active_graph.nodes.get(nid));

        let mut curr_weapon_base = player_pos + Vec3::Y * 1.12;
        let mut curr_weapon_tip = curr_weapon_base + player_fwd * active_wpn.length_m;

        if let Some(ref carried_wpn) = self.action_rpg.combat_ctrl.weapon_in_inventory {
            if let Some(gid) = self.action_rpg.equipped_item_entity_id {
                let item_socket = self
                    .action_rpg
                    .equipped_item_def_id
                    .as_ref()
                    .and_then(|id| self.action_rpg.item_defs.get(id))
                    .and_then(|d| d.socket_attachment.as_ref());
                // When `item_socket` is present, `EquipmentAttachmentController` already evaluated the
                // authoritative weapon world transform + wall deflection + LeftHand off-hand IK!
                // Only run legacy fallback when no `socket_attachment` spec exists.
                if item_socket.is_none() || !self.action_rpg.melee.initialized_weapon_pose {
                    let (target_w_pos, target_w_rot) =
                        if self.action_rpg.combat_ctrl.weapon_drawn_in_hand {
                            let bone_name = item_socket
                                .map(|s| s.drawn_socket_bone.as_str())
                                .unwrap_or(&carried_wpn.socket_bone_hint);
                            let socket = self
                                .mannequin_skel
                                .find_socket_bone(bone_name)
                                .and_then(|i| self.action_rpg.socket_bone_globals.get(i).copied());
                            let (off, eul) = item_socket
                                .map(|s| (s.drawn_local_offset, s.drawn_local_euler_rad))
                                .unwrap_or((
                                    carried_wpn.grip_local_offset,
                                    carried_wpn.grip_local_euler_rad,
                                ));
                            engine_gameplay::advanced_combat::compute_bone_socket_transform(
                                player_pos,
                                player_rot,
                                player_scale,
                                socket,
                                off,
                                eul,
                            )
                        } else {
                            (
                                player_pos + player_rot * Vec3::new(-0.14, 1.16, -0.22),
                                player_rot * Quat::from_rotation_z(-0.55),
                            )
                        };
                    let blend = if active_node.is_some() {
                        (dt * 38.0).clamp(0.0, 1.0)
                    } else {
                        (dt * 16.0).clamp(0.0, 1.0)
                    };
                    if !self.action_rpg.melee.initialized_weapon_pose {
                        self.action_rpg.melee.current_weapon_pos = target_w_pos;
                        self.action_rpg.melee.current_weapon_rot = target_w_rot;
                        self.action_rpg.melee.initialized_weapon_pose = true;
                    } else {
                        self.action_rpg.melee.current_weapon_pos = self
                            .action_rpg
                            .melee
                            .current_weapon_pos
                            .lerp(target_w_pos, blend);
                        self.action_rpg.melee.current_weapon_rot = self
                            .action_rpg
                            .melee
                            .current_weapon_rot
                            .slerp(target_w_rot, blend);
                    }
                    if let Some(ge) = self.ctx.world.write().get_mut(gid) {
                        ge.transform.position = self.action_rpg.melee.current_weapon_pos;
                        ge.transform.rotation = self.action_rpg.melee.current_weapon_rot;
                        ge.active = self.action_rpg.active_vehicle_id.is_none();
                    }
                }
                if is_armed {
                    let wpn_axis =
                        (self.action_rpg.melee.current_weapon_rot * Vec3::Y).normalize_or_zero();
                    curr_weapon_base = self.action_rpg.melee.current_weapon_pos - wpn_axis * 0.36;
                    curr_weapon_tip =
                        self.action_rpg.melee.current_weapon_pos + wpn_axis * carried_wpn.length_m;
                }
            }
        }
        if !is_armed {
            if let Some(node) = active_node {
                // Use the attack's actual named socket, including either hand or foot.
                let limb_mat = self
                    .mannequin_skel
                    .find_socket_bone(&node.socket_bone)
                    .and_then(|i| self.action_rpg.socket_bone_globals.get(i).copied());
                let (limb_pos, _) = engine_gameplay::advanced_combat::compute_bone_socket_transform(
                    player_pos,
                    player_rot,
                    player_scale,
                    limb_mat,
                    [0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0],
                );
                curr_weapon_base = player_pos + Vec3::Y * 1.05;
                curr_weapon_tip = limb_pos + player_fwd * 0.55;
            }
        }

        // Active-Frame Swept Capsule Hitbox vs Humanoid Hurtboxes (zero phantom hits, zero tunneling, zero double-hits!)
        if let Some(tr) = self.niagara.vfx.weapon_trails.get_mut("ProtagonistWeapon") {
            tr.samples.clear();
        }
        if let Some(node) = active_node.cloned() {
            if node.is_hitbox_active(self.action_rpg.combat_ctrl.node_elapsed_s) {
                let mut hurtboxes = Vec::with_capacity(self.zombie_enemies.len() * 3);
                for (idx, z) in self.zombie_enemies.iter().enumerate() {
                    if z.alive {
                        hurtboxes.extend(
                            engine_gameplay::advanced_combat::CharacterHurtbox::humanoid_set(
                                1000 + idx as u64,
                                z.loco.position,
                            ),
                        );
                    }
                }

                let hit_radius = if is_armed { 0.48 } else { 0.42 };
                self.action_rpg.active_swept_capsule_viz =
                    Some((curr_weapon_base, curr_weapon_tip, hit_radius));
                let prev_base = self
                    .action_rpg
                    .melee
                    .prev_weapon_base
                    .unwrap_or(curr_weapon_base);
                let prev_tip = self
                    .action_rpg
                    .melee
                    .prev_weapon_tip
                    .unwrap_or(curr_weapon_tip);
                self.action_rpg.melee.prev_weapon_base = Some(curr_weapon_base);
                self.action_rpg.melee.prev_weapon_tip = Some(curr_weapon_tip);
                let swept_hits = engine_gameplay::advanced_combat::evaluate_swept_capsule_hits(
                    1,
                    prev_base,
                    curr_weapon_base,
                    prev_tip,
                    curr_weapon_tip,
                    hit_radius,
                    node.max_targets,
                    &hurtboxes,
                    &mut self.action_rpg.combat_ctrl.hit_targets_this_swing,
                );

                for sh in swept_hits {
                    self.action_rpg.combat_ctrl.hit_confirmed = true;
                    let idx = (sh.target_id - 1000) as usize;
                    let loc_zone =
                        engine_gameplay::unified_combat::LocalizedHitZone::from_hurtbox(sh.zone);
                    let is_crit = loc_zone
                        == engine_gameplay::unified_combat::LocalizedHitZone::Head
                        || self.action_rpg.next_rand_01() < 0.18;
                    let wpn_scale = active_wpn.base_damage / 24.0;
                    let (mat_scale, mat_tag) =
                        engine_gameplay::advanced_combat::compute_material_combat_feedback(
                            active_wpn.material,
                            engine_physics::materials::MaterialKind::Flesh,
                            &self.physics.material_interactions,
                        );
                    let dmg = (node.base_damage
                        * wpn_scale
                        * mat_scale.clamp(0.75, 1.5)
                        * loc_zone.damage_multiplier()
                        * if is_crit { 1.35 } else { 1.0 })
                    .round()
                    .max(8.0);
                    self.action_rpg.event_tracer.record(
                        self.action_rpg.interaction_system.sim_time_s,
                        "CombatHit",
                        "Player",
                        format!(
                            "Hit '{}' [{:?}, {}] -> {:.0} dmg",
                            self.zombie_enemies[idx].display_name, loc_zone, mat_tag, dmg
                        ),
                    );
                    let _ = mat_scale;
                    let z_pos = self.zombie_enemies[idx].loco.position;
                    let push = Vec3::new(z_pos.x - player_pos.x, 0.0, z_pos.z - player_pos.z)
                        .normalize_or_zero();

                    // Route through `take_damage` so enemy plays full HitReaction, releases AI token, and plays Death animation onto ground!
                    let (_, died) = self.zombie_enemies[idx].take_damage(
                        &self.ctx,
                        dmg,
                        push * (node.knockback_force * 0.25),
                        player_pos,
                        &mut self.combat_coordinator,
                    );

                    let is_heavy = node.base_damage >= 35.0;
                    let sfx_key = if is_crit {
                        "melee.hit_crit"
                    } else if is_heavy {
                        "melee.hit_heavy"
                    } else {
                        "melee.hit_light"
                    };
                    if let Some(sfx) = self.action_rpg.skill_sfx.get(sfx_key) {
                        self.audio_mixer.play_stereo_buffer(
                            sfx,
                            engine_audio::AudioBus::Sfx,
                            0.92,
                            0.92,
                        );
                    }

                    let impact_pt = sh.impact_point;
                    // Orient SdfRing / shockwave burst directly toward the active camera so it renders as a
                    // crisp Tekken-style radial impact instead of an edge-on horizontal line!
                    let to_camera = (self.camera.position - impact_pt).normalize_or_zero();
                    let impact_normal = if to_camera.length_squared() > 0.01 {
                        to_camera
                    } else {
                        Vec3::Z
                    };
                    let hit_vfx = if is_armed {
                        &self.action_rpg.vfx_bindings.weapon_hit_vfx
                    } else if is_heavy {
                        &self.action_rpg.vfx_bindings.heavy_hit_vfx
                    } else {
                        &self.action_rpg.vfx_bindings.light_hit_vfx
                    };
                    let impact_params = engine_render::niagara::assets::NiagaraUserParams {
                        impact_normal,
                        intensity: if is_crit {
                            1.65
                        } else if is_heavy {
                            1.45
                        } else {
                            1.25
                        },
                        ..Default::default()
                    };
                    let _ = self.niagara.vfx.spawn_system_at_location(
                        hit_vfx,
                        impact_pt,
                        if is_crit {
                            1.35
                        } else if is_heavy {
                            1.15
                        } else {
                            1.0
                        },
                        "CombatHitVfx",
                        Some(impact_params.clone()),
                    );
                    if is_crit || is_heavy {
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            &self.action_rpg.vfx_bindings.critical_hit_vfx,
                            impact_pt,
                            if is_crit { 1.30 } else { 0.92 },
                            "CombatCritShockwave",
                            Some(impact_params),
                        );
                    }
                    if died {
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            &self.action_rpg.vfx_bindings.enemy_death_vfx,
                            z_pos + Vec3::Y * 0.9,
                            1.15,
                            "EnemyDefeatVfx",
                            Some(engine_render::niagara::assets::NiagaraUserParams {
                                impact_normal,
                                ..Default::default()
                            }),
                        );
                    }

                    self.camera.shake_intensity =
                        self.camera.shake_intensity.max(node.camera_shake);
                    self.action_rpg.melee.hitstop_remaining_s = node.hitstop_s;
                    self.action_rpg.progression.energy = (self.action_rpg.progression.energy + 6.0)
                        .min(self.action_rpg.progression.max_energy);
                    self.action_rpg.record_combo_hit(&node.display_name, dmg);

                    let (fct_txt, fct_kind, fct_scale) = if is_crit {
                        (
                            format!("{:.0} CRITICO!", dmg),
                            crate::action_rpg_pie::CombatTextKind::Critical,
                            1.32,
                        )
                    } else if is_heavy {
                        (
                            format!("{:.0}", dmg),
                            crate::action_rpg_pie::CombatTextKind::Heavy,
                            1.14,
                        )
                    } else {
                        (
                            format!("{:.0}", dmg),
                            crate::action_rpg_pie::CombatTextKind::Normal,
                            1.0,
                        )
                    };
                    self.action_rpg.spawn_fct(
                        impact_pt + Vec3::Y * 0.45,
                        fct_txt,
                        fct_kind,
                        fct_scale,
                    );

                    if died {
                        self.action_rpg.enemies_defeated += 1;
                        self.action_rpg.progression.grant_xp(60);
                        let _ = self.action_rpg.player_progression.grant_xp(
                            60,
                            &mut self.action_rpg.player_combatant.attributes,
                            Some(&mut self.action_rpg.player_skill_tree),
                        );
                        let _ = self.action_rpg.mission_director.notify_trigger(
                            &engine_gameplay::factions_progression::MissionTrigger::EnemyDefeated {
                                faction_or_archetype: None,
                            },
                        );
                        self.action_rpg.spawn_fct(
                            impact_pt + Vec3::Y * 0.95,
                            "+60 ESP",
                            crate::action_rpg_pie::CombatTextKind::EnergyGain,
                            1.05,
                        );
                    }
                }
            }
        }

        // Signature Skills ([1]..[4]) — E is reserved for Contextual Interaction!
        let trigger_slot = if self
            .action_rpg
            .edge_trigger(1, self.keys_held.contains(&KeyCode::Digit1))
        {
            Some(1)
        } else if self
            .action_rpg
            .edge_trigger(2, self.keys_held.contains(&KeyCode::Digit2))
        {
            Some(2)
        } else if self
            .action_rpg
            .edge_trigger(3, self.keys_held.contains(&KeyCode::Digit3))
        {
            Some(3)
        } else if self
            .action_rpg
            .edge_trigger(4, self.keys_held.contains(&KeyCode::Digit4))
        {
            Some(4)
        } else {
            None
        };

        // Advance previously cast abilities every gameplay frame. Hits are only emitted by the
        // action asset while its active window overlaps this frame, never at button-press time.
        if let Some((ability, hits)) =
            self.action_rpg
                .tick_pending_ability(dt, player_pos, player_fwd, &enemy_candidates)
        {
            let slot = self
                .action_rpg
                .abilities
                .iter()
                .position(|candidate| candidate.attack_id == ability.attack_id)
                .unwrap_or(0);
            for (combatant_id, damage, impulse) in hits {
                let Some(idx) = combatant_id
                    .checked_sub(1000)
                    .and_then(|value| usize::try_from(value).ok())
                else {
                    continue;
                };
                let Some(enemy) = self.zombie_enemies.get(idx) else {
                    continue;
                };
                if !enemy.alive {
                    continue;
                }

                // Use the shared damage pipeline, then pass its resolved value into the existing
                // character reaction/death path so health and animation stay in sync.
                let mut target_attributes = engine_gameplay::gas::AttributeSet::default();
                target_attributes.define(engine_gameplay::gas::AttributeDef {
                    id: "Health".into(),
                    base_value: enemy.hp,
                    min_value: 0.0,
                    max_value: enemy.max_hp.max(enemy.hp),
                    regen_per_sec: 0.0,
                });
                let mut tag_registry = engine_gameplay::foundation::GameplayTagRegistry::new();
                let physical_tag = tag_registry.register("Damage.Physical");
                let target_id = enemy.entity_id.as_u128() as u64;
                let mut request =
                    engine_gameplay::damage_resolution::CombatDamageRequest::from_attack(
                        &ability,
                        self.action_rpg
                            .combat_ctrl
                            .entity_uid
                            .wrapping_add(target_id),
                        self.action_rpg.combat_ctrl.entity_uid,
                        target_id,
                        "Physical",
                        "Body",
                        vec![physical_tag],
                        impulse,
                        false,
                        1.5,
                    );
                request.context.base_damage = damage;
                request.impulse = impulse;
                request.context.physical_impulse = impulse.length();
                let resolution = request.resolve(
                    &engine_gameplay::combat::DamagePipeline::default(),
                    &tag_registry,
                    &engine_gameplay::foundation::GameplayTagContainer::default(),
                    &mut target_attributes,
                );
                let final_damage = resolution.result.final_damage;
                if final_damage <= 0.0 {
                    continue;
                }

                let z_pos = self.zombie_enemies[idx].loco.position;
                let impact_pt = z_pos + Vec3::Y * 1.15;
                let to_camera = (self.camera.position - impact_pt).normalize_or_zero();
                let impact_normal = if to_camera.length_squared() > 0.01 {
                    to_camera
                } else {
                    Vec3::Z
                };
                let (_, died) = self.zombie_enemies[idx].take_damage(
                    &self.ctx,
                    final_damage,
                    impulse,
                    player_pos,
                    &mut self.combat_coordinator,
                );
                let hit_vfx = if slot >= 3 {
                    "NS_Hit_Energy"
                } else if slot == 2 {
                    "NS_Hit_Weapon"
                } else {
                    "NS_Hit_Kick"
                };
                let _ = self.niagara.vfx.spawn_system_at_location(
                    hit_vfx,
                    impact_pt,
                    if slot == 4 { 1.45 } else { 1.2 },
                    "AbilityHitVfx",
                    Some(engine_render::niagara::assets::NiagaraUserParams {
                        impact_normal,
                        intensity: if slot == 4 { 1.8 } else { 1.5 },
                        ..Default::default()
                    }),
                );
                self.action_rpg.melee.hitstop_remaining_s = ability.hitstop_s;
                self.camera.shake_intensity =
                    self.camera.shake_intensity.max(ability.camera_shake * 0.45);
                if let Some(sfx) = ability
                    .audio_tag
                    .as_ref()
                    .and_then(|tag| self.action_rpg.skill_sfx.get(tag))
                    .or_else(|| self.action_rpg.skill_sfx.get(&ability.attack_id))
                {
                    self.audio_mixer.play_stereo_buffer(
                        sfx,
                        engine_audio::AudioBus::Sfx,
                        0.95,
                        0.95,
                    );
                }
                let kind = if slot >= 3 {
                    crate::action_rpg_pie::CombatTextKind::Energy
                } else {
                    crate::action_rpg_pie::CombatTextKind::Heavy
                };
                self.action_rpg.spawn_fct(
                    z_pos + Vec3::Y * 1.9,
                    format!("{:.0}", final_damage),
                    kind,
                    if slot == 4 { 1.4 } else { 1.15 },
                );
                if died {
                    self.action_rpg.enemies_defeated += 1;
                    self.action_rpg.progression.grant_xp(60);
                }
            }
        }

        if let Some(slot) = trigger_slot {
            if let Some((ab, _)) =
                self.action_rpg
                    .try_cast_ability(slot, player_pos, player_fwd, &enemy_candidates)
            {
                if let Some(sfx) = self.action_rpg.skill_sfx.get(&ab.attack_id) {
                    self.audio_mixer.play_stereo_buffer(
                        sfx,
                        engine_audio::AudioBus::Sfx,
                        0.95,
                        0.95,
                    );
                }
                let burst_origin = player_pos + Vec3::Y * 1.15 + player_fwd * 1.05;
                let to_cam = (self.camera.position - burst_origin).normalize_or_zero();
                let cam_normal = if to_cam.length_squared() > 0.01 {
                    to_cam
                } else {
                    Vec3::Z
                };
                let bound_vfx = self
                    .action_rpg
                    .vfx_bindings
                    .skill_slot_vfx
                    .get(slot.saturating_sub(1))
                    .map(|s| s.as_str())
                    .unwrap_or("NS_Skill_MetalGrowl");
                match slot {
                    // Slot 1: Montante Devastante — rising Tekken uppercut burst facing camera + forward lunge!
                    1 => {
                        self.player_ctrl.position += player_fwd * 0.55;
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            bound_vfx,
                            burst_origin + Vec3::Y * 0.25,
                            1.35,
                            "SkillSlot_1_Uppercut",
                            Some(engine_render::niagara::assets::NiagaraUserParams {
                                impact_normal: cam_normal,
                                intensity: 1.65,
                                ..Default::default()
                            }),
                        );
                    }
                    // Slot 2: Fendente Power-Chord — electric guitar shock-arc + high-voltage sparks!
                    2 => {
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            bound_vfx,
                            burst_origin,
                            1.45,
                            "SkillSlot_2_PowerChord",
                            Some(engine_render::niagara::assets::NiagaraUserParams {
                                impact_normal: cam_normal,
                                intensity: 1.75,
                                ..Default::default()
                            }),
                        );
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            "NS_Anime_StylizedLightning",
                            burst_origin + player_fwd * 0.85,
                            1.15,
                            "SkillSlot_2_Arc",
                            None,
                        );
                    }
                    // Slot 3: Onda Growl Metal — 360° ground acoustic shockwave ring + sonic blast + dust wave!
                    3 => {
                        let center = player_pos + Vec3::Y * 0.28;
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            bound_vfx,
                            center,
                            1.55,
                            "SkillSlot_3_GrowlGroundRing",
                            Some(engine_render::niagara::assets::NiagaraUserParams {
                                impact_normal: Vec3::Y,
                                intensity: 1.85,
                                ..Default::default()
                            }),
                        );
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            "NS_Hit_Shockwave",
                            player_pos + Vec3::Y * 1.25,
                            1.45,
                            "SkillSlot_3_GrowlSonicFront",
                            Some(engine_render::niagara::assets::NiagaraUserParams {
                                impact_normal: cam_normal,
                                intensity: 1.55,
                                ..Default::default()
                            }),
                        );
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            "NS_Hit_LandingDust",
                            player_pos + Vec3::Y * 0.12,
                            2.2,
                            "SkillSlot_3_GrowlDust",
                            None,
                        );
                    }
                    // Slot 4: Urlo dei Dannati (Ultimate) — apocalyptic 360° shockwave + crimson pillar + lightning + cracks!
                    4 => {
                        let center = player_pos + Vec3::Y * 0.25;
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            bound_vfx,
                            center,
                            1.85,
                            "SkillSlot_4_UltimateRing",
                            Some(engine_render::niagara::assets::NiagaraUserParams {
                                impact_normal: Vec3::Y,
                                intensity: 2.2,
                                ..Default::default()
                            }),
                        );
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            "NS_Anime_EnergyPillar",
                            player_pos + Vec3::Y * 0.2,
                            1.55,
                            "SkillSlot_4_UltimatePillar",
                            None,
                        );
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            "NS_Anime_StylizedLightning",
                            player_pos + Vec3::Y * 1.4,
                            1.75,
                            "SkillSlot_4_UltimateLightning",
                            None,
                        );
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            "NS_Hit_CracksDecal",
                            player_pos + Vec3::Y * 0.04,
                            1.8,
                            "SkillSlot_4_UltimateCracks",
                            None,
                        );
                    }
                    _ => {
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            bound_vfx,
                            burst_origin,
                            1.25,
                            format!("SkillSlot_{}", slot),
                            Some(engine_render::niagara::assets::NiagaraUserParams {
                                impact_normal: cam_normal,
                                ..Default::default()
                            }),
                        );
                    }
                }
                // Damage / spark nearby Destructible props (e.g. Cassa_Amplificatore_Metal) on heavy/AoE skills!
                let prop_radius = if slot == 4 {
                    10.0
                } else if slot == 3 {
                    7.0
                } else {
                    3.5
                };
                let destructible_hits: Vec<(engine_core::world::EntityId, Vec3)> = {
                    let w = self.ctx.world.read();
                    w.entities
                        .values()
                        .filter(|e| e.active && e.tags.contains("Destructible"))
                        .filter(|e| e.transform.position.distance(player_pos) <= prop_radius)
                        .map(|e| (e.id, e.transform.position))
                        .collect()
                };
                for (did, dpos) in destructible_hits {
                    let _ = self.niagara.vfx.spawn_system_at_location(
                        "NS_Debris_MetalSparks",
                        dpos + Vec3::Y * 0.65,
                        1.25,
                        "DestructibleSkillHit",
                        None,
                    );
                    if slot >= 3 {
                        if let Some(de) = self.ctx.world.write().get_mut(did) {
                            de.active = false;
                        }
                        // Real 3D Convex Polyhedral Voronoi Fracture + Dynamic Physics Shards!
                        let seeds = [
                            Vec3::new(-0.22, 0.25, -0.18),
                            Vec3::new(0.24, 0.20, 0.15),
                            Vec3::new(-0.15, -0.22, 0.22),
                            Vec3::new(0.20, -0.18, -0.20),
                            Vec3::new(0.0, 0.30, 0.02),
                        ];
                        let shards = engine_physics::voronoi_fracture::voronoi_fracture_box(
                            Vec3::splat(0.45),
                            &seeds,
                            2400.0,
                        );
                        let mut gc =
                            engine_physics::voronoi_fracture::GeometryCollection::from_shards(
                                shards, 12.0,
                            );
                        let _ = gc.apply_impact(Vec3::ZERO, 120.0, 1.5);
                        let shard_mat = self
                            .ctx
                            .materials
                            .read()
                            .get("mat_iron_dark")
                            .cloned()
                            .unwrap_or_else(|| {
                                engine_core::material::Material::preset(
                                    "shard_iron",
                                    engine_core::material::PhysicalSurfaceType::Metal,
                                )
                            });
                        for (si, shard) in gc.shards.iter().take(5).enumerate() {
                            let offset = shard.center_of_mass + Vec3::new(0.0, 0.55, 0.0);
                            let sid = {
                                let mut w = self.ctx.world.write();
                                let mut se = engine_core::world::Entity::new(format!(
                                    "VoronoiShard_{}_{}",
                                    did, si
                                ));
                                se.transform.position = dpos + offset;
                                se.transform.scale = Vec3::splat(0.26);
                                se.mesh = Some("cube".into());
                                se.material = Some("mat_iron_dark".into());
                                se.tags.insert("NoSave".into());
                                se.persistence_policy =
                                    engine_core::persistence_id::PersistencePolicy::Temporary;
                                w.spawn(se)
                            };
                            let dir =
                                (offset.normalize_or_zero() + Vec3::Y * 0.85).normalize_or_zero();
                            self.physics.add_mesh_aabb_collider_with_material(
                                sid,
                                dpos + offset,
                                glam::Quat::IDENTITY,
                                Vec3::splat(0.26),
                                engine_core::mesh::Aabb {
                                    min: Vec3::splat(-0.5),
                                    max: Vec3::splat(0.5),
                                },
                                engine_physics::BodyKind::Dynamic,
                                &shard_mat,
                            );
                            self.physics
                                .apply_impulse(sid, dir * (14.0 + si as f32 * 3.5));
                        }
                        let _ = self.niagara.vfx.spawn_system_at_location(
                            "NS_Debris_Rubble",
                            dpos + Vec3::Y * 0.5,
                            1.2,
                            "DestructibleShatter",
                            None,
                        );
                        self.audio_mixer
                            .play_surface_impact(engine_core::material::PhysicalSurfaceType::Metal);
                    }
                }
                self.camera.shake_intensity =
                    self.camera.shake_intensity.max(ab.camera_shake * 0.48);
            }
        }

        if !self.action_rpg.quest_completed
            && self.action_rpg.enemies_total > 0
            && self.action_rpg.enemies_defeated >= self.action_rpg.enemies_total
        {
            self.action_rpg.quest_completed = true;
            let lvls = self.action_rpg.progression.grant_xp(250);
            if let Some(sfx) = self.action_rpg.skill_sfx.get("ui.level_up") {
                self.audio_mixer
                    .play_stereo_buffer(sfx, engine_audio::AudioBus::Ui, 0.90, 0.90);
            }
            self.show_toast(format!(
                "MISSIONE COMPLETATA: {}! (+250 ESP, +{} LIV)",
                self.action_rpg.quest_title, lvls
            ));
        }
    }
}

#[cfg(test)]
mod runtime_vehicle_articulation_tests {
    use super::*;

    #[test]
    fn pie_steps_saved_door_state_into_child_transform() {
        let mut world = engine_core::world::World::default();
        let vehicle_id = world.spawn(Entity::new("RuntimeVehicle"));
        let mut prefab = engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab::build_reference_automobile();
        assert!(prefab.set_part_open("door_front_left", true));
        let door = prefab
            .parts
            .iter()
            .find(|part| part.id == "door_front_left")
            .unwrap();
        let mut part_entity = Entity::new("RuntimeDoor");
        part_entity.parent = Some(vehicle_id);
        part_entity
            .components
            .insert("VehiclePartId".into(), serde_json::json!("door_front_left"));
        let part_entity_id = world.spawn(part_entity);
        world.get_mut(vehicle_id).unwrap().components.insert(
            "VehiclePrefabState".into(),
            serde_json::to_value(&prefab).unwrap(),
        );

        step_vehicle_prefab_entities(&mut world, 0.25);

        let updated = serde_json::from_value::<
            engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab,
        >(
            world.get(vehicle_id).unwrap().components["VehiclePrefabState"].clone()
        )
        .unwrap();
        let articulation = updated
            .parts
            .iter()
            .find(|part| part.id == "door_front_left")
            .unwrap()
            .articulation
            .as_ref()
            .unwrap();
        assert!(articulation.current_deg > 0.0);
        assert!(
            world
                .get(part_entity_id)
                .unwrap()
                .transform
                .rotation
                .dot(Quat::IDENTITY)
                .abs()
                < 0.999
        );
        assert!(
            door.articulation.as_ref().unwrap().current_deg == 0.0,
            "the serialized source prefab remains immutable"
        );
    }

    #[test]
    fn part_interaction_selects_door_then_first_movable_component() {
        use engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab as Prefab;
        let car = Prefab::build_reference_automobile();
        let bus = Prefab::build_reference_urban_bus();
        let motorcycle = Prefab::build_reference_motorcycle();
        let scooter = Prefab::build_reference_electric_scooter();
        assert_eq!(
            preferred_articulated_vehicle_part(&car),
            Some("door_front_left")
        );
        assert_eq!(
            preferred_articulated_vehicle_part(&bus),
            Some("door_front_double")
        );
        assert_eq!(
            preferred_articulated_vehicle_part(&motorcycle),
            Some("kickstand_side")
        );
        assert_eq!(
            preferred_articulated_vehicle_part(&scooter),
            Some("folding_stem_hinge")
        );
    }

    #[test]
    fn driving_profile_uses_vehicle_prefab_spec_seat_wheels_and_cameras() {
        use engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab as Prefab;
        let prefabs = [
            Prefab::build_reference_automobile(),
            Prefab::build_reference_urban_bus(),
            Prefab::build_reference_motorcycle(),
            Prefab::build_reference_electric_scooter(),
        ];
        for prefab in prefabs {
            let (spec, asset, cameras) = vehicle_runtime_profile(&prefab);
            assert_eq!(spec.kind, prefab.base.spec.kind);
            assert_eq!(spec.mass_kg, prefab.base.mass_kg);
            assert_eq!(
                asset.driver_seat().unwrap().local_pos,
                prefab.base.driver_seat().unwrap().local_pos
            );
            assert_eq!(asset.wheels.len(), prefab.base.wheels.len());
            assert_eq!(cameras.len(), prefab.cameras.len());
            let half = glam::Vec3::from_array(spec.collision_half_extents_m);
            assert!(half.is_finite() && half.min_element() > 0.0);
        }
    }
}

#[cfg(test)]
mod locomotion_input_basis_tests {
    use super::*;

    #[test]
    fn camera_relative_right_input_uses_rh_screen_right_for_camera_forward() {
        assert_eq!(camera_relative_wish(Vec3::Z, 0.0, 1.0), Vec3::NEG_X);
        assert_eq!(camera_relative_wish(Vec3::NEG_Z, 0.0, 1.0), Vec3::X);
        assert_eq!(camera_relative_wish(Vec3::Z, 1.0, 0.0), Vec3::Z);
        assert_eq!(camera_relative_wish(Vec3::ZERO, 1.0, 0.0), Vec3::NEG_Z);
    }

    #[test]
    fn only_full_body_montage_root_motion_drives_the_motor() {
        let mut graph = engine_animation::runtime_graph::UnifiedAnimGraph::default();
        graph.play_montage_with_root_motion(
            "rooted",
            engine_animation::runtime_graph::MontageLayerSlot::FullBody,
            0.6,
            0.05,
            0.05,
            1.0,
            true,
            RootMotionMode::ExtractHorizontal,
        );
        assert_eq!(
            root_motion_mode_for_motor(&graph, false),
            RootMotionMode::ExtractHorizontal
        );
        assert_eq!(
            root_motion_mode_for_motor(&graph, true),
            RootMotionMode::InPlace
        );
        graph.play_montage_with_root_motion(
            "upper",
            engine_animation::runtime_graph::MontageLayerSlot::UpperBody,
            0.6,
            0.05,
            0.05,
            1.0,
            false,
            RootMotionMode::ExtractFull3D,
        );
        assert_eq!(
            root_motion_mode_for_motor(&graph, false),
            RootMotionMode::InPlace
        );
    }
}

fn active_scene_camera<'w>(world: &'w engine_core::world::World, name: &str) -> Option<&'w Entity> {
    world.find_by_name(name).filter(|entity| entity.active)
}

fn scene_camera_trigger_rank(
    trigger: &engine_core::world::TriggerComponent,
    transform: &engine_core::world::Transform,
    player_pos: Vec3,
    is_current: bool,
    was_fired: bool,
) -> Option<(i32, bool)> {
    // One-shot state blocks re-entry; a trigger that still owns the camera can be retained.
    if trigger.one_shot && was_fired && !is_current {
        return None;
    }

    let half = transform.scale.abs().max(Vec3::splat(0.6)) * 0.5;
    let margin = if is_current {
        trigger.hysteresis_margin.max(0.0)
    } else {
        0.0
    };
    let local_pos = transform.rotation.inverse() * (player_pos - transform.position);
    let inside = local_pos.x.abs() <= half.x + margin
        && local_pos.y.abs() <= half.y + margin + 0.5
        && local_pos.z.abs() <= half.z + margin;
    inside.then_some((trigger.priority, is_current))
}

#[cfg(test)]
mod scene_camera_director_tests {
    use super::*;
    use engine_core::world::{Transform, TriggerComponent, World};

    #[test]
    fn fired_one_shot_is_preferred_at_equal_priority_until_actual_exit() {
        let trigger = TriggerComponent {
            priority: 7,
            one_shot: true,
            revert_on_exit: true,
            hysteresis_margin: 0.1,
            ..Default::default()
        };
        let transform = Transform::default();
        let current =
            scene_camera_trigger_rank(&trigger, &transform, Vec3::new(0.55, 0.0, 0.0), true, true);
        assert_eq!(current, Some((7, true)));
        assert!(
            current > scene_camera_trigger_rank(&trigger, &transform, Vec3::ZERO, false, false)
        );
        assert_eq!(
            scene_camera_trigger_rank(&trigger, &transform, Vec3::X, true, true),
            None
        );
        assert_eq!(
            scene_camera_trigger_rank(&trigger, &transform, Vec3::ZERO, false, true),
            None
        );
    }

    #[test]
    fn inactive_and_removed_targets_do_not_own_the_follow_camera() {
        let mut world = World::default();
        let target = world.spawn(Entity::new("LinkedCamera"));
        assert!(active_scene_camera(&world, "LinkedCamera").is_some());

        world.get_mut(target).unwrap().active = false;
        assert!(active_scene_camera(&world, "LinkedCamera").is_none());
        world.despawn(target).unwrap();
        assert!(active_scene_camera(&world, "LinkedCamera").is_none());
    }
}

impl EditorApp {
    fn release_scene_camera_ownership(&mut self) {
        let owned_plate = self.scene_cam_director.loaded_plate_key.is_some();
        let fired_one_shots = std::mem::take(&mut self.scene_cam_director.fired_one_shots);
        self.scene_cam_director.reset();
        self.scene_cam_director.fired_one_shots = fired_one_shots;
        if owned_plate {
            if let Some(renderer) = self.renderer.as_mut() {
                renderer.prerendered_mode = false;
            }
        }
    }

    /// Evaluates all placed `TriggerVolume` -> `CameraActor` links in the active World during PIE:
    /// - Exact OBB trigger overlap detection with priority, hysteresis, one-shot & revert-on-exit
    /// - Supports both `Fixed` (static Resident Evil angle) and `LookAtPlayer` (semi-moving tracking with yaw/pitch clamp)
    /// - Smoothly blends (`blend_time_sec`) or hard-cuts (`0.0s`)
    /// - Automatically loads/unloads each camera's Pre-Rendered 2D Background Plate + Depth Map!
    /// Returns `true` when an entity-placed `CameraActor` is actively driving `self.camera`.
    #[allow(dead_code)]
    pub(crate) fn step_scene_camera_director(&mut self, dt: f32) -> bool {
        use engine_core::world::{CameraComponent, EntityId, SceneCameraMode};

        let player_p = self.player_ctrl.position + Vec3::new(0.0, 0.90, 0.0);

        // 1. Scan all active camera triggers & initial cameras in the World
        let (winning_trigger, initial_cam_name, has_any_linked_system) = {
            let w = self.ctx.world.read();
            let mut best_trig: Option<(i32, bool, EntityId, String, bool, bool)> = None; // (priority, is_current, tid, cam_name, revert, one_shot)
            let mut best_init: Option<(i32, String)> = None;
            let mut has_system = false;

            for ent in w.entities.values() {
                if !ent.active {
                    continue;
                }
                if let Some(ref cam) = ent.camera {
                    if cam.is_initial_camera {
                        has_system = true;
                        if best_init
                            .as_ref()
                            .map(|(p, _)| cam.priority > *p)
                            .unwrap_or(true)
                        {
                            best_init = Some((cam.priority, ent.name.clone()));
                        }
                    }
                }
                if let Some(ref trig) = ent.trigger {
                    let Some(ref linked_cam) = trig.linked_camera else {
                        continue;
                    };
                    if linked_cam.is_empty() || active_scene_camera(&w, linked_cam).is_none() {
                        continue;
                    }
                    has_system = true;
                    let is_current = self.scene_cam_director.active_trigger_id == Some(ent.id);
                    let was_fired =
                        trig.one_shot && self.scene_cam_director.fired_one_shots.contains(&ent.id);
                    let Some(rank) = scene_camera_trigger_rank(
                        trig,
                        &ent.transform,
                        player_p,
                        is_current,
                        was_fired,
                    ) else {
                        continue;
                    };
                    if best_trig
                        .as_ref()
                        .is_none_or(|(priority, current, ..)| rank > (*priority, *current))
                    {
                        best_trig = Some((
                            rank.0,
                            rank.1,
                            ent.id,
                            linked_cam.clone(),
                            trig.revert_on_exit,
                            trig.one_shot,
                        ));
                    }
                }
            }
            (best_trig, best_init.map(|(_, n)| n), has_system)
        };

        if !has_any_linked_system {
            self.release_scene_camera_ownership();
            return false;
        }

        // 2. Resolve active camera name transitions
        let mut switched_cam = false;
        if let Some((_, _, tid, cam_name, _, one_shot)) = winning_trigger {
            if self.scene_cam_director.active_camera_name.as_deref() != Some(cam_name.as_str()) {
                self.scene_cam_director.previous_camera_name =
                    self.scene_cam_director.active_camera_name.clone();
                self.scene_cam_director.active_camera_name = Some(cam_name);
                switched_cam = true;
            }
            self.scene_cam_director.active_trigger_id = Some(tid);
            if one_shot {
                self.scene_cam_director.fired_one_shots.insert(tid);
            }
        } else {
            // Player is outside all camera triggers: check if exited trigger had `revert_on_exit`
            if let Some(prev_tid) = self.scene_cam_director.active_trigger_id.take() {
                let should_revert = self
                    .ctx
                    .world
                    .read()
                    .get(prev_tid)
                    .and_then(|e| e.trigger.as_ref())
                    .map(|t| t.revert_on_exit)
                    .unwrap_or(false);
                if should_revert {
                    if let Some(prev_cam) = self.scene_cam_director.previous_camera_name.take() {
                        self.scene_cam_director.active_camera_name = Some(prev_cam);
                        switched_cam = true;
                    } else {
                        self.release_scene_camera_ownership();
                        return false;
                    }
                }
            }
            if self.scene_cam_director.active_camera_name.is_none() {
                if let Some(init_name) = initial_cam_name {
                    self.scene_cam_director.active_camera_name = Some(init_name);
                    switched_cam = true;
                }
            }
        }

        // 3. Read active CameraActor transform & CameraComponent
        let cam_snapshot: Option<(Vec3, Quat, CameraComponent)> = {
            let w = self.ctx.world.read();
            self.scene_cam_director
                .active_camera_name
                .as_deref()
                .and_then(|name| active_scene_camera(&w, name))
                .map(|e| {
                    (
                        e.transform.position,
                        e.transform.rotation,
                        e.camera.clone().unwrap_or_default(),
                    )
                })
        };
        let Some((cam_pos, base_rot, cam_c)) = cam_snapshot else {
            self.release_scene_camera_ownership();
            return false;
        };

        // 4. Handle smooth blend start & Pre-Rendered Plate + Depth Map switching
        if switched_cam {
            if cam_c.blend_time_sec > 0.01 {
                self.scene_cam_director.blend_from = Some((
                    self.camera.position,
                    self.camera.target,
                    self.camera.fov_degrees,
                ));
                self.scene_cam_director.blend_elapsed = 0.0;
                self.scene_cam_director.blend_duration = cam_c.blend_time_sec;
            } else {
                self.scene_cam_director.blend_from = None;
                self.scene_cam_director.blend_duration = 0.0;
            }
            self.scene_cam_director.current_rot = Some(base_rot);
        }

        let desired_plate_key =
            if cam_c.use_prerendered && !cam_c.prerendered_plate_path.trim().is_empty() {
                Some(format!(
                    "{}|{}",
                    cam_c.prerendered_plate_path.trim(),
                    cam_c.depth_map_path.trim()
                ))
            } else {
                None
            };
        if self.scene_cam_director.loaded_plate_key != desired_plate_key {
            self.scene_cam_director.loaded_plate_key = desired_plate_key.clone();
            if let Some(r) = self.renderer.as_mut() {
                if cam_c.use_prerendered && !cam_c.prerendered_plate_path.trim().is_empty() {
                    let ws = crate::packager::resolve_workspace_root();
                    let pp = {
                        let p = std::path::PathBuf::from(cam_c.prerendered_plate_path.trim());
                        if p.is_absolute() {
                            p
                        } else {
                            ws.join(p)
                        }
                    };
                    let dp = if cam_c.depth_map_path.trim().is_empty() {
                        None
                    } else {
                        let p = std::path::PathBuf::from(cam_c.depth_map_path.trim());
                        Some(if p.is_absolute() { p } else { ws.join(p) })
                    };
                    r.prerendered_mode = true;
                    let _ = r.load_prerendered_plate(&pp, dp.as_deref());
                } else {
                    r.prerendered_mode = false;
                }
            }
        }

        // 5. Compute desired Camera target (`Fixed` vs `LookAtPlayer` semi-moving rotation)
        let desired_rot = match cam_c.mode {
            SceneCameraMode::Fixed => base_rot,
            SceneCameraMode::LookAtPlayer => {
                let aim_pt = self.player_ctrl.position + Vec3::new(0.0, cam_c.target_offset_y, 0.0);
                let to_player = (aim_pt - cam_pos).normalize_or_zero();
                if to_player.length_squared() > 1e-4 {
                    // Convert world direction into camera's base local frame so yaw/pitch clamp works at any angle!
                    let local_dir = (base_rot.inverse() * to_player).normalize_or_zero();
                    let rel_yaw = (-local_dir.x).atan2(-local_dir.z);
                    let rel_pitch = local_dir.y.clamp(-0.999, 0.999).asin();
                    let max_y = cam_c.max_yaw_deg.clamp(1.0, 180.0).to_radians();
                    let max_p = cam_c.max_pitch_deg.clamp(1.0, 85.0).to_radians();
                    let clamped_rel = Quat::from_euler(
                        glam::EulerRot::YXZ,
                        rel_yaw.clamp(-max_y, max_y),
                        rel_pitch.clamp(-max_p, max_p),
                        0.0,
                    );
                    let target_q = (base_rot * clamped_rel).normalize();
                    let prev_q = self.scene_cam_director.current_rot.unwrap_or(base_rot);
                    let alpha = (1.0 - (-cam_c.tracking_speed.max(0.5) * dt.clamp(0.0, 0.1)).exp())
                        .clamp(0.0, 1.0);
                    let smoothed = prev_q.slerp(target_q, alpha).normalize();
                    self.scene_cam_director.current_rot = Some(smoothed);
                    smoothed
                } else {
                    base_rot
                }
            }
        };

        let fwd = (desired_rot * -Vec3::Z).normalize_or_zero();
        let target_pos = cam_pos;
        let target_look = cam_pos + fwd * 5.0;
        let target_fov = cam_c.fov_degrees.clamp(20.0, 110.0);

        // 6. Apply transition blend (or instant cut)
        if let Some((from_p, from_t, from_fov)) = self.scene_cam_director.blend_from {
            self.scene_cam_director.blend_elapsed += dt.clamp(0.0, 0.1);
            let u = (self.scene_cam_director.blend_elapsed
                / self.scene_cam_director.blend_duration.max(0.01))
            .clamp(0.0, 1.0);
            let ease = u * u * (3.0 - 2.0 * u);
            self.camera.position = from_p.lerp(target_pos, ease);
            self.camera.target = from_t.lerp(target_look, ease);
            self.camera.fov_degrees = from_fov + (target_fov - from_fov) * ease;
            if u >= 1.0 {
                self.scene_cam_director.blend_from = None;
            }
        } else {
            self.camera.position = target_pos;
            self.camera.target = target_look;
            self.camera.fov_degrees = target_fov;
        }

        true
    }
}
