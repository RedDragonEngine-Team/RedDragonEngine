//! Standalone Runtime Survival Horror Combat, Weapon Socket, Zombie Damage & Audio Helpers.

use crate::StandaloneGame;
use engine_animation::BoneTransform;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::world::{Entity, LightComponent, Transform};
use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;
use std::time::Instant;

impl StandaloneGame {
    pub(crate) fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    /// Registers the survival-horror pistol content mesh and `pistol_metal` material, and ensures the `Remy_Pistol`
    /// entity exists in the runtime World.
    pub(crate) fn ensure_pistol_entity(&self) {
        if !self.ctx.contains_mesh("Remy_Pistol") {
            #[cfg(feature = "plugin_survival_horror")]
            let pistol_mesh = plugin_survival_horror::weapons::procedural_tactical_pistol_mesh();
            #[cfg(not(feature = "plugin_survival_horror"))]
            let pistol_mesh = engine_core::mesh::MeshData::cube(0.18);
            self.ctx.insert_mesh("Remy_Pistol", pistol_mesh);
        }
        {
            let mut mats = self.ctx.materials.write();
            if mats.get("pistol_metal").is_none() {
                let mut m = Material::preset("pistol_metal", PhysicalSurfaceType::Metal);
                m.base_color = [0.85, 0.87, 0.90, 1.0];
                m.metallic = 0.82;
                m.roughness = 0.28;
                mats.insert(m);
            }
        }
        let mut w = self.ctx.world.write();
        if w.find_by_name("Remy_Pistol").is_none() {
            let mut pistol = Entity::new("Remy_Pistol")
                .with_class("StaticMeshActor")
                .with_transform(Transform::from_xyz(0.0, 1.1, 0.0))
                .with_mesh("Remy_Pistol", "pistol_metal")
                .with_tag("RemyPart")
                .with_tag("NoCollision")
                .with_tag("Weapon");
            pistol.active = self.horror_pistol_equipped;
            w.spawn(pistol);
        }
    }

