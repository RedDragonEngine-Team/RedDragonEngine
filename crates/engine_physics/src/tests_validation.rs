//! Analytical & Integration Physics Validation Tests (`engine_physics`).

#[cfg(test)]
mod tests {
    use crate::destruction::{
        fracture_box_preserving_momentum, DamageableState, DebrisBudgetManager, ImpactAnalysis,
        ImpactSeverity,
    };
    use crate::materials::{
        compute_closed_mesh_volume_m3, compute_compound_mass_and_com, compute_shape_volume_m3,
        MaterialInteractionMatrix, MaterialKind, PhysicalMaterial, STANDARD_GRAVITY_M_S2,
    };
    use crate::prefab::PhysicsPrefab;
    use crate::simulation::{
        evaluate_gravity_at, FixedTimestepClock, FluidVolume, GravityFieldKind, GravityVolume,
        WindVolume,
    };
    use crate::vehicle::{
        step_vehicle_dynamics, step_vehicle_dynamics_with_compression, VehicleConfig, VehicleInput,
        VehicleState,
    };
    use crate::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
    use engine_core::material::{Material, PhysicalSurfaceType};
    use engine_core::mesh::MeshData;
    use engine_core::world::Entity;
    use engine_core::EngineContext;
    use glam::{Quat, Vec3};

    #[test]
    fn physics_dynamic_tag_builds_a_material_driven_dynamic_body_from_scene_mesh() {
        let ctx = EngineContext::new();
        let wood = Material::preset("lab_wood", PhysicalSurfaceType::Wood);
        ctx.materials.write().insert(wood);
        let floor = ctx.world.write().spawn(
            Entity::new("LabFloor")
                .with_mesh("cube", "default")
                .with_transform(engine_core::world::Transform {
                    position: Vec3::new(0.0, -0.25, 0.0),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(10.0, 0.5, 10.0),
                }),
        );
        let prop = ctx.world.write().spawn(
            Entity::new("FallingWoodProp")
                .with_mesh("cube", "lab_wood")
                .with_transform(engine_core::world::Transform::from_xyz(0.0, 2.0, 0.0)),
        );

        let mut physics = PhysicsWorld::default();
        let report = physics.sync_world_static_colliders_with_materials(
            &ctx.world.read(),
            &ctx.asset_registry.read(),
            &ctx.materials.read(),
        );
        assert_eq!(report.missing_colliders_repaired, 2);
        assert!(physics.dynamic_body_mass_and_velocity(prop).is_none());
        ctx.world
            .write()
            .get_mut(prop)
            .unwrap()
            .tags
            .insert("PhysicsDynamic".into());
        let conversion = physics.sync_world_static_colliders_with_materials(
            &ctx.world.read(),
            &ctx.asset_registry.read(),
            &ctx.materials.read(),
        );
        assert_eq!(conversion.missing_colliders_repaired, 1);
        let (mass, _) = physics
            .dynamic_body_mass_and_velocity(prop)
            .expect("PhysicsDynamic tag must create a dynamic body");
        assert!(
            (mass - 700.0).abs() < 5.0,
            "unit wood cube should use material density, mass was {mass}"
        );

        for _ in 0..30 {
            physics.step(&ctx, 1.0 / 60.0);
        }
        let y = ctx.world.read().get(prop).unwrap().transform.position.y;
        assert!(
            y < 1.0,
            "dynamic scene prop did not fall under gravity: y={y}"
        );
        assert!(physics.has_body(floor));
    }

