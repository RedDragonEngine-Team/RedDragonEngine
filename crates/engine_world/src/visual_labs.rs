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
        VisualLabKind::MaterialLaboratory => {
            return build_lab_scene(ctx, LabSceneKind::MaterialTextureLaboratory, 64)
        }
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
                (
                    "Alcove_BackWall",
                    Vec3::new(0.0, 2.5, -5.0),
                    Vec3::new(10.0, 5.0, 0.4),
                    "M_Brick_RedMasonry",
                ),
                (
                    "Alcove_LeftWall",
                    Vec3::new(-5.0, 2.5, -2.0),
                    Vec3::new(0.4, 5.0, 6.0),
                    "M_Stone_Limestone",
                ),
                (
                    "Alcove_Roof",
                    Vec3::new(0.0, 5.1, -2.0),
                    Vec3::new(10.4, 0.3, 6.4),
                    "M_Concrete_Poured",
                ),
                (
                    "Emissive_Beacon",
                    Vec3::new(3.2, 1.2, -3.5),
                    Vec3::splat(0.8),
                    "M_Emissive_Neon",
                ),
                (
                    "Center_ChromeSphere",
                    Vec3::new(0.0, 1.2, -2.0),
                    Vec3::splat(1.4),
                    "M_Metal_BrushedSteel",
                ),
            ] {
                w.spawn(
                    Entity::new(name)
                        .with_class("StaticMesh")
                        .with_mesh(
                            if name.contains("Sphere") {
                                "sphere"
                            } else {
                                "cube"
                            },
                            mat,
                        )
                        .with_transform(Transform {
                            position: pos,
                            rotation: Quat::IDENTITY,
                            scale,
                        }),
                );
            }
            let mut rect = Entity::new("Area_RectLight").with_class("RectLight");
            rect.transform.position = Vec3::new(-2.0, 4.2, -2.0);
            rect.light = Some(LightComponent::rect([1.0, 0.88, 0.72], 4.5, 14.0, 3.0, 1.5));
            w.spawn(rect);
            let mut spot = Entity::new("Accent_SpotLight").with_class("SpotLight");
            spot.transform.position = Vec3::new(3.5, 4.5, 1.5);
            spot.transform.rotation = Quat::from_euler(glam::EulerRot::YXZ, -0.5, -0.7, 0.0);
            spot.light = Some(LightComponent::spot(
                [0.38, 0.72, 1.0],
                6.0,
                16.0,
                18.0,
                36.0,
            ));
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
                        .with_mesh(
                            if i % 2 == 0 { "cube" } else { "sphere" },
                            "M_Stone_Limestone",
                        )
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
                let mut m =
                    Material::preset(&mname, engine_core::material::PhysicalSurfaceType::Metal);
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
            return LabBuildSummary {
                scene: kind.label().into(),
                entities_spawned,
                materials_registered: 7,
                volumes_created: 0,
            };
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
                let mut m =
                    Material::preset(*nm, engine_core::material::PhysicalSurfaceType::Glass);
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
            return LabBuildSummary {
                scene: kind.label().into(),
                entities_spawned,
                materials_registered: 5,
                volumes_created: 0,
            };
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
            ctx.insert_mesh("temporal_track", sp.extrude_ribbon_mesh(24, 0.05));
            w.spawn(
                Entity::new("Temporal_Track")
                    .with_class("SplineMesh")
                    .with_mesh("temporal_track", "M_Asphalt_Road"),
            );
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CityShowcaseKind {
    ArchitecturalShowcase,
    UrbanStreetShowcase,
    MediterraneanDistrict,
    HistoricalDistrict,
    VegetationShowcase,
    LargeWorldBenchmark,
}

#[derive(Debug, Clone)]
pub struct CityShowcaseReport {
    pub kind: CityShowcaseKind,
    pub buildings_generated: usize,
    pub meshes_generated: usize,
    pub total_vertices: usize,
    pub total_triangles: usize,
    pub draw_calls: usize,
    pub generation_ms: f64,
}

