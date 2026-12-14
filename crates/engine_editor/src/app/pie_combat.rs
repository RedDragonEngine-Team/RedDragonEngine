//! PIE Lifecycle (Snapshot/Restore, PlayerStart) & Survival Horror Pistol Combat (`app/pie_combat.rs`).
//! Extracted from `character_rig.rs` to keep every module focused, modular, and well under 1,000 lines.

use crate::EditorApp;
use engine_core::world::{Entity, EntityId, Transform};
use glam::{Quat, Vec3};

impl EditorApp {
    /// Fires Remy's pistol in Survival Horror PIE mode:
    /// - Plays `Shooting` skeletal animation clip with fast blend
    /// - Triggers synthesized gunshot audio, muzzle-flash point light & camera recoil shake
    /// - Performs a forward 3D raycast to detect hits on world targets/enemies
    pub(crate) fn fire_horror_pistol(&mut self) {
        if !self.horror_weapon_enabled || !self.pie_active {
            return;
        }
        if !self.horror_pistol_equipped {
            self.show_toast(
                "Nessuna arma equipaggiata! Premi [Tab / I] per equipaggiare la Pistola.",
            );
            return;
        }
        if self.shoot_anim_timer > 0.18 {
            return; // Respect pistol fire-rate cooldown
        }
        if self.horror_ammo == 0 {
            self.show_toast("Out of ammo! Press [R] to reload (12 rounds)");
            return;
        }
        self.horror_ammo -= 1;
        #[cfg(feature = "plugin_survival_horror")]
        {
            self.remake_inventory.sync_ammo_from_game(self.horror_ammo);
        }

        // 1. Trigger `Shooting` animation on Remy
        let clip_dur = self
            .mannequin_clips
            .get("Shooting")
            .map(|c| c.duration.clamp(0.28, 1.2))
            .unwrap_or(0.45);
        self.mannequin_sm.blend_from_state = Some(self.mannequin_sm.current_state.clone());
        self.mannequin_sm.blend_elapsed = 0.0;
        self.mannequin_sm.blend_duration = 0.06;
        self.mannequin_sm.current_state = "Shooting".into();
        self.mannequin_sm.current_time = 0.0;
        self.shoot_anim_timer = clip_dur;

        // 2. Gunshot MetaSound SFX + recoil camera shake
        let sfx = engine_audio::MetaSoundPatch::preset_explosion();
        let _ = self.audio_mixer.play_patch_pitched(
            &sfx,
            &std::collections::HashMap::new(),
            0.72,
            0.72,
            2.35,
        );
        self.camera.shake_intensity = 0.14;

        // 3. Spawn brief Muzzle Flash light & originate 3D LineTrace directly from the tip of the 3D pistol barrel!
        let player_fwd = (self.player_ctrl.rotation() * Vec3::Z).normalize_or_zero();
        let muzzle_pos = self.pistol_muzzle_pos.unwrap_or_else(|| {
            self.player_ctrl.position + Vec3::new(0.0, 1.38, 0.0) + player_fwd * 0.75
        });
        let fwd = if self.mannequin_sm.current_state == "Aim"
            || self.mannequin_sm.current_state == "Shooting"
        {
            player_fwd
        } else {
            self.pistol_muzzle_dir.unwrap_or(player_fwd)
        };
        {
            let mut w = self.ctx.world.write();
            if let Some(existing) = w.find_by_name("MuzzleFlash_FX").map(|e| e.id) {
                if let Some(e) = w.get_mut(existing) {
                    e.transform.position = muzzle_pos;
                    e.active = true;
                }
            } else {
                let flash = Entity::new("MuzzleFlash_FX")
                    .with_class("PointLight")
                    .with_transform(Transform::from_xyz(
                        muzzle_pos.x,
                        muzzle_pos.y,
                        muzzle_pos.z,
                    ))
                    .with_light(engine_core::world::LightComponent::point(
                        [1.0, 0.78, 0.35],
                        9.0,
                        7.5,
                    ));
                w.spawn(flash);
            }
        }
        self.muzzle_flash_timer = 0.075;

        // 3b. Emit AI Perception Hearing stimulus (gunshot) to all enemies in the level!
        let shot_stim = engine_gameplay::enemy_ai::PerceptionStimulus {
            kind: engine_gameplay::enemy_ai::StimulusKind::Hearing { loudness: 1.2 },
            location: self.player_ctrl.position,
        };
        for z in &mut self.zombie_enemies {
            z.push_stimulus(shot_stim);
        }

        // 4. Forward 3D raycast hit detection (check all live BP_ZombieEnemy instances first, then static props)
        let mut zombie_hit: Option<(String, f32, f32, bool, f32)> = None;
        let mut best_z_idx: Option<(usize, f32)> = None;
        {
            let w = self.ctx.world.read();
            for (zi, z) in self.zombie_enemies.iter().enumerate() {
                if !z.alive {
                    continue;
                }
                let zpos = w
                    .get(z.entity_id)
                    .map(|e| e.transform.position)
                    .unwrap_or(Vec3::ZERO);
                let z_center = zpos + Vec3::new(0.0, 1.05, 0.0);
                let to_z = z_center - muzzle_pos;
                let proj = to_z.dot(fwd);
                if proj > 0.2 && proj < best_z_idx.map(|(_, d)| d).unwrap_or(35.0) {
                    let perp_sq = (to_z - fwd * proj).length_squared();
                    if perp_sq <= 0.90 * 0.90 {
                        best_z_idx = Some((zi, proj));
                    }
                }
            }
        }
        if let Some((zi, dist)) = best_z_idx {
            let z = &mut self.zombie_enemies[zi];
            let zname = z.display_name.clone();
            let zmax = z.max_hp;
            let (rem_hp, died) = z.take_damage(
                &self.ctx,
                34.0,
                fwd,
                self.player_ctrl.position,
                &mut self.combat_coordinator,
            );
            zombie_hit = Some((zname, rem_hp, zmax, died, dist));
        }

        let msg = if let Some((zname, rem_hp, zmax, died, dist)) = zombie_hit {
            if died {
                format!(
                    "{} ELIMINATED ({:.1}m)! | Ammo: {}/15",
                    zname, dist, self.horror_ammo
                )
            } else {
                format!(
                    "HIT {}! (-34 HP | HP: {:.0}/{:.0} | {:.1}m) | Ammo: {}/15",
                    zname, rem_hp, zmax, dist, self.horror_ammo
                )
            }
        } else {
            let mut hit_name: Option<String> = None;
            let mut best_t = 35.0_f32;
            {
                let w = self.ctx.world.read();
                for e in w.entities.values() {
                    if !e.active
                        || e.mesh.is_none()
                        || e.class_name == "PlayerStart"
                        || e.tags.iter().any(|t| {
                            t == "Player"
                                || t == "RemyPart"
                                || t == "ZombiePart"
                                || t == "PlayerStart"
                        })
                    {
                        continue;
                    }
                    let to_e = e.transform.position - muzzle_pos;
                    let proj = to_e.dot(fwd);
                    if proj > 0.2 && proj < best_t {
                        let perp_sq = (to_e - fwd * proj).length_squared();
                        let rad = e.transform.scale.abs().max_element().max(0.75) * 0.7;
                        if perp_sq <= rad * rad {
                            best_t = proj;
                            hit_name = Some(e.name.clone());
                        }
                    }
                }
            }
            if let Some(target) = hit_name {
                format!(
                    "BANG! Hit '{}' ({:.1}m) | Ammo: {}/12",
                    target, best_t, self.horror_ammo
                )
            } else {
                format!("BANG! | Ammo: {}/12  ([R] Reload)", self.horror_ammo)
            }
        };
        self.ctx.logger.info("SurvivalHorror", &msg);
        self.show_toast(msg);
    }

