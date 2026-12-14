//! Modular 3D Character Capsule Collision Solver (Wall Sliding + Stair Step-Up + Ground Support).
//! Resolves a player character's vertical capsule against solid world actor AABBs so characters
//! smoothly slide along walls/boxes/pillars and step up onto ledges and stairs.

use engine_core::world::World;
use glam::Vec3;

#[derive(Debug, Clone, Copy)]
pub struct ObstacleBox {
    pub min: Vec3,
    pub max: Vec3,
}

#[derive(Debug, Clone, Copy)]
pub struct CollisionOutcome {
    pub position: Vec3,
    pub grounded: bool,
    pub hit_wall: bool,
}

/// Capsule-vs-AABB character collision solver with smooth XZ wall sliding and stair step-up.
#[derive(Debug, Clone, Copy)]
pub struct CharacterCollider {
    pub radius: f32,
    pub height: f32,
    pub step_height: f32,
}

impl Default for CharacterCollider {
    fn default() -> Self {
        Self {
            radius: 0.38,
            height: 1.75,
            step_height: 0.55,
        }
    }
}

impl CharacterCollider {
    /// Collect solid obstacle AABBs from the active World, skipping the player, lights, floors,
    /// and giant enclosing shell meshes (e.g. `Sponza_Atrium` exterior bounds).
    pub fn gather_world_obstacles(
        world: &World,
        meshes: &engine_core::asset_registry::AssetRegistry,
    ) -> Vec<ObstacleBox> {
        let mut boxes = Vec::new();
        for ent in world.entities.values() {
            if !ent.active || ent.light.is_some() {
                continue;
            }
            let mut ancestor_excluded = false;
            let mut cur_parent = ent.parent;
            let mut depth = 0usize;
            while let Some(pid) = cur_parent {
                if let Some(pe) = world.entities.get(&pid) {
                    if !pe.active
                        || pe.tags.contains("CharacterRoot")
                        || pe.tags.contains("CharacterVisual")
                        || pe.tags.contains("NoCollision")
                        || pe.tags.contains("Dead")
                    {
                        ancestor_excluded = true;
                        break;
                    }
                    cur_parent = pe.parent;
                } else {
                    break;
                }
                depth += 1;
                if depth > 64 {
                    break;
                }
            }
            if ancestor_excluded
                || ent.name == "Floor_Terrain"
                || ent.name == "Arena_Floor"
                || ent.name.contains("Sponza")
                || ent.class_name == "PlayerStart"
                || ent.class_name == "NiagaraActor"
                || ent.class_name == "SkeletalCharacterPart"
                || ent.tags.contains("PlayerStart")
                || ent.tags.contains("NiagaraVFX")
                || ent.tags.contains("CharacterRoot")
                || ent.tags.contains("CharacterVisual")
                || ent.tags.contains("RemyPart")
                || ent.tags.contains("SkeletalCharacterPart")
                || ent.tags.contains("M50DynamicActor")
                || ent.tags.contains("Weapon")
                || ent.tags.contains("Dead")
                || ent.tags.contains("NoCollision")
                || ent.tags.contains("Light")
            {
                continue;
            }
            let Some(mname) = ent.mesh.as_deref() else {
                continue;
            };
            let Some(mesh) = meshes.peek_mesh_by_name(mname) else {
                continue;
            };
            let aabb = mesh.aabb();
            if !aabb.min.is_finite() || !aabb.max.is_finite() || !aabb.min.cmple(aabb.max).all() {
                continue;
            }
            let mat = world.world_matrix(ent.id);
            // Exact world-space AABB accounting for full 3D rotation, non-uniform scale & parent hierarchy
            let local_c = aabb.center();
            let local_e = aabb.extents();
            let c = mat.transform_point3(local_c);
            let ext = mat.x_axis.truncate().abs() * local_e.x
                + mat.y_axis.truncate().abs() * local_e.y
                + mat.z_axis.truncate().abs() * local_e.z;
            // Skip flat floor planes or giant enclosing shells (> 18m on X and Z)
            if !c.is_finite() || !ext.is_finite() || ext.y < 0.08 || (ext.x > 18.0 && ext.z > 18.0)
            {
                continue;
            }
            boxes.push(ObstacleBox {
                min: c - ext,
                max: c + ext,
            });
        }
        boxes
    }

    /// Resolve capsule at `pos` against `obstacles`, returning corrected position + grounded/wall flags.
    pub fn resolve(&self, pos: Vec3, obstacles: &[ObstacleBox]) -> CollisionOutcome {
        self.resolve_with_ground(pos, obstacles, 0.0)
    }

