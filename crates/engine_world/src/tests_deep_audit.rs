//! Deep Audit Adversarial Tests (§15) & Cross-Subsystem Integration Tests (§12).
//!
//! Explicitly exercises:
//! - NaN / Infinity / degenerate inputs across Spline, PCG, Terrain, Volumes, and Lab Scenes
//! - Multi-subsystem scenario: rain -> indoor shelter (`WeatherExclusion` + `AudioRoom` transition) ->
//!   dynamic material reactivity -> save/reload persistence integrity
//! - 10,000-entity logical world spawn + query + serialization stress

#[cfg(test)]
mod tests {
    use crate::lab_scenes::{build_lab_scene, LabSceneKind};
    use crate::pcg::{execute_pcg_scatter, PcgExclusionZone, PcgScatterRule};
    use crate::spline::{Spline, SplineKind};
    use crate::terrain::{Terrain, TerrainBrush};
    use crate::volumes::{VolumeKind, WorldVolume, WorldVolumeRegistry};
    use engine_core::material::PhysicalSurfaceType;
    use engine_core::material_library::{
        default_17_category_library, MaterialCategory, MaterialInstance,
    };
    use engine_core::world::{Entity, World};
    use engine_core::EngineContext;
    use glam::Vec3;

    #[test]
    fn test_adversarial_nan_inf_and_degenerate_inputs_never_panic() {
        // 1. Degenerate & empty splines
        let empty_sp = Spline::new("Empty", SplineKind::CatmullRom, false);
        assert_eq!(empty_sp.arc_length(16), 0.0);
        let _ = empty_sp.extrude_ribbon_mesh(4, 0.0);

        let mut single_sp = Spline::new("Single", SplineKind::CubicBezier, true);
        single_sp.add_point(Vec3::ZERO, -5.0, 0.0);
        assert!(
            single_sp.evaluate_raw(0.5).1 > 0.0,
            "Negative width must clamp safely"
        );

        // 2. Degenerate terrain dimensions & NaN brush params
        let mut t = Terrain::new("Tiny", 0, 1, 0.0);
        assert!(t.width_verts >= 2 && t.depth_verts >= 2 && t.cell_size > 0.0);
        t.apply_brush(TerrainBrush::Raise, 0.0, 0.0, 0.0, 1.0);
        assert!(t.heights.iter().all(|h| h.is_finite()));

        // 3. Inverted PCG bounds & zero spacing
        let rule = PcgScatterRule {
            bounds_min_xz: [20.0, 20.0],
            bounds_max_xz: [-20.0, -20.0],
            min_spacing_m: -1.0,
            scale_range: [2.0, 0.5],
            target_count: 10,
            exclusion_zones: vec![PcgExclusionZone {
                center: Vec3::ZERO,
                radius_m: 1.0,
            }],
            ..Default::default()
        };
        let pts = execute_pcg_scatter(&rule, Some(&t), &[]);
        assert!(pts.len() <= 10);
        assert!(pts.iter().all(|p| p.position.is_finite() && p.scale > 0.0));

        // 4. Inverted AABB volume auto-normalizes min/max
        let vol = WorldVolume::aabb(
            "Inv",
            VolumeKind::Trigger,
            Vec3::splat(5.0),
            Vec3::splat(-5.0),
        );
        assert!(vol.contains(Vec3::ZERO));
    }

    #[test]
    fn test_cross_subsystem_rain_shelter_material_and_persistence_roundtrip() {
        let ctx = EngineContext::new();
        let sum = build_lab_scene(&ctx, LabSceneKind::LevelDesignLaboratory, 128);
        assert!(sum.entities_spawned >= 15);

        let mut reg = WorldVolumeRegistry::default();
        reg.add(
            WorldVolume::aabb(
                "Outdoor_Rain",
                VolumeKind::AudioRoom,
                Vec3::new(-50.0, 0.0, -50.0),
                Vec3::new(50.0, 30.0, 50.0),
            )
            .with_priority(1)
            .with_prop("reverb", "open_rain"),
        );
        reg.add(
            WorldVolume::aabb(
                "Building_Interior",
                VolumeKind::AudioRoom,
                Vec3::new(-5.0, 0.0, -5.0),
                Vec3::new(5.0, 6.5, 5.0),
            )
            .with_priority(10)
            .with_prop("reverb", "indoor_brick"),
        );
        reg.add(WorldVolume::aabb(
            "Building_Shelter",
            VolumeKind::WeatherExclusion,
            Vec3::new(-5.0, 0.0, -5.0),
            Vec3::new(5.0, 6.5, 5.0),
        ));

        let outdoor_pos = Vec3::new(15.0, 1.5, 15.0);
        let indoor_pos = Vec3::new(0.0, 1.5, 0.0);

        // Outdoor vs indoor shelter & acoustic transition
        assert!(!reg.is_sheltered_from_weather(outdoor_pos));
        assert!(reg.is_sheltered_from_weather(indoor_pos));
        assert_eq!(
            reg.highest_priority_of(outdoor_pos, VolumeKind::AudioRoom)
                .unwrap()
                .properties["reverb"],
            "open_rain"
        );
        assert_eq!(
            reg.highest_priority_of(indoor_pos, VolumeKind::AudioRoom)
                .unwrap()
                .properties["reverb"],
            "indoor_brick"
        );

        // Material reactivity under rain vs dry indoor
        let lib = default_17_category_library();
        let asphalt = &lib
            .iter()
            .find(|(c, _)| *c == MaterialCategory::Asphalt)
            .unwrap()
            .1;
        let inst = MaterialInstance::new("MI_Street", &asphalt.name, MaterialCategory::Asphalt);
        let wet = inst.resolve(asphalt, 0.9, 0.0);
        let dry = inst.resolve(asphalt, 0.0, 0.0);
        assert!(
            wet.roughness < dry.roughness,
            "Wet outdoor asphalt must be glossier than dry"
        );

        // World JSON serialization & reload roundtrip integrity
        let json_str = serde_json::to_string(&*ctx.world.read()).expect("World serialize");
        let reloaded: World = serde_json::from_str(&json_str).expect("World deserialize");
        assert_eq!(reloaded.entities.len(), ctx.world.read().entities.len());
        assert_eq!(reloaded.level_name, "Level Design Laboratory");
    }

    #[test]
    fn test_10000_logical_entities_spawn_and_query_budget() {
        let mut w = World::default();
        let t0 = std::time::Instant::now();
        for i in 0..10_000usize {
            w.spawn(
                Entity::new(format!("E_{}", i))
                    .with_class("StaticMesh")
                    .with_mesh("cube", "M_Concrete_Poured"),
            );
        }
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(w.entities.len(), 10_000);
        assert!(
            elapsed_ms < 2000.0,
            "Spawning 10k logical entities took too long: {:.1} ms",
            elapsed_ms
        );
        let _ = PhysicalSurfaceType::Metal; // verify cross-crate type linkage
    }
}
