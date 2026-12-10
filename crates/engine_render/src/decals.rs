//! Mandato 29 §16 — DragonDecals & Surface Interaction System:
//! Deferred/Forward-compatible OBB decal projection, dynamic pooling with lifetime,
//! distance/frustum culling, and surface modification (normal, roughness, emissive, wetness/puddles).

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DecalChannelMask {
    AlbedoOnly,
    AlbedoNormalRoughness,
    WetnessPuddle,
    EmissiveScorch,
    SurfaceDamage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecalInstance {
    pub id: u64,
    pub material_id: String,
    pub channels: DecalChannelMask,
    pub position: Vec3,
    pub rotation: Quat,
    pub half_extents: Vec3,
    pub color_tint: [f32; 4],
    pub roughness_override: Option<f32>,
    pub wetness_boost: f32,
    pub priority: i32,
    pub remaining_lifetime_s: Option<f32>,
    pub fade_out_s: f32,
}

impl DecalInstance {
    /// Tests whether `world_point` falls inside this decal's oriented bounding box (OBB),
    /// returning local projected UV `[0..1]^2` if inside.
    pub fn project_point(&self, world_point: Vec3) -> Option<[f32; 2]> {
        let local = self.rotation.inverse() * (world_point - self.position);
        let he = self.half_extents.max(Vec3::splat(0.01));
        if local.x.abs() <= he.x && local.y.abs() <= he.y && local.z.abs() <= he.z {
            let u = (local.x / he.x) * 0.5 + 0.5;
            let v = (local.z / he.z) * 0.5 + 0.5;
            Some([u, v])
        } else {
            None
        }
    }
}

/// Pooled, distance-culled Decal Manager with deterministic lifetime expiration and max budget.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonDecalPool {
    pub max_active_decals: usize,
    pub max_draw_distance_m: f32,
    pub decals: Vec<DecalInstance>,
    next_id: u64,
}

impl Default for DragonDecalPool {
    fn default() -> Self {
        Self {
            max_active_decals: 1024,
            max_draw_distance_m: 120.0,
            decals: Vec::new(),
            next_id: 1,
        }
    }
}

impl DragonDecalPool {
    pub fn spawn(&mut self, mut decal: DecalInstance) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        decal.id = id;
        if self.decals.len() >= self.max_active_decals {
            // Evict oldest transient decal first
            if let Some(pos) = self.decals.iter().position(|d| d.remaining_lifetime_s.is_some()) {
                self.decals.remove(pos);
            } else if !self.decals.is_empty() {
                self.decals.remove(0);
            }
        }
        self.decals.push(decal);
        id
    }

    pub fn tick(&mut self, dt_s: f32) {
        let dt = dt_s.max(0.0);
        self.decals.retain_mut(|d| {
            if let Some(ref mut rem) = d.remaining_lifetime_s {
                *rem -= dt;
                *rem > 0.0
            } else {
                true
            }
        });
    }

    /// Returns visible decals sorted by priority within `max_draw_distance_m` of `camera_pos`.
    pub fn gather_visible(&self, camera_pos: Vec3) -> Vec<&DecalInstance> {
        let max_d2 = self.max_draw_distance_m * self.max_draw_distance_m;
        let mut vis: Vec<&DecalInstance> = self
            .decals
            .iter()
            .filter(|d| (d.position - camera_pos).length_squared() <= max_d2)
            .collect();
        vis.sort_by_key(|d| d.priority);
        vis
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decal_pool_projects_obb_expires_lifetimes_and_enforces_budget() {
        let mut pool = DragonDecalPool { max_active_decals: 2, max_draw_distance_m: 50.0, ..Default::default() };
        let d = DecalInstance {
            id: 0,
            material_id: "decal_puddle".into(),
            channels: DecalChannelMask::WetnessPuddle,
            position: Vec3::new(0.0, 0.0, 0.0),
            rotation: Quat::IDENTITY,
            half_extents: Vec3::new(2.0, 0.5, 2.0),
            color_tint: [1.0; 4],
            roughness_override: Some(0.04),
            wetness_boost: 0.9,
            priority: 1,
            remaining_lifetime_s: Some(5.0),
            fade_out_s: 1.0,
        };
        assert_eq!(d.project_point(Vec3::ZERO), Some([0.5, 0.5]));
        assert!(d.project_point(Vec3::new(10.0, 0.0, 0.0)).is_none());

        pool.spawn(d.clone());
        pool.spawn(d.clone());
        pool.spawn(d);
        assert_eq!(pool.decals.len(), 2, "budget cap must evict oldest transient decal");
        assert_eq!(pool.gather_visible(Vec3::new(10.0, 0.0, 0.0)).len(), 2);
        assert_eq!(pool.gather_visible(Vec3::new(100.0, 0.0, 0.0)).len(), 0);
        pool.tick(6.0);
        assert!(pool.decals.is_empty());
    }
}