    /// Resolve capsule at `pos` against `obstacles` with an explicit floor height `ground_y`.
    pub fn resolve_with_ground(
        &self,
        mut pos: Vec3,
        obstacles: &[ObstacleBox],
        ground_y: f32,
    ) -> CollisionOutcome {
        let mut grounded = pos.y <= ground_y + 0.002;
        let mut hit_wall = false;

        // 2 iterations handle corners cleanly without jitter
        for _ in 0..2 {
            for b in obstacles {
                // Vertical overlap check between capsule [pos.y .. pos.y + height] and box [b.min.y .. b.max.y]
                if pos.y + self.height <= b.min.y || pos.y >= b.max.y + 0.02 {
                    continue;
                }
                // Closest point on box XZ to capsule center
                let cx = pos.x.clamp(b.min.x, b.max.x);
                let cz = pos.z.clamp(b.min.z, b.max.z);
                let dx = pos.x - cx;
                let dz = pos.z - cz;
                let dist_sq = dx * dx + dz * dz;

                if dist_sq < self.radius * self.radius {
                    // Check if the top of this box is low enough to step up / stand on
                    let rise = b.max.y - pos.y;
                    if rise >= -0.05 && rise <= self.step_height {
                        pos.y = b.max.y;
                        grounded = true;
                        continue;
                    }
                    // Otherwise push out smoothly along the shallowest XZ normal (wall slide)
                    hit_wall = true;
                    if dist_sq > 1e-6 {
                        let dist = dist_sq.sqrt();
                        let push = self.radius - dist;
                        pos.x += (dx / dist) * push;
                        pos.z += (dz / dist) * push;
                    } else {
                        // Capsule center is inside box XZ: push out along nearest face
                        let left = (pos.x - b.min.x).abs();
                        let right = (b.max.x - pos.x).abs();
                        let front = (pos.z - b.min.z).abs();
                        let back = (b.max.z - pos.z).abs();
                        let m = left.min(right).min(front).min(back);
                        if (m - left).abs() < 1e-4 {
                            pos.x = b.min.x - self.radius;
                        } else if (m - right).abs() < 1e-4 {
                            pos.x = b.max.x + self.radius;
                        } else if (m - front).abs() < 1e-4 {
                            pos.z = b.min.z - self.radius;
                        } else {
                            pos.z = b.max.z + self.radius;
                        }
                    }
                }
            }
        }

        if pos.y < ground_y {
            pos.y = ground_y;
            grounded = true;
        }
        CollisionOutcome {
            position: pos,
            grounded,
            hit_wall,
        }
    }
}

/// Unreal Engine 5 `USpringArmComponent` Camera Collision Solver (`bDoCollisionTest` + `ProbeSize`):
/// Sweeps a sphere of `probe_radius` (Minkowski-expanded slab raycast) from `focus` (player shoulder/head)
/// toward `desired_pos` against every solid `ObstacleBox`, pulling the camera cleanly in front of walls,
/// ceilings, pillars, and props so it never clips outside the level!
pub fn resolve_camera_spring_arm(
    focus: Vec3,
    desired_pos: Vec3,
    probe_radius: f32,
    obstacles: &[ObstacleBox],
) -> Vec3 {
    let delta = desired_pos - focus;
    let total_dist = delta.length();
    if total_dist < 1e-4 {
        return desired_pos;
    }
    let dir = delta / total_dist;
    let r = probe_radius.max(0.05);
    let mut best_t = total_dist;

    for b in obstacles {
        let bmin = b.min - Vec3::splat(r);
        let bmax = b.max + Vec3::splat(r);
        if let Some(t_hit) = ray_aabb_hit(focus, dir, bmin, bmax, best_t) {
            if t_hit > 0.02 && t_hit < best_t {
                best_t = t_hit;
            }
        }
    }

    // Clamp above floor and keep a minimum 0.35m distance from the player's head
    let clamped_dist = best_t.max(0.35_f32.min(total_dist));
    let mut out = focus + dir * clamped_dist;
    out.y = out.y.max(r + 0.05);
    out
}