    /// Places `Remy_Pistol` in Remy's right palm socket using the live skeletal pose,
    /// hides it when unarmed, and caches exact barrel muzzle world position & direction.
    pub(crate) fn update_attached_pistol_socket(&mut self, poses: &[BoneTransform]) {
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
        let Some(skel) = self.remy_skel.as_ref() else {
            return;
        };
        let rh_idx = skel.bones.iter().position(|b| {
            let n = b.name.to_lowercase();
            n.contains("righthand")
                && !n.contains("thumb")
                && !n.contains("index")
                && !n.contains("middle")
                && !n.contains("ring")
                && !n.contains("pinky")
        });
        let rh_mid_idx = skel
            .bones
            .iter()
            .position(|b| b.name.to_lowercase().contains("righthandmiddle1"));
        let global_bones = skel.compute_global_bone_matrices(poses);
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
        let aiming_or_shooting = self.mouse_down || self.shoot_anim_timer > 0.0;

        let (pistol_pos, pistol_rot) = if let Some(idx) = rh_idx {
            let hand_world = player_world * global_bones[idx];
            let wrist_pos = hand_world.transform_point3(Vec3::ZERO);
            let (_, hand_rot, _) = hand_world.to_scale_rotation_translation();
            let palm_pos = if let Some(mid_i) = rh_mid_idx {
                let mid_pos = (player_world * global_bones[mid_i]).transform_point3(Vec3::ZERO);
                wrist_pos.lerp(mid_pos, 0.72)
            } else {
                wrist_pos + (hand_rot * Vec3::Y) * 0.075
            };
            let rot = if aiming_or_shooting {
                player_tf.rotation
            } else {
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
        let muzzle_local = Vec3::new(0.0, 0.04, 0.16);
        let muzzle_pos = pistol_pos + pistol_rot * muzzle_local;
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

    /// Plays a short UI / click sound scaled by `master_volume`.
    pub(crate) fn play_ui_click_sfx(&self) {
        let vol = (self.config.master_volume * 0.25).clamp(0.0, 0.45);
        if vol <= 0.005 {
            return;
        }
        let sfx = engine_audio::MetaSoundPatch::preset_ui_click();
        self.audio
            .play_patch_pitched(&sfx, &HashMap::new(), vol, vol, 1.0);
    }

    /// Plays a soft footstep sound scaled by `master_volume`.
    pub(crate) fn play_footstep_sfx(&mut self, sprinting: bool) {
        if self.action_sounds.step(&self.audio, self.config.master_volume, sprinting) {
            return;
        }
        let vol = (self.config.master_volume * if sprinting { 0.24 } else { 0.16 }).clamp(0.0, 0.4);
        if vol <= 0.005 {
            return;
        }
        let sfx = engine_audio::MetaSoundPatch::preset_footstep(PhysicalSurfaceType::Concrete);
        let pitch = if sprinting { 1.07 } else { 1.0 };
        self.audio
            .play_patch_pitched(&sfx, &HashMap::new(), vol, vol, pitch);
    }

    /// Fires the equipped sidearm with gunshot audio, muzzle flash, recoil shake,
    /// and 3D hit detection against all active hostile actors.
    pub(crate) fn fire_pistol(&mut self) {
        if !self.has_survival_inventory || self.inventory_open || self.player_hp <= 0.0 {
            return;
        }
        if !self.horror_pistol_equipped {
            self.show_toast(
                "Nessuna arma equipaggiata! Premi [Tab / I] per equipaggiare la Pistola.",
            );
            self.play_ui_click_sfx();
            return;
        }
        if self.shoot_anim_timer > 0.16 {
            return;
        }
        if self.horror_ammo == 0 {
            self.play_ui_click_sfx();
            self.show_toast("Munizioni finite! Premi [R] per ricaricare");
            return;
        }

        self.horror_ammo -= 1;
        #[cfg(feature = "plugin_survival_horror")]
        self.remake_inventory.sync_ammo_from_game(self.horror_ammo);

        let clip_dur = self
            .remy_clips
            .get("Shooting")
            .map(|c| c.duration.clamp(0.28, 0.9))
            .unwrap_or(0.42);
        self.shoot_anim_timer = clip_dur;
        self.shoot_anim_elapsed = 0.0;

        // Gunshot audio scaled by master_volume + recoil camera shake
        let vol = (self.config.master_volume * 0.78).clamp(0.05, 0.95);
        let sfx = engine_audio::MetaSoundPatch::preset_explosion();
        self.audio
            .play_patch_pitched(&sfx, &HashMap::new(), vol, vol, 2.35);
        self.camera.shake_intensity = 0.14;

        // Muzzle flash PointLight + 3D forward raycast
        let player_fwd =
            (Quat::from_rotation_y(self.player_ctrl.yaw) * Vec3::Z).normalize_or_zero();
        let muzzle_pos = self.pistol_muzzle_pos.unwrap_or_else(|| {
            self.player_ctrl.position + Vec3::new(0.0, 1.38, 0.0) + player_fwd * 0.75
        });
        let fwd = player_fwd;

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
                    .with_light(LightComponent::point([1.0, 0.78, 0.35], 9.0, 7.5));
                w.spawn(flash);
            }
        }
        self.muzzle_flash_timer = 0.08;

        // Raycast hit check against all alive Zombies (respecting solid world wall occlusion!)
        let wall_block_dist = if self.physics.metrics().total_colliders > 0 {
            let player_eid = self.ctx.world.read().find_by_name("Remy_Player").map(|e| e.id);
            self.physics
                .raycast_closest(muzzle_pos, fwd, 35.0, player_eid)
                .map(|h| h.distance)
                .unwrap_or(35.0)
        } else {
            35.0
        };
        let mut best_hit: Option<(usize, f32)> = None;
        {
            let w = self.ctx.world.read();
            for (zi, z) in self.zombies.iter().enumerate() {
                if !z.alive || !z.crowd_active {
                    continue;
                }
                let zpos = w
                    .get(z.entity_id)
                    .map(|e| e.transform.position)
                    .unwrap_or(Vec3::ZERO);
                let z_center = zpos + Vec3::new(0.0, 1.05, 0.0);
                let to_z = z_center - muzzle_pos;
                let proj = to_z.dot(fwd);
                if proj > 0.2
                    && proj <= wall_block_dist
                    && proj < best_hit.map(|(_, d)| d).unwrap_or(35.0)
                {
                    let perp_sq = (to_z - fwd * proj).length_squared();
                    if perp_sq <= 0.95 * 0.95 {
                        best_hit = Some((zi, proj));
                    }
                }
            }
        }

        if let Some((zi, dist)) = best_hit {
            let (z_ent, zname, rem_hp, max_hp, died) = {
                let z = &mut self.zombies[zi];
                z.hp = (z.hp - 34.0).max(0.0);
                let died = z.hp <= 0.0;
                (
                    z.entity_id,
                    z.display_name.clone(),
                    z.hp,
                    z.max_hp,
                    died,
                )
            };
            let hit_world = muzzle_pos + fwd * dist;
            // Wall-aware capsule knockback sweep instead of blind teleport
            let z_cur = self
                .ctx
                .world
                .read()
                .get(z_ent)
                .map(|e| e.transform.position)
                .unwrap_or(hit_world);
            let z_pushed = if self.physics.metrics().total_colliders > 0 {
                self.physics
                    .move_character_capsule_stateful(
                        z_cur,
                        fwd * 0.28,
                        0.34,
                        1.75,
                        0.40,
                        46.0,
                        true,
                        1.0 / 60.0,
                        Some(z_ent),
                    )
                    .position
            } else {
                z_cur + fwd * 0.28
            };
            if let Some(e) = self.ctx.world.write().get_mut(z_ent) {
                e.transform.position = z_pushed;
            }
            let _ = self.niagara.vfx.spawn_system_at_location(
                "NS_Hit_Punch",
                hit_world,
                1.0,
                "CombatPistolHit",
                Some(engine_render::niagara::NiagaraUserParams {
                    impact_normal: -fwd,
                    intensity: 1.15,
                    ..Default::default()
                }),
            );
            self.audio.play_surface_impact(PhysicalSurfaceType::Wood);
            if died {
                let z = &mut self.zombies[zi];
                z.alive = false;
                z.death_time = 0.0;
                self.show_toast(format!(
                    "✓ {} ELIMINATO ({:.1}m)! | Colpi: {}/15",
                    zname, dist, self.horror_ammo
                ));
            } else {
                self.show_toast(format!(
                    "COLPITO {} (-34 HP | {:.0}/{:.0}) | Colpi: {}/15",
                    zname, rem_hp, max_hp, self.horror_ammo
                ));
            }
        } else {
            self.show_toast(format!(
                "BANG! | Colpi: {}/15 ([R] Ricarica)",
                self.horror_ammo
            ));
        }
    }

    /// Reloads the equipped handgun or restarts the game if the player died.
    pub(crate) fn reload_or_restart(&mut self) {
        if self.player_hp <= 0.0 {
            self.player_hp = 100.0;
            self.damage_flash_timer = 0.0;
            self.player_ctrl.position = self.spawn_pos;
            self.player_ctrl.yaw = self.spawn_yaw;
            self.player_ctrl.velocity_y = 0.0;
            self.horror_ammo = 15;
            #[cfg(feature = "plugin_survival_horror")]
            self.remake_inventory.sync_ammo_from_game(15);
            let mut w = self.ctx.world.write();
            for z in &mut self.zombies {
                z.hp = z.max_hp;
                z.alive = true;
                z.attack_cooldown = 0.8;
                z.death_time = 0.0;
                if let Some(e) = w.get_mut(z.entity_id) {
                    e.transform.position = z.spawn_pos;
                }
            }
            drop(w);
            self.show_toast("Partita riavviata!");
            return;
        }
        if self.has_survival_inventory && self.horror_pistol_equipped {
            self.horror_ammo = 15;
            #[cfg(feature = "plugin_survival_horror")]
            self.remake_inventory.sync_ammo_from_game(15);
            self.play_ui_click_sfx();
            self.show_toast("Pistola ricaricata (15/15)");
        }
    }
}
