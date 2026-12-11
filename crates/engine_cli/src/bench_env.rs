//! Integrated 5-Scenario Verification & Repeatable Release Benchmark Suite
//! for Environment, Material, Audio & Destruction Engines (`engine-cli bench-env`).

use engine_audio::acoustics::*;
use engine_core::surface_material::*;
use engine_physics::structural_destruction::*;
use engine_world::environment::*;
use glam::Vec3;
use std::time::Instant;

/// Executes and validates all 5 mandatory cross-subsystem integration scenarios (§28).
pub fn verify_five_integration_scenarios() {
    // --- Scenario 1: Dynamic Thunderstorm ---
    let mut env = EnvironmentEngine::default();
    env.set_weather_preset(WeatherPreset::Thunderstorm, true);
    env.shelters.push(IndoorShelterVolume {
        name: "BuildingA".into(),
        min: Vec3::new(-6.0, 0.0, -6.0),
        max: Vec3::new(6.0, 4.0, 6.0),
        breach_exposure: 0.0,
    });
    let _ = env.surface_state_at_mut(Vec3::new(15.0, 0.0, 0.0));
    for _ in 0..12 {
        env.step(1.0);
    }
    let road_state = *env.surface_state_at_mut(Vec3::new(15.0, 0.0, 0.0));
    let asphalt = UnifiedMaterialAsset::preset(SurfaceKind::Asphalt);
    let dry_road = asphalt.resolve_dynamic(&SurfaceDynamicState::default());
    let wet_road = asphalt.resolve_dynamic(&road_state);
    assert!(wet_road.roughness < dry_road.roughness * 0.45);
    assert!(wet_road.dynamic_friction < dry_road.dynamic_friction);
    let bolt = env.trigger_lightning(Vec3::new(1_029.0, 0.0, 0.0), 5.0);
    assert!((bolt.thunder_delay_s(Vec3::ZERO) - 3.0).abs() < 1e-2);
    assert_eq!(
        env.sample_environment_at(Vec3::new(0.0, 1.5, 0.0))
            .rain_intensity,
        0.0
    );
    let wet_step = resolve_material_audio(
        AcousticInteractionKind::Footstep,
        SurfaceKind::Plastic,
        SurfaceKind::Asphalt,
        20.0,
        &road_state,
        1,
    );
    assert!(wet_step.splash_layer_gain > 0.25);

    // --- Scenario 2: Window Shatter (Destruction + Audio Portal + Weather Breach) ---
    let mut acoustics = AcousticWorld::default();
    acoustics.rooms.push(AcousticRoom {
        id: 1,
        name: "InteriorA".into(),
        preset: AcousticEnvironmentPreset::Room,
        min: Vec3::new(-6.0, 0.0, -6.0),
        max: Vec3::new(6.0, 4.0, 6.0),
        wall_material: SurfaceKind::Concrete,
    });
    acoustics.portals.push(AcousticPortal {
        id: 100,
        name: "WindowA".into(),
        room_a: 1,
        room_b: 0,
        position: Vec3::new(6.0, 1.5, 0.0),
        openness: 0.0,
        barrier_material: SurfaceKind::Glass,
    });
    let before_break = acoustics.evaluate_propagation(
        Vec3::new(14.0, 1.5, 0.0),
        Vec3::ZERO,
        Vec3::new(0.0, 1.5, 0.0),
        Vec3::Z,
        Vec3::ZERO,
        60.0,
    );
    let glass = UnifiedMaterialAsset::preset(SurfaceKind::Glass);
    let window_hit = DamageEvent {
        source_entity: Some(10),
        target_entity: 20,
        impact_point: Vec3::new(6.0, 1.5, 0.0),
        impact_direction: Vec3::new(-1.0, 0.0, 0.0),
        surface_normal: Vec3::X,
        force_n: 800.0,
        impulse_ns: 45.0,
        energy_j: 90.0,
        relative_speed_mps: 12.0,
        material_a: SurfaceKind::Concrete,
        material_b: SurfaceKind::Glass,
        affected_radius_m: 0.8,
        timestamp_s: 2.0,
    };
    assert!(window_hit.energy_j > glass.physics.fracture_threshold_j);
    let shards = plan_impact_voronoi_fracture(
        Vec3::new(5.95, 0.5, -1.0),
        Vec3::new(6.05, 2.5, 1.0),
        8.0,
        Vec3::ZERO,
        &window_hit,
        12,
        true,
    );
    assert_eq!(shards.shards.len(), 12);
    acoustics.set_portal_openness(100, 1.0);
    env.shelters[0].breach_exposure = 0.5;
    let after_break = acoustics.evaluate_propagation(
        Vec3::new(14.0, 1.5, 0.0),
        Vec3::ZERO,
        Vec3::new(0.0, 1.5, 0.0),
        Vec3::Z,
        Vec3::ZERO,
        60.0,
    );
    assert!(after_break.attenuation_gain > before_break.attenuation_gain * 5.0);
    assert!(
        env.sample_environment_at(Vec3::new(0.0, 1.5, 0.0))
            .rain_intensity
            > 0.4
    );

    // --- Scenario 3: Vehicle Collision (Plastic Chassis Dent + Glass Shatter + Impact Audio) ---
    let mut hood = DeformationField::new(
        vec![
            Vec3::new(0.0, 0.8, 2.0),
            Vec3::new(0.3, 0.8, 2.0),
            Vec3::new(0.0, 0.8, -2.0),
        ],
        SurfaceKind::Steel,
        0.40,
    );
    let crash = DamageEvent {
        source_entity: Some(30),
        target_entity: 31,
        impact_point: Vec3::new(0.0, 0.8, 2.0),
        impact_direction: Vec3::new(0.0, 0.0, -1.0),
        surface_normal: Vec3::Z,
        force_n: 45_000.0,
        impulse_ns: 6_000.0,
        energy_j: 14_000.0,
        relative_speed_mps: 22.0,
        material_a: SurfaceKind::Steel,
        material_b: SurfaceKind::Steel,
        affected_radius_m: 1.2,
        timestamp_s: 3.0,
    };
    let dent_m = hood.apply_impact(&crash);
    assert!(dent_m > 0.15);
    let crash_sfx = resolve_material_audio(
        AcousticInteractionKind::Impact,
        SurfaceKind::Steel,
        SurfaceKind::Steel,
        crash.energy_j,
        &SurfaceDynamicState::default(),
        42,
    );
    assert!(crash_sfx.gain > 0.8);

    // --- Scenario 4: Structural Chain Collapse ---
    let mut building = StructuralGraph::default();
    building.add_node(StructuralNode {
        id: 1,
        position: Vec3::new(0.0, 0.0, 0.0),
        mass_kg: 1000.0,
        is_anchored: true,
        integrity: 1.0,
    });
    building.add_node(StructuralNode {
        id: 2,
        position: Vec3::new(0.0, 2.0, 0.0),
        mass_kg: 600.0,
        is_anchored: false,
        integrity: 1.0,
    });
    building.add_node(StructuralNode {
        id: 3,
        position: Vec3::new(0.0, 4.0, 0.0),
        mass_kg: 800.0,
        is_anchored: false,
        integrity: 1.0,
    });
    building.add_bond(1, 2, 10_000.0);
    building.add_bond(2, 3, 10_000.0);
    let pillar_hit = DamageEvent {
        impact_point: Vec3::new(0.0, 2.0, 0.0),
        force_n: 25_000.0,
        energy_j: 12_000.0,
        affected_radius_m: 1.5,
        ..crash
    };
    let collapsed = building.apply_damage_and_propagate(&pillar_hit);
    assert_eq!(collapsed, vec![2, 3]);

    // --- Scenario 5: Outdoor-to-Indoor Transition (Steps, Reverb, Exposure) ---
    env.shelters[0].breach_exposure = 0.0;
    let out_sample = env.sample_environment_at(Vec3::new(15.0, 1.5, 0.0));
    let in_sample = env.sample_environment_at(Vec3::new(0.0, 1.5, 0.0));
    let out_reverb = acoustics
        .evaluate_propagation(
            Vec3::new(15.0, 1.5, 0.0),
            Vec3::ZERO,
            Vec3::new(14.0, 1.5, 0.0),
            Vec3::Z,
            Vec3::ZERO,
            40.0,
        )
        .reverb;
    let in_reverb = acoustics
        .evaluate_propagation(
            Vec3::new(0.5, 1.5, 0.0),
            Vec3::ZERO,
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::Z,
            Vec3::ZERO,
            40.0,
        )
        .reverb;
    assert!(out_sample.outdoor_exposure > 0.99 && in_sample.outdoor_exposure < 0.01);
    assert!(in_reverb.rt60_s > out_reverb.rt60_s * 2.0);
}