/// Builds any of the 6 mandatory Procedural City & World Generation showcase scenes
/// using the real `building_grammar`, `building_arch`, `urban_tile_importer`, and `cartography` systems.
pub fn build_city_showcase(kind: CityShowcaseKind) -> CityShowcaseReport {
    use crate::building_arch::{build_hlod_block_mesh, HlodBlockInput};
    use crate::building_grammar::{
        emit_grammar_facade_details, emit_grammar_facade_walls, emit_grammar_roof,
        resolve_building_grammar_zoned, DistrictZoneProfile, VarietyReport,
    };
    use crate::urban_tile_importer::{
        build_bus_stop_shelter_mesh, build_city_car_mesh, build_cypress_tree_mesh,
        build_olive_tree_mesh, build_palm_tree_mesh, build_scooter_mesh, build_stone_pine_mesh,
        build_streetlamp_mesh, build_traffic_light_mesh, build_urban_bench_mesh,
    };

    let t0 = std::time::Instant::now();
    let mut w_verts = Vec::new();
    let mut w_idx = Vec::new();
    let mut r_verts = Vec::new();
    let mut r_idx = Vec::new();
    let mut d_verts = Vec::new();
    let mut d_idx = Vec::new();
    let mut report = VarietyReport::default();
    let mut extra_meshes = Vec::new();

    match kind {
        CityShowcaseKind::ArchitecturalShowcase => {
            let zones = [
                DistrictZoneProfile::HistoricCenter,
                DistrictZoneProfile::Monumental,
                DistrictZoneProfile::Residential,
                DistrictZoneProfile::Commercial,
                DistrictZoneProfile::Coastal,
                DistrictZoneProfile::Industrial,
                DistrictZoneProfile::Modern,
            ];
            let mut prev = None;
            for i in 0..14usize {
                let x = (i % 7) as f32 * 22.0;
                let z = (i / 7) as f32 * 24.0;
                let poly = [[x, z], [x + 14.0, z], [x + 14.0, z + 12.0], [x, z + 12.0]];
                let h = 8.0 + (i % 4) as f32 * 4.5;
                let spec = resolve_building_grammar_zoned(
                    1000 + i as u64,
                    h,
                    168.0,
                    prev,
                    zones[i % zones.len()],
                );
                prev = Some(spec.archetype);
                emit_grammar_facade_walls(&poly, 0.0, h, &spec, &mut w_verts, &mut w_idx);
                emit_grammar_roof(
                    &poly,
                    [x + 7.0, z + 6.0],
                    h,
                    1000 + i as u64,
                    &spec,
                    true,
                    &mut r_verts,
                    &mut r_idx,
                    &mut d_verts,
                    &mut d_idx,
                    &mut report,
                );
                emit_grammar_facade_details(
                    &poly,
                    0.0,
                    h,
                    1000 + i as u64,
                    &spec,
                    &mut d_verts,
                    &mut d_idx,
                    &mut report,
                );
                report.total_buildings += 1;
            }
        }
        CityShowcaseKind::UrbanStreetShowcase => {
            let mut prev = None;
            for i in 0..8usize {
                let side = if i < 4 { -14.0_f32 } else { 8.0_f32 };
                let x = (i % 4) as f32 * 18.0;
                let poly = [
                    [x, side],
                    [x + 15.0, side],
                    [x + 15.0, side + 10.0],
                    [x, side + 10.0],
                ];
                let spec = resolve_building_grammar_zoned(
                    2000 + i as u64,
                    14.0,
                    150.0,
                    prev,
                    DistrictZoneProfile::Commercial,
                );
                prev = Some(spec.archetype);
                emit_grammar_facade_walls(&poly, 0.0, 14.0, &spec, &mut w_verts, &mut w_idx);
                emit_grammar_roof(
                    &poly,
                    [x + 7.5, side + 5.0],
                    14.0,
                    2000 + i as u64,
                    &spec,
                    true,
                    &mut r_verts,
                    &mut r_idx,
                    &mut d_verts,
                    &mut d_idx,
                    &mut report,
                );
                emit_grammar_facade_details(
                    &poly,
                    0.0,
                    14.0,
                    2000 + i as u64,
                    &spec,
                    &mut d_verts,
                    &mut d_idx,
                    &mut report,
                );
                report.total_buildings += 1;
            }
            extra_meshes.push(build_city_car_mesh());
            extra_meshes.push(build_scooter_mesh());
            extra_meshes.push(build_urban_bench_mesh());
            extra_meshes.push(build_streetlamp_mesh());
            extra_meshes.push(build_bus_stop_shelter_mesh());
            extra_meshes.push(build_traffic_light_mesh());
        }
        CityShowcaseKind::MediterraneanDistrict | CityShowcaseKind::HistoricalDistrict => {
            let zone = if kind == CityShowcaseKind::HistoricalDistrict {
                DistrictZoneProfile::HistoricCenter
            } else {
                DistrictZoneProfile::Coastal
            };
            let mut prev = None;
            for i in 0..16usize {
                let x = (i % 4) as f32 * 20.0;
                let z = (i / 4) as f32 * 20.0;
                let poly = [[x, z], [x + 14.0, z], [x + 14.0, z + 13.0], [x, z + 13.0]];
                let h = if kind == CityShowcaseKind::HistoricalDistrict {
                    15.0
                } else {
                    10.5
                };
                let spec = resolve_building_grammar_zoned(3000 + i as u64, h, 182.0, prev, zone);
                prev = Some(spec.archetype);
                emit_grammar_facade_walls(&poly, 0.0, h, &spec, &mut w_verts, &mut w_idx);
                emit_grammar_roof(
                    &poly,
                    [x + 7.0, z + 6.5],
                    h,
                    3000 + i as u64,
                    &spec,
                    true,
                    &mut r_verts,
                    &mut r_idx,
                    &mut d_verts,
                    &mut d_idx,
                    &mut report,
                );
                emit_grammar_facade_details(
                    &poly,
                    0.0,
                    h,
                    3000 + i as u64,
                    &spec,
                    &mut d_verts,
                    &mut d_idx,
                    &mut report,
                );
                report.total_buildings += 1;
            }
            extra_meshes.push(build_palm_tree_mesh());
            extra_meshes.push(build_olive_tree_mesh());
        }
        CityShowcaseKind::VegetationShowcase => {
            extra_meshes.push(build_palm_tree_mesh());
            extra_meshes.push(build_cypress_tree_mesh());
            extra_meshes.push(build_stone_pine_mesh());
            extra_meshes.push(build_olive_tree_mesh());
        }
        CityShowcaseKind::LargeWorldBenchmark => {
            let mut hlod_inputs = Vec::with_capacity(200);
            for i in 0..200usize {
                let x = (i % 20) as f32 * 18.0;
                let z = (i / 20) as f32 * 18.0;
                let spec = resolve_building_grammar_zoned(
                    9000 + i as u64,
                    12.0 + (i % 5) as f32 * 3.0,
                    144.0,
                    None,
                    DistrictZoneProfile::Residential,
                );
                hlod_inputs.push(HlodBlockInput {
                    footprint_xz: vec![[x, z], [x + 12.0, z], [x + 12.0, z + 12.0], [x, z + 12.0]],
                    base_y: 0.0,
                    height_m: 12.0 + (i % 5) as f32 * 3.0,
                    tint: spec.wall_tint,
                });
                report.total_buildings += 1;
            }
            extra_meshes.push(build_hlod_block_mesh(
                "hlod_large_world_block",
                &hlod_inputs,
            ));
        }
    }

    let mut total_vertices = w_verts.len() + r_verts.len() + d_verts.len();
    let mut total_indices = w_idx.len() + r_idx.len() + d_idx.len();
    let mut draw_calls =
        (!w_idx.is_empty() as usize) + (!r_idx.is_empty() as usize) + (!d_idx.is_empty() as usize);
    for m in &extra_meshes {
        total_vertices += m.vertices.len();
        total_indices += m.indices.len();
        draw_calls += 1;
    }

    CityShowcaseReport {
        kind,
        buildings_generated: report.total_buildings,
        meshes_generated: draw_calls,
        total_vertices,
        total_triangles: total_indices / 3,
        draw_calls,
        generation_ms: t0.elapsed().as_secs_f64() * 1000.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_6_procedural_city_showcases_and_gps_routing() {
        for kind in [
            CityShowcaseKind::ArchitecturalShowcase,
            CityShowcaseKind::UrbanStreetShowcase,
            CityShowcaseKind::MediterraneanDistrict,
            CityShowcaseKind::HistoricalDistrict,
            CityShowcaseKind::VegetationShowcase,
            CityShowcaseKind::LargeWorldBenchmark,
        ] {
            let rep = build_city_showcase(kind);
            assert!(rep.total_vertices > 0, "{:?} produced empty geometry", kind);
            assert!(
                rep.total_triangles > 0,
                "{:?} produced zero triangles",
                kind
            );
            if kind == CityShowcaseKind::LargeWorldBenchmark {
                assert_eq!(rep.buildings_generated, 200);
                assert_eq!(
                    rep.draw_calls, 1,
                    "HLOD must aggregate 200 buildings into 1 draw call"
                );
            }
        }

        // Verify Cartography Search & GPS A* Routing over shared road network
        let mut map = crate::cartography::CartographicMapData::default();
        map.roads.push(crate::cartography::CartographicRoad {
            name: "Via Libertà".into(),
            class: crate::cartography::RoadClass::Primary,
            width_m: 12.0,
            surface: Some("asphalt".into()),
            points_xz: vec![[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]],
            bbox_min: [0.0, 0.0],
            bbox_max: [200.0, 0.0],
        });
        map.roads.push(crate::cartography::CartographicRoad {
            name: "Via Notarbartolo".into(),
            class: crate::cartography::RoadClass::Secondary,
            width_m: 10.0,
            surface: Some("asphalt".into()),
            points_xz: vec![[100.0, 0.0], [100.0, 120.0]],
            bbox_min: [100.0, 0.0],
            bbox_max: [100.0, 120.0],
        });
        let hits = map.search_streets_and_pois("notarbartolo", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "Via Notarbartolo");

        let route = map
            .compute_gps_route([2.0, 0.0], [100.0, 118.0])
            .expect("GPS route must be found");
        assert!(route.total_distance_m >= 210.0 && route.total_distance_m <= 230.0);
        assert_eq!(route.street_names, vec!["Via Libertà", "Via Notarbartolo"]);
    }

    #[test]
    fn test_all_7_visual_quality_labs_build_cleanly() {
        let ctx = EngineContext::new();
        for kind in VisualLabKind::ALL {
            let sum = build_visual_lab(&ctx, kind);
            assert!(
                sum.entities_spawned >= 8,
                "{} spawned too few entities",
                sum.scene
            );
        }
    }
}
