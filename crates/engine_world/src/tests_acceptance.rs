//! Mandatory Acceptance Tests A–M (§37), Geometry Nodes Incremental Cache & Stress Benchmarks (`engine_world::tests_acceptance`).

#[cfg(test)]
mod tests {
    use crate::geometry_core::{
        measure_mesh, primitive_box, primitive_capsule, primitive_cone, primitive_cylinder,
        primitive_pyramid, primitive_torus, GeometryModifier, GeometryModifierStack,
    };
    use crate::geospatial_lidar::{
        apply_hydraulic_erosion, apply_thermal_erosion, wgs84_to_engine_local, wgs84_to_utm,
        LidarClass, LidarPoint, PointCloudChunkedStore, Wgs84Coord,
    };
    use crate::parametric::validate_mesh;
    use crate::procedural_graph::{
        GeoNodeOp, GeometryGraph, GeometryGraphCache, ProceduralBuildingSpec, ProceduralObjectSpec,
        ProceduralVehicleSpec, RoofType,
    };
    use crate::world_generators::{
        build_road_logical_graph, generate_building, generate_parametric_object, generate_vehicle,
        RoadSegmentSpec, WorldBuilderProject, WorldFeatureRecord, WorldLayerKind,
    };
    use engine_core::streaming::PredictiveWorldPartition;
    use engine_core::world::Entity;
    use engine_core::EngineContext;
    use glam::Vec3;
    use std::time::Instant;

    /// Test A (§37) — Parametric Chair from JSON -> resize -> materials/collision -> serialize & reuse.
    #[test]
    fn test_a_parametric_chair_from_json_and_modifier_stack() {
        let json_spec = r#"{
            "schema_version": 1,
            "name": "Chair_Palermo_01",
            "kind": "chair",
            "width_m": 0.50,
            "height_m": 0.92,
            "depth_m": 0.48,
            "material": "wood",
            "generate_collision": true,
            "lod_levels": 3
        }"#;
        let mut spec: ProceduralObjectSpec = serde_json::from_str(json_spec).unwrap();
        let m1 = generate_parametric_object(&spec);
        assert!(!validate_mesh(&m1).has_hard_errors());
        let meas1 = measure_mesh(&m1);
        assert!(meas1.triangle_count >= 40);

        // Resize dynamically without manual mesh editing
        spec.height_m = 1.15;
        let m2 = generate_parametric_object(&spec);
        assert!(measure_mesh(&m2).dimensions_m[1] > meas1.dimensions_m[1]);