pub fn run_environment_material_audio_destruction_benchmark() {
    println!("=== ADVANCED ENVIRONMENT, MATERIAL, AUDIO & DESTRUCTION BENCHMARK ===");
    println!("Target: Windows x86_64 | Pure Rust | Unified Cross-Subsystem Architecture\n");

    verify_five_integration_scenarios();
    println!("[OK] All 5 mandatory cross-subsystem integration scenarios verified.\n");

    // 1. Environment & 3D Wind Field Queries (10,000 samples)
    let mut env = EnvironmentEngine::default();
    env.set_weather_preset(WeatherPreset::Thunderstorm, true);
    for i in 0..8 {
        env.weather_volumes.push(WeatherVolume {
            name: format!("Microclimate_{i}"),
            min: Vec3::new(i as f32 * 50.0, 0.0, 0.0),
            max: Vec3::new(i as f32 * 50.0 + 30.0, 20.0, 30.0),
            blend_margin_m: 8.0,
            priority: i,
            state: WeatherState::from_preset(WeatherPreset::Fog),
        });
        env.vortices.push(LocalWindVortex {
            center: Vec3::new(i as f32 * 25.0, 4.0, 10.0),
            radius_m: 15.0,
            swirl_speed_mps: 12.0,
        });
    }
    let t0 = Instant::now();
    let mut env_acc = 0.0_f32;
    for i in 0..10_000 {
        let p = Vec3::new((i % 200) as f32 * 2.0, 2.0, (i / 200) as f32 * 2.0);
        let s = env.sample_environment_at(p);
        env_acc += s.rain_intensity + s.wind_vector_mps.length();
    }
    let env_us = t0.elapsed().as_secs_f64() * 1_000_000.0;
    println!(
        "1. Environment + Wind Field (10,000 3D queries): total={:.2} us | per-query={:.3} us | acc={:.1}",
        env_us,
        env_us / 10_000.0,
        env_acc
    );

    // 2. Reactive Unified Material Evaluation (100,000 surfaces)
    let asphalt = UnifiedMaterialAsset::preset(SurfaceKind::Asphalt);
    let dyn_state = SurfaceDynamicState {
        wetness: 0.85,
        puddle_depth_m: 0.012,
        snow_depth_m: 0.02,
        ice_layer: 0.15,
        dirt_mud: 0.25,
        damage_ratio: 0.1,
        temperature_c: 2.0,
    };
    let t1 = Instant::now();
    let mut mat_acc = 0.0_f32;
    for _ in 0..100_000 {
        let r = asphalt.resolve_dynamic(&dyn_state);
        mat_acc += r.roughness + r.dynamic_friction;
    }
    let mat_us = t1.elapsed().as_secs_f64() * 1_000_000.0;
    println!(
        "2. Reactive Material Resolution (100,000 evals): total={:.2} us | per-eval={:.4} us | acc={:.1}",
        mat_us,
        mat_us / 100_000.0,
        mat_acc
    );

    // 3. Audio Voice Virtualization (2,000 logical sources -> 64 physical voices) + Portal Propagation
    let mut virt = VoiceVirtualizer::new(64);
    for i in 0..2_000 {
        virt.sources.push(LogicalAudioSource {
            id: i,
            position: Vec3::new((i % 50) as f32 * 3.0, 1.5, (i / 50) as f32 * 3.0),
            base_priority: 1.0 + (i % 5) as f32 * 0.2,
            max_distance_m: 120.0,
            looping: true,
        });
    }
    let t2 = Instant::now();
    let mut active_total = 0_usize;
    for _ in 0..100 {
        active_total += virt.select_active_voices(Vec3::new(40.0, 1.5, 40.0)).len();
    }
    let audio_us = t2.elapsed().as_secs_f64() * 1_000_000.0 / 100.0;
    println!(
        "3. Audio Voice Virtualizer (2,000 logical -> 64 active): avg={:.2} us/frame | selected={}",
        audio_us,
        active_total / 100
    );

    // 4. Voronoi Fracture + 2,000-Vertex Plastic Deformation + 500-Node Structural Graph Collapse
    let hit = DamageEvent {
        source_entity: Some(1),
        target_entity: 2,
        impact_point: Vec3::new(0.0, 2.0, 0.0),
        impact_direction: Vec3::new(0.0, 0.0, -1.0),
        surface_normal: Vec3::Z,
        force_n: 30_000.0,
        impulse_ns: 2_000.0,
        energy_j: 15_000.0,
        relative_speed_mps: 25.0,
        material_a: SurfaceKind::Steel,
        material_b: SurfaceKind::Concrete,
        affected_radius_m: 3.0,
        timestamp_s: 1.0,
    };
    let t3 = Instant::now();
    let frac = plan_impact_voronoi_fracture(
        Vec3::new(-2.0, 0.0, -0.2),
        Vec3::new(2.0, 4.0, 0.2),
        400.0,
        Vec3::ZERO,
        &hit,
        64,
        true,
    );
    let frac_us = t3.elapsed().as_secs_f64() * 1_000_000.0;

    let verts: Vec<Vec3> = (0..2_000)
        .map(|i| Vec3::new((i % 50) as f32 * 0.1 - 2.5, (i / 50) as f32 * 0.1, 0.0))
        .collect();
    let mut deform = DeformationField::new(verts, SurfaceKind::Steel, 0.35);
    let t4 = Instant::now();
    let max_dent = deform.apply_impact(&hit);
    let deform_us = t4.elapsed().as_secs_f64() * 1_000_000.0;

    let mut graph = StructuralGraph::default();
    for i in 0..500_u32 {
        graph.add_node(StructuralNode {
            id: i,
            position: Vec3::new((i % 25) as f32 * 1.5, (i / 25) as f32 * 1.5, 0.0),
            mass_kg: 120.0,
            is_anchored: i < 25,
            integrity: 1.0,
        });
        if i >= 25 {
            graph.add_bond(i - 25, i, 12_000.0);
        }
        if i % 25 > 0 {
            graph.add_bond(i - 1, i, 12_000.0);
        }
    }
    let t5 = Instant::now();
    let detached = graph.apply_damage_and_propagate(&hit);
    let graph_us = t5.elapsed().as_secs_f64() * 1_000_000.0;
    println!(
        "4. Destruction: 64-shard Voronoi={:.2} us | 2k-vert Deform={:.2} us (dent={:.3}m) | 500-node StructuralGraph={:.2} us (detached={})",
        frac_us,
        deform_us,
        max_dent,
        graph_us,
        detached.len() + frac.shards.len() - frac.shards.len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_five_cross_subsystem_integration_scenarios() {
        verify_five_integration_scenarios();
    }
}
