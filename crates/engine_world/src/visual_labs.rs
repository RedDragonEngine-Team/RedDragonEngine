//! Standardized Visual Quality Laboratory Scenes (§58).
//!
//! Provides reproducible test scenes for:
//! - `LightingLaboratory` (Direct, Indirect GI, Area Rect, Spot, Emissive, Interior/Exterior)
//! - `ShadowLaboratory` (Near/Far, Small/Large casters, Dynamic moving casters, Penumbra)
//! - `ReflectionLaboratory` (Mirrors, Metals, Glass, Water, Roughness sweep 0.05..0.95)
//! - `MaterialLaboratory` (PBR 17-category showcase)
//! - `ColorHdrLaboratory` (High-luminance HDR highlights, deep shadows, saturated primaries)
//! - `TemporalQualityLaboratory` (Thin fences/bars, fine checkerboards, high-contrast edges)
//! - `OpenWorldVisualBenchmark` (Urban buildings, roads, interior, lights, water, foliage)

use crate::lab_scenes::{build_lab_scene, LabBuildSummary, LabSceneKind};
use crate::spline::{Spline, SplineKind};
use engine_core::material::Material;
use engine_core::material_library::default_17_category_library;
use engine_core::world::{Entity, LightComponent, Transform};
use engine_core::EngineContext;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VisualLabKind {
    LightingLaboratory,
    ShadowLaboratory,
    ReflectionLaboratory,
    MaterialLaboratory,
    ColorHdrLaboratory,
    TemporalQualityLaboratory,
    OpenWorldVisualBenchmark,
}

impl VisualLabKind {
    pub const ALL: [Self; 7] = [
        Self::LightingLaboratory,
        Self::ShadowLaboratory,
        Self::ReflectionLaboratory,
        Self::MaterialLaboratory,
        Self::ColorHdrLaboratory,
        Self::TemporalQualityLaboratory,
        Self::OpenWorldVisualBenchmark,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::LightingLaboratory => "Lighting Laboratory",
            Self::ShadowLaboratory => "Shadow Laboratory",
            Self::ReflectionLaboratory => "Reflection & Water Laboratory",
            Self::MaterialLaboratory => "Material Laboratory",
            Self::ColorHdrLaboratory => "Color & HDR Laboratory",
            Self::TemporalQualityLaboratory => "Temporal Quality Laboratory",
            Self::OpenWorldVisualBenchmark => "Open World Visual Benchmark",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let l = name.to_lowercase();
        if l.contains("shadow") {
            Some(Self::ShadowLaboratory)
        } else if l.contains("reflect") || l.contains("water") {
            Some(Self::ReflectionLaboratory)
        } else if l.contains("material") {
            Some(Self::MaterialLaboratory)
        } else if l.contains("color") || l.contains("hdr") {
            Some(Self::ColorHdrLaboratory)
        } else if l.contains("temporal") {
            Some(Self::TemporalQualityLaboratory)
        } else if l.contains("open") || l.contains("world") {
            Some(Self::OpenWorldVisualBenchmark)
        } else if l.contains("light") {
            Some(Self::LightingLaboratory)
        } else {
            None
        }
    }
}