    #[test]
    fn analytical_free_fall_and_galileo_mass_independence() {
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld {
            gravity: Vec3::new(0.0, -STANDARD_GRAVITY_M_S2, 0.0),
            ..Default::default()
        };

        let light = ctx.world.write().spawn(Entity::new("Light_1kg"));
        let heavy = ctx.world.write().spawn(Entity::new("Heavy_100kg"));
        phys.add_body(
            light,
            Vec3::new(-2.0, 20.0, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                mass: 1.0,
                linear_damping: 0.0,
                shape: ColliderShapeDesc::Sphere { radius: 0.2 },
                ..Default::default()
            },
        );
        phys.add_body(
            heavy,
            Vec3::new(2.0, 20.0, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                mass: 100.0,
                linear_damping: 0.0,
                shape: ColliderShapeDesc::Sphere { radius: 0.2 },
                ..Default::default()
            },
        );

        let dt = 1.0 / 60.0;
        for _ in 0..60 {
            phys.step(&ctx, dt);
        }
        let y_light = ctx.world.read().get(light).unwrap().transform.position.y;
        let y_heavy = ctx.world.read().get(heavy).unwrap().transform.position.y;
        let expected_y = 20.0 - 0.5 * STANDARD_GRAVITY_M_S2 * 1.0 * 1.0;

        assert!(
            (y_light - y_heavy).abs() < 1e-3,
            "Galileo mass independence failed: {} vs {}",
            y_light,
            y_heavy
        );
        assert!(
            (y_light - expected_y).abs() < 0.25,
            "Free fall diverged from analytical y={}: got {}",
            expected_y,
            y_light
        );
    }

    #[test]
    fn high_render_rates_do_not_inflate_physics_time() {
        fn fall_after_one_second(fps: usize, time_scale: f32) -> f32 {
            let ctx = EngineContext::new();
            let mut physics = PhysicsWorld {
                time_scale,
                ..Default::default()
            };
            let body = ctx.world.write().spawn(Entity::new("FallingBody"));
            physics.add_body(
                body,
                Vec3::new(0.0, 100.0, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    linear_damping: 0.0,
                    shape: ColliderShapeDesc::Sphere { radius: 0.2 },
                    ..Default::default()
                },
            );
            for _ in 0..fps {
                physics.step(&ctx, 1.0 / fps as f32);
            }
            let y = ctx.world.read().get(body).unwrap().transform.position.y;
            y
        }
        for scale in [1.0, 0.5] {
            let y_240 = fall_after_one_second(240, scale);
            let y_300 = fall_after_one_second(300, scale);
            assert!((y_240 - y_300).abs() < 0.03,
                "simulation speed changed with frame rate: scale={scale}, 240Hz={y_240}, 300Hz={y_300}");
        }
    }

    #[test]
    fn analytical_impulse_momentum_and_ccd_anti_tunneling() {
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld {
            gravity: Vec3::ZERO,
            ..Default::default()
        };

        // Thin wall at z = 5.0 (thickness 0.1m)
        let wall = ctx.world.write().spawn(Entity::new("ThinWall"));
        phys.add_body(
            wall,
            Vec3::new(0.0, 1.0, 5.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [5.0, 5.0, 0.05],
                },
                ..Default::default()
            },
        );

