//! 9 Mandatory Landscape, Water, Biome & Vegetation Demo Scenes + Benchmarks (§31–§32).
//!
//! Uses ONLY public engine APIs (`LandscapeEngine`, `BiomeMap`, `VegetationField`, `WaterEngine`, `Spline`).

use crate::biomes_vegetation::{
    BiomeAsset, BiomeKind, BiomeMap, ProceduralTreeSpec, ProceduralVegetationCache,
    VegetationField, VegetationSpeciesAsset,
};
use crate::landscape::{
    DeformationLevel, FalloffCurve, LandscapeConfig, LandscapeEngine, LandscapeMaterialId,
    LayerBlendMode, SculptBrushKind, SculptBrushParams, TerrainLayerKind,
};
use crate::spline::{Spline, SplineKind};
use crate::water::WaterEngine;
use engine_core::world::{Entity, Transform};
use engine_core::EngineContext;
use glam::{IVec2, Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LandscapeDemoKind {
    Demo1TerrainLab,
    Demo2Mediterranean,
    Demo3MountainValley,
    Demo4Desert,
    Demo5TropicalIsland,
    Demo6WaterPhysicsLab,
    Demo7LargeWorldStreaming,
    Demo8DynamicTerrain,
    Demo9ProceduralAiWorld,
}

impl LandscapeDemoKind {
    pub fn all() -> [Self; 9] {
        [
            Self::Demo1TerrainLab,
            Self::Demo2Mediterranean,
            Self::Demo3MountainValley,
            Self::Demo4Desert,
            Self::Demo5TropicalIsland,
            Self::Demo6WaterPhysicsLab,
            Self::Demo7LargeWorldStreaming,
            Self::Demo8DynamicTerrain,
            Self::Demo9ProceduralAiWorld,
        ]
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Demo1TerrainLab => "Demo 1: Terrain Laboratory",
            Self::Demo2Mediterranean => "Demo 2: Mediterranean Landscape",
            Self::Demo3MountainValley => "Demo 3: Mountain Valley & Cave",
            Self::Demo4Desert => "Demo 4: Desert & Oasis",
            Self::Demo5TropicalIsland => "Demo 5: Tropical Island",
            Self::Demo6WaterPhysicsLab => "Demo 6: Water Physics Laboratory",
            Self::Demo7LargeWorldStreaming => "Demo 7: Large World Streaming",
            Self::Demo8DynamicTerrain => "Demo 8: Dynamic Terrain Deformation",
            Self::Demo9ProceduralAiWorld => "Demo 9: Procedural & AI World",
        }
    }
}

pub struct BuiltLandscapeDemo {
    pub kind: LandscapeDemoKind,
    pub landscape: LandscapeEngine,
    pub biomes: BiomeMap,
    pub vegetation: VegetationField,
    pub water: WaterEngine,
}