/// Near-plane-protected & frame-rate-independent Camera Collision Solver (`WS68`–`WS70`, `WS75`):
/// - Expands Minkowski probe by `near_plane_m * 1.5 + 0.08` so the near frustum plane never clips walls.
/// - Pulls in immediately on obstruction (0 clipping) and recovers smoothly via `1 - exp(-dt * 7.5)`
///   when clear (identical recovery curve at 30, 60, and 120 FPS; zero snap or jitter).
/// Returns `(resolved_camera_pos, resolved_dist, obstructed)`.
pub fn resolve_camera_spring_arm_with_near_plane(
    focus: Vec3,
    desired_pos: Vec3,
    probe_radius: f32,
    near_plane_m: f32,
    prev_dist: f32,
    dt: f32,
    obstacles: &[ObstacleBox],
) -> (Vec3, f32, bool) {
    let delta = desired_pos - focus;
    let total_dist = delta.length();
    if total_dist < 1e-4 {
        return (desired_pos, 0.0, false);
    }
    let dir = delta / total_dist;
    let safe_r = probe_radius.max(near_plane_m * 1.5 + 0.08).max(0.14);
    let mut best_t = total_dist;
    let mut obstructed = false;

    for b in obstacles {
        let bmin = b.min - Vec3::splat(safe_r);
        let bmax = b.max + Vec3::splat(safe_r);
        if let Some(t_hit) = ray_aabb_hit(focus, dir, bmin, bmax, best_t) {
            if t_hit > 0.02 && t_hit < best_t {
                best_t = t_hit;
                obstructed = true;
            }
        }
    }

    let target_dist = best_t.max(0.38_f32.min(total_dist));
    let smooth_dist = if target_dist < prev_dist || prev_dist <= 0.0 {
        // Immediate pull-in on new obstruction (zero wall clipping)
        target_dist
    } else {
        // Frame-rate independent exponential recovery when obstacle clears
        let alpha = 1.0 - (-dt.clamp(0.0, 0.1) * 7.5).exp();
        prev_dist + (target_dist - prev_dist) * alpha
    };
    let mut out = focus + dir * smooth_dist;
    out.y = out.y.max(safe_r + 0.05);
    (out, smooth_dist, obstructed)
}

/// Returns `true` if any solid `ObstacleBox` intersects the segment `[from, to]` (`WS74`, `WS75`, `WS77`),
/// preventing melee punches, kicks, and weapon swings from dealing damage through walls or pillars.
pub fn segment_obstructed_by_obstacles(from: Vec3, to: Vec3, obstacles: &[ObstacleBox]) -> bool {
    let delta = to - from;
    let dist = delta.length();
    if dist < 1e-4 || obstacles.is_empty() {
        return false;
    }
    let dir = delta / dist;
    for b in obstacles {
        if let Some(t_hit) = ray_aabb_hit(from, dir, b.min, b.max, dist) {
            if t_hit > 0.01 && t_hit < dist - 0.01 {
                return true;
            }
        }
    }
    false
}

