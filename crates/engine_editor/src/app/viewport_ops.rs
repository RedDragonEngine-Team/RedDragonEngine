//! Viewport Operations: PIE Mouse Capture, Light/Actor Spawning, Terrain Sculpting & 3D Ray Picking.

use crate::EditorApp;
use engine_core::world::{Entity, EntityId, LightComponent, Transform};
use glam::{Quat, Vec3};
use winit::window::CursorGrabMode;

impl EditorApp {
    /// Captures or releases the OS mouse cursor during Play-In-Editor (UE5 `Shift+F1` workflow!).
    pub(crate) fn set_pie_mouse_capture(&mut self, capture: bool) {
        self.pie_mouse_captured = capture;
        if let Some(win) = self.window.as_ref() {
            if capture {
                let _ = win
                    .set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| win.set_cursor_grab(CursorGrabMode::Confined));
                win.set_cursor_visible(false);
            } else {
                let _ = win.set_cursor_grab(CursorGrabMode::None);
                win.set_cursor_visible(true);
            }
        }
    }

    pub(crate) fn spawn_light_actor(
        &mut self,
        name: &str,
        pos: Vec3,
        rot: Quat,
        light: LightComponent,
    ) -> EntityId {
        let id = self.ctx.world.write().spawn(
            Entity::new(name)
                .with_transform(Transform {
                    position: pos,
                    rotation: rot,
                    scale: Vec3::ONE,
                })
                .with_light(light),
        );
        id
    }

    pub(crate) fn spawn_default_level_lights(&mut self) {
        // Directional Sun Light pointing diagonally down (-Z rotated by pitch/yaw)
        let sun_rot = Quat::from_euler(glam::EulerRot::YXZ, 0.58, -0.82, 0.0);
        self.spawn_light_actor(
            "DirectionalLight_Sun",
            Vec3::new(0.0, 12.0, 0.0),
            sun_rot,
            LightComponent::directional(),
        );
        self.spawn_light_actor(
            "SkyLight_Atmosphere",
            Vec3::new(0.0, 14.0, 0.0),
            Quat::IDENTITY,
            LightComponent::sky_light([0.32, 0.52, 0.82], 0.85),
        );
    }

    pub(crate) fn spawn_actor(
        &mut self,
        prefix: &str,
        mesh: &str,
        material: &str,
        pos: Vec3,
        tag: &str,
    ) {
        self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
        let c = self.ctx.world.read().entities.len();
        let id = self.ctx.world.write().spawn(
            Entity::new(format!("{}_{}", prefix, c))
                .with_transform(Transform::from_xyz(pos.x, pos.y, pos.z))
                .with_mesh(mesh, material)
                .with_tag(tag),
        );
        self.selected_entity = Some(id);
    }

    /// Spawns a real `NiagaraActor` Entity in the World (visible in Outliner, movable with 3D Gizmo,
    /// toggleable & deletable) linked to a live Niagara Emitter / System!
    pub(crate) fn spawn_niagara_actor(
        &mut self,
        name: impl Into<String>,
        pos: Vec3,
        system_name: Option<&str>,
    ) -> EntityId {
        let name = name.into();
        let mut ent = Entity::new(name.clone())
            .with_class("NiagaraActor")
            .with_transform(Transform::from_xyz(pos.x, pos.y, pos.z))
            .with_tag("Niagara");
        if let Some(sys) = system_name {
            ent.components
                .insert("niagara_system".into(), serde_json::json!(sys));
            let _ = self
                .niagara
                .vfx
                .spawn_system_at_location(sys, pos, 1.0, name.clone(), None);
        } else {
            ent.components
                .insert("niagara_emitter".into(), serde_json::json!(name.clone()));
            self.niagara
                .add_emitter(engine_render::particles::ParticleEmitterConfig {
                    name: name.clone(),
                    position: pos,
                    ..Default::default()
                });
        }
        let id = self.ctx.world.write().spawn(ent);
        self.selected_entity = Some(id);
        self.playing = true;
        id
    }

    /// Synchronizes all `NiagaraActor` entities in `World` with `self.niagara`:
    /// - Auto-registers any standalone `self.niagara.emitters` into `World` so every emitter appears in Outliner.
    /// - Syncs Transform position & Active visibility from Outliner/Gizmo -> live particle emitter.
    /// - Removes emitters whose `NiagaraActor` was deleted from the Outliner.
    pub(crate) fn sync_niagara_actors(&mut self) {
        // 1. Ensure every emitter in `self.niagara.emitters` has a corresponding `NiagaraActor` in World
        {
            let mut w = self.ctx.world.write();
            for (cfg, _, _) in &self.niagara.emitters {
                let exists = w
                    .entities
                    .values()
                    .any(|e| e.class_name == "NiagaraActor" && e.name == cfg.name);
                if !exists {
                    let mut ent = Entity::new(cfg.name.clone())
                        .with_class("NiagaraActor")
                        .with_transform(Transform::from_xyz(
                            cfg.position.x,
                            cfg.position.y,
                            cfg.position.z,
                        ))
                        .with_tag("Niagara");
                    ent.components.insert(
                        "niagara_emitter".into(),
                        serde_json::json!(cfg.name.clone()),
                    );
                    w.spawn(ent);
                }
            }
        }

        // 2. Pull live Transform + Active state from World -> Niagara emitters & pooled VFX instances
        let actor_states: std::collections::HashMap<String, (Vec3, bool)> = {
            let w = self.ctx.world.read();
            w.entities
                .values()
                .filter(|e| e.class_name == "NiagaraActor")
                .map(|e| (e.name.clone(), (e.transform.position, e.active)))
                .collect()
        };

        self.niagara.emitters.retain_mut(|(cfg, _, _)| {
            if let Some(&(pos, active)) = actor_states.get(&cfg.name) {
                cfg.position = pos;
                cfg.active = active;
                true
            } else {
                false // Deleted from Outliner!
            }
        });

        for inst in &mut self.niagara.vfx.instances {
            if !inst.pooled {
                if let Some(&(pos, active)) = actor_states.get(&inst.tag) {
                    inst.world_pos = pos;
                    inst.active = active;
                }
            }
        }
    }

    /// Raycast onto the ground plane (`y=0`) and sculpt the Landscape terrain live under the cursor!
    pub(crate) fn sculpt_terrain_at_mouse(&mut self, mouse: egui::Pos2) {
        let vp = self.viewport_rect_logical;
        if !vp.contains(mouse) {
            return;
        }
        let (origin, dir) = self.camera.screen_ray(
            mouse.x - vp.left(),
            mouse.y - vp.top(),
            vp.width(),
            vp.height(),
        );
        if dir.y.abs() < 1e-4 {
            return;
        }
        let t = -origin.y / dir.y;
        if t <= 0.0 || t > 200.0 {
            return;
        }
        let hit = origin + dir * t;
        self.terrain.apply_brush(
            self.brush_kind,
            hit.x,
            hit.z,
            self.brush_radius,
            self.brush_strength * 0.15,
        );
        self.ctx
            .insert_mutable_mesh("terrain", self.terrain.to_mesh());
        if let Some(r) = self.renderer.as_mut() {
            r.invalidate_mesh("terrain");
        }
    }

    /// Exact UE5-style 3D Viewport Ray-OBB Picker:
    /// - Transforms the mouse ray into each entity's local space via `world_matrix.inverse()`
    ///   so parent scaling (e.g. Mixamo 0.01 cm->m on Zombies & Remy) and rotated walls/props are 100% exact!
    /// - Resolves composite sub-mesh parts (`ZombiePart`, `RemyPart`, `ImportedPart`) cleanly to their root Actor.
    /// - Prioritizes Actors/Characters/Lights over background floors/terrains; clicking empty space deselects.
    pub(crate) fn pick_entity_in_viewport(&mut self, mouse: egui::Pos2) {
        let vp = self.viewport_rect_logical;
        if !vp.contains(mouse) {
            return;
        }
        let local_x = mouse.x - vp.left();
        let local_y = mouse.y - vp.top();
        let (ray_origin, ray_dir) =
            self.camera
                .screen_ray(local_x, local_y, vp.width(), vp.height());

        fn ray_aabb_slab(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
            let mut tmin = 0.0_f32;
            let mut tmax = f32::INFINITY;
            for axis in 0..3 {
                let o = origin[axis];
                let d = dir[axis];
                let bmin = min[axis];
                let bmax = max[axis];
                if d.abs() < 1e-6 {
                    if o < bmin || o > bmax {
                        return None;
                    }
                } else {
                    let inv = 1.0 / d;
                    let mut t1 = (bmin - o) * inv;
                    let mut t2 = (bmax - o) * inv;
                    if t1 > t2 {
                        std::mem::swap(&mut t1, &mut t2);
                    }
                    tmin = tmin.max(t1);
                    tmax = tmax.min(t2);
                    if tmin > tmax {
                        return None;
                    }
                }
            }
            if tmax >= 0.0 {
                Some(tmin)
            } else {
                None
            }
        }

        let world = self.ctx.world.read();
        let meshes = self.ctx.asset_registry.read();

        // 1) First check clickable UE5 3D Billboard Sprites in screen space (Lights, Cameras,
        //    PlayerStart, TriggerVolumes, Niagara, AmbientSound, Empty Actors — just like UE5!)
        let mut best_billboard: Option<(f32, EntityId)> = None;
        for ent in world.entities.values() {
            if !ent.active || ent.tags.contains("InvisibleWall") {
                continue;
            }
            let cls = ent.class_name.as_str();
            let billboard_pos = if ent.light.is_some()
                || cls == "CameraActor"
                || cls == "BP_PreRenderedLevelManager"
                || cls == "TriggerVolume"
                || cls == "BP_PreRenderedCameraZone"
                || cls == "NiagaraActor"
                || cls == "AmbientSound"
                || cls == "AudioActor"
                || ent.tags.contains("Niagara")
                || ent.tags.contains("Audio")
            {
                Some(ent.transform.position)
            } else if cls == "PlayerStart" || ent.tags.contains("PlayerStart") {
                Some(ent.transform.position + Vec3::new(0.0, 0.95, 0.0))
            } else if ent.mesh.is_none()
                && !ent.tags.contains("Zombie")
                && !ent.tags.contains("Player")
                && !ent.tags.contains("CharacterRoot")
                && !ent.tags.contains("ZombiePart")
                && !ent.tags.contains("RemyPart")
                && !ent.tags.contains("PlayerPart")
            {
                Some(ent.transform.position)
            } else {
                None
            };
            if let Some(bpos) = billboard_pos {
                if let Some([sx, sy]) = self.camera.project_to_screen(bpos, vp.width(), vp.height())
                {
                    let screen_p = egui::Pos2::new(vp.left() + sx, vp.top() + sy);
                    let px_dist = screen_p.distance(mouse);
                    if px_dist <= 22.0 {
                        let cam_dist = (bpos - ray_origin).length();
                        if best_billboard.map(|(bd, _)| cam_dist < bd).unwrap_or(true) {
                            best_billboard = Some((cam_dist, ent.id));
                        }
                    }
                }
            }
        }
        if let Some((_, bid)) = best_billboard {
            self.selected_entity = Some(bid);
            return;
        }

        let mut best_actor: Option<(f32, EntityId)> = None;
        let mut best_floor: Option<(f32, EntityId)> = None;

        for ent in world.entities.values() {
            if !ent.active {
                continue;
            }
            let is_floor = ent.mesh.as_deref() == Some("plane")
                || ent.mesh.as_deref() == Some("terrain")
                || ent.name.contains("Floor")
                || ent.name == "Floor_Terrain";

            let hit_t = if let Some(m) = ent
                .mesh
                .as_deref()
                .and_then(|n| meshes.peek_mesh_by_name(n))
            {
                let mut aabb = m.aabb();
                // Ensure flat planes/thin parts have slight local thickness for reliable picking
                let ext = aabb.extents();
                let pad = Vec3::new(
                    if ext.x < 0.05 { 0.05 } else { 0.0 },
                    if ext.y < 0.05 { 0.05 } else { 0.0 },
                    if ext.z < 0.05 { 0.05 } else { 0.0 },
                );
                aabb.min -= pad;
                aabb.max += pad;

                let mat = world.world_matrix(ent.id);
                let inv = mat.inverse();
                let lo = inv.transform_point3(ray_origin);
                let ld = inv.transform_vector3(ray_dir);
                if ld.length_squared() < 1e-10 {
                    continue;
                }
                ray_aabb_slab(lo, ld, aabb.min, aabb.max).map(|local_t| {
                    let hit_world = mat.transform_point3(lo + ld * local_t);
                    (hit_world - ray_origin).length()
                })
            } else if ent.light.is_some() {
                // Clickable icon sphere for Light Actors (Directional, Point, Spot, Rect, SkyLight)
                let oc = ray_origin - ent.transform.position;
                let r = 0.55_f32;
                let b = oc.dot(ray_dir);
                let c = oc.length_squared() - r * r;
                let disc = b * b - c;
                if disc >= 0.0 {
                    let t = -b - disc.sqrt();
                    if t > 0.0 {
                        Some(t)
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                // Composite root (e.g. BP_ZombieEnemy_01 / Remy_Player): picked via its child sub-meshes
                // or fallback capsule if no sub-meshes hit
                if ent.class_name == "BP_ZombieEnemy"
                    || ent.tags.contains("Zombie")
                    || ent.tags.contains("Player")
                {
                    let p = ent.transform.position;
                    ray_aabb_slab(
                        ray_origin,
                        ray_dir,
                        p + Vec3::new(-0.42, 0.0, -0.42),
                        p + Vec3::new(0.42, 1.85, 0.42),
                    )
                } else {
                    None
                }
            };

            if let Some(t) = hit_t {
                if is_floor {
                    if best_floor.map(|(bt, _)| t < bt).unwrap_or(true) {
                        best_floor = Some((t, ent.id));
                    }
                } else if best_actor.map(|(bt, _)| t < bt).unwrap_or(true) {
                    best_actor = Some((t, ent.id));
                }
            }
        }

        let picked = best_actor.or(best_floor);
        if let Some((hit_t, id)) = picked {
            let target_id = world
                .get(id)
                .filter(|e| {
                    e.tags.contains("RemyPart")
                        || e.tags.contains("ZombiePart")
                        || e.tags.contains("ImportedPart")
                })
                .and_then(|e| e.parent)
                .unwrap_or(id);
            let picked_name = world.get(target_id).map(|e| e.name.clone());
            drop(world);
            self.selected_entity = Some(target_id);
            if let (Some(ref doc), Some(ref name)) = (&self.m66_world, &picked_name) {
                let hit_pos = ray_origin + ray_dir * hit_t;
                if let Some(sem) = doc.resolve_render_entity_pick(
                    name,
                    hit_pos.to_array(),
                    self.urban_world_editor.component_pick_mode,
                ) {
                    self.urban_world_editor.m66_selection = Some(sem);
                }
            }
        } else {
            drop(world);
            self.selected_entity = None;
        }
    }
}
