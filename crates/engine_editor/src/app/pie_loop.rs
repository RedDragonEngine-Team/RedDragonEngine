//! Play-In-Editor (PIE) & Live Simulation Tick Module (`app/pie_loop.rs`).
//! Extracted from `main.rs` for clean OOP modularity:
//! - PlayerController input, capsule wall sliding & stair step-up
//! - Single-pass obstacle gathering shared by Player + all `BP_ZombieEnemy` units
//! - Zombie AI attack damage feedback (camera shake + audio impact + BP Health sync)
//! - Multi-core `rayon` skeletal skinning with zero-stall in-place Vulkan vertex upload

use crate::EditorApp;
use engine_animation::{blend_layered_pose, sample_clip_normalized};
use engine_gameplay::collision::CharacterCollider;
use engine_gameplay::player_controller::PlayerInput;
use glam::{Mat4, Quat, Vec3};
use winit::keyboard::KeyCode;

impl EditorApp {
    /// Forces `cached_obstacles` to rebuild on the next tick (call after any transform/rotation/scale edit!).
    pub(crate) fn invalidate_collision_cache(&mut self) {
        self.cached_obstacles.clear();
        self.cached_obstacles_entity_count = usize::MAX;
    }

    /// Single source of truth for sampling the active level's walkable ground height at `(x, z)`.
    pub(crate) fn sample_scene_floor_y(&self, x: f32, z: f32) -> f32 {
        let (has_terrain, has_sponza) = {
            let w = self.ctx.world.read();
            (w.find_by_name("Floor_Terrain").is_some(), w.find_by_name("Sponza_Atrium").is_some())
        };
        if has_terrain {
            self.terrain.sample_height(x, z)
        } else if has_sponza {
            -0.025
        } else {
            0.0
        }
    }