    /// Spawns a UE5-style `PlayerStart` actor (visible in Editor, hidden during PIE; spawns player on Play!).
    pub(crate) fn spawn_player_start(&mut self, pos: Vec3, rot: Quat) -> EntityId {
        {
            let mut mats = self.ctx.materials.write();
            if mats.get("player_start_ue5").is_none() {
                let mut m = engine_core::material::Material::preset(
                    "player_start_ue5",
                    engine_core::material::PhysicalSurfaceType::Custom,
                );
                m.base_color = [0.16, 0.62, 1.0, 0.92];
                m.emissive = [0.12, 0.55, 1.0];
                m.emissive_strength = 0.65;
                m.roughness = 0.35;
                mats.insert(m);
            }
        }
        {
            let mut reg = self.ctx.classes.write();
            if reg.get("PlayerStart").is_none() {
                let mut cls = engine_core::actor_class::ClassDef::new(
                    "PlayerStart",
                    Some("Actor"),
                    engine_core::actor_class::ClassCategory::Custom,
                    "UE5 Player Start: marks where the Player spawns when entering Play-In-Editor (PIE).",
                );
                cls.icon = "PS".into();
                cls.color = [40, 158, 255];
                reg.register(cls);
            }
        }
        let mut w = self.ctx.world.write();
        let count = w
            .entities
            .values()
            .filter(|e| e.class_name == "PlayerStart")
            .count();
        let name = if count == 0 {
            "PlayerStart".to_string()
        } else {
            format!("PlayerStart_{}", count + 1)
        };
        w.spawn(
            Entity::new(name)
                .with_class("PlayerStart")
                .with_transform(Transform {
                    position: Vec3::new(pos.x, pos.y + 0.9, pos.z),
                    rotation: rot,
                    scale: Vec3::new(0.55, 1.8, 0.55),
                })
                .with_mesh("cube", "player_start_ue5")
                .with_tag("PlayerStart"),
        )
    }

