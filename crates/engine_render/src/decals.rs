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
            if let Some(pos) = self
                .decals
                .iter()
                .position(|d| d.remaining_lifetime_s.is_some())
            {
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

/// Mandato 30 §17 (WS11): Canonical surface interaction decal presets (impact, tire skid, puddle, scorch, footprint).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DecalSurfacePreset {
    BulletImpactConcrete,
    TireSkidMark,
    WetRainPuddle,
    PlasmaScorch,
    SnowFootprint,
    MudSplatter,
}

impl DecalSurfacePreset {
    pub const ALL: [Self; 6] = [
        Self::BulletImpactConcrete,
        Self::TireSkidMark,
        Self::WetRainPuddle,
        Self::PlasmaScorch,
        Self::SnowFootprint,
        Self::MudSplatter,
    ];

    pub fn instantiate(self, position: Vec3, rotation: Quat) -> DecalInstance {
        match self {
            Self::BulletImpactConcrete => DecalInstance {
                id: 0,
                material_id: "rde.decal.bullet_concrete".into(),
                channels: DecalChannelMask::SurfaceDamage,
                position,
                rotation,
                half_extents: Vec3::new(0.18, 0.15, 0.18),
                color_tint: [0.22, 0.21, 0.20, 0.95],
                roughness_override: Some(0.92),
                wetness_boost: 0.0,
                priority: 10,
                remaining_lifetime_s: Some(45.0),
                fade_out_s: 3.0,
            },
            Self::TireSkidMark => DecalInstance {
                id: 0,
                material_id: "rde.decal.tire_skid".into(),
                channels: DecalChannelMask::AlbedoNormalRoughness,
                position,
                rotation,
                half_extents: Vec3::new(0.16, 0.10, 1.40),
                color_tint: [0.06, 0.06, 0.07, 0.85],
                roughness_override: Some(0.76),
                wetness_boost: 0.0,
                priority: 5,
                remaining_lifetime_s: Some(60.0),
                fade_out_s: 5.0,
            },
            Self::WetRainPuddle => DecalInstance {
                id: 0,
                material_id: "rde.decal.wet_puddle".into(),
                channels: DecalChannelMask::WetnessPuddle,
                position,
                rotation,
                half_extents: Vec3::new(1.80, 0.25, 1.80),
                color_tint: [0.55, 0.58, 0.62, 0.90],
                roughness_override: Some(0.03),
                wetness_boost: 0.95,
                priority: 1,
                remaining_lifetime_s: None,
                fade_out_s: 2.0,
            },
            Self::PlasmaScorch => DecalInstance {
                id: 0,
                material_id: "rde.decal.plasma_scorch".into(),
                channels: DecalChannelMask::EmissiveScorch,
                position,
                rotation,
                half_extents: Vec3::new(0.85, 0.30, 0.85),
                color_tint: [1.0, 0.38, 0.08, 1.0],
                roughness_override: Some(0.88),
                wetness_boost: 0.0,
                priority: 15,
                remaining_lifetime_s: Some(25.0),
                fade_out_s: 4.0,
            },
            Self::SnowFootprint => DecalInstance {
                id: 0,
                material_id: "rde.decal.snow_footprint".into(),
                channels: DecalChannelMask::AlbedoNormalRoughness,
                position,
                rotation,
                half_extents: Vec3::new(0.14, 0.12, 0.28),
                color_tint: [0.78, 0.84, 0.92, 0.88],
                roughness_override: Some(0.65),
                wetness_boost: 0.15,
                priority: 8,
                remaining_lifetime_s: Some(90.0),
                fade_out_s: 8.0,
            },
            Self::MudSplatter => DecalInstance {
                id: 0,
                material_id: "rde.decal.mud_splatter".into(),
                channels: DecalChannelMask::AlbedoNormalRoughness,
                position,
                rotation,
                half_extents: Vec3::new(0.65, 0.20, 0.65),
                color_tint: [0.24, 0.17, 0.10, 0.92],
                roughness_override: Some(0.32),
                wetness_boost: 0.55,
                priority: 6,
                remaining_lifetime_s: Some(50.0),
                fade_out_s: 4.0,
            },
        }
    }
}

/// Mandato 30 §17 (WS11): WGSL Compute Shader for OBB Decal Projection, Normal-Angle Stretching
/// Rejection, Radial Soft Edge Falloff, and PBR Roughness/Wetness Modification (validated via naga).
pub const DECAL_OBB_PROJECT_WGSL: &str = r#"
struct DecalProjCase {
    world_pos_pad: vec4<f32>,      // xyz = receiver world_pos
    surf_normal_rough: vec4<f32>,  // xyz = receiver world_normal, w = base_roughness
    decal_center_wet: vec4<f32>,   // xyz = decal_center, w = decal_target_roughness
    decal_half_ext_op: vec4<f32>,  // xyz = half_extents, w = decal_opacity
    out_uv_alpha_rough: vec4<f32>, // xy = decal_uv, z = effective_alpha, w = blended_roughness
};

@group(0) @binding(0) var<storage, read_write> cases: array<DecalProjCase>;

@compute @workgroup_size(64)
fn decal_obb_project_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&cases)) { return; }
    let c = cases[id.x];
    let he = max(c.decal_half_ext_op.xyz, vec3<f32>(0.01));
    let local = (c.world_pos_pad.xyz - c.decal_center_wet.xyz) / he;
    if (abs(local.x) > 1.0 || abs(local.y) > 1.0 || abs(local.z) > 1.0) {
        cases[id.x].out_uv_alpha_rough = vec4<f32>(0.0, 0.0, 0.0, c.surf_normal_rough.w);
        return;
    }
    let uv = local.xz * 0.5 + vec2<f32>(0.5);
    // Reject steep grazing surfaces (dot with +Y projection axis) to prevent wall stretching
    let angle_fade = smoothstep(0.15, 0.45, dot(normalize(c.surf_normal_rough.xyz), vec3<f32>(0.0, 1.0, 0.0)));
    let radial = 1.0 - smoothstep(0.75, 1.0, length(local.xz));
    let alpha = clamp(c.decal_half_ext_op.w * angle_fade * radial, 0.0, 1.0);
    let rough = mix(c.surf_normal_rough.w, c.decal_center_wet.w, alpha);
    cases[id.x].out_uv_alpha_rough = vec4<f32>(uv, alpha, rough);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decal_pool_projects_obb_expires_lifetimes_and_enforces_budget() {
        let mut pool = DragonDecalPool {
            max_active_decals: 2,
            max_draw_distance_m: 50.0,
            ..Default::default()
        };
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
        assert_eq!(
            pool.decals.len(),
            2,
            "budget cap must evict oldest transient decal"
        );
        assert_eq!(pool.gather_visible(Vec3::new(10.0, 0.0, 0.0)).len(), 2);
        assert_eq!(pool.gather_visible(Vec3::new(100.0, 0.0, 0.0)).len(), 0);
        pool.tick(6.0);
        assert!(pool.decals.is_empty());

        for p in DecalSurfacePreset::ALL {
            let inst = p.instantiate(Vec3::ZERO, Quat::IDENTITY);
            assert!(inst.project_point(Vec3::ZERO).is_some());
        }
        let spv = crate::shaders::compile_wgsl_to_spirv(
            DECAL_OBB_PROJECT_WGSL,
            "decal_obb_project_main",
            crate::shaders::ShaderStage::Compute,
        )
        .expect("DECAL_OBB_PROJECT_WGSL must compile to SPIR-V");
        assert!(!spv.is_empty());
    }
}