pub fn build_landscape_demo(kind: LandscapeDemoKind) -> BuiltLandscapeDemo {
    let mut cfg = LandscapeConfig::default();
    cfg.name = kind.display_name().into();
    cfg.tile_size_m = 128.0;
    cfg.default_tile_verts = 33;

    let mut landscape = LandscapeEngine::new(cfg);
    landscape.ensure_tile(IVec2::new(0, 0), None);
    let sculpt_layer = landscape.layers[1].id;
    let mut water = WaterEngine::new();
    let mut veg = VegetationField::new(32.0);
    let mut biomes = BiomeMap::new(BiomeAsset::preset(BiomeKind::Temperate));

    match kind {
        LandscapeDemoKind::Demo1TerrainLab => {
            landscape.apply_brush(
                sculpt_layer,
                Vec3::new(40.0, 0.0, 40.0),
                &SculptBrushParams {
                    kind: SculptBrushKind::Mountain,
                    radius_m: 32.0,
                    strength: 22.0,
                    ..Default::default()
                },
            );
            landscape.apply_brush(
                sculpt_layer,
                Vec3::new(90.0, 0.0, 80.0),
                &SculptBrushParams {
                    kind: SculptBrushKind::Terrace,
                    radius_m: 24.0,
                    strength: 0.85,
                    terrace_step_m: 3.0,
                    ..Default::default()
                },
            );
            landscape.apply_auto_materials_to_tile(IVec2::ZERO);
            landscape.paint_material(64.0, 64.0, 14.0, LandscapeMaterialId::Sand);
        }
        LandscapeDemoKind::Demo2Mediterranean => {
            biomes = BiomeMap::new(BiomeAsset::preset(BiomeKind::Mediterranean));
            landscape.apply_brush(
                sculpt_layer,
                Vec3::new(72.0, 0.0, 72.0),
                &SculptBrushParams {
                    kind: SculptBrushKind::Hill,
                    radius_m: 48.0,
                    strength: 18.0,
                    ..Default::default()
                },
            );
            landscape.apply_brush(
                sculpt_layer,
                Vec3::new(15.0, 0.0, 15.0),
                &SculptBrushParams {
                    kind: SculptBrushKind::Lower,
                    radius_m: 36.0,
                    strength: 6.0,
                    ..Default::default()
                },
            );
            landscape.apply_auto_materials_to_tile(IVec2::ZERO);
            water.add_ocean("MediterraneanSea", 0.0);
            water.apply_shoreline_wetness(&mut landscape, 0.0, 2.5);
            let olive = veg.register_species(VegetationSpeciesAsset::preset("tree.olive"));
            veg.scatter_tile(&landscape, IVec2::ZERO, olive, 120, 102, &[]);
        }
        LandscapeDemoKind::Demo3MountainValley => {
            biomes = BiomeMap::new(BiomeAsset::preset(BiomeKind::Alpine));
            landscape.apply_brush(
                sculpt_layer,
                Vec3::new(32.0, 0.0, 32.0),
                &SculptBrushParams {
                    kind: SculptBrushKind::Mountain,
                    radius_m: 45.0,
                    strength: 145.0,
                    ..Default::default()
                },
            );
            let river_layer = landscape.add_layer(
                "ValleyRiver",
                TerrainLayerKind::RiverCarve,
                LayerBlendMode::Add,
            );
            let mut sp = Spline::new("AlpineRiver", SplineKind::CatmullRom, false);
            sp.add_point(Vec3::new(10.0, 8.0, 64.0), 8.0, 0.0);
            sp.add_point(Vec3::new(64.0, 4.0, 64.0), 10.0, 0.0);
            sp.add_point(Vec3::new(118.0, 1.0, 64.0), 12.0, 0.0);
            water.add_river(
                "AlpineRiver",
                sp,
                3.2,
                Some((&mut landscape, river_layer, 2.5)),
            );
            water.add_lake(
                "AlpineLake",
                Vec2::new(96.0, 96.0),
                Vec2::new(18.0, 18.0),
                2.0,
            );
            // Carve a real 3D Sparse Voxel Cave inside the mountain!
            landscape.apply_brush(
                sculpt_layer,
                Vec3::new(36.0, 18.0, 36.0),
                &SculptBrushParams {
                    kind: SculptBrushKind::Cave,
                    radius_m: 6.0,
                    ..Default::default()
                },
            );
            landscape.apply_auto_materials_to_tile(IVec2::ZERO);
            let pine = veg.register_species(VegetationSpeciesAsset::preset("tree.pine"));
            veg.scatter_tile(&landscape, IVec2::ZERO, pine, 180, 103, &[]);
        }
        LandscapeDemoKind::Demo4Desert => {
            biomes = BiomeMap::new(BiomeAsset::preset(BiomeKind::Desert));
            landscape.apply_brush(
                sculpt_layer,
                Vec3::new(64.0, 0.0, 64.0),
                &SculptBrushParams {
                    kind: SculptBrushKind::Dune,
                    radius_m: 58.0,
                    strength: 9.0,
                    ..Default::default()
                },
            );
            landscape.apply_brush(
                sculpt_layer,
                Vec3::new(30.0, 0.0, 85.0),
                &SculptBrushParams {
                    kind: SculptBrushKind::Canyon,
                    radius_m: 18.0,
                    strength: 12.0,
                    ..Default::default()
                },
            );
            landscape.paint_material(64.0, 64.0, 96.0, LandscapeMaterialId::Sand);
            water.add_lake(
                "DesertOasis",
                Vec2::new(88.0, 42.0),
                Vec2::new(12.0, 10.0),
                0.5,
            );
            let palm = veg.register_species(VegetationSpeciesAsset::preset("tree.palm_oasis"));
            veg.scatter_tile(&landscape, IVec2::ZERO, palm, 40, 104, &[]);
        }
        LandscapeDemoKind::Demo5TropicalIsland => {
            biomes = BiomeMap::new(BiomeAsset::preset(BiomeKind::Tropical));
            landscape.apply_brush(
                sculpt_layer,
                Vec3::new(64.0, 0.0, 64.0),
                &SculptBrushParams {
                    kind: SculptBrushKind::Volcano,
                    radius_m: 52.0,
                    strength: 36.0,
                    ..Default::default()
                },
            );
            water.add_ocean("TropicalOcean", 2.0);
            landscape.apply_auto_materials_to_tile(IVec2::ZERO);
            water.apply_shoreline_wetness(&mut landscape, 0.0, 3.0);
            let palm = veg.register_species(VegetationSpeciesAsset::preset("tree.palm"));
            veg.scatter_tile(&landscape, IVec2::ZERO, palm, 150, 105, &[]);
        }
        LandscapeDemoKind::Demo6WaterPhysicsLab => {
            water.add_lake(
                "BuoyancyBasin",
                Vec2::new(64.0, 64.0),
                Vec2::new(50.0, 50.0),
                10.0,
            );
            let mut sp = Spline::new("CurrentChannel", SplineKind::Linear, false);
            sp.add_point(Vec3::new(10.0, 12.0, 30.0), 10.0, 0.0);
            sp.add_point(Vec3::new(110.0, 10.0, 30.0), 10.0, 0.0);
            water.add_river("CurrentChannel", sp, 5.0, None);
            if let Some(lake) = water.bodies.first_mut() {
                lake.add_ripple(Vec2::new(64.0, 64.0), 0.0, 0.35);
            }
        }
        LandscapeDemoKind::Demo7LargeWorldStreaming => {
            landscape.config.world_size_m = 32_000.0; // > 1,000 km^2 logical world
            landscape.config.tile_size_m = 256.0;
            for tz in -2..=2 {
                for tx in -2..=2 {
                    landscape.ensure_tile(IVec2::new(tx, tz), Some(17));
                }
            }
            landscape.update_tile_lods(Vec3::ZERO);
        }
        LandscapeDemoKind::Demo8DynamicTerrain => {
            landscape.paint_material(64.0, 64.0, 64.0, LandscapeMaterialId::Snow);
            landscape.apply_runtime_deformation(
                Vec3::new(40.0, 0.0, 40.0),
                1.5,
                0.25,
                DeformationLevel::L1SurfaceIndent,
                true,
            );
            landscape.apply_runtime_deformation(
                Vec3::new(64.0, 0.0, 64.0),
                8.0,
                3.5,
                DeformationLevel::L2PhysicalCollision,
                true,
            );
            landscape.apply_runtime_deformation(
                Vec3::new(90.0, -2.0, 64.0),
                4.0,
                4.0,
                DeformationLevel::L3VolumetricVoxel,
                true,
            );
        }
        LandscapeDemoKind::Demo9ProceduralAiWorld => {
            biomes = BiomeMap::new(BiomeAsset::preset(BiomeKind::Mediterranean));
            biomes.add_region(
                BiomeAsset::preset(BiomeKind::Alpine),
                [32.0, 32.0],
                28.0,
                14.0,
            );
            landscape.apply_brush(
                sculpt_layer,
                Vec3::new(32.0, 0.0, 32.0),
                &SculptBrushParams {
                    kind: SculptBrushKind::Mountain,
                    radius_m: 36.0,
                    strength: 60.0,
                    falloff: FalloffCurve::Smoothstep,
                    ..Default::default()
                },
            );
            landscape.apply_brush(
                sculpt_layer,
                Vec3::new(32.0, 0.0, 32.0),
                &SculptBrushParams {
                    kind: SculptBrushKind::ThermalErosion,
                    radius_m: 40.0,
                    strength: 1.0,
                    ..Default::default()
                },
            );
            landscape.apply_auto_materials_to_tile(IVec2::ZERO);
            water.add_ocean("AiWorldSea", 0.0);
            let olive = veg.register_species(VegetationSpeciesAsset::preset("tree.olive"));
            veg.scatter_tile(&landscape, IVec2::ZERO, olive, 100, 109, &[]);
        }
    }

    BuiltLandscapeDemo {
        kind,
        landscape,
        biomes,
        vegetation: veg,
        water,
    }
}