        let bullet = ctx.world.write().spawn(Entity::new("Bullet_CCD"));
        phys.add_body(
            bullet,
            Vec3::new(0.0, 1.0, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                mass: 2.0,
                linear_damping: 0.0,
                ccd_enabled: true,
                restitution: 0.5,
                shape: ColliderShapeDesc::Sphere { radius: 0.1 },
                ..Default::default()
            },
        );
        // Apply impulse J = 200 N*s on m = 2 kg -> v = 100 m/s!
        phys.apply_impulse(bullet, Vec3::new(0.0, 0.0, 200.0));
        for _ in 0..10 {
            phys.step(&ctx, 1.0 / 60.0);
        }
        let z = ctx.world.read().get(bullet).unwrap().transform.position.z;
        assert!(
            z < 5.1,
            "CCD projectile tunneled through thin wall! z={}",
            z
        );
    }

    #[test]
    fn material_interactions_and_exact_geometry_volume() {
        let mat = MaterialInteractionMatrix::default();
        let asphalt = mat.resolve(MaterialKind::Rubber, MaterialKind::Asphalt);
        let ice = mat.resolve(MaterialKind::Rubber, MaterialKind::Ice);
        let mud = mat.resolve(MaterialKind::Rubber, MaterialKind::Mud);
        assert!(asphalt.dynamic_friction > ice.dynamic_friction * 10.0);
        assert!(mud.rolling_resistance > asphalt.rolling_resistance * 5.0);

        let cube_mesh = MeshData::cube(1.0);
        let vol = compute_closed_mesh_volume_m3(&cube_mesh);
        assert!(
            (vol - 1.0).abs() < 1e-3,
            "Exact unit cube volume must be 1.0 m³, got {}",
            vol
        );

        let sphere_v = compute_shape_volume_m3(&ColliderShapeDesc::Sphere { radius: 1.0 });
        assert!((sphere_v - 4.18879).abs() < 1e-3);

        let (m, com) = compute_compound_mass_and_com(&[
            (Vec3::new(-1.0, 0.0, 0.0), 10.0),
            (Vec3::new(1.0, 0.0, 0.0), 30.0),
        ]);
        assert!((m - 40.0).abs() < 1e-4);
        assert!((com.x - 0.5).abs() < 1e-4);
    }

    #[test]
    fn fixed_timestep_consistency_and_environmental_volumes() {
        let mut clock60 = FixedTimestepClock::default();
        let mut clock144 = FixedTimestepClock::default();
        let mut s60 = 0;
        let mut s144 = 0;
        for _ in 0..60 {
            s60 += clock60.advance(1.0 / 60.0).0;
        }
        for _ in 0..144 {
            s144 += clock144.advance(1.0 / 144.0).0;
        }
        assert!(
            (s60 as i32 - s144 as i32).abs() <= 1,
            "60Hz ({}) vs 144Hz ({}) diverged",
            s60,
            s144
        );

        // Spiral-of-death clamp check
        let (clamped, _) = clock60.advance(2.5);
        assert_eq!(clamped, clock60.max_catchup_steps);

        // Gravity volume override
        let zero_g = GravityVolume {
            name: "SpaceStation".into(),
            priority: 10,
            min: Vec3::splat(-5.0),
            max: Vec3::splat(5.0),
            field: GravityFieldKind::ZeroGravity,
        };
        assert_eq!(
            evaluate_gravity_at(Vec3::ZERO, Vec3::new(0.0, -9.81, 0.0), &[zero_g]),
            Vec3::ZERO
        );

        // Archimedes buoyancy: Wood (450 kg/m³) floats, Steel (7850 kg/m³) sinks!
        let water = FluidVolume::default();
        let (f_wood, sub_w) = water.compute_forces(-1.0, 0.5, 1.0, Vec3::ZERO);
        let wood_weight =
            PhysicalMaterial::preset(MaterialKind::WoodLight).density_kg_m3 * STANDARD_GRAVITY_M_S2;
        let steel_weight =
            PhysicalMaterial::preset(MaterialKind::Steel).density_kg_m3 * STANDARD_GRAVITY_M_S2;
        assert!((sub_w - 1.0).abs() < 1e-4);
        assert!(
            f_wood.y > wood_weight,
            "Wood must float (buoyancy {} > weight {})",
            f_wood.y,
            wood_weight
        );
        assert!(
            f_wood.y < steel_weight,
            "Steel must sink (buoyancy {} < weight {})",
            f_wood.y,
            steel_weight
        );

        let wind = WindVolume {
            direction: Vec3::X,
            base_speed_m_s: 15.0,
            gust_amplitude_m_s: 3.0,
            gust_frequency_hz: 0.5,
            drag_coefficient: 1.1,
        };
        assert!(wind.aerodynamic_force(Vec3::ZERO, 2.0, 0.0).x > 100.0);
    }

    #[test]
    fn destruction_momentum_conservation_and_debris_budget() {
        let matrix = MaterialInteractionMatrix::default();
        let glass_impact = ImpactAnalysis::compute(
            5.0,
            Vec3::new(0.0, 0.0, 12.0),
            MaterialKind::Glass,
            None,
            Vec3::ZERO,
            MaterialKind::Stone,
            Vec3::Z,
            &matrix,
        );
        assert_eq!(glass_impact.severity, ImpactSeverity::StructuralBreak);

        let mut dmg = DamageableState::for_material(MaterialKind::Glass);
        assert!(
            dmg.apply_impact(&glass_impact),
            "Glass must fracture under high-energy impact"
        );

        let parent_mass = 24.0;
        let parent_vel = Vec3::new(3.0, -1.5, 4.0);
        let frags =
            fracture_box_preserving_momentum(Vec3::splat(0.5), parent_mass, parent_vel, [2, 2, 2]);
        assert_eq!(frags.len(), 8);
        let sum_m: f32 = frags.iter().map(|f| f.mass_kg).sum();
        let sum_p: Vec3 = frags.iter().map(|f| f.linear_velocity * f.mass_kg).sum();
        assert!(
            (sum_m - parent_mass).abs() < 1e-4,
            "Total fragment mass must equal parent mass"
        );
        assert!(
            (sum_p - parent_vel * parent_mass).length() < 1e-3,
            "Linear momentum must be strictly conserved"
        );

        let mut budget = DebrisBudgetManager::new(4, 2.0);
        let mut evicted = 0;
        for _ in 0..10 {
            if budget.register_fragment(uuid::Uuid::new_v4()).is_some() {
                evicted += 1;
            }
        }
        assert_eq!(budget.active_count(), 4);
        assert_eq!(evicted, 6);
        assert_eq!(budget.tick(3.0).len(), 4);
    }

    #[test]
    fn vehicle_surface_grip_and_prefab_validation() {
        let cfg = VehicleConfig::default();
        let matrix = MaterialInteractionMatrix::default();
        let mut st_asphalt = VehicleState::new(Vec3::ZERO, cfg.wheels.len());
        let mut st_ice = VehicleState::new(Vec3::ZERO, cfg.wheels.len());
        let inp = VehicleInput {
            throttle: 1.0,
            brake: 0.0,
            steer: 0.0,
            handbrake: false,
        };
        for _ in 0..120 {
            step_vehicle_dynamics(
                &cfg,
                &mut st_asphalt,
                inp,
                MaterialKind::Asphalt,
                &matrix,
                1.0 / 60.0,
            );
            step_vehicle_dynamics(
                &cfg,
                &mut st_ice,
                inp,
                MaterialKind::Ice,
                &matrix,
                1.0 / 60.0,
            );
        }
        assert!(
            st_asphalt.speed_kmh > st_ice.speed_kmh * 4.0,
            "Asphalt ({:.1} km/h) must accelerate far faster than Ice ({:.1} km/h)",
            st_asphalt.speed_kmh,
            st_ice.speed_kmh
        );

        for p in PhysicsPrefab::builtin_catalog() {
            assert!(p.validate().is_ok());
            let r = p.to_ron().expect("RON");
            assert_eq!(PhysicsPrefab::from_ron(&r).expect("parse RON").name, p.name);
        }
        let mut bad = PhysicsPrefab::builtin_catalog().remove(0);
        bad.mass_override_kg = Some(-10.0);
        assert!(bad.validate().is_err());
    }

    #[test]
    fn vehicle_wheelbase_comes_from_steering_and_rear_axles() {
        let car = VehicleConfig::default();
        assert!((car.wheelbase_m() - 2.65).abs() < 1e-4);

        let mut bus = car.clone();
        bus.wheels = vec![
            crate::vehicle::WheelSpec {
                local_anchor: Vec3::new(-1.1, 0.5, 3.25),
                steerable: true,
                ..car.wheels[0].clone()
            },
            crate::vehicle::WheelSpec {
                local_anchor: Vec3::new(1.1, 0.5, 3.25),
                steerable: true,
                ..car.wheels[0].clone()
            },
            crate::vehicle::WheelSpec {
                local_anchor: Vec3::new(-1.1, 0.5, -2.6),
                steerable: false,
                ..car.wheels[0].clone()
            },
            crate::vehicle::WheelSpec {
                local_anchor: Vec3::new(1.1, 0.5, -2.6),
                steerable: false,
                ..car.wheels[0].clone()
            },
        ];
        assert!((bus.wheelbase_m() - 5.85).abs() < 1e-4);
        // Four-wheel steering still measures from the forward steering axle.
        bus.wheels[2].steerable = true;
        bus.wheels[3].steerable = true;
        assert!((bus.wheelbase_m() - 5.85).abs() < 1e-4);

        let mut scooter = car.clone();
        scooter.wheels = vec![
            crate::vehicle::WheelSpec {
                local_anchor: Vec3::new(0.0, 0.125, 0.43),
                steerable: true,
                ..car.wheels[0].clone()
            },
            crate::vehicle::WheelSpec {
                local_anchor: Vec3::new(0.0, 0.125, -0.43),
                steerable: false,
                ..car.wheels[0].clone()
            },
        ];
        assert!((scooter.wheelbase_m() - 0.86).abs() < 1e-4);

        let mut malformed = car;
        malformed.wheels.clear();
        assert!((malformed.wheelbase_m() - 2.65).abs() < 1e-4);
    }

    #[test]
    fn sampled_wheel_compression_drives_suspension_and_airborne_fall() {
        let cfg = VehicleConfig::default();
        let matrix = MaterialInteractionMatrix::default();
        let input = VehicleInput::default();
        let dt = 1.0 / 60.0;
        let static_compression = (cfg.mass_kg * STANDARD_GRAVITY_M_S2
            / cfg.wheels.len() as f32
            / cfg.wheels[0].spring_stiffness_n_m)
            .clamp(0.0, cfg.wheels[0].rest_length_m);
        let flat = vec![static_compression; cfg.wheels.len()];
        let mut state = VehicleState::new(Vec3::new(0.0, 1.0, 0.0), cfg.wheels.len());

        step_vehicle_dynamics_with_compression(
            &cfg,
            &mut state,
            input,
            MaterialKind::Asphalt,
            &matrix,
            &flat,
            dt,
        );
        assert!(
            state.velocity.y.abs() < 1e-4,
            "static wheel load should balance gravity"
        );
        assert_eq!(state.grounded_wheels, cfg.wheels.len());
        for _ in 0..600 {
            step_vehicle_dynamics_with_compression(
                &cfg,
                &mut state,
                input,
                MaterialKind::Asphalt,
                &matrix,
                &flat,
                dt,
            );
        }
        assert!(
            (state.position.y - 1.0).abs() < 1e-3,
            "flat suspension should not drift over ten seconds"
        );

        let bump = vec![static_compression + 0.03; cfg.wheels.len()];
        step_vehicle_dynamics_with_compression(
            &cfg,
            &mut state,
            input,
            MaterialKind::Asphalt,
            &matrix,
            &bump,
            dt,
        );
        assert!(
            state.velocity.y > 0.0,
            "compressed springs should push the chassis upward"
        );
        let bump_velocity = state.velocity.y;

        let airborne = vec![0.0; cfg.wheels.len()];
        step_vehicle_dynamics_with_compression(
            &cfg,
            &mut state,
            input,
            MaterialKind::Asphalt,
            &matrix,
            &airborne,
            dt,
        );
        assert_eq!(state.grounded_wheels, 0);
        assert!(
            state.velocity.y < bump_velocity,
            "airborne chassis should fall without wheel support"
        );
    }

    #[test]
    fn vehicle_dynamics_respects_configured_forward_and_reverse_limits() {
        let mut cfg = VehicleConfig::default();
        cfg.max_speed_m_s = 5.0;
        cfg.max_reverse_speed_m_s = 2.0;
        let matrix = MaterialInteractionMatrix::default();
        let mut state = VehicleState::new(Vec3::ZERO, cfg.wheels.len());
        let throttle = VehicleInput {
            throttle: 1.0,
            ..Default::default()
        };
        for _ in 0..180 {
            step_vehicle_dynamics(
                &cfg,
                &mut state,
                throttle,
                MaterialKind::Asphalt,
                &matrix,
                1.0 / 60.0,
            );
        }
        assert!(state.speed_m_s <= cfg.max_speed_m_s + 1e-4);

        state.velocity = Vec3::new(0.0, 0.0, -4.0);
        let coast = VehicleInput::default();
        step_vehicle_dynamics(
            &cfg,
            &mut state,
            coast,
            MaterialKind::Asphalt,
            &matrix,
            1.0 / 60.0,
        );
        assert!(state.velocity.dot(Vec3::Z) >= -cfg.max_reverse_speed_m_s - 1e-4);
    }
}