    /// Sets visibility (`active`) of `Remy_Player` and all its `RemyPart` children.
    pub(crate) fn set_player_visible_in_world(&self, visible: bool) {
        let mut w = self.ctx.world.write();
        let player_root = w.find_by_name("Remy_Player").map(|e| e.id);
        for e in w.entities.values_mut() {
            let is_player_root = player_root.is_some_and(|pid| e.id == pid);
            let is_player_child = player_root.is_some_and(|pid| e.parent == Some(pid));
            if e.name == "Remy_Pistol" {
                e.active = visible && self.horror_pistol_equipped;
            } else if is_player_root || is_player_child || e.tags.iter().any(|t| t == "RemyPart") {
                e.active = visible;
            }
        }
    }

    /// Called when entering Play-In-Editor (PIE): snapshots the entire Editor World & Camera
    /// (so Stop PIE restores every actor, enemy & transform cleanly like UE5/Unity), hides `PlayerStart`
    /// markers, and spawns/positions `Remy_Player` at the active `PlayerStart`.
    pub(crate) fn enter_pie_at_player_start(&mut self) {
        let loaded_project_profile = match self
            .character_debug
            .load_project_movement_profile(&self.current_project.project_dir())
        {
            Ok(loaded) => {
                self.character_debug
                    .apply_profile_to_controller(&mut self.player_ctrl);
                if loaded {
                    self.ctx.logger.info(
                        "CharacterProfile",
                        format!(
                            "Loaded project movement profile '{}'",
                            self.character_debug.profile.profile_id
                        ),
                    );
                }
                loaded
            }
            Err(error) => {
                self.character_debug
                    .apply_profile_to_controller(&mut self.player_ctrl);
                self.ctx.logger.error(
                    "CharacterProfile",
                    format!(
                        "Could not load project movement profile; keeping editor preset: {error}"
                    ),
                );
                false
            }
        };
        // Always apply project engine settings & character Blueprint speeds on EVERY PIE entry
        // (including "Nuova Partita" & respawn when `pie_snapshot` is already `Some`), so
        // `preset_humanoid_athletic()` (5.6/9.2 m/s) can NEVER overwrite `BP_HorrorSurvivor`!
        if !loaded_project_profile {
            self.player_ctrl
                .apply_engine_settings(&self.engine_settings);
        }
        self.character_debug.last_synced_bp_sig = 0;
        self.sync_character_blueprint_to_controller();
        if self.pie_snapshot.is_none() {
            let world_clone = self.ctx.world.read().clone();
            self.pie_snapshot = Some(crate::PieSceneSnapshot {
                world: world_clone,
                active_level_path: self.active_level_path.clone(),
                level_name: self.current_project.level_name.clone(),
                cam_pos: self.camera.position,
                cam_target: self.camera.target,
                cam_fov: self.camera.fov_degrees,
                player_pos: self.player_ctrl.position,
                player_yaw: self.player_ctrl.yaw,
                player_cam_yaw: self.player_ctrl.cam_yaw,
                player_cam_pitch: self.player_ctrl.cam_pitch,
                player_cam_distance: self.player_ctrl.cam_distance,
                #[cfg(feature = "plugin_survival_horror")]
                remake_inventory: self.remake_inventory.clone(),
            });
            let initial_max_hp = if self.action_rpg.enabled {
                self.action_rpg.player_combatant.max_health()
            } else {
                100.0
            };
            self.player_hp = initial_max_hp;
            self.action_rpg
                .player_combatant
                .attributes
                .set_base("Health", initial_max_hp);
            self.horror_ammo = 12;
            self.shoot_anim_timer = 0.0;
            self.muzzle_flash_timer = 0.0;
            self.combat_coordinator = engine_gameplay::enemy_ai::CombatCoordinator::new(
                self.engine_settings.max_attack_tokens.max(1),
            );
            // Sync all Rapier3D physics bodies to current World transforms before entering PIE
            {
                let w = self.ctx.world.read();
                for e in w.entities.values() {
                    self.physics.set_body_transform(
                        e.id,
                        e.transform.position,
                        e.transform.rotation,
                    );
                }
            }
            self.invalidate_collision_cache();
        }
        self.scene_cam_director.reset();

        let start_tf = {
            let mut w = self.ctx.world.write();
            let mut found: Option<(Vec3, Quat)> = None;
            for e in w.entities.values_mut() {
                if e.class_name == "PlayerStart" || e.tags.iter().any(|t| t == "PlayerStart") {
                    if found.is_none() {
                        let mut spawn_pos = e.transform.position;
                        spawn_pos.y -= 0.9; // PlayerStart marker is centered over the character feet.
                        found = Some((spawn_pos, e.transform.rotation));
                    }
                    e.active = false;
                }
            }
            found
        };

        let show_third_person_body = self.player_ctrl.scheme
            != engine_gameplay::player_controller::ControlScheme::FirstPerson;
        self.set_player_visible_in_world(show_third_person_body);

        let (mut pos, rot, from_player_start) = if let Some((p, r)) = start_tf {
            (p, r, true)
        } else {
            let fallback = {
                let w = self.ctx.world.read();
                w.find_by_name("Remy_Player")
                    .map(|e| (e.transform.position, e.transform.rotation))
            }
            .unwrap_or((self.player_ctrl.position, self.player_ctrl.rotation()));
            (fallback.0, fallback.1, false)
        };
        let floor_y = if self.physics.metrics().total_colliders > 0 {
            self.physics
                .probe_ground_surface(Vec3::new(pos.x, pos.y + 0.9, pos.z), 0.12, 2.2, None)
                .map(|hit| hit.point.y)
                .unwrap_or(pos.y)
        } else {
            self.sample_scene_floor_y(pos.x, pos.z)
        };
        if !from_player_start || (pos.y - floor_y).abs() < 0.45 {
            pos.y = floor_y;
        }
        let (yaw, _, _) = rot.to_euler(glam::EulerRot::YXZ);
        self.player_ctrl.ground_y = floor_y;
        self.player_ctrl.position = pos;
        self.player_ctrl.velocity_y = 0.0;
        self.player_ctrl.velocity_xz = Vec3::ZERO;
        self.player_ctrl.external_velocity = Vec3::ZERO;
        self.player_ctrl.last_landing_impact_speed = 0.0;
        self.player_ctrl.grounded = (pos.y - floor_y).abs() <= 0.05;
        self.player_ctrl.yaw = yaw;
        self.character_debug.reset_runtime_for_pie(pos);
        self.pie_prev_player_pose = None;
        self.pie_prev_player_yaw = yaw;
        self.pie_smoothed_foot_ik_weight = 0.92;
        self.pie_landing_elapsed_s = 10.0;
        self.character_debug.motor.yaw_rad = yaw;
        self.character_debug.motor.grounded = self.player_ctrl.grounded;
        if self.player_ctrl.scheme
            == engine_gameplay::player_controller::ControlScheme::FirstPerson
        {
            self.player_ctrl.cam_yaw = yaw;
            self.player_ctrl.cam_pitch = 0.0;
        }
        self.mannequin_speed = 0.0;
        self.mannequin_sm.current_state = "Idle".into();
        self.mannequin_sm.current_time = 0.0;
        self.mannequin_sm.blend_from_state = None;
        self.mannequin_sm.blend_elapsed = 0.0;
        self.mannequin_sm.set_param("Speed", 0.0);
        let init_poses =
            self.mannequin_sm
                .update(0.0, &self.mannequin_clips, &self.mannequin_skel, None);
        let init_mats = self.mannequin_skel.compute_skin_matrices(&init_poses);
        if let Some(r) = self.renderer.as_mut() {
            for (mesh_key, base_mesh, _) in &self.player_rig_parts {
                r.queue_skin_pose(mesh_key, base_mesh, &init_mats);
            }
        }
        {
            let mut w = self.ctx.world.write();
            if let Some(pid) = w.find_by_name("Remy_Player").map(|e| e.id) {
                if let Some(pe) = w.get_mut(pid) {
                    pe.transform.position = pos;
                    pe.transform.rotation = self.player_ctrl.rotation();
                }
            }
        }
        if from_player_start {
            self.ctx.logger.info(
                "PlayerStart",
                format!(
                    "Spawned Remy_Player at PlayerStart ({:.2}, {:.2}, {:.2})",
                    pos.x, pos.y, pos.z
                ),
            );
        }

        // UE5 Level-Driven Main Menu & UMG Lifecycle:
        // Execute `BeginPlay` on Actor Blueprints actually placed in the current level (e.g. `BP_MainMenu`
        // inside `MainMenu.scene.json` -> `CreateWidget(WBP_MainMenu) -> AddToViewport -> SetShowMouseCursor(true)`).
        // When playing `HotelRoom_204.scene.json` directly (no `BP_MainMenu` placed), enters gameplay immediately!
        #[cfg(feature = "plugin_survival_horror")]
        if self.current_project.template == "SurvivalHorror" {
            self.load_horror_saves_and_options();
            self.restore_horror_window_for_play();
            self.apply_horror_controls();
        }
        let placed_bp_names: std::collections::HashSet<String> = {
            let w = self.ctx.world.read();
            w.entities
                .values()
                .filter(|e| e.active)
                .flat_map(|e| [e.class_name.clone(), e.name.clone()])
                .collect()
        };
        {
            let mut bps = self.blueprints.write();
            let enabled = bps.enabled.clone();
            // Collect attached CustomBlueprintComponent classes from all placed Actor Blueprints
            // AND automatically include the active level's Level Blueprint (`BP_Level_<LevelName>`)!
            let mut active_bp_targets: std::collections::HashSet<String> = placed_bp_names.clone();
            let cur_lvl_clean: String = self
                .ctx
                .world
                .read()
                .level_name
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !cur_lvl_clean.is_empty() {
                active_bp_targets.insert(format!("BP_Level_{}", cur_lvl_clean));
                active_bp_targets.insert(format!("BP_Level_{}", cur_lvl_clean.replace('_', "")));
            }
            // UE5 GameMode & Default Pawn lifecycle: always execute `BeginPlay` on the active
            // Player Character Blueprint & GameMode Blueprint in gameplay levels (not pure MainMenu)!
            if !placed_bp_names.contains("BP_MainMenu") {
                if !self.engine_settings.default_game_mode.is_empty() {
                    active_bp_targets.insert(self.engine_settings.default_game_mode.clone());
                }
                let default_pawn_bp = match self.current_project.template.as_str() {
                    "SurvivalHorror" => "BP_HorrorSurvivor",
                    "FirstPerson" => "BP_FirstPersonCharacter",
                    "ThirdPerson" => "BP_ThirdPersonCharacter",
                    "StarterBase" => "BP_StarterCharacter",
                    _ => "BP_ThirdPersonCharacter",
                };
                active_bp_targets.insert(default_pawn_bp.to_string());
            }
            for (bp_name, graph) in &bps.graphs {
                if placed_bp_names.contains(bp_name) {
                    for comp in &graph.components {
                        if comp.kind
                            == engine_scripting::BlueprintComponentKind::CustomBlueprintComponent
                            && comp.visible
                            && !comp.asset_path.is_empty()
                        {
                            active_bp_targets.insert(comp.asset_path.clone());
                        }
                    }
                }
            }
            for (bp_name, graph) in &mut bps.graphs {
                if !*enabled.get(bp_name).unwrap_or(&true) {
                    continue;
                }
                if active_bp_targets.contains(bp_name) {
                    graph.execute_event("BeginPlay", 0.016, &self.ctx);
                }
            }
            bps.flush_pending_messages(&self.ctx);
        }
        self.process_pending_ui_bp_commands();

        // M50 Canonical Unified Gameplay & DragonUI Session in PIE (`WS02`, `WS68–WS85`)
        if self.current_project.template != "SurvivalHorror" && !self.horror_weapon_enabled {
            let content_dir = self.current_project.content_dir();
            if let Some(proj_root) = content_dir.parent() {
                if engine_gameplay::m50_unified_session::UnifiedGameplaySession::project_uses_unified_session(proj_root) {
                    self.m50_ui_backend
                        .set_project_root(Some(proj_root.to_path_buf()));
                    let mut sess = engine_gameplay::m50_unified_session::UnifiedGameplaySession::load_from_project_dir(
                        proj_root,
                        &self.ctx,
                        false,
                    );
                    let spawn_skeletal_npcs =
                        !sess.npcs.active_npcs.is_empty() || self.zombie_enemies.is_empty();
                    sess.ensure_world_entities_spawned(&self.ctx, Some(&mut self.physics), spawn_skeletal_npcs);
                    for (&actor_id, &eid) in &sess.interactable_world_entities {
                        if let Some(spec) = sess.interactable_specs.iter().find(|s| s.actor_id == actor_id) {
                            if spec.archetype == "Door" && !self.physics.has_body(eid) {
                                let scale = Vec3::from_array(spec.scale);
                                let pos = Vec3::from_array(spec.position) + Vec3::Y * (scale.y * 0.5);
                                self.physics.add_mesh_aabb_collider(
                                    eid,
                                    pos,
                                    Quat::IDENTITY,
                                    scale,
                                    engine_core::mesh::Aabb {
                                        min: -Vec3::splat(0.5),
                                        max: Vec3::splat(0.5),
                                    },
                                    engine_physics::BodyKind::Static,
                                );
                            }
                        }
                    }
                    self.m50_hot_reload.prime_from_project(proj_root);
                    if let Ok(declared) = engine_assets::player_clips::declared(&content_dir) {
                        let mut loaded = std::collections::HashSet::new();
                        for (tag, rel) in declared {
                            if engine_assets::player_clips::resolve_clip_source(&content_dir, &rel).is_ok() {
                                loaded.insert(tag);
                            }
                        }
                        sess.loaded_player_clips = Some(loaded);
                    }
                    self.m50_session = Some(sess);
                }
            }
        }

        // If no Main Menu widget was opened by the level's placed Blueprints, enter gameplay directly
        // (and auto-play any active `CutsceneActor` with `auto_play == true` placed in this level!).
        if !self.horror_main_menu.is_open() {
            let auto_cutscene = self
                .ctx
                .world
                .read()
                .entities
                .values()
                .find(|e| e.active && e.cutscene.as_ref().map(|c| c.auto_play).unwrap_or(false))
                .and_then(|e| e.cutscene.clone());
            if let Some(cs) = auto_cutscene {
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

    /// Processes queued UE5 UMG Blueprint commands (`AddToViewport`, `RemoveFromParent`, `SetShowMouseCursor`).
    pub(crate) fn process_pending_ui_bp_commands(&mut self) {
        let cmds: Vec<(String, String, bool)> = {
            let mut q = self.pending_ui_bp_commands.lock();
            if q.is_empty() {
                return;
            }
            std::mem::take(&mut *q)
        };
        for (op, wclass, flag) in cmds {
            match op.as_str() {
                "add" => match wclass.as_str() {
                    "WBP_MainMenu" => {
                        self.horror_main_menu.open_title();
                    }
                    "WBP_Inventory" => {
                        self.active_widget_name = "WBP_Inventory".into();
                        self.show_hud_overlay = true;
                    }
                    other => {
                        self.active_widget_name = other.to_string();
                        self.show_hud_overlay = true;
                    }
                },
                "remove" => match wclass.as_str() {
                    "WBP_MainMenu" => {
                        self.horror_main_menu.close();
                    }
                    "WBP_Inventory" => {
                        self.active_widget_name = "WBP_MainHUD".into();
                        if self.horror_weapon_enabled {
                            self.show_hud_overlay = false;
                        }
                    }
                    _ => {
                        self.show_hud_overlay = false;
                    }
                },
                "cursor" => {
                    self.set_pie_mouse_capture(!flag);
                }
                _ => {}
            }
        }
    }

    /// Called when exiting Play-In-Editor (PIE): fully restores the pre-PIE World snapshot,
    /// resets all `BP_ZombieEnemy` rigs, resets Player stats/anim and Editor camera.
    pub(crate) fn exit_pie_restore_player_start(&mut self) {
        self.horror_main_menu.close();
        self.m50_session = None;
        *self.ctx.dragon_input.write() = engine_core::dragon_input::DragonInput::new();
        self.horror_intro_cutscene.reset_session();
        self.scene_cam_director.reset();
        if let Some(r) = self.renderer.as_mut() {
            #[cfg(feature = "plugin_prerendered_bg")]
            if !self.prerendered_bg.enabled {
                r.prerendered_mode = false;
            }
            #[cfg(not(feature = "plugin_prerendered_bg"))]
            {
                r.prerendered_mode = false;
            }
        }
        if let Some(vehicle) = self.action_rpg.active_vehicle_id.take() {
            self.physics.end_kinematic_control(vehicle, Vec3::ZERO);
        }
        if let Some(snap) = self.pie_snapshot.take() {
            *self.ctx.world.write() = snap.world;
            self.active_level_path = snap.active_level_path;
            self.current_project.level_name = snap.level_name;
            self.rebuild_level_physics();
            self.camera.position = snap.cam_pos;
            self.camera.target = snap.cam_target;
            self.camera.fov_degrees = snap.cam_fov;
            self.camera.shake_intensity = 0.0;
            self.player_ctrl.position = snap.player_pos;
            self.player_ctrl.yaw = snap.player_yaw;
            self.player_ctrl.velocity_y = 0.0;
            self.player_ctrl.grounded = true;
            self.player_ctrl.cam_yaw = snap.player_cam_yaw;
            self.player_ctrl.cam_pitch = snap.player_cam_pitch;
            self.player_ctrl.cam_distance = snap.player_cam_distance;
            #[cfg(feature = "plugin_survival_horror")]
            {
                self.remake_inventory = snap.remake_inventory;
                self.horror_pistol_equipped = self
                    .remake_inventory
                    .equipped_weapon()
                    .map(|w| w.kind == plugin_survival_horror::RemakeItemKind::Handgun)
                    .unwrap_or(false);
            }
        }
        // Clear PIE-only locomotion authority and debug state together with the restored player.
        self.character_debug
            .reset_runtime_for_pie(self.player_ctrl.position);
        self.character_debug.motor.yaw_rad = self.player_ctrl.yaw;
        self.character_debug.motor.grounded = self.player_ctrl.grounded;
        self.action_rpg.reset_pickup_session();

        self.combat_coordinator = engine_gameplay::enemy_ai::CombatCoordinator::new(
            self.engine_settings.max_attack_tokens.max(1),
        );
        for z in &mut self.zombie_enemies {
            z.reset_for_editor(&self.ctx, self.renderer.as_mut());
        }

        let restored_max_hp = if self.action_rpg.enabled {
            self.action_rpg.player_combatant.max_health()
        } else {
            100.0
        };
        self.player_hp = restored_max_hp;
        self.action_rpg
            .player_combatant
            .attributes
            .set_base("Health", restored_max_hp);
        self.horror_ammo = 12;
        self.shoot_anim_timer = 0.0;
        self.muzzle_flash_timer = 0.0;
        self.horror_aim_pitch = 0.0;
        self.quick_turn_remaining = 0.0;
        self.pistol_muzzle_pos = None;
        self.pistol_muzzle_dir = None;
        self.mannequin_speed = 0.0;
        self.mannequin_sm.current_state = "Idle".into();
        self.mannequin_sm.current_time = 0.0;
        self.mannequin_sm.blend_from_state = None;
        self.mannequin_sm.blend_elapsed = 0.0;
        self.mannequin_sm.set_param("Speed", 0.0);
        let poses =
            self.mannequin_sm
                .update(0.0, &self.mannequin_clips, &self.mannequin_skel, None);
        let skin_mats = self.mannequin_skel.compute_skin_matrices(&poses);
        if let Some(r) = self.renderer.as_mut() {
            for (mesh_key, base_mesh, _) in &self.player_rig_parts {
                r.queue_skin_pose(mesh_key, base_mesh, &skin_mats);
            }
        }

        self.invalidate_collision_cache();

        let has_player_start = {
            let mut w = self.ctx.world.write();
            let mut any = false;
            for e in w.entities.values_mut() {
                if e.class_name == "PlayerStart" || e.tags.iter().any(|t| t == "PlayerStart") {
                    e.active = true;
                    any = true;
                }
            }
            any
        };
        if has_player_start {
            self.set_player_visible_in_world(false);
        }
        self.show_toast("■ Stop PIE — Scena, nemici e posizioni resettati allo stato iniziale");
        self.ctx.logger.info(
            "PIE",
            "Restored pre-PIE World snapshot, Zombie rigs & Editor camera",
        );
    }
}