fn ray_aabb_hit(origin: Vec3, dir: Vec3, bmin: Vec3, bmax: Vec3, max_t: f32) -> Option<f32> {
    let mut tmin = 0.0_f32;
    let mut tmax = max_t;
    for axis in 0..3 {
        let o = origin[axis];
        let d = dir[axis];
        if d.abs() < 1e-6 {
            if o < bmin[axis] || o > bmax[axis] {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (bmin[axis] - o) * inv;
            let mut t2 = (bmax[axis] - o) * inv;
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
    Some(tmin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_capsule_wall_slide_and_stair_step_up() {
        let col = CharacterCollider::default();

        // Near-plane camera protection + 30/60/120 FPS smooth recovery (`WS69`, `WS70`, `WS75`)
        let wall = ObstacleBox {
            min: Vec3::new(-2.0, 0.0, -2.5),
            max: Vec3::new(2.0, 4.0, -2.0),
        };
        let focus = Vec3::new(0.0, 1.5, 0.0);
        let desired = Vec3::new(0.0, 1.5, -4.0);
        let (cam_hit, d_hit, obstructed) =
            resolve_camera_spring_arm_with_near_plane(focus, desired, 0.18, 0.10, 4.0, 1.0 / 60.0, &[wall]);
        assert!(obstructed);
        // Camera must stay at least near_plane * 1.5 + 0.08 (= 0.23m) in front of wall face z=-2.0
        assert!(cam_hit.z > -1.80, "Near-plane clipped wall: z={}", cam_hit.z);

        // Recovery after wall clears must converge identically at 30, 60, and 120 FPS
        let mut final_dists = Vec::new();
        for fps in [30usize, 60, 120] {
            let dt = 1.0_f32 / fps as f32;
            let mut d = d_hit;
            for _ in 0..(fps / 2) {
                let (_, nd, obs) =
                    resolve_camera_spring_arm_with_near_plane(focus, desired, 0.18, 0.10, d, dt, &[]);
                assert!(!obs);
                d = nd;
            }
            final_dists.push(d);
        }
        assert!((final_dists[0] - final_dists[1]).abs() < 0.02);
        assert!((final_dists[1] - final_dists[2]).abs() < 0.02);

        // 1. Tall wall at X in [1.0..2.0], Y in [0.0..3.0], Z in [-2.0..2.0]
        let wall = ObstacleBox {
            min: Vec3::new(1.0, 0.0, -2.0),
            max: Vec3::new(2.0, 3.0, 2.0),
        };
        let res = col.resolve(Vec3::new(0.85, 0.0, 0.0), &[wall]);
        assert!(res.hit_wall);
        assert!(res.position.x <= 1.0 - col.radius + 0.01);

        // 2. Low stair step at Y in [0.0..0.35] -> character steps smoothly on top!
        let step = ObstacleBox {
            min: Vec3::new(-1.0, 0.0, -1.0),
            max: Vec3::new(1.0, 0.35, 1.0),
        };
        let res2 = col.resolve(Vec3::new(0.0, 0.0, 0.0), &[step]);
        assert!(!res2.hit_wall);
        assert!(res2.grounded);
        assert!((res2.position.y - 0.35).abs() < 1e-4);
    }

    #[test]
    fn test_camera_spring_arm_wall_collision() {
        // Wall behind player at Z in [2.0..3.0]
        let wall = ObstacleBox {
            min: Vec3::new(-4.0, 0.0, 2.0),
            max: Vec3::new(4.0, 4.0, 3.0),
        };
        let focus = Vec3::new(0.0, 1.4, 0.0);
        let desired = Vec3::new(0.0, 1.8, 4.8);
        let probe = 0.24;

        let blocked = resolve_camera_spring_arm(focus, desired, probe, &[wall]);
        assert!(
            blocked.z <= 2.0 - probe + 0.02,
            "Camera must stop in front of wall (got z={})",
            blocked.z
        );

        let clear = resolve_camera_spring_arm(focus, desired, probe, &[]);
        assert!(
            (clear - desired).length() < 1e-3,
            "Unobstructed camera should reach full boom distance"
        );
    }

    #[test]
    fn test_rotated_and_lifted_obstacle_leaves_no_ghost_collision() {
        let mut world = World::default();
        let mut meshes = engine_core::asset_registry::AssetRegistry::default();
        meshes.register_mesh("cube", engine_core::mesh::MeshData::cube(1.0), true);

        // 1. Place a long beam (4m on X, 1m on Y, 0.5m on Z) on the floor at (0, 0.5, 0)
        let id = world.spawn(
            engine_core::world::Entity::new("Beam")
                .with_mesh("cube", "metal")
                .with_transform(engine_core::world::Transform {
                    position: Vec3::new(0.0, 0.5, 0.0),
                    rotation: glam::Quat::IDENTITY,
                    scale: Vec3::new(4.0, 1.0, 0.5),
                }),
        );
        let col = CharacterCollider::default();
        let obs1 = CharacterCollider::gather_world_obstacles(&world, &meshes);
        assert!(col.resolve(Vec3::new(1.5, 0.0, 0.0), &obs1).hit_wall);

        // 2. Rotate 90 deg around Y (now 0.5m on X, 4m on Z) and lift up to Y = 4.0
        if let Some(e) = world.get_mut(id) {
            e.transform.rotation = glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
            e.transform.position = Vec3::new(0.0, 4.0, 0.0);
        }
        let obs2 = CharacterCollider::gather_world_obstacles(&world, &meshes);
        assert_eq!(obs2.len(), 1);
        // Rotated extents must reflect 90 deg rotation (X half-extent ~0.25, Z half-extent ~2.0)
        let ext = (obs2[0].max - obs2[0].min) * 0.5;
        assert!((ext.x - 0.25).abs() < 1e-3 && (ext.z - 2.0).abs() < 1e-3);
        // Ground at old position (1.5, 0, 0) and directly underneath (0, 0, 0) must be completely clear!
        assert!(!col.resolve(Vec3::new(1.5, 0.0, 0.0), &obs2).hit_wall);
        assert!(!col.resolve(Vec3::new(0.0, 0.0, 0.0), &obs2).hit_wall);
    }

    #[test]
    fn empty_streaming_layers_do_not_become_character_obstacles() {
        let mut world = World::default();
        let mut meshes = engine_core::asset_registry::AssetRegistry::default();
        let empty = engine_core::mesh::MeshData::new("unloaded", Vec::new(), Vec::new());
        meshes.register_mesh("unloaded", empty, true);
        world.spawn(
            engine_core::world::Entity::new("Unloaded layer").with_mesh("unloaded", "default"),
        );

        assert!(CharacterCollider::gather_world_obstacles(&world, &meshes).is_empty());
    }

    #[test]
    fn test_character_roles_and_dead_entities_never_block_player() {
        let mut world = World::default();
        let mut meshes = engine_core::asset_registry::AssetRegistry::default();
        meshes.register_mesh("cube", engine_core::mesh::MeshData::cube(1.0), true);

        world.spawn(
            engine_core::world::Entity::new("Fighter_Visual")
                .with_class("StaticMeshActor")
                .with_mesh("cube", "character_mat")
                .with_tag("CharacterVisual"),
        );
        world.spawn(
            engine_core::world::Entity::new("Dead_Corpse")
                .with_mesh("cube", "character_mat")
                .with_tag("CharacterRoot")
                .with_tag("Dead"),
        );
        let obs = CharacterCollider::gather_world_obstacles(&world, &meshes);
        assert!(
            obs.is_empty(),
            "character roles and dead entities must not become static walls"
        );
    }
}