    /// Steps the entire per-frame PIE, Editor Camera, Physics, AI, Blueprints & Skeletal Skinning loop.
    pub(crate) fn step_pie_and_simulation(&mut self, dt: f32) {
        // Gather world AABB obstacles with entity-count cache (avoids rebuilding static obstacle list every frame!)
        if self.pie_active || (self.playing && !self.zombie_enemies.is_empty()) {
            let ent_len = self.ctx.world.read().entities.len();
            if self.cached_obstacles_entity_count != ent_len {
                self.cached_obstacles =
                    CharacterCollider::gather_world_obstacles(&self.ctx.world.read(), &self.ctx.meshes.read());
                self.cached_obstacles_entity_count = ent_len;
            }
        }

        let remake_inv_paused = self.pie_active
            && self.horror_weapon_enabled
            && self.active_widget_name == "WBP_Inventory";

        if self.pie_active && !remake_inv_paused {
            self.sync_character_blueprint_to_controller();
            let raw_fwd = (self.keys_held.contains(&KeyCode::KeyW) as i32
                - self.keys_held.contains(&KeyCode::KeyS) as i32) as f32;
            let raw_right = (self.keys_held.contains(&KeyCode::KeyD) as i32
                - self.keys_held.contains(&KeyCode::KeyA) as i32) as f32;
            let sprint_held = self.keys_held.contains(&KeyCode::ShiftLeft)
                || self.keys_held.contains(&KeyCode::ShiftRight);

            let aiming_horror = self.horror_weapon_enabled
                && self.horror_pistol_equipped
                && self.right_mouse_down
                && self.quick_turn_remaining <= 0.01;

            // Classic Resident Evil Remake 180-degree Quick-Turn (`Q`)
            let mut input = PlayerInput {
                forward: if aiming_horror || self.quick_turn_remaining > 0.01 { 0.0 } else { raw_fwd },
                right: if self.quick_turn_remaining > 0.01 { 0.0 } else { raw_right },
                jump: !self.horror_weapon_enabled && self.keys_held.contains(&KeyCode::Space),
                sprint: sprint_held && raw_fwd > 0.0,
            };
            if self.quick_turn_remaining > 0.0 {
                let step = (std::f32::consts::PI / 0.36 * dt).min(self.quick_turn_remaining);
                self.player_ctrl.yaw += step;
                self.quick_turn_remaining = (self.quick_turn_remaining - step).max(0.0);
                input.forward = 0.0;
                input.right = 0.0;
            }
            // Authentic REmake 3-level Aim Pitch while holding Right-Click (W = Aim Up, S = Aim Down)
            let target_pitch = if aiming_horror { raw_fwd * 0.42 } else { 0.0 };
            self.horror_aim_pitch += (target_pitch - self.horror_aim_pitch) * (dt * 12.0).clamp(0.0, 1.0);

            // Sample true floor height under player (sculpted Terrain, Sponza courtyard, or flat floor)
            self.player_ctrl.ground_y =
                self.sample_scene_floor_y(self.player_ctrl.position.x, self.player_ctrl.position.z);

            let speed = self.player_ctrl.update(input, dt, &mut self.camera);
            let col = CharacterCollider::default().resolve_with_ground(
                self.player_ctrl.position,
                &self.cached_obstacles,
                self.player_ctrl.ground_y,
            );
            self.player_ctrl.position = col.position;
            self.player_ctrl.resolve_camera_collision(&mut self.camera, &self.cached_obstacles, dt);
            if col.grounded {
                self.player_ctrl.grounded = true;
                if self.player_ctrl.velocity_y < 0.0 {
                    self.player_ctrl.velocity_y = 0.0;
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
                if let engine_animation::horror_locomotion::LocomotionEvent::Footstep { camera_shake, .. } = *ev {
                    max_step_shake = max_step_shake.max(camera_shake);
                }
            }
            if max_step_shake > 0.0 {
                self.camera.shake_intensity = self.camera.shake_intensity.max(max_step_shake);
            }

            // Sync live gameplay state into `BPI_AnimationData` (`LocomotionData`) & Thread-Safe `AnimationBlueprint`!
            self.abp_locomotion_data.velocity = fwd_vec * speed;
            self.abp_locomotion_data.actor_rotation = self.player_ctrl.rotation();
            self.abp_locomotion_data.is_accelerating = speed > 0.15;
            self.abp_locomotion_data.is_in_air = !self.player_ctrl.grounded;
            self.abp_locomotion_data.stance = if aiming_horror {
                engine_animation::abp::CharacterStance::Aiming
            } else {
                engine_animation::abp::CharacterStance::Standing
            };
            let desired_layer = if self.horror_pistol_equipped { "ABP_Layer_Pistol" } else { "ABP_Layer_Unarmed" };
            if self.abp.active_layer.layer_name != desired_layer {
                let next_layer = if self.horror_pistol_equipped {
                    engine_animation::abp::AnimLayerSet::preset_pistol()
                } else {
                    engine_animation::abp::AnimLayerSet::preset_unarmed()
                };
                self.abp.link_anim_class_layers(next_layer, 0.16);
            }
            let cam_dist = self.camera.position.distance(self.player_ctrl.position);
            let _ = self.abp.evaluate(
                &self.mannequin_skel,
                &self.mannequin_clips,
                &self.abp_locomotion_data,
                dt,
                cam_dist,
                true,
                Some(&self.ctx),
            );

            // Resident Evil Remake Locomotion State Machine (supports both Tank & Modern movement!)
            if self.horror_weapon_enabled && self.shoot_anim_timer <= 0.0 {
                let is_tank = self.engine_settings.movement_mode == engine_core::settings::MovementMode::Tank;
                let moving_modern = !is_tank && (raw_fwd.abs() > 0.1 || raw_right.abs() > 0.1);
                let desired_state = if self.quick_turn_remaining > 0.01 {
                    "TurnRight"
                } else if aiming_horror && self.mannequin_sm.state_clips.contains_key("Aim") {
                    "Aim"
                } else if is_tank && raw_fwd < -0.1 && self.mannequin_sm.state_clips.contains_key("WalkBack") {
                    "WalkBack"
                } else if (raw_fwd > 0.1 || moving_modern) && sprint_held && self.mannequin_sm.state_clips.contains_key("Run") {
                    "Run"
                } else if raw_fwd > 0.1 || moving_modern {
                    "Walk"
                } else if is_tank && raw_right < -0.1 && self.mannequin_sm.state_clips.contains_key("TurnLeft") {
                    "TurnLeft"
                } else if is_tank && raw_right > 0.1 && self.mannequin_sm.state_clips.contains_key("TurnRight") {
                    "TurnRight"
                } else {
                    "Idle"
                };
                if self.mannequin_sm.current_state != desired_state {
                    let blend_dur = match (self.mannequin_sm.current_state.as_str(), desired_state) {
                        (_, "Aim") | ("Aim", _) => 0.11,
                        (_, "TurnLeft") | (_, "TurnRight") => 0.12,
                        _ => 0.16,
                    };
                    self.mannequin_sm.blend_from_state = Some(self.mannequin_sm.current_state.clone());
                    self.mannequin_sm.blend_elapsed = 0.0;
                    self.mannequin_sm.blend_duration = blend_dur;
                    self.mannequin_sm.current_state = desired_state.into();
                    self.mannequin_sm.current_time = 0.0;
                }
            } else if !self.horror_weapon_enabled {
                // Standard ThirdPerson / Starter locomotion: smooth Jump & Fall transitions + landing recovery!
                let airborne = !self.player_ctrl.grounded;
                let cur_state = self.mannequin_sm.current_state.as_str();
                if airborne {
                    let target_air = if self.player_ctrl.velocity_y < -1.5
                        && (cur_state != "Jump" || self.mannequin_sm.current_time > 0.45)
                        && self.mannequin_sm.state_clips.contains_key("Fall")
                    {
                        "Fall"
                    } else if cur_state != "Fall" && self.mannequin_sm.state_clips.contains_key("Jump") {
                        "Jump"
                    } else {
                        cur_state
                    };
                    if cur_state != target_air {
                        self.mannequin_sm.blend_from_state = Some(self.mannequin_sm.current_state.clone());
                        self.mannequin_sm.blend_elapsed = 0.0;
                        self.mannequin_sm.blend_duration = 0.12;
                        self.mannequin_sm.current_state = target_air.into();
                        self.mannequin_sm.current_time = 0.0;
                    }
                } else if cur_state == "Jump" || cur_state == "Fall" {
                    let land_target = if speed > 5.8 {
                        "Run"
                    } else if speed > 0.25 {
                        "Walk"
                    } else {
                        "Idle"
                    };
                    self.mannequin_sm.blend_from_state = Some(self.mannequin_sm.current_state.clone());
                    self.mannequin_sm.blend_elapsed = 0.0;
                    self.mannequin_sm.blend_duration = 0.14;
                    self.mannequin_sm.current_state = land_target.into();
                    self.mannequin_sm.current_time = 0.0;
                }
            }
            let mut w = self.ctx.world.write();
            let player_id = w
                .find_by_name("Remy_Player")
                .or_else(|| w.find_by_name("SK_Mannequin_01"))
                .map(|e| e.id);
            if let Some(pid) = player_id {
                if let Some(e) = w.get_mut(pid) {
                    e.transform.position = self.player_ctrl.position;
                    e.transform.rotation = self.player_ctrl.rotation();
                }
            }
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
            let npc_id = self.ctx.world.read().find_by_name(&self.npc_agent.entity_name).map(|e| e.id);
            if let Some(nid) = npc_id {
                let cur = self.ctx.world.read().get(nid).map(|e| e.transform.position).unwrap_or(Vec3::ZERO);
                let (new_pos, yaw, moving) = self.npc_agent.step(cur, dt);
                if moving {
                    if let Some(e) = self.ctx.world.write().get_mut(nid) {
                        e.transform.position = new_pos;
                        e.transform.rotation = Quat::from_rotation_y(yaw);
                    }
                }
            }
        }

        self.ctx.profiler.begin_frame();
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
                self.blueprints.write().tick_all(dt, &self.ctx);
            }
            self.niagara.update_with_camera(dt, self.camera.position);
            if !self.niagara.vfx.exported_events.is_empty() {
                let events = std::mem::take(&mut self.niagara.vfx.exported_events);
                for ev in events {
                    self.ctx.hooks.do_action(
                        &ev.hook_name,
                        "niagara",
                        &serde_json::json!({
                            "system": ev.system_name,
                            "pos": [ev.position.x, ev.position.y, ev.position.z],
                            "vel": [ev.velocity.x, ev.velocity.y, ev.velocity.z],
                        }),
                    );
                }
            }
            self.plugins.update_all(&self.ctx, dt);

            // Update all BP_ZombieEnemy instances with reused scratch buffers (zero per-frame Vec reallocations!)
            if self.pie_active && !remake_inv_paused && self.engine_settings.ai_enabled {
                let player_eid = self.ctx.world.read().find_by_name("Remy_Player").map(|e| e.id);
                self.zombie_pos_scratch.clear();
                {
                    let w = self.ctx.world.read();
                    for z in &self.zombie_enemies {
                        if z.alive {
                            if let Some(e) = w.get(z.entity_id) {
                                self.zombie_pos_scratch.push((z.entity_id, e.transform.position));
                            }
                        }
                    }
                }
                let mut attacker_hit: Option<(usize, String)> = None;
                for (zi, z) in self.zombie_enemies.iter_mut().enumerate() {
                    self.zombie_allies_scratch.clear();
                    for &(id, p) in &self.zombie_pos_scratch {
                        if id != z.entity_id {
                            self.zombie_allies_scratch.push(p);
                        }
                    }
                    if z.update(
                        &self.ctx,
                        self.renderer.as_mut(),
                        player_eid,
                        self.player_ctrl.position,
                        &self.zombie_allies_scratch,
                        &self.cached_obstacles,
                        &mut self.combat_coordinator,
                        dt,
                    ) {
                        attacker_hit = Some((zi, z.display_name.clone()));
                    }
                }
                if let Some((zi, attacker)) = attacker_hit {
                    // Check Resident Evil Remake Defensive Item Auto-Counter (Dagger / Flash Grenade)!
                    if let Some(def_item) = self.horror_weapon_enabled
                        .then(|| self.remake_inventory.trigger_defensive_counter())
                        .flatten()
                    {
                        self.camera.shake_intensity = 0.16;
                        let fwd = (self.player_ctrl.rotation() * Vec3::Z).normalize_or_zero();
                        let (rem_hp, died) = self.zombie_enemies[zi].take_damage(
                            &self.ctx,
                            55.0,
                            fwd,
                            self.player_ctrl.position,
                            &mut self.combat_coordinator,
                        );
                        if died {
                            self.show_toast(format!("DEFENSIVE COUNTER ({}) — {} ELIMINATED!", def_item.display_name(), attacker));
                        } else {
                            self.show_toast(format!("DEFENSIVE COUNTER ({})! {} pushed back ({:.0} HP)", def_item.display_name(), attacker, rem_hp));
                        }
                    } else {
                        self.camera.shake_intensity = 0.22;
                        let impact = engine_audio::MetaSoundPatch::preset_surface_impact(
                            engine_core::material::PhysicalSurfaceType::Rock,
                        );
                        let _ = self
                            .audio_mixer
                            .play_patch_pitched(&impact, &std::collections::HashMap::new(), 0.85, 0.85, 0.55);
                        let base_dmg = self.zombie_enemies[zi].attack_damage;
                        let dmg = if self.remake_inventory.defense_boost_timer > 0.0 {
                            (base_dmg * 0.55).max(1.0)
                        } else {
                            base_dmg
                        };
                        self.player_hp = (self.player_hp - dmg).max(0.0);
                        if let Some(bp) = self.blueprints.write().graphs.get_mut("BP_ThirdPersonCharacter") {
                            bp.execute_event("TakeDamage", dt, &self.ctx);
                        }
                        if self.player_hp <= 0.0 {
                            self.player_hp = 100.0;
                            self.horror_ammo = 12;
                            self.remake_inventory.sync_ammo_from_game(12);
                            self.enter_pie_at_player_start();
                            self.show_toast("YOU DIED — Respawned at PlayerStart! (HP: 100)");
                        } else {
                            self.show_toast(format!("{} hit Remy! (-{:.0} HP | HP: {:.0}/100)", attacker, dmg, self.player_hp));
                        }
                    }
                }
            } else if !self.pie_active {
                for z in &mut self.zombie_enemies {
                    z.tick_editor_idle(&self.ctx, self.renderer.as_mut(), dt);
                }
            }

            // Live Multi-Core Skeletal Skinning for Remy (Zero-Stall In-Place Vulkan Upload!)
            let sm_poses = self
                .mannequin_sm
                .update(dt, &self.mannequin_clips, &self.mannequin_skel, Some(&self.ctx));
            let mut poses = if self.use_blendspace {
                self.mannequin_blendspace.evaluate(
                    self.mannequin_speed,
                    self.mannequin_sm.current_time,
                    &self.mannequin_clips,
                    &self.mannequin_skel,
                )
            } else {
                sm_poses
            };
            if let Some(layer_clip) = self.upper_body_layer.as_deref() {
                let ov = sample_clip_normalized(
                    self.mannequin_clips.get(layer_clip),
                    self.mannequin_sm.current_time * 1.4,
                    &self.mannequin_skel,
                );
                poses = blend_layered_pose(&poses, &ov, &[0.0, 0.25, 1.0, 1.0, 1.0], self.upper_body_weight);
            }
            if self.horror_weapon_enabled && self.horror_aim_pitch.abs() > 1e-4 {
                crate::app::survival_horror_anims::apply_aim_pitch_to_poses(
                    &self.mannequin_skel,
                    &mut poses,
                    self.horror_aim_pitch,
                );
            }
            let skin_mats = self.mannequin_skel.compute_skin_matrices(&poses);
            let mut min_skinned_y = f32::INFINITY;
            if let Some(r) = self.renderer.as_mut() {
                for (mesh_key, base_mesh, _) in &self.player_rig_parts {
                    let verts = engine_animation::apply_cpu_skinning_vertices(base_mesh, &skin_mats);
                    if mesh_key.to_lowercase().contains("shoe") || self.player_rig_parts.len() == 1 {
                        for v in &verts {
                            if v.position[1] < min_skinned_y {
                                min_skinned_y = v.position[1];
                            }
                        }
                    }
                    r.update_mesh_vertices_in_place(mesh_key, &verts);
                }
            }
            // Ground-contact foot alignment: keep Remy's shoes planted firmly on the floor when grounded
            // (eliminates any animation float or curved-sole air gap across Idle, Walk, and FastRun!)
            if self.player_ctrl.grounded && min_skinned_y.is_finite() {
                let foot_offset = (min_skinned_y * self.player_rig_scale).clamp(-0.6, 0.6);
                let mut w = self.ctx.world.write();
                if let Some(pid) = w.find_by_name("Remy_Player").map(|e| e.id) {
                    if let Some(e) = w.get_mut(pid) {
                        e.transform.position.y = self.player_ctrl.position.y - foot_offset - 0.012;
                    }
                }
            }

            // Update 3D Pistol (`Remy_Pistol`) attached to Remy's `RightHand` bone socket + exact barrel muzzle tip
            if self.horror_weapon_enabled {
                self.update_attached_pistol_socket(&poses);
            }
        }

