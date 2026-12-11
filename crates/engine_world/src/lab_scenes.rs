//! Mandatory Demonstration & Validation Laboratory Scenes (§49).
//!
//! Deterministic, runnable scene builders usable from the Editor, CLI, MCP, and automated tests:
//! - `PhysicsLaboratory`
//! - `CharacterPhysicsLaboratory`
//! - `MaterialTextureLaboratory`
//! - `LevelDesignLaboratory`
//! - `LargeWorldBenchmark`

use crate::blockout::blockout_stairs;
use crate::pcg::{execute_pcg_scatter, PcgExclusionZone, PcgScatterRule};
use crate::spline::{Spline, SplineKind};
use crate::terrain::{Terrain, TerrainBrush};
use crate::volumes::{VolumeKind, WorldVolume, WorldVolumeRegistry};
use engine_core::material_library::default_17_category_library;
use engine_core::world::{Entity, LightComponent, Transform};
use engine_core::EngineContext;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LabSceneKind {
    PhysicsLaboratory,
    CharacterPhysicsLaboratory,
    MaterialTextureLaboratory,
    LevelDesignLaboratory,
    LargeWorldBenchmark,
}

impl LabSceneKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::PhysicsLaboratory => "Physics Laboratory",
            Self::CharacterPhysicsLaboratory => "Character Physics Laboratory",
            Self::MaterialTextureLaboratory => "Material & Texture Laboratory",
            Self::LevelDesignLaboratory => "Level Design Laboratory",
            Self::LargeWorldBenchmark => "Large World Benchmark",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let l = name.to_lowercase();
        if l.contains("character") {
            Some(Self::CharacterPhysicsLaboratory)
        } else if l.contains("physics") {
            Some(Self::PhysicsLaboratory)
        } else if l.contains("material") || l.contains("texture") {
            Some(Self::MaterialTextureLaboratory)
        } else if l.contains("level") {
            Some(Self::LevelDesignLaboratory)
        } else if l.contains("large") || l.contains("bench") {
            Some(Self::LargeWorldBenchmark)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LabBuildSummary {
    pub scene: String,
    pub entities_spawned: usize,
    pub materials_registered: usize,
    pub volumes_created: usize,
}

/// Builds one of the 5 mandatory demonstration laboratory scenes into `ctx`.
pub fn build_lab_scene(
    ctx: &EngineContext,
    kind: LabSceneKind,
    benchmark_scale: usize,
) -> LabBuildSummary {
    let mut volumes = WorldVolumeRegistry::default();
    let mut mats_added = 0usize;

    // Ensure 17-category material library is registered
    {
        let mut mlib = ctx.materials.write();
        for (_cat, mat) in default_17_category_library() {
            if mlib.get(&mat.name).is_none() {
                mlib.insert(mat);
                mats_added += 1;
            }
        }
    }

    // Reset world cleanly with sun + sky light
    {
        let mut w = ctx.world.write();
        w.entities.clear();
        w.level_name = kind.label().to_string();
        let mut sun = Entity::new("Sun_DirectionalLight").with_class("DirectionalLight");
        sun.transform.position = Vec3::new(0.0, 18.0, 0.0);
        sun.transform.rotation = Quat::from_euler(glam::EulerRot::YXZ, 0.65, -0.78, 0.0);
        sun.light = Some(LightComponent::directional());
        w.spawn(sun);

        let mut sky = Entity::new("Sky_HemisphereLight").with_class("SkyLight");
        sky.transform.position = Vec3::new(0.0, 14.0, 0.0);
        sky.light = Some(LightComponent::sky_light([0.38, 0.58, 0.88], 0.9));
        w.spawn(sky);

        // Base floor
        w.spawn(
            Entity::new("Lab_Floor")
                .with_class("StaticMesh")
                .with_mesh("cube", "M_Concrete_Poured")
                .with_transform(Transform {
                    position: Vec3::new(0.0, -0.25, 0.0),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(60.0, 0.5, 60.0),
                }),
        );
    }

    match kind {
        LabSceneKind::PhysicsLaboratory => {
            let mut w = ctx.world.write();
            // 1. Stacked tower (stability test)
            for i in 0..6 {
                w.spawn(
                    Entity::new(format!("Stack_Cube_{}", i))
                        .with_class("StaticMesh")
                        .with_mesh("cube", "M_Wood_OakPlanks")
                        .with_tag("PhysicsDynamic")
                        .with_transform(Transform {
                            position: Vec3::new(-4.0, 0.5 + i as f32 * 1.01, 0.0),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::splat(1.0),
                        }),
                );
            }
            // 2. Material friction ramps (Wood, Steel, Asphalt, Rubber)
            for (idx, (mat, x)) in [
                ("M_Wood_OakPlanks", 1.5),
                ("M_Metal_BrushedSteel", 4.5),
                ("M_Asphalt_Road", 7.5),
                ("M_Glass_Architectural", 10.5),
            ]
            .iter()
            .enumerate()
            {
                w.spawn(
                    Entity::new(format!("Friction_Ramp_{}", idx))
                        .with_class("Blockout")
                        .with_mesh("cube", *mat)
                        .with_transform(Transform {
                            position: Vec3::new(*x, 1.2, -3.0),
                            rotation: Quat::from_rotation_x(24.0_f32.to_radians()),
                            scale: Vec3::new(2.2, 0.2, 6.0),
                        }),
                );
                w.spawn(
                    Entity::new(format!("Test_Mass_Sphere_{}", idx))
                        .with_class("StaticMesh")
                        .with_mesh("sphere", *mat)
                        .with_tag("PhysicsDynamic")
                        .with_transform(Transform {
                            position: Vec3::new(*x, 2.8, -5.2),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::splat(0.65),
                        }),
                );
            }
            // 3. Pendulum / Rope anchor frame
            w.spawn(
                Entity::new("Pendulum_Anchor_Beam")
                    .with_class("StaticMesh")
                    .with_mesh("cube", "M_Metal_BrushedSteel")
                    .with_transform(Transform {
                        position: Vec3::new(-9.0, 5.5, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(4.0, 0.3, 0.3),
                    }),
            );
            volumes.add(
                WorldVolume::aabb(
                    "LowGravity_TestZone",
                    VolumeKind::Physics,
                    Vec3::new(-12.0, 0.0, 4.0),
                    Vec3::new(-6.0, 6.0, 10.0),
                )
                .with_prop("gravity_y", "-1.62"),
            );
        }
        LabSceneKind::CharacterPhysicsLaboratory => {
            ctx.insert_mesh("lab_stairs", blockout_stairs(3.0, 2.4, 4.5, 10));
            let mut w = ctx.world.write();
            w.spawn(
                Entity::new("PlayerStart_CharLab")
                    .with_class("PlayerStart")
                    .with_transform(Transform {
                        position: Vec3::new(0.0, 0.0, 6.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    }),
            );
            w.spawn(
                Entity::new("Staircase_Test")
                    .with_class("Blockout")
                    .with_mesh("lab_stairs", "M_Concrete_Poured")
                    .with_transform(Transform {
                        position: Vec3::new(-4.5, 0.0, -2.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    }),
            );
            for (idx, deg) in [(0, 18.0f32), (1, 35.0), (2, 55.0)] {
                w.spawn(
                    Entity::new(format!("Slope_Ramp_{}deg", deg as i32))
                        .with_class("Blockout")
                        .with_mesh("cube", "M_Asphalt_Road")
                        .with_transform(Transform {
                            position: Vec3::new(2.5 + idx as f32 * 3.2, 1.0, -2.5),
                            rotation: Quat::from_rotation_x(deg.to_radians()),
                            scale: Vec3::new(2.5, 0.2, 5.0),
                        }),
                );
            }
            for i in 0..4 {
                w.spawn(
                    Entity::new(format!("Pushable_Crate_{}", i))
                        .with_class("StaticMesh")
                        .with_mesh("cube", "M_Wood_OakPlanks")
                        .with_tag("PhysicsDynamic")
                        .with_transform(Transform {
                            position: Vec3::new(-2.0 + i as f32 * 1.4, 0.5, 2.0),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::splat(0.9),
                        }),
                );
            }
            volumes.add(WorldVolume::aabb(
                "Ragdoll_ImpactZone",
                VolumeKind::Trigger,
                Vec3::new(6.0, 0.0, 2.0),
                Vec3::new(11.0, 3.0, 7.0),
            ));
        }
        LabSceneKind::MaterialTextureLaboratory => {
            let lib = default_17_category_library();
            let mut w = ctx.world.write();
            for (idx, (_cat, mat)) in lib.iter().enumerate() {
                let col = (idx % 6) as f32;
                let row = (idx / 6) as f32;
                let x = (col - 2.5) * 2.4;
                let z = (row - 1.0) * 2.8;
                w.spawn(
                    Entity::new(format!("Pedestal_{}", mat.name))
                        .with_class("StaticMesh")
                        .with_mesh("cube", "M_Stone_Limestone")
                        .with_transform(Transform {
                            position: Vec3::new(x, 0.45, z),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::new(1.1, 0.9, 1.1),
                        }),
                );
                w.spawn(
                    Entity::new(format!("Preview_{}", mat.name))
                        .with_class("StaticMesh")
                        .with_mesh("sphere", &mat.name)
                        .with_transform(Transform {
                            position: Vec3::new(x, 1.45, z),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::splat(0.95),
                        }),
                );
            }
            let mut key_light = Entity::new("Studio_KeyLight").with_class("RectLight");
            key_light.transform.position = Vec3::new(0.0, 6.0, 5.5);
            key_light.light = Some(LightComponent::rect([1.0, 0.98, 0.94], 4.5, 18.0, 4.0, 2.0));
            w.spawn(key_light);
        }
        LabSceneKind::LevelDesignLaboratory => {
            // Spline road + sculpted terrain + enterable multi-story blockout + PCG trees + volumes
            let mut road = Spline::new("Lab_MainRoad", SplineKind::CatmullRom, false);
            road.add_point(Vec3::new(-18.0, 0.04, 10.0), 5.0, 0.0);
            road.add_point(Vec3::new(-4.0, 0.04, 8.5), 5.0, 0.0);
            road.add_point(Vec3::new(10.0, 0.04, 11.0), 5.2, 2.0);
            road.add_point(Vec3::new(22.0, 0.04, 7.0), 5.0, 0.0);
            ctx.insert_mesh("lab_spline_road", road.extrude_ribbon_mesh(28, 0.05));
            ctx.insert_mesh("lab_bldg_stairs", blockout_stairs(2.2, 3.2, 4.0, 12));

            let mut terrain = Terrain::new("Lab_Terrain", 24, 24, 2.0);
            terrain.apply_brush(TerrainBrush::Raise, -14.0, -14.0, 8.0, 2.8);
            let pcg_pts = execute_pcg_scatter(
                &PcgScatterRule {
                    asset_tag: "tree_pine".into(),
                    seed: 42,
                    bounds_min_xz: [-22.0, -22.0],
                    bounds_max_xz: [22.0, 22.0],
                    target_count: 24,
                    min_spacing_m: 3.5,
                    exclusion_zones: vec![PcgExclusionZone {
                        center: Vec3::ZERO,
                        radius_m: 11.0,
                    }],
                    ..Default::default()
                },
                Some(&terrain),
                &[],
            );

            let mut w = ctx.world.write();
            w.spawn(
                Entity::new("Spline_MainRoad")
                    .with_class("SplineMesh")
                    .with_mesh("lab_spline_road", "M_Asphalt_Road"),
            );
            // Multi-story enterable building (ground walls, upper floor slab, roof, interior stairs)
            for (name, pos, scale, mat) in [
                (
                    "Bldg_Wall_North",
                    Vec3::new(0.0, 3.2, -5.0),
                    Vec3::new(10.0, 6.4, 0.4),
                    "M_Brick_RedMasonry",
                ),
                (
                    "Bldg_Wall_West",
                    Vec3::new(-5.0, 3.2, 0.0),
                    Vec3::new(0.4, 6.4, 10.0),
                    "M_Brick_RedMasonry",
                ),
                (
                    "Bldg_Wall_East",
                    Vec3::new(5.0, 3.2, 0.0),
                    Vec3::new(0.4, 6.4, 10.0),
                    "M_Brick_RedMasonry",
                ),
                (
                    "Bldg_Floor_Level2",
                    Vec3::new(-1.5, 3.2, 0.0),
                    Vec3::new(6.8, 0.3, 9.6),
                    "M_Concrete_Poured",
                ),
                (
                    "Bldg_Roof",
                    Vec3::new(0.0, 6.5, 0.0),
                    Vec3::new(10.6, 0.35, 10.6),
                    "M_Concrete_Poured",
                ),
                (
                    "Bldg_Window_Glass",
                    Vec3::new(0.0, 4.8, 5.0),
                    Vec3::new(5.0, 2.0, 0.12),
                    "M_Glass_Architectural",
                ),
            ] {
                w.spawn(
                    Entity::new(name)
                        .with_class("StaticMesh")
                        .with_mesh("cube", mat)
                        .with_transform(Transform {
                            position: pos,
                            rotation: Quat::IDENTITY,
                            scale,
                        }),
                );
            }
            w.spawn(
                Entity::new("Bldg_Interior_Stairs")
                    .with_class("Blockout")
                    .with_mesh("lab_bldg_stairs", "M_Wood_OakPlanks")
                    .with_transform(Transform {
                        position: Vec3::new(3.2, 0.0, -1.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    }),
            );
            for (i, pt) in pcg_pts.iter().enumerate() {
                w.spawn(
                    Entity::new(format!("PCG_Tree_{}", i))
                        .with_class("Foliage")
                        .with_mesh("cube", "M_Vegetation_Foliage")
                        .with_transform(Transform {
                            position: pt.position + Vec3::new(0.0, 1.5 * pt.scale, 0.0),
                            rotation: Quat::from_rotation_y(pt.yaw_rad),
                            scale: Vec3::new(0.6 * pt.scale, 3.0 * pt.scale, 0.6 * pt.scale),
                        }),
                );
            }
            volumes.add(WorldVolume::aabb(
                "Building_Interior_Audio",
                VolumeKind::AudioRoom,
                Vec3::new(-5.0, 0.0, -5.0),
                Vec3::new(5.0, 6.5, 5.0),
            ));
            volumes.add(WorldVolume::aabb(
                "Building_Weather_Shelter",
                VolumeKind::WeatherExclusion,
                Vec3::new(-5.0, 0.0, -5.0),
                Vec3::new(5.0, 6.5, 5.0),
            ));
            volumes.add(WorldVolume::aabb(
                "Entrance_Trigger",
                VolumeKind::Trigger,
                Vec3::new(-2.0, 0.0, 4.0),
                Vec3::new(2.0, 2.5, 6.5),
            ));
        }
        LabSceneKind::LargeWorldBenchmark => {
            let count = benchmark_scale.clamp(64, 5000);
            let side = (count as f32).sqrt().ceil() as usize;
            let mats = [
                "M_Concrete_Poured",
                "M_Brick_RedMasonry",
                "M_Metal_BrushedSteel",
                "M_Wood_OakPlanks",
                "M_Glass_Architectural",
                "M_Vegetation_Foliage",
            ];
            let mut w = ctx.world.write();
            for i in 0..count {
                let gx = (i % side) as f32;
                let gz = (i / side) as f32;
                let x = (gx - side as f32 * 0.5) * 3.5;
                let z = (gz - side as f32 * 0.5) * 3.5;
                let h = 1.0 + ((i * 37) % 9) as f32 * 0.85;
                w.spawn(
                    Entity::new(format!("World_Prop_{}", i))
                        .with_class("StaticMesh")
                        .with_mesh(
                            if i % 5 == 0 { "sphere" } else { "cube" },
                            mats[i % mats.len()],
                        )
                        .with_transform(Transform {
                            position: Vec3::new(x, h * 0.5, z),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::new(1.2, h, 1.2),
                        }),
                );
            }
        }
    }

    let entities_spawned = ctx.world.read().entities.len();
    LabBuildSummary {
        scene: kind.label().into(),
        entities_spawned,
        materials_registered: mats_added,
        volumes_created: volumes.volumes.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_5_mandatory_lab_scenes_build_cleanly() {
        let ctx = EngineContext::new();
        for kind in [
            LabSceneKind::PhysicsLaboratory,
            LabSceneKind::CharacterPhysicsLaboratory,
            LabSceneKind::MaterialTextureLaboratory,
            LabSceneKind::LevelDesignLaboratory,
            LabSceneKind::LargeWorldBenchmark,
        ] {
            let sum = build_lab_scene(&ctx, kind, 256);
            assert!(
                sum.entities_spawned >= 10,
                "{} spawned too few entities: {}",
                sum.scene,
                sum.entities_spawned
            );
        }
    }
}
