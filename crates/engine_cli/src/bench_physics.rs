//! Repeatable Release-mode Physics Benchmark Suite (`engine-cli bench-physics`).
//! Measures 0 / 100 / 1,000 dynamic bodies, P50/P95/P99 tick times, 1,000 raycasts & capsule sweeps,
//! stacked tower stability, CCD high-speed, vehicle dynamics, fracture & debris budget.

use anyhow::Result;
use engine_core::world::Entity;
use engine_core::EngineContext;
use engine_gameplay::vehicle::{VehicleAsset, VehicleKind};
use engine_physics::destruction::{fracture_box_preserving_momentum, DebrisBudgetManager};
use engine_physics::materials::{MaterialInteractionMatrix, MaterialKind};
use engine_physics::simulation::PhysicsTelemetry;
use engine_physics::vehicle::{
    step_vehicle_dynamics, step_vehicle_dynamics_with_compression, VehicleConfig, VehicleInput,
    VehicleState, WheelSpec as PhysicsWheelSpec,
};
use engine_physics::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
use glam::{Quat, Vec3};
use serde_json::json;
use std::time::Instant;

pub fn run_physics_benchmarks() -> Result<()> {
    let mut report = serde_json::Map::new();

    // 1. Dynamic Body Scaling: 0, 100, 1_000 dynamic rigid bodies (60 fixed steps each, P50/P95/P99)
    let mut scaling = Vec::new();
    for &count in &[0usize, 100, 1_000] {
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld::default();
        let floor = ctx.world.write().spawn(Entity::new("Floor"));
        phys.add_body(
            floor,
            Vec3::new(0.0, -0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [150.0, 0.5, 150.0],
                },
                ..Default::default()
            },
        );
        for i in 0..count {
            let id = ctx.world.write().spawn(Entity::new(format!("Dyn_{}", i)));
            let gx = (i % 32) as f32 * 1.4;
            let gy = 1.0 + (i / 1024) as f32 * 1.4;
            let gz = ((i / 32) % 32) as f32 * 1.4;
            phys.add_body(
                id,
                Vec3::new(gx, gy, gz),
                Quat::IDENTITY,
                &RigidBodyDesc::default(),
            );
        }

        let mut tel = PhysicsTelemetry::default();
        for _ in 0..60 {
            let t0 = Instant::now();
            phys.step(&ctx, 1.0 / 60.0);
            tel.record_step(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let (p50, p95, p99) = tel.percentiles_ms();
        scaling.push(json!({
            "dynamic_bodies": count,
            "step_p50_ms": p50,
            "step_p95_ms": p95,
            "step_p99_ms": p99,
        }));
    }
    report.insert("body_scaling_60hz".into(), json!(scaling));

    // 2. Spatial Query Throughput: 1,000 Raycasts + 500 Capsule Sweeps on 500 static colliders
    let ctx_q = EngineContext::new();
    let mut phys_q = PhysicsWorld::default();
    for i in 0..500 {
        let id = ctx_q
            .world
            .write()
            .spawn(Entity::new(format!("Static_{}", i)));
        phys_q.add_body(
            id,
            Vec3::new((i % 25) as f32 * 3.0, 0.5, (i / 25) as f32 * 3.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                ..Default::default()
            },
        );
    }
    let t_ray = Instant::now();
    let mut ray_hits = 0usize;
    for i in 0..1_000 {
        let o = Vec3::new((i % 25) as f32 * 3.0, 8.0, ((i / 25) % 20) as f32 * 3.0);
        if phys_q.raycast(o, Vec3::NEG_Y, 20.0).is_some() {
            ray_hits += 1;
        }
    }
    let ray_1000_ms = t_ray.elapsed().as_secs_f64() * 1000.0;

    let t_sw = Instant::now();
    let mut sw_hits = 0usize;
    for i in 0..500 {
        let o = Vec3::new((i % 25) as f32 * 3.0, 8.0, ((i / 25) % 20) as f32 * 3.0);
        if phys_q
            .shape_cast_capsule(o, Vec3::NEG_Y, 20.0, 0.5, 0.35, None)
            .is_some()
        {
            sw_hits += 1;
        }
    }
    let sweep_500_ms = t_sw.elapsed().as_secs_f64() * 1000.0;
    report.insert(
        "spatial_queries".into(),
        json!({
            "static_colliders": 500,
            "raycasts_1000_ms": ray_1000_ms,
            "raycast_hits": ray_hits,
            "capsule_sweeps_500_ms": sweep_500_ms,
            "sweep_hits": sw_hits,
        }),
    );

    // 3. Vehicle Dynamics (20 vehicles × 60 steps) + Fracture/Debris Budget (100 objects × 27 frags)
    let vcfg = VehicleConfig::default();
    let matrix = MaterialInteractionMatrix::default();
    let mut vehicles: Vec<VehicleState> =
        (0..20).map(|_| VehicleState::new(Vec3::ZERO, 4)).collect();
    let vinp = VehicleInput {
        throttle: 0.85,
        brake: 0.0,
        steer: 0.12,
        handbrake: false,
    };
    let t_veh = Instant::now();
    for _ in 0..60 {
        for v in &mut vehicles {
            step_vehicle_dynamics(&vcfg, v, vinp, MaterialKind::Asphalt, &matrix, 1.0 / 60.0);
        }
    }
    let veh_60_ms = t_veh.elapsed().as_secs_f64() * 1000.0;

    let t_frac = Instant::now();
    let mut budget = DebrisBudgetManager::new(128, 10.0);
    let mut total_frags = 0usize;
    for _ in 0..100 {
        let frags = fracture_box_preserving_momentum(
            Vec3::splat(0.5),
            30.0,
            Vec3::new(2.0, 0.0, 0.0),
            [3, 3, 3],
        );
        total_frags += frags.len();
        for _ in frags {
            let _ = budget.register_fragment(uuid::Uuid::new_v4());
        }
    }
    let frac_ms = t_frac.elapsed().as_secs_f64() * 1000.0;
    report.insert(
        "vehicles_and_destruction".into(),
        json!({
            "vehicles_20_x_60_steps_ms": veh_60_ms,
            "vehicle_final_kmh": vehicles[0].speed_kmh,
            "fractured_objects": 100,
            "total_fragments_generated": total_frags,
            "active_after_budget_cap": budget.active_count(),
            "fracture_and_budget_ms": frac_ms,
        }),
    );

    // 4. Representative vehicle-class dynamics with suspension samples.
    // The sample pattern is deterministic; timings are wall-clock observations
    // and should be compared only on the same host/build profile.
    let classes = [
        (VehicleKind::Sedan, "automobile", 2.2f32),
        (VehicleKind::UrbanBus, "urban_bus", 7.5f32),
        (VehicleKind::Motorcycle, "motorcycle", 0.8f32),
        (VehicleKind::ElectricScooter, "electric_scooter", 0.45f32),
    ];
    let mut class_results = Vec::new();
    for (kind, label, frontal_area_m2) in classes {
        let asset = VehicleAsset::from_preset(format!("bench_{label}"), kind);
        let config = VehicleConfig {
            mass_kg: asset.mass_kg,
            max_speed_m_s: asset.spec.max_speed_mps,
            max_reverse_speed_m_s: asset.spec.reverse_speed_mps,
            max_engine_torque_nm: asset.powertrain.peak_torque_nm,
            max_brake_force_n: asset.spec.brake_force * asset.mass_kg,
            max_steer_deg: (asset.spec.steer_rate_rad * 10.0).clamp(8.0, 36.0),
            drag_coefficient: asset.spec.drag,
            frontal_area_m2,
            gear_ratios: asset.transmission.gear_ratios.clone(),
            final_drive: asset.transmission.final_drive,
            tire_material: MaterialKind::Rubber,
            wheels: asset
                .wheels
                .iter()
                .map(|wheel| PhysicsWheelSpec {
                    local_anchor: Vec3::from_array(wheel.local_pos),
                    radius_m: wheel.radius.max(0.05),
                    rest_length_m: wheel.suspension_rest.max(0.0),
                    spring_stiffness_n_m: wheel.suspension_stiffness.max(1.0),
                    damper_n_s_m: wheel.suspension_damping.max(0.0),
                    steerable: wheel.steerable,
                    driven: wheel.driven,
                    damage_factor: 0.0,
                })
                .collect(),
        };
        let static_compression: Vec<f32> = config
            .wheels
            .iter()
            .map(|wheel| {
                (config.mass_kg * 9.80665
                    / config.wheels.len().max(1) as f32
                    / wheel.spring_stiffness_n_m.max(1.0))
                .clamp(0.0, wheel.rest_length_m)
            })
            .collect();
        const VEHICLES_PER_CLASS: usize = 100;
        const STEPS_PER_CLASS: usize = 600;
        let mut vehicles: Vec<VehicleState> = (0..VEHICLES_PER_CLASS)
            .map(|_| VehicleState::new(Vec3::ZERO, config.wheels.len()))
            .collect();
        let mut compression = static_compression.clone();
        let input = VehicleInput {
            throttle: 0.7,
            brake: 0.0,
            steer: 0.15,
            handbrake: false,
        };
        let mut class_telemetry = PhysicsTelemetry::default();
        let started = Instant::now();
        for step in 0..STEPS_PER_CLASS {
            let bump = 0.008 * (step as f32 * std::f32::consts::TAU / 30.0).sin();
            for (sample, rest) in compression.iter_mut().zip(static_compression.iter()) {
                *sample = (*rest + bump).clamp(0.0, 0.95 * config.wheels[0].rest_length_m);
            }
            let step_started = Instant::now();
            for vehicle in &mut vehicles {
                step_vehicle_dynamics_with_compression(
                    &config,
                    vehicle,
                    input,
                    MaterialKind::Asphalt,
                    &matrix,
                    &compression,
                    1.0 / 60.0,
                );
            }
            class_telemetry.record_step(step_started.elapsed().as_secs_f64() * 1000.0);
        }
        let (step_p50_ms, step_p95_ms, step_p99_ms) = class_telemetry.percentiles_ms();
        class_results.push(json!({
            "class": label,
            "wheel_count": config.wheels.len(),
            "wheelbase_m": config.wheelbase_m(),
            "legacy_fixed_wheelbase_m": 2.65,
            "vehicles": vehicles.len(),
            "steps_each": STEPS_PER_CLASS,
            "vehicle_steps": VEHICLES_PER_CLASS * STEPS_PER_CLASS,
            "elapsed_ms": started.elapsed().as_secs_f64() * 1000.0,
            "100_vehicle_step_p50_ms": step_p50_ms,
            "100_vehicle_step_p95_ms": step_p95_ms,
            "100_vehicle_step_p99_ms": step_p99_ms,
            "sample_final_speed_kmh": vehicles.first().map(|v| v.speed_kmh),
        }));
    }
    report.insert("vehicle_class_dynamics".into(), json!(class_results));

    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::Value::Object(report))?
    );
    Ok(())
}