        if self.prerendered_bg.enabled && self.pie_active {
            if let Some((zone, switched)) =
                self.prerendered_bg.evaluate_player_position(self.player_ctrl.position, &self.ctx)
            {
                self.camera.position = zone.camera_pos;
                self.camera.target = zone.camera_target;
                self.camera.fov_degrees = zone.fov_degrees;
                let plate_rel = zone.background_plate_path.clone();
                let depth_rel = zone.depth_mask_path.clone();
                let title = zone.display_title.clone();
                let lights_snap = zone.dynamic_lights.clone();

                if switched {
                    let ws = crate::packager::resolve_workspace_root();
                    let plate_path = ws.join(&plate_rel);
                    let depth_path = depth_rel.as_ref().map(|d| ws.join(d));
                    if let Some(r) = self.renderer.as_mut() {
                        r.prerendered_mode = true;
                        let _ = r.load_prerendered_plate(&plate_path, depth_path.as_deref());
                    }
                    self.show_toast(format!("🎬 {}", title));
                }

                // Animate flickering dynamic shadow lights (oil lantern / fireplace embers)
                let t_now = self.renderer.as_ref().map(|r| r.elapsed_time).unwrap_or(0.0);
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
        } else if self.re_fixed_camera_mode && self.pie_active {
            self.camera.position = Vec3::new(3.8, 3.1, 6.2);
            self.camera.target = self.player_ctrl.position + Vec3::new(0.0, 1.15, 0.0);
            self.camera.fov_degrees = 46.0;
        } else {
            self.sequencer.update(dt, &mut self.camera, &self.ctx);
        }
        self.camera.update_shake(dt);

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
        if !self.horror_pistol_equipped {
            let mut w = self.ctx.world.write();
            if let Some(pid) = w.find_by_name("Remy_Pistol").map(|e| e.id) {
                if let Some(pe) = w.get_mut(pid) {
                    pe.active = false;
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
        let Some((player_tf, player_active)) = w
            .find_by_name("Remy_Player")
            .map(|e| (e.transform, e.active))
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

        let muzzle_pos = pistol_pos + pistol_rot * engine_core::mesh::MeshData::PISTOL_MUZZLE_LOCAL;
        let muzzle_dir = (pistol_rot * Vec3::Z).normalize_or_zero();
        self.pistol_muzzle_pos = Some(muzzle_pos);
        self.pistol_muzzle_dir = Some(muzzle_dir);

        if let Some(pid) = w.find_by_name("Remy_Pistol").map(|e| e.id) {
            if let Some(pe) = w.get_mut(pid) {
                pe.transform.position = pistol_pos;
                pe.transform.rotation = pistol_rot;
                pe.transform.scale = Vec3::ONE;
                pe.active = player_active && self.horror_pistol_equipped;
            }
        }
    }
}