pub fn build_visual_lab(ctx: &EngineContext, kind: VisualLabKind) -> LabBuildSummary {
    match kind {
        VisualLabKind::MaterialLaboratory => return build_lab_scene(ctx, LabSceneKind::MaterialTextureLaboratory, 64),
        VisualLabKind::OpenWorldVisualBenchmark => {
            let mut sum = build_lab_scene(ctx, LabSceneKind::LevelDesignLaboratory, 512);
            sum.scene = kind.label().into();
            return sum;
        }
        _ => {}
    }

    {
        let mut mlib = ctx.materials.write();
        for (_cat, mat) in default_17_category_library() {
            if mlib.get(&mat.name).is_none() {
                mlib.insert(mat);
            }
        }
    }

    let mut w = ctx.world.write();
    w.entities.clear();
    w.level_name = kind.label().to_string();

    let mut sun = Entity::new("Sun_DirectionalLight").with_class("DirectionalLight");
    sun.transform.position = Vec3::new(0.0, 18.0, 0.0);
    sun.transform.rotation = Quat::from_euler(glam::EulerRot::YXZ, 0.65, -0.75, 0.0);
    sun.light = Some(LightComponent::directional());
    w.spawn(sun);

    let mut sky = Entity::new("Sky_HemisphereLight").with_class("SkyLight");
    sky.transform.position = Vec3::new(0.0, 14.0, 0.0);
    sky.light = Some(LightComponent::sky_light([0.36, 0.56, 0.86], 0.85));
    w.spawn(sky);

    w.spawn(
        Entity::new("VisualLab_Floor")
            .with_class("StaticMesh")
            .with_mesh("cube", "M_Concrete_Poured")
            .with_transform(Transform {
                position: Vec3::new(0.0, -0.25, 0.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(50.0, 0.5, 50.0),
            }),
    );

    match kind {
        VisualLabKind::LightingLaboratory => {
            // Enclosed alcove + outdoor area + Rect/Spot/Point/Emissive lights for color bleeding & indoor/outdoor contrast
            for (name, pos, scale, mat) in [
                ("Alcove_BackWall", Vec3::new(0.0, 2.5, -5.0), Vec3::new(10.0, 5.0, 0.4), "M_Brick_RedMasonry"),
                ("Alcove_LeftWall", Vec3::new(-5.0, 2.5, -2.0), Vec3::new(0.4, 5.0, 6.0), "M_Stone_Limestone"),
                ("Alcove_Roof", Vec3::new(0.0, 5.1, -2.0), Vec3::new(10.4, 0.3, 6.4), "M_Concrete_Poured"),
                ("Emissive_Beacon", Vec3::new(3.2, 1.2, -3.5), Vec3::splat(0.8), "M_Emissive_Neon"),
                ("Center_ChromeSphere", Vec3::new(0.0, 1.2, -2.0), Vec3::splat(1.4), "M_Metal_BrushedSteel"),
            ] {
                w.spawn(Entity::new(name).with_class("StaticMesh").with_mesh(if name.contains("Sphere") { "sphere" } else { "cube" }, mat).with_transform(Transform { position: pos, rotation: Quat::IDENTITY, scale }));
            }
            let mut rect = Entity::new("Area_RectLight").with_class("RectLight");
            rect.transform.position = Vec3::new(-2.0, 4.2, -2.0);
            rect.light = Some(LightComponent::rect([1.0, 0.88, 0.72], 4.5, 14.0, 3.0, 1.5));
            w.spawn(rect);
            let mut spot = Entity::new("Accent_SpotLight").with_class("SpotLight");
            spot.transform.position = Vec3::new(3.5, 4.5, 1.5);
            spot.transform.rotation = Quat::from_euler(glam::EulerRot::YXZ, -0.5, -0.7, 0.0);
            spot.light = Some(LightComponent::spot([0.38, 0.72, 1.0], 6.0, 16.0, 18.0, 36.0));
            w.spawn(spot);
        }
        VisualLabKind::ShadowLaboratory => {
            // Near tiny objects + medium pillars + tall tower to stress shadow bias, acne, and penumbra
            for i in 0..8 {
                let x = (i as f32 - 3.5) * 2.2;
                let s = 0.18 + (i as f32) * 0.25;
                w.spawn(
                    Entity::new(format!("Shadow_Caster_{}", i))
                        .with_class("StaticMesh")
                        .with_mesh(if i % 2 == 0 { "cube" } else { "sphere" }, "M_Stone_Limestone")
                        .with_transform(Transform {
                            position: Vec3::new(x, s * 1.4, -2.0),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::new(s, s * 2.8, s),
                        }),
                );
            }
        }
        VisualLabKind::ReflectionLaboratory => {
            // Roughness sweep spheres (0.05..0.95) + Water pool + Glass panels
            drop(w);
            for i in 0..7 {
                let r = 0.06 + (i as f32 / 6.0) * 0.88;
                let mname = format!("M_ReflSweep_{}", i);
                let mut m = Material::preset(&mname, engine_core::material::PhysicalSurfaceType::Metal);
                m.base_color = [0.85, 0.86, 0.90, 1.0];
                m.metallic = 1.0;
                m.roughness = r;
                ctx.materials.write().insert(m);
                ctx.world.write().spawn(
                    Entity::new(format!("Metal_Rough_{:.2}", r))
                        .with_class("StaticMesh")
                        .with_mesh("sphere", mname)
                        .with_transform(Transform {
                            position: Vec3::new((i as f32 - 3.0) * 2.1, 1.2, -1.5),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::splat(1.2),
                        }),
                );
            }
            let mut w2 = ctx.world.write();
            w2.spawn(
                Entity::new("Animated_Water_Pool")
                    .with_class("StaticMesh")
                    .with_mesh("cube", "M_Water_Clear")
                    .with_transform(Transform {
                        position: Vec3::new(0.0, 0.08, 4.5),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(14.0, 0.16, 6.0),
                    }),
            );
            w2.spawn(
                Entity::new("Glass_Pane_1")
                    .with_class("StaticMesh")
                    .with_mesh("cube", "M_Glass_Architectural")
                    .with_transform(Transform {
                        position: Vec3::new(0.0, 2.0, 1.2),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(6.0, 3.0, 0.12),
                    }),
            );
            drop(w2);
            let entities_spawned = ctx.world.read().entities.len();
            return LabBuildSummary { scene: kind.label().into(), entities_spawned, materials_registered: 7, volumes_created: 0 };
        }
        VisualLabKind::ColorHdrLaboratory => {
            drop(w);
            let primaries = [
                ("HDR_Red", [1.0, 0.05, 0.05, 1.0], 6.0),
                ("HDR_Green", [0.05, 1.0, 0.08, 1.0], 6.0),
                ("HDR_Blue", [0.08, 0.22, 1.0, 1.0], 6.0),
                ("HDR_WhitePeak", [1.0, 0.98, 0.95, 1.0], 14.0),
                ("HDR_Gold", [1.0, 0.72, 0.15, 1.0], 8.0),
            ];
            for (idx, (nm, col, str_e)) in primaries.iter().enumerate() {
                let mut m = Material::preset(*nm, engine_core::material::PhysicalSurfaceType::Glass);
                m.base_color = *col;
                m.emissive = [col[0], col[1], col[2]];
                m.emissive_strength = *str_e;
                ctx.materials.write().insert(m);
                ctx.world.write().spawn(
                    Entity::new(*nm)
                        .with_class("StaticMesh")
                        .with_mesh("sphere", *nm)
                        .with_transform(Transform {
                            position: Vec3::new((idx as f32 - 2.0) * 2.5, 1.3, 0.0),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::splat(1.2),
                        }),
                );
            }
            let entities_spawned = ctx.world.read().entities.len();
            return LabBuildSummary { scene: kind.label().into(), entities_spawned, materials_registered: 5, volumes_created: 0 };
        }
        VisualLabKind::TemporalQualityLaboratory => {
            // Thin vertical fence slats & high-frequency spline road to test aliasing & temporal stability
            for i in 0..24 {
                w.spawn(
                    Entity::new(format!("Thin_Bar_{}", i))
                        .with_class("StaticMesh")
                        .with_mesh("cube", "M_Metal_BrushedSteel")
                        .with_transform(Transform {
                            position: Vec3::new((i as f32 - 11.5) * 0.45, 1.5, -3.0),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::new(0.06, 3.0, 0.06),
                        }),
                );
            }
            let mut sp = Spline::new("Temporal_Track", SplineKind::CatmullRom, false);
            sp.add_point(Vec3::new(-12.0, 0.05, 4.0), 3.0, 0.0);
            sp.add_point(Vec3::new(0.0, 0.05, 6.0), 3.0, 0.0);
            sp.add_point(Vec3::new(12.0, 0.05, 4.0), 3.0, 0.0);
            ctx.meshes.write().insert("temporal_track".into(), sp.extrude_ribbon_mesh(24, 0.05));
            w.spawn(Entity::new("Temporal_Track").with_class("SplineMesh").with_mesh("temporal_track", "M_Asphalt_Road"));
        }
        VisualLabKind::MaterialLaboratory | VisualLabKind::OpenWorldVisualBenchmark => {}
    }

    let entities_spawned = w.entities.len();
    LabBuildSummary {
        scene: kind.label().into(),
        entities_spawned,
        materials_registered: 0,
        volumes_created: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_7_visual_quality_labs_build_cleanly() {
        let ctx = EngineContext::new();
        for kind in VisualLabKind::ALL {
            let sum = build_visual_lab(&ctx, kind);
            assert!(sum.entities_spawned >= 8, "{} spawned too few entities", sum.scene);
        }
    }
}