/// Spawns any of the 9 Landscape Demos directly into the live `EngineContext` Editor viewport (zero Play required! §22).
pub fn spawn_landscape_demo_into_world(kind: LandscapeDemoKind, ctx: &EngineContext) -> String {
    let demo = build_landscape_demo(kind);
    let mut tree_cache = ProceduralVegetationCache::default();
    let tree_mesh = tree_cache.get_or_generate_tree(&ProceduralTreeSpec {
        species_name: "demo_tree".into(),
        trunk_height_m: 2.2,
        trunk_radius_m: 0.28,
        crown_layers: 3,
        crown_radius_m: 1.6,
        foliage_color: [0.18, 0.46, 0.20, 1.0],
        seed: 7,
    });
    ctx.insert_mesh("demo_proc_tree", tree_mesh);

    let mut tile_count = 0usize;
    for (coord, tile) in &demo.landscape.tiles {
        let mesh = tile.build_lod_mesh(tile.lod_level);
        let mesh_name = format!("demo_land_{}_{}", coord.x, coord.y);
        ctx.insert_mesh(mesh_name.clone(), mesh);
        ctx.world.write().spawn(
            Entity::new(format!(
                "{}_Tile_{}_{}",
                kind.display_name(),
                coord.x,
                coord.y
            ))
            .with_class("LandscapeTileActor")
            .with_transform(Transform::from_xyz(0.0, 0.0, 0.0))
            .with_mesh(mesh_name, "grass")
            .with_tag("Landscape"),
        );
        tile_count += 1;
    }

    let mut water_count = 0usize;
    for body in &demo.water.bodies {
        let mesh =
            demo.water
                .build_adaptive_ocean_clipmap(body, Vec3::new(64.0, 0.0, 64.0), 0.0, 3);
        let mesh_name = format!("demo_water_{}", body.id);
        ctx.insert_mesh(mesh_name.clone(), mesh);
        ctx.world.write().spawn(
            Entity::new(format!("Water_{}", body.name))
                .with_class("WaterBodyActor")
                .with_transform(Transform::from_xyz(0.0, 0.0, 0.0))
                .with_mesh(mesh_name, "water")
                .with_tag("Water"),
        );
        water_count += 1;
    }

    format!(
        "Spawned '{}' ({} terrain tiles, {} water bodies, {} packed vegetation instances)",
        kind.display_name(),
        tile_count,
        water_count,
        demo.vegetation.total_instances()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::water::{
        extract_hydrology_from_heightfield, FluidProperties, HydrologyNode, HydrologyNodeKind,
        ReflectionMode, WaterBodyKind,
    };
    use std::time::Instant;

    #[test]
    fn test_all_9_landscape_demos_and_non_destructive_layers_undo_redo() {
        for kind in LandscapeDemoKind::all() {
            let demo = build_landscape_demo(kind);
            assert!(
                !demo.landscape.tiles.is_empty(),
                "{:?} must have tiles",
                kind
            );
        }

        // Verify non-destructive layer toggle, Undo/Redo, and Sparse Voxel cave in Demo 3
        let mut d3 = build_landscape_demo(LandscapeDemoKind::Demo3MountainValley);
        let tile0 = d3.landscape.tiles.get(&IVec2::ZERO).unwrap();
        assert!(tile0
            .voxels
            .as_ref()
            .unwrap()
            .is_carved(Vec3::new(36.0, 18.0, 36.0)));

        let h_with_river = d3.landscape.sample_height(64.0, 64.0);
        // Disable river layer non-destructively -> terrain restores immediately!
        d3.landscape
            .layers
            .iter_mut()
            .find(|l| l.name == "ValleyRiver")
            .unwrap()
            .visible = false;
        d3.landscape.recomposite_tile(IVec2::ZERO);
        let h_without_river = d3.landscape.sample_height(64.0, 64.0);
        assert_ne!(h_with_river, h_without_river);

        // Undo & Redo on Demo 1
        let mut d1 = build_landscape_demo(LandscapeDemoKind::Demo1TerrainLab);
        let before = d1.landscape.sample_height(40.0, 40.0);
        let sculpt_id = d1.landscape.layers[1].id;
        d1.landscape.apply_brush(
            sculpt_id,
            Vec3::new(40.0, 0.0, 40.0),
            &SculptBrushParams {
                kind: SculptBrushKind::Raise,
                radius_m: 12.0,
                strength: 10.0,
                ..Default::default()
            },
        );
        let raised = d1.landscape.sample_height(40.0, 40.0);
        assert!(raised > before + 2.0);
        assert!(d1.landscape.undo());
        assert!((d1.landscape.sample_height(40.0, 40.0) - before).abs() < 1e-3);
        assert!(d1.landscape.redo());
        assert!((d1.landscape.sample_height(40.0, 40.0) - raised).abs() < 1e-3);

        // Checksummed serialization & tamper detection (§28)
        let (json, hash) = d1.landscape.serialize_with_checksum().unwrap();
        assert!(LandscapeEngine::deserialize_verified(&json, &hash).is_ok());
        assert!(LandscapeEngine::deserialize_verified(&json, "bad_hash").is_err());
    }

    #[test]
    fn test_water_buoyancy_underwater_hydrology_graph_and_d8_extraction() {
        let demo = build_landscape_demo(LandscapeDemoKind::Demo6WaterPhysicsLab);
        // Buoyancy + Current drift check (§17)
        let b_float = demo.water.compute_buoyancy_force(
            Vec3::new(64.0, 9.5, 64.0),
            Vec3::ZERO,
            2.0,
            1.5,
            1.0,
            1.0,
        );
        assert!(b_float.submerged_ratio > 0.5);
        assert!(b_float.total_force.y > 7000.0);

        // Underwater camera detection (§16)
        let above = demo
            .water
            .compute_underwater_state(Vec3::new(64.0, 15.0, 64.0), 0.0);
        let below = demo
            .water
            .compute_underwater_state(Vec3::new(64.0, 4.0, 64.0), 0.0);
        assert!(!above.is_underwater && above.audio_lowpass_hz > 15000.0);
        assert!(below.is_underwater && below.depth_m > 5.0 && below.audio_lowpass_hz < 650.0);

        // Custom fluid Lava & Reflection fallback (§13.1, §13.3)
        let lava = FluidProperties::lava();
        assert!(lava.temperature_c > 1000.0 && lava.damage_per_sec > 0.0);
        assert_eq!(
            ReflectionMode::RayTraced.resolve_for_hardware(false),
            ReflectionMode::ScreenSpace
        );

        // HydrologyGraph validation & flow propagation (§14.2)
        let mut hg = crate::water::HydrologyGraph::default();
        hg.add_node(HydrologyNode {
            id: 1,
            name: "SpringA".into(),
            kind: HydrologyNodeKind::Source,
            elevation_m: 400.0,
            base_inflow_m3_s: 12.0,
        });
        hg.add_node(HydrologyNode {
            id: 2,
            name: "SpringB".into(),
            kind: HydrologyNodeKind::Source,
            elevation_m: 350.0,
            base_inflow_m3_s: 8.0,
        });
        hg.add_node(HydrologyNode {
            id: 3,
            name: "Confluence".into(),
            kind: HydrologyNodeKind::Confluence,
            elevation_m: 120.0,
            base_inflow_m3_s: 0.0,
        });
        hg.add_node(HydrologyNode {
            id: 4,
            name: "Sea".into(),
            kind: HydrologyNodeKind::OceanOutlet,
            elevation_m: 0.0,
            base_inflow_m3_s: 0.0,
        });
        hg.connect(1, 3, 500.0);
        hg.connect(2, 3, 400.0);
        hg.connect(3, 4, 1200.0);
        assert!(hg.validate().is_ok());
        let flows = hg.compute_flow_rates();
        assert!((flows[&4] - 20.0).abs() < 1e-3);

        // Impossible uphill flow rejected
        hg.connect(4, 1, 1000.0);
        assert!(hg.validate().is_err());

        // D8 topographic hydrology extraction (§14.3)
        let mut h = vec![0.0f32; 16 * 16];
        for z in 0..16 {
            for x in 0..16 {
                let dist_center = (x as f32 - 8.0).abs();
                h[z * 16 + x] = dist_center * 3.0 + (15 - z) as f32;
            }
        }
        let (_acc, rivers) = extract_hydrology_from_heightfield(&h, 16, 16, 20);
        assert!(!rivers.is_empty());
    }

    #[test]
    fn test_benchmark_1m_packed_vegetation_culling_promotion_and_tree_cache() {
        let mut veg = VegetationField::new(128.0);
        let sp_idx = veg.register_species(VegetationSpeciesAsset::preset("tree.pine"));

        // Populate 1,000,000 ultra-compact 32-byte vegetation instances across 10x10 km world (§31)
        let t0 = Instant::now();
        let mut id = 1u64;
        for cz in 0..40 {
            for cx in 0..40 {
                let mut chunk = Vec::with_capacity(625);
                for i in 0..625 {
                    chunk.push(crate::biomes_vegetation::PackedVegetationInstance {
                        instance_id: id,
                        pos_x: cx as f32 * 128.0 + (i % 25) as f32 * 5.0,
                        pos_y: 12.0,
                        pos_z: cz as f32 * 128.0 + (i / 25) as f32 * 5.0,
                        yaw_rad: 0.0,
                        scale: 1.0,
                        species_idx: sp_idx,
                        flags: 0,
                    });
                    id += 1;
                }
                veg.chunks.insert(IVec2::new(cx, cz), chunk);
            }
        }
        let alloc_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(veg.total_instances(), 1_000_000);
        assert_eq!(
            std::mem::size_of::<crate::biomes_vegetation::PackedVegetationInstance>(),
            32
        );

        let t1 = Instant::now();
        let stats = veg.cull_for_camera(Vec3::new(2560.0, 20.0, 2560.0), 1.0);
        let cull_ms = t1.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(stats.total_instances, 1_000_000);
        assert!(stats.culled_instances > 900_000);
        assert!(
            cull_ms < 50.0,
            "1M vegetation spatial cull took {:.2}ms (alloc {:.2}ms)",
            cull_ms,
            alloc_ms
        );

        // Dynamic Entity Promotion preserves stable ID (§10.5)
        let promoted = veg.promote_instance_to_entity(42);
        assert!(promoted.is_some());
        assert!(veg.promoted_ids.contains(&42));
        assert!(veg.promote_instance_to_entity(42).is_none()); // cannot double-promote

        // Procedural Tree blake3 cache (§11)
        let mut cache = ProceduralVegetationCache::default();
        let spec = ProceduralTreeSpec {
            species_name: "olive".into(),
            trunk_height_m: 2.0,
            trunk_radius_m: 0.3,
            crown_layers: 3,
            crown_radius_m: 1.5,
            foliage_color: [0.3, 0.45, 0.25, 1.0],
            seed: 1,
        };
        let _ = cache.get_or_generate_tree(&spec);
        let _ = cache.get_or_generate_tree(&spec);
        assert_eq!(cache.cache_misses, 1);
        assert_eq!(cache.cache_hits, 1);

        // Biome smooth blending (§12)
        let mut bm = BiomeMap::new(BiomeAsset::preset(BiomeKind::Mediterranean));
        bm.add_region(
            BiomeAsset::preset(BiomeKind::Desert),
            [100.0, 0.0],
            50.0,
            25.0,
        );
        let mid = bm.sample_weights(162.5, 0.0);
        assert_eq!(mid.len(), 2);
        let sum: f32 = mid.iter().map(|(_, w)| *w).sum();
        assert!((sum - 1.0).abs() < 1e-4);

        // Physical terrain surface query (§8)
        let mut land = build_landscape_demo(LandscapeDemoKind::Demo8DynamicTerrain).landscape;
        let snow_props = land.query_physical_surface(64.0, 64.0);
        assert_eq!(snow_props.material, LandscapeMaterialId::Snow);
        assert!(snow_props.deformability > 0.8);
        assert_eq!(snow_props.footstep_sound_tag, "sfx.footstep.snow");
        let _ = land.update_tile_lods(Vec3::ZERO);
        let _ = WaterBodyKind::Ocean;
    }
}