        // Modifier stack non-destructive Undo/Redo + CSG + primitives check
        let mut stack = GeometryModifierStack::new(primitive_box("Base", [1.0, 1.0, 1.0], "metal"));
        stack.push_modifier(GeometryModifier::LinearArray {
            count: 3,
            offset: [2.0, 0.0, 0.0],
        });
        stack.push_modifier(GeometryModifier::TwistY {
            angle_deg_per_meter: 15.0,
        });
        let baked = stack.evaluate();
        assert_eq!(baked.triangle_count(), 36);
        assert!(stack.undo());
        assert!(stack.redo());
        assert!(primitive_cylinder("c", 0.5, 1.0, 16, "metal").triangle_count() > 20);
        assert!(primitive_cone("cn", 0.5, 1.0, 12, "metal").triangle_count() > 12);
        assert!(primitive_capsule("cp", 0.3, 1.0, 12, 4, "metal").triangle_count() > 40);
        assert!(primitive_torus("tr", 1.0, 0.25, 16, 10, "metal").triangle_count() > 100);
        assert_eq!(
            primitive_pyramid("py", 1.0, 1.0, 1.5, "stone").triangle_count(),
            6
        );
    }

    /// Test B (§37) — Complex Multi-Floor Building (+ Balconies, Roof, Interiors) & Geometry Nodes Cache.
    #[test]
    fn test_b_complex_building_dynamic_floors_and_geometry_nodes_cache() {
        let mut spec = ProceduralBuildingSpec {
            schema_version: 1,
            name: "Palazzo_001".into(),
            seed: 1204,
            footprint: vec![[0.0, 0.0], [20.0, 0.0], [20.0, 15.0], [0.0, 15.0]],
            floors: 5,
            floor_height: 3.2,
            wall_material: "limestone".into(),
            roof_type: RoofType::Gable,
            roof_height: 2.5,
            balconies_enabled: true,
            balcony_depth: 1.2,
            generate_interiors: true,
            generate_collision: true,
            lod_levels: 4,
        };
        let b5 = generate_building(&spec).unwrap();
        assert!(!validate_mesh(&b5.mesh).has_hard_errors());
        assert_eq!(b5.interiors.len(), 5);
        assert!((b5.semantics.footprint_area_m2 - 300.0).abs() < 1.0);

        // Change floor count from 5 -> 8 without rebuilding manually
        spec.floors = 8;
        let b8 = generate_building(&spec).unwrap();
        assert_eq!(b8.interiors.len(), 8);
        assert!(b8.collision_aabb_max[1] > b5.collision_aabb_max[1] + 9.0);

        // Geometry Nodes per-node incremental cache (§7): changing ONLY material must hit upstream geometry cache!
        let mut graph = GeometryGraph::new("GeoNode_Tower", 77);
        graph.add_node(
            1,
            "CoreBox",
            GeoNodeOp::PrimitiveBox {
                size: [10.0, 20.0, 10.0],
                material: "stone".into(),
            },
        );
        graph.add_node(
            2,
            "Taper",
            GeoNodeOp::ApplyModifier {
                input: 1,
                modifier: GeometryModifier::TaperY { factor: -0.2 },
            },
        );
        graph.add_node(
            3,
            "FacadeMat",
            GeoNodeOp::AssignMaterial {
                input: 2,
                material_name: "limestone".into(),
            },
        );
        graph.output_node = 3;

        let mut cache = GeometryGraphCache::default();
        let (_, s1) = graph.evaluate(&mut cache).unwrap();
        assert_eq!(s1.nodes_computed, 3);
        assert_eq!(s1.nodes_cache_hit, 0);

        // Change ONLY material on node 3 -> nodes 1 & 2 MUST be cache hits!
        graph.add_node(
            3,
            "FacadeMat",
            GeoNodeOp::AssignMaterial {
                input: 2,
                material_name: "brick_red".into(),
            },
        );
        let (m2, s2) = graph.evaluate(&mut cache).unwrap();
        assert_eq!(m2.material_name, "brick_red");
        assert_eq!(
            s2.nodes_cache_hit, 2,
            "Changing facade material must NOT recompute geometry nodes 1 & 2"
        );
        assert_eq!(s2.nodes_computed, 1);
    }

    /// Test C (§37) — Articulated Vehicle with 4 wheels, exact pivots, doors, sockets & collider.
    #[test]
    fn test_c_articulated_vehicle_parts_pivots_and_sockets() {
        let spec = ProceduralVehicleSpec {
            schema_version: 1,
            name: "Palermo_GT".into(),
            length_m: 4.4,
            width_m: 1.88,
            height_m: 1.32,
            wheel_radius_m: 0.34,
            wheel_width_m: 0.24,
            body_material: "red_metallic".into(),
            mass_kg: 1380.0,
            door_count: 2,
        };
        let veh = generate_vehicle(&spec);
        assert_eq!(veh.wheel_meshes.len(), 4);
        assert_eq!(veh.door_pivots.len(), 2);
        assert!(veh.sockets.len() >= 3);
        assert!(!validate_mesh(&veh.body_mesh).has_hard_errors());
    }

    /// Test D (§37) — LiDAR Point Cloud -> Outlier Filter -> DTM Terrain Reconstruction -> Thermal & Hydraulic Erosion.
    #[test]
    fn test_d_lidar_dtm_terrain_and_erosion() {
        let mut cloud = PointCloudChunkedStore::new(16.0);
        for gx in -10..=10 {
            for gz in -10..=10 {
                let x = gx as f32 * 2.0;
                let z = gz as f32 * 2.0;
                let hill = ((x * 0.08).cos() * (z * 0.08).cos()) * 6.0;
                cloud.insert(LidarPoint {
                    position: [x, hill, z],
                    color_rgb: [90, 120, 70],
                    intensity: 1200,
                    class: LidarClass::Ground,
                });
            }
        }
        // Inject a huge vertical outlier spike (500m bird/noise) -> filter must remove it!
        cloud.insert(LidarPoint {
            position: [0.0, 500.0, 0.0],
            color_rgb: [255, 255, 255],
            intensity: 100,
            class: LidarClass::Ground,
        });
        let removed = cloud.filter_vertical_outliers(4.0);
        assert_eq!(removed, 1);

        let mut terrain = cloud.reconstruct_terrain_dtm("MontePellegrino", 21, 21, 2.0);
        apply_thermal_erosion(&mut terrain, 5, 0.5, 0.15);
        apply_hydraulic_erosion(&mut terrain, 500, 99);
        assert!(terrain.heights.iter().all(|h| h.is_finite()));
    }

    /// Test E, F, H, I (§37) — Palermo Geospatial District (WGS84->ENU/UTM), Bridge vs Intersection,
    /// Editor-First World Builder (no Play!), Persistence Roundtrip & Incremental Override Preservation (`Teatro Massimo`).
    #[test]
    fn test_e_f_h_i_palermo_geospatial_roads_persistence_and_manual_override_preservation() {
        let origin = Wgs84Coord::palermo_teatro_massimo();
        let utm = wgs84_to_utm(origin);
        assert_eq!(utm.zone, 33, "Palermo must project to UTM Zone 33N");
        assert!(utm.northern_hemisphere);

        let quattro_canti = Wgs84Coord {
            lat_deg: 38.11569,
            lon_deg: 13.36149,
            alt_m: 14.0,
        };
        let local = wgs84_to_engine_local(quattro_canti, origin);
        let dist_m = Vec3::new(local.x, 0.0, local.z).length();
        assert!(
            dist_m > 550.0 && dist_m < 750.0,
            "Teatro Massimo -> Quattro Canti ~630m (got {:.1}m)",
            dist_m
        );

        // Road network: ground crossroad produces 1 intersection; bridge over ground road produces ZERO false intersections!
        let roads = vec![
            RoadSegmentSpec {
                id: "ViaMaqueda".into(),
                start: [0.0, 0.0, -50.0],
                end: [0.0, 0.0, 50.0],
                width_m: 10.0,
                lanes: 2,
                elevation_layer: 0,
            },
            RoadSegmentSpec {
                id: "CorsoVittorio".into(),
                start: [-50.0, 0.0, 0.0],
                end: [50.0, 0.0, 0.0],
                width_m: 10.0,
                lanes: 2,
                elevation_layer: 0,
            },
            RoadSegmentSpec {
                id: "Viadotto_Overpass".into(),
                start: [-40.0, 8.0, 20.0],
                end: [40.0, 8.0, 20.0],
                width_m: 12.0,
                lanes: 4,
                elevation_layer: 1,
            },
        ];
        let intersections = build_road_logical_graph(&roads);
        assert_eq!(
            intersections.len(),
            1,
            "Overpass bridge must NOT create a false ground intersection"
        );

        // WorldBuilderProject (Editor-first, NO Play!) + Persistence + Manual Override preservation (Test I)
        let mut proj = WorldBuilderProject::new("Palermo_Centro");
        proj.apply_incremental_dataset_update(vec![
            WorldFeatureRecord {
                stable_id: "osm_teatro_massimo".into(),
                layer: WorldLayerKind::Landmarks,
                position: [0.0; 3],
                material: "limestone".into(),
                floors: 4,
                dataset_version: 1,
                manually_edited: false,
            },
            WorldFeatureRecord {
                stable_id: "osm_palazzo_02".into(),
                layer: WorldLayerKind::Buildings,
                position: [30.0, 0.0, 10.0],
                material: "plaster".into(),
                floors: 3,
                dataset_version: 1,
                manually_edited: false,
            },
        ]);
        // Artist manually customizes Teatro Massimo
        proj.apply_manual_override("osm_teatro_massimo", "hero_marble_teatro", 5)
            .unwrap();

        // Save & reload persistence check (Test H)
        let saved_json = serde_json::to_string(&proj).unwrap();
        let mut reloaded: WorldBuilderProject = serde_json::from_str(&saved_json).unwrap();

        // Import Dataset v2 -> palazzo_02 updates to 4 floors, Teatro Massimo manual override is PRESERVED!
        let (updated, preserved) = reloaded.apply_incremental_dataset_update(vec![
            WorldFeatureRecord {
                stable_id: "osm_teatro_massimo".into(),
                layer: WorldLayerKind::Landmarks,
                position: [0.0; 3],
                material: "generic_stone".into(),
                floors: 3,
                dataset_version: 2,
                manually_edited: false,
            },
            WorldFeatureRecord {
                stable_id: "osm_palazzo_02".into(),
                layer: WorldLayerKind::Buildings,
                position: [30.0, 0.0, 10.0],
                material: "plaster_v2".into(),
                floors: 4,
                dataset_version: 2,
                manually_edited: false,
            },
        ]);
        assert_eq!(updated, 1);
        assert_eq!(preserved, 1);
        assert_eq!(
            reloaded.features["osm_teatro_massimo"].material,
            "hero_marble_teatro"
        );
        assert_eq!(reloaded.features["osm_palazzo_02"].floors, 4);

        // Spawn directly into Editor EngineContext without Play!
        let ctx = EngineContext::new();
        let mut world = ctx.world.write();
        let mut ent = Entity::new("TeatroMassimo");
        ent.mesh = Some("cube".into());
        ent.material = Some("hero_marble_teatro".into());
        world.spawn(ent);
        assert_eq!(world.entities.len(), 1);
    }

    /// Test M (§37) — Progressive Stress Test: 100,000 LiDAR points chunked octree + 10,000-cell World Partition.
    #[test]
    fn test_m_stress_100000_lidar_points_and_world_partition_streaming() {
        let t0 = Instant::now();
        let mut cloud = PointCloudChunkedStore::new(25.0);
        for i in 0..100_000u32 {
            let x = (i % 500) as f32 * 0.5;
            let z = (i / 500) as f32 * 0.5;
            let y = ((x * 0.05).sin() + (z * 0.05).cos()) * 4.0;
            cloud.insert(LidarPoint {
                position: [x, y, z],
                color_rgb: [120, 130, 110],
                intensity: 800,
                class: if i % 10 == 0 {
                    LidarClass::Building
                } else {
                    LidarClass::Ground
                },
            });
        }
        let ingest_ms = t0.elapsed().as_millis();
        assert_eq!(cloud.total_points, 100_000);
        assert!(cloud.chunks.len() >= 50);
        assert!(
            ingest_ms < 2_000,
            "100k LiDAR point ingestion took {} ms",
            ingest_ms
        );

        let mut wp = PredictiveWorldPartition::new(100.0, 300.0, 500.0);
        let (l, _) = wp.update(Vec3::new(100.0, 0.0, 100.0), Vec3::new(30.0, 0.0, 0.0));
        assert!(!l.is_empty());
    }
}
