//! Comprehensive VFX Engine Quality Gate Tests (`engine_render::niagara`, `§28`).

#[cfg(test)]
mod tests {
    use crate::niagara::ai_authoring::{generate_vfx_from_prompt, optimize_vfx_gpu_cost};
    use crate::niagara::budget::{
        ActiveEffectSlot, VfxBudgetManager, VfxLodPolicy, VfxLodTier, VfxPriority,
    };
    use crate::niagara::geometry_vfx::{
        generate_lightning_bolt, DecalBudgetManager, RibbonTrail, SurfaceDecal,
    };
    use crate::niagara::graph::{
        VfxCompilerCache, VfxEdge, VfxGraph, VfxNode, VfxNodeKind, VfxPortType, VfxSubgraphLibrary,
    };
    use crate::niagara::interop::{
        bake_procedural_fire_flipbook_rgba8, export_fga_vector_field, parse_fga_vector_field,
        SparseVolumeGrid, VfxSimulationCache,
    };
    use crate::niagara::preset_catalog::{
        build_complete_vfx_preset_catalog, resolve_surface_vfx_by_properties, SimpleModeControls,
        SurfaceInteractionKind, VfxPresetCategory,
    };
    use crate::niagara::sim::VfxController;
    use crate::niagara::soa_sim::{
        blackbody_temperature_rgb, curl_noise_3d, fbm_3d, sample_lut64, CompactGpuParticle,
        EmissionShape, FastRng, FloatCurve, GpuRenderParticleInstance, SoaParticleBuffer,
        VfxCollisionStrategy, VfxForceField,
    };
    use engine_core::material::{Material, PhysicalSurfaceType};
    use glam::Vec3;

    #[test]
    fn soa_deterministic_seed_forces_and_gpu_packing() {
        let mut a = SoaParticleBuffer::with_capacity(256);
        let mut b = SoaParticleBuffer::with_capacity(256);
        let mut rng_a = FastRng::new(42);
        let mut rng_b = FastRng::new(42);
        a.spawn_burst(
            128,
            Vec3::Y,
            Vec3::splat(0.5),
            Vec3::new(0.0, 2.0, 0.0),
            1.5,
            0.2,
            &mut rng_a,
        );
        b.spawn_burst(
            128,
            Vec3::Y,
            Vec3::splat(0.5),
            Vec3::new(0.0, 2.0, 0.0),
            1.5,
            0.2,
            &mut rng_b,
        );

        let forces = vec![
            VfxForceField::Gravity(Vec3::new(0.0, -9.81, 0.0)),
            VfxForceField::Vortex {
                center: Vec3::ZERO,
                axis: Vec3::Y,
                strength: 4.0,
                pull: 1.0,
            },
            VfxForceField::PlaneBounce {
                plane_y: 0.0,
                restitution: 0.5,
                friction: 0.2,
            },
        ];
        for _ in 0..30 {
            a.step(1.0 / 60.0, &forces);
            b.step(1.0 / 60.0, &forces);
        }
        assert_eq!(a.len(), b.len());
        assert_eq!(
            a.pos_x, b.pos_x,
            "Identical seeds must produce bit-exact trajectories"
        );
        assert!(a.pos_y.iter().all(|y| y.is_finite() && *y >= 0.0));

        let mut gpu = Vec::new();
        a.pack_gpu_particles(&mut gpu);
        assert_eq!(gpu.len(), a.len());
        assert_eq!(std::mem::size_of::<CompactGpuParticle>(), 32);

        let mut ext = Vec::new();
        a.pack_gpu_render_instances(&mut ext);
        assert_eq!(ext.len(), a.len());
        assert_eq!(std::mem::size_of::<GpuRenderParticleInstance>(), 48);
    }

    #[test]
    fn blackbody_thermal_curve_and_nan_compaction_resilience() {
        let ember = blackbody_temperature_rgb(1200.0);
        let flame = blackbody_temperature_rgb(2800.0);
        let plasma = blackbody_temperature_rgb(9000.0);
        assert!(ember[0] > ember[2], "1200K ember must be red-dominant");
        assert!(
            flame[1] > ember[1],
            "2800K flame must be brighter yellow-orange"
        );
        assert!(
            plasma[2] > ember[2],
            "9000K plasma/blue-fire must have strong blue"
        );

        // Inject NaN & Inf into particle buffer -> must safely compact without panic (§24)
        let mut buf = SoaParticleBuffer::with_capacity(32);
        let mut rng = FastRng::new(99);
        buf.spawn_shaped(
            16,
            Vec3::Y,
            &EmissionShape::Torus {
                major_radius: 1.0,
                minor_radius: 0.2,
            },
            Vec3::ZERO,
            Vec3::splat(0.5),
            1.5,
            0.1,
            2400.0,
            2.0,
            1.0,
            0xFFFF_8040,
            &mut rng,
        );
        buf.pos_x[3] = f32::NAN;
        buf.vel_y[7] = f32::INFINITY;
        buf.step(
            1.0 / 60.0,
            &[VfxForceField::ThermalBuoyancy {
                ambient_kelvin: 295.0,
                buoyancy_coeff: 1.8,
                cooling_rate: 200.0,
            }],
        );
        assert_eq!(
            buf.len(),
            14,
            "Corrupted NaN/Inf particles must be safely compacted"
        );
        assert!(buf.pos_x.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn multi_strategy_collisions_sdf_aabb_and_heightfield() {
        let mut buf = SoaParticleBuffer::with_capacity(32);
        let mut rng = FastRng::new(7);
        buf.spawn_burst(
            16,
            Vec3::new(0.0, 0.4, 0.0),
            Vec3::splat(0.1),
            Vec3::new(0.0, -5.0, 0.0),
            2.0,
            0.1,
            &mut rng,
        );

        let colliders = vec![
            VfxCollisionStrategy::SdfSphere {
                center: Vec3::ZERO,
                radius: 0.6,
                restitution: 0.6,
            },
            VfxCollisionStrategy::SolidAabb {
                min: Vec3::new(-2.0, -1.0, -2.0),
                max: Vec3::new(2.0, 0.05, 2.0),
                restitution: 0.5,
            },
            VfxCollisionStrategy::Heightfield {
                origin_xz: [-4.0, -4.0],
                cell_size: 4.0,
                nx: 3,
                nz: 3,
                heights: vec![0.0; 9],
                restitution: 0.4,
                friction: 0.2,
            },
        ];
        let mut events = Vec::new();
        buf.step_with_collisions(1.0 / 30.0, &[], &colliders, 32, &mut events);
        assert!(
            !events.is_empty(),
            "Particles colliding with SDF sphere / AABB must emit collision hits"
        );
    }

    #[test]
    fn procedural_noise_and_curve_lut64_accuracy() {
        let n = fbm_3d(Vec3::new(1.5, 2.3, -0.7), 7, 4, 2.0, 0.5);
        assert!(n.is_finite() && n.abs() <= 2.0);
        let c = curl_noise_3d(Vec3::new(0.4, 1.2, 3.1), 19);
        assert!(c.is_finite());

        let curve = FloatCurve {
            keys: vec![(0.0, 0.1), (0.3, 1.0), (1.0, 0.0)],
        };
        let lut = curve.bake_lut64();
        let mut max_err = 0.0f32;
        for i in 0..=100 {
            let t = i as f32 / 100.0;
            max_err = max_err.max((curve.sample(t) - sample_lut64(&lut, t)).abs());
        }
        assert!(
            max_err < 0.02,
            "Curve LUT64 discretization error {} too high",
            max_err
        );
    }

    #[test]
    fn vfx_graph_9_stages_constant_folding_subgraphs_cpu_plan_and_spirv_cache() {
        let mut lib = VfxSubgraphLibrary::default();
        lib.subgraphs.insert(
            "WindAndDragMacro".into(),
            VfxGraph {
                name: "WindAndDragMacro".into(),
                nodes: vec![
                    VfxNode::new(
                        1,
                        "Wind",
                        VfxNodeKind::WindForce {
                            velocity: [2.0, 0.0, 0.5],
                            drag: 0.8,
                        },
                        VfxPortType::Vec3,
                    ),
                    VfxNode::new(
                        2,
                        "Drag",
                        VfxNodeKind::Drag { coefficient: 0.3 },
                        VfxPortType::Vec3,
                    ),
                ],
                edges: vec![VfxEdge {
                    from_node: 1,
                    to_node: 2,
                    port_type: VfxPortType::Vec3,
                }],
            },
        );

        let g = VfxGraph {
            name: "VortexSparksCompute".into(),
            nodes: vec![
                VfxNode::new(10, "C1", VfxNodeKind::ConstFloat(3.0), VfxPortType::Float),
                VfxNode::new(11, "C2", VfxNodeKind::ConstFloat(4.0), VfxPortType::Float),
                VfxNode::new(12, "FoldSum", VfxNodeKind::MathAdd, VfxPortType::Float),
                VfxNode::new(
                    1,
                    "Gravity",
                    VfxNodeKind::Gravity {
                        accel: [0.0, -9.81, 0.0],
                    },
                    VfxPortType::Vec3,
                ),
                VfxNode::new(
                    2,
                    "SubMacro",
                    VfxNodeKind::SubgraphRef {
                        subgraph_name: "WindAndDragMacro".into(),
                    },
                    VfxPortType::Vec3,
                ),
                VfxNode::new(
                    3,
                    "Vortex",
                    VfxNodeKind::Vortex {
                        strength: 5.0,
                        pull: 1.5,
                    },
                    VfxPortType::Vec3,
                ),
                VfxNode::new(
                    4,
                    "Bounce",
                    VfxNodeKind::PlaneBounce {
                        plane_y: 0.0,
                        restitution: 0.6,
                    },
                    VfxPortType::Vec3,
                ),
                VfxNode::new(5, "Output", VfxNodeKind::OutputUpdate, VfxPortType::Vec3),
                VfxNode::new(
                    99,
                    "DeadUnusedNode",
                    VfxNodeKind::ConstFloat(123.0),
                    VfxPortType::Float,
                ),
            ],
            edges: vec![
                VfxEdge {
                    from_node: 10,
                    to_node: 12,
                    port_type: VfxPortType::Float,
                },
                VfxEdge {
                    from_node: 11,
                    to_node: 12,
                    port_type: VfxPortType::Float,
                },
                VfxEdge {
                    from_node: 1,
                    to_node: 2,
                    port_type: VfxPortType::Vec3,
                },
                VfxEdge {
                    from_node: 2,
                    to_node: 3,
                    port_type: VfxPortType::Vec3,
                },
                VfxEdge {
                    from_node: 3,
                    to_node: 4,
                    port_type: VfxPortType::Vec3,
                },
                VfxEdge {
                    from_node: 4,
                    to_node: 5,
                    port_type: VfxPortType::Vec3,
                },
            ],
        };

        let (folded_graph, folded_count) =
            g.fold_constants().expect("Constant folding must succeed");
        assert_eq!(
            folded_count, 1,
            "3.0 + 4.0 must fold at compile time into ConstFloat(7.0)"
        );
        let expanded = folded_graph
            .expand_subgraphs(&lib)
            .expect("Subgraph macro expansion must succeed");
        let plan = expanded
            .compile_cpu_plan()
            .expect("Flat CPU execution plan must compile");
        assert!(
            plan.forces.len() >= 3,
            "Expanded flat CPU plan must flatten forces with zero AST overhead"
        );
        assert!(!plan.collisions.is_empty());

        let cache = VfxCompilerCache::default();
        let c1 = cache
            .compile_shader_cached(&expanded)
            .expect("First SPIR-V compile must succeed");
        let c2 = cache
            .compile_shader_cached(&expanded)
            .expect("Cached SPIR-V fetch must succeed");
        assert!(!c1.cache_hit);
        assert!(c2.cache_hit);
        assert_eq!(c1.spirv_words[0], 0x0723_0203);
        assert_eq!(c1.content_hash, c2.content_hash);

        let cyclic = VfxGraph {
            name: "BadCycle".into(),
            nodes: vec![
                VfxNode::new(1, "A", VfxNodeKind::MathAdd, VfxPortType::Float),
                VfxNode::new(2, "B", VfxNodeKind::MathMul, VfxPortType::Float),
            ],
            edges: vec![
                VfxEdge {
                    from_node: 1,
                    to_node: 2,
                    port_type: VfxPortType::Float,
                },
                VfxEdge {
                    from_node: 2,
                    to_node: 1,
                    port_type: VfxPortType::Float,
                },
            ],
        };
        assert!(cyclic.validate_and_topo_sort().is_err());
    }

    #[test]
    fn complete_115_preset_library_across_all_8_categories_and_composition() {
        let (catalog, systems) = build_complete_vfx_preset_catalog();
        assert!(
            catalog.len() >= 115 && systems.len() >= 115,
            "Expected >= 115 production presets across 8 categories, got {}",
            catalog.len()
        );
        for cat in VfxPresetCategory::ALL {
            let count = catalog.values().filter(|d| d.category == cat).count();
            assert!(
                count >= 8,
                "Category {:?} must have rich preset coverage (got {})",
                cat,
                count
            );
        }

        let mut fire = systems
            .into_iter()
            .find(|s| s.name == "NS_Fire_Campfire")
            .expect("Campfire preset must exist");
        let mut simple = SimpleModeControls::default();
        simple.size = 2.0;
        simple.temperature_kelvin = 8800.0;
        simple.apply_to_system(&mut fire);
        assert!((fire.default_params.radius - 0.70).abs() < 0.05);

        let mut ctrl = VfxController::default();
        let comp_id = ctrl
            .spawn_composition("COMP_CinematicEnergyBlast", Vec3::new(0.0, 1.2, 0.0), 1.0)
            .expect("Multi-phase composition must spawn");
        assert!(comp_id >= 1);
        let mut total_cues = 0usize;
        for _ in 0..45 {
            ctrl.update(0.05, Vec3::new(0.0, 2.0, 6.0));
            total_cues += ctrl.cinematic_cues.len();
        }
        assert!(
            total_cues >= 3,
            "Multi-phase composition must emit synchronized audio/shake/hitstop cues"
        );
        let (alpha_mesh, add_mesh) =
            ctrl.build_dual_vfx_meshes(Vec3::new(0.0, 2.0, 6.0), Vec3::X, Vec3::Y);
        assert!(
            alpha_mesh.triangle_count() + add_mesh.triangle_count() > 0,
            "Active multi-phase VFX must build renderable Vulkan geometry"
        );
    }

    #[test]
    fn property_driven_surface_material_vfx_without_hardcoded_names() {
        let metal = Material::preset("Steel", PhysicalSurfaceType::Metal).physical;
        let water = Material::preset("Lake", PhysicalSurfaceType::Water).physical;
        let wood = Material::preset("Pine", PhysicalSurfaceType::Wood).physical;

        let r_metal =
            resolve_surface_vfx_by_properties(&metal, SurfaceInteractionKind::Impact, 1.2);
        let r_wet = resolve_surface_vfx_by_properties(&water, SurfaceInteractionKind::Water, 1.0);
        let r_burn =
            resolve_surface_vfx_by_properties(&wood, SurfaceInteractionKind::Combustion, 1.5);
        assert_eq!(r_metal.system_name, "NS_Debris_MetalSparks");
        assert_eq!(r_wet.system_name, "NS_Water_Splash");
        assert_eq!(r_burn.system_name, "NS_Fire_WoodBurning");
    }

    #[test]
    fn external_dcc_fga_sparse_vdb_flipbook_and_scrubbing_cache() {
        let grid = SparseVolumeGrid::bake_procedural_fire_plume(2.4, 0.8, 0.2, 0.5, 77);
        assert!(!grid.active_voxels.is_empty());

        let vf = crate::niagara::soa_sim::VectorField3D::procedural_vortex(6, 2.0, 3.0, 1.2);
        let fga_txt = export_fga_vector_field(&vf);
        let parsed = parse_fga_vector_field(&fga_txt).expect(".fga roundtrip must parse cleanly");
        assert_eq!(parsed.dims, vf.dims);
        assert_eq!(parsed.vectors.len(), vf.vectors.len());

        let vdb_bytes = [0x20, 0x42, 0x44, 0x56, 0, 0, 0, 0, 224, 0, 0, 0];
        assert_eq!(
            SparseVolumeGrid::inspect_vdb_magic(&vdb_bytes).unwrap(),
            "OpenVDB"
        );

        let (w, h, pixels) = bake_procedural_fire_flipbook_rgba8(4, 4, 16, 123);
        assert_eq!((w, h, pixels.len()), (64, 64, 64 * 64 * 4));

        let mut cache = VfxSimulationCache::new(1.0 / 30.0, 60);
        let mut buf = SoaParticleBuffer::with_capacity(16);
        let mut rng = FastRng::new(5);
        buf.spawn_burst(10, Vec3::ZERO, Vec3::ONE, Vec3::Y, 2.0, 0.1, &mut rng);
        cache.bake_from_buffer(
            buf,
            &[VfxForceField::Gravity(Vec3::new(0.0, -9.81, 0.0))],
            1.0,
        );
        assert!(!cache.sample_at(0.5).is_empty());
    }

    #[test]
    fn ai_natural_language_authoring_and_gpu_optimizer() {
        let bundle = generate_vfx_from_prompt("fuoco blu alto 3 metri con scintille e vento");
        assert_eq!(bundle.category, VfxPresetCategory::FireCombustion);
        assert!(bundle.system.emitters.len() >= 3);
        assert!(bundle.graph.compile_to_compute_spirv().is_ok());

        let mut heavy = bundle.system.clone();
        let report = optimize_vfx_gpu_cost(&mut heavy, 0.45);
        assert!(
            report.particles_after < report.particles_before,
            "AI GPU optimizer must reduce particle count while compensating sprite area"
        );
        assert!(!report.actions_applied.is_empty());
    }

    #[test]
    fn ribbon_trail_lightning_decal_budget_and_priority_lod() {
        let mut trail = RibbonTrail::new(16, 1.0, 0.05);
        for i in 0..10 {
            trail.push_sample(Vec3::new(i as f32 * 0.2, 1.0, 0.0), 0.3);
        }
        let mesh = trail.build_ribbon_mesh(Vec3::new(1.0, 2.0, 5.0));
        assert_eq!(mesh.triangle_count(), 18);

        let bolt =
            generate_lightning_bolt(Vec3::ZERO, Vec3::new(0.0, 8.0, 0.0), 4, 0.8, 0.25, 1337);
        assert!(bolt.len() >= 16);

        let mut decals = DecalBudgetManager {
            max_decals: 4,
            ..Default::default()
        };
        for i in 0..10 {
            decals.spawn(SurfaceDecal {
                position: Vec3::new(i as f32, 0.0, 0.0),
                normal: Vec3::Y,
                size: 0.5,
                material_tag: "Scorch".into(),
                remaining_life_s: 5.0,
                fade_duration_s: 1.0,
            });
        }
        assert_eq!(decals.decals.len(), 4);

        let mut budget = VfxBudgetManager {
            max_particles: 1000,
            max_emitters: 2,
            max_dynamic_lights: 4,
            ..Default::default()
        };
        assert!(budget
            .admit(ActiveEffectSlot::simple(
                1,
                "Dust",
                VfxPriority::Cosmetic,
                600,
                0
            ))
            .is_some());
        let evicted = budget
            .admit(ActiveEffectSlot::simple(
                2,
                "BossExplosion",
                VfxPriority::GameplayCritical,
                800,
                1,
            ))
            .expect("Critical must evict cosmetic");
        assert_eq!(evicted, vec![1]);

        let lod = VfxLodPolicy::default();
        assert_eq!(
            lod.select(120.0, VfxLodTier::Ultra, VfxPriority::GameplayCritical),
            VfxLodTier::Ultra
        );
        assert_eq!(
            lod.select(50.0, VfxLodTier::Ultra, VfxPriority::Ambient),
            VfxLodTier::Medium
        );
    }

    #[test]
    fn mandato_15_nextgen_vfx_params_curves_shapes_showcases_and_spirv() {
        use crate::niagara::graph::VfxNodeKind;
        use crate::niagara::nextgen_vfx::*;
        use crate::vulkan_renderer::gpu_vfx_pass::compile_gpu_vfx_compute_spirv;

        // 1. Both Stylized Anime VFX shader & Persistent GPU Particle Compute shader compile to valid SPIR-V 1.3!
        let anime_spv =
            compile_stylized_anime_vfx_spirv().expect("Anime VFX WGSL must compile to SPIR-V");
        let gpu_sim_spv =
            compile_gpu_vfx_compute_spirv().expect("GPU VFX Compute WGSL must compile to SPIR-V");
        assert!(anime_spv.len() > 64 && gpu_sim_spv.len() > 64);

        // 2. All 8 Showcases (A-H) build valid procedural 3D meshes, HDR gradients & typed ParamBlocks!
        for kind in ShowcaseVfxKind::ALL {
            let s = build_showcase_vfx(kind);
            assert!(
                !s.primary_mesh.vertices.is_empty(),
                "{:?} must generate 3D mesh",
                kind
            );
            assert!(!s.primary_mesh.indices.is_empty());
            assert!(s.layers.enabled_count() >= 3);
            let hdr = s.gradient.sample_hdr(0.0);
            assert!(
                hdr[0].is_finite() && (hdr[0] > 1.0 || hdr[1] > 1.0 || hdr[2] > 1.0),
                "HDR intensity > 1.0"
            );
        }

        // 3. Compiled ParamSlotId + AudioReactiveSnapshot (zero string lookup on hotpath, NaN guard!)
        let mut s = build_showcase_vfx(ShowcaseVfxKind::GoldenAscension);
        let inten_slot = s.params.resolve_slot("Intensity").unwrap();
        let turb_slot = s.params.resolve_slot("Turbulence").unwrap();
        assert!(!s.params.set(inten_slot, VfxParamValue::Float(f32::NAN)));
        let audio = AudioReactiveSnapshot {
            amplitude: 0.7,
            bass: 0.8,
            mid: 0.4,
            treble: 0.5,
            beat_impulse: 1.0,
        };
        audio.apply_to_params(&mut s.params, inten_slot, turb_slot);
        assert!(s.params.get_float(inten_slot, 0.0) > 2.5);

        // 4. Hermite curve + PingPong wrap + LUT64
        let curve = VfxCurve {
            keys: vec![
                VfxKeyframe {
                    time: 0.0,
                    value: 0.0,
                    in_tangent: 0.0,
                    out_tangent: 2.0,
                    interp: CurveInterp::Hermite,
                },
                VfxKeyframe {
                    time: 1.0,
                    value: 1.0,
                    in_tangent: 0.0,
                    out_tangent: 0.0,
                    interp: CurveInterp::Hermite,
                },
            ],
            wrap: CurveWrapMode::PingPong,
        };
        assert!(curve.sample(0.5) > 0.5);
        assert!((curve.sample(1.5) - curve.sample(0.5)).abs() < 1e-4);
        let lut = curve.bake_lut64();
        assert!(lut[63] > 0.99);

        // 5. Emission shapes deterministic sampling
        let mut rng = FastRng::new(42);
        for shape in [
            EmissionShape::Torus {
                major_radius: 2.0,
                minor_radius: 0.3,
            },
            EmissionShape::Helix {
                radius: 1.0,
                height: 3.0,
                turns: 2.0,
            },
            EmissionShape::Spiral {
                max_radius: 2.0,
                turns: 3.0,
            },
            EmissionShape::Capsule {
                radius: 0.5,
                half_height: 1.0,
            },
        ] {
            let (p, n) = shape.sample(&mut rng);
            assert!(p.is_finite() && n.is_finite());
        }

        // 6. Explicit CPU/GPU Node Compatibility Matrix
        assert!(
            VfxNodeKind::Vortex {
                strength: 5.0,
                pull: 1.0
            }
            .backend_support()
            .gpu
        );
        assert!(
            !VfxNodeKind::TriggerAudio {
                sound_tag: "hit".into(),
                volume: 1.0
            }
            .backend_support()
            .gpu
        );
        assert!(
            VfxNodeKind::TriggerAudio {
                sound_tag: "hit".into(),
                volume: 1.0
            }
            .backend_support()
            .hybrid
        );
    }

    #[test]
    fn mandato_15b_universal_vfx_morphing_splines_skills_and_secure_content_pack() {
        use crate::niagara::procedural_shape::*;
        use crate::niagara::skill_pack::*;
        use crate::niagara::vfx_studio::*;
        use crate::vulkan_renderer::gpu_vfx_pass::{
            compile_gpu_vfx_billboard_spirv, compile_gpu_vfx_compute_spirv,
        };

        // 1. Both Compute (with alive compaction) AND Indirect Billboard Graphics shaders compile to SPIR-V 1.3!
        assert!(compile_gpu_vfx_compute_spirv().unwrap().len() > 64);
        assert!(compile_gpu_vfx_billboard_spirv().unwrap().len() > 64);

        // 2. Deformation Stack + Shape Morphing + Spline Profile Sweep + Dispersion/Reassembly
        let mut sphere = engine_core::mesh::MeshData::sphere(1.0, 12, 16);
        let before_v0 = sphere.vertices[0].position;
        apply_deformation_stack(
            &mut sphere,
            &[
                DeformationOp::Stretch {
                    axis: [0.0, 1.0, 0.0],
                    factor: 2.0,
                    weight: 1.0,
                },
                DeformationOp::Twist {
                    angle_deg_per_unit: 45.0,
                    weight: 1.0,
                },
                DeformationOp::Wave {
                    amplitude: 0.1,
                    frequency: 3.0,
                    speed: 2.0,
                    weight: 1.0,
                },
            ],
            0.5,
        );
        assert_ne!(sphere.vertices[0].position, before_v0);

        let cube = engine_core::mesh::MeshData::cube(1.5);
        let morphed = morph_meshes_parametric(&sphere, &cube, 0.5);
        assert_eq!(morphed.vertices.len(), sphere.vertices.len());

        let spline = CatmullRomSpline3D {
            control_points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 1.5, 2.0],
                [0.0, 2.5, 5.0],
                [-1.0, 1.0, 8.0],
            ],
            closed: false,
        };
        let swept = spline.sweep_profile(
            &CrossSectionProfile::Star {
                outer_r: 0.5,
                inner_r: 0.25,
                points: 5,
            },
            16,
            180.0,
        );
        assert!(swept.vertices.len() > 50 && !swept.indices.is_empty());

        let disp = evaluate_dispersion_reassembly(
            &[Vec3::ZERO, Vec3::X],
            &[Vec3::Y * 3.0, Vec3::Z * 3.0],
            1.0,
            2.0,
        );
        assert!((disp[0] - Vec3::Y * 3.0).length() < 1e-3);

        // 3. Modulator & SafeMathExpr (div-by-zero guarded!)
        let m = ParamModulator {
            target_param: "Intensity".into(),
            kind: ModulatorKind::Sine {
                frequency: 1.0,
                amplitude: 2.0,
                phase: 0.0,
            },
            blend: ModulatorBlend::Add,
        };
        assert!((m.evaluate(5.0, 0.25) - 7.0).abs() < 1e-3);
        let safe_div = SafeMathExpr::Div(
            Box::new(SafeMathExpr::Const(10.0)),
            Box::new(SafeMathExpr::Const(0.0)),
        );
        assert_eq!(safe_div.eval(0.0, 0.0, 0), 0.0);

        // 4. VfxModuleRegistry behavioral search ("allarga" -> radial_expand!)
        let reg = VfxModuleRegistry::with_builtin_modules();
        assert!(reg
            .search("allarga")
            .iter()
            .any(|d| d.id == "mod.shape.radial_expand"));

        // 5. All 8 Showcases + 3 Generic Skill Assets + Secure Content Pack round-trip!
        let pack = build_demo_content_pack();
        assert_eq!(pack.vfx_assets.len(), 8);
        assert_eq!(pack.skill_assets.len(), 3);
        assert!(pack.skill_assets[0].authoritative_duration_s() > 2.0);
        let json_txt = pack.to_json().unwrap();
        let restored = ContentPackArchive::from_json_validated(&json_txt, &reg).unwrap();
        assert_eq!(restored.vfx_assets.len(), 8);

        // 6. Security rejection: path traversal & non-declarative pack MUST fail!
        let mut evil = pack.clone();
        evil.manifest.pack_id = "../escape".into();
        assert!(evil.validate_security(&reg).is_err());
        let mut native_pack = pack;
        native_pack.manifest.declarative_only = false;
        assert!(native_pack.validate_security(&reg).is_err());
    }

    #[test]
    fn tekken_hit_vfx_and_horizontal_speedlines_build_non_degenerate_additive_meshes_and_lights() {
        let mut sys = crate::particles::NiagaraSystem::default();
        for preset in ["NS_Hit_Punch", "NS_Hit_Shockwave", "NS_Anime_EnergyShield"] {
            assert!(
                sys.vfx
                    .spawn_system_at_location(preset, Vec3::ZERO, 1.2, "TestTekken", None)
                    .is_some(),
                "Tekken preset '{preset}' must spawn cleanly"
            );
        }
        sys.update_with_camera(1.0 / 60.0, Vec3::new(0.0, 1.5, 5.0));

        // Ensure horizontal VelocityStreak / SpeedLineWedge quads along cam_right (+X) have non-zero area!
        let cam_pos = Vec3::new(0.0, 1.5, 5.0);
        let cam_right = Vec3::X;
        let cam_up = Vec3::Y;
        let (_alpha_mesh, add_mesh) =
            sys.build_dual_vfx_meshes(cam_pos, cam_right, cam_up);
        assert!(
            !add_mesh.indices.is_empty() && add_mesh.vertices.len() >= 12,
            "Tekken hit bursts must emit additive vertices"
        );
        for tri in add_mesh.indices.chunks_exact(3) {
            let p0 = Vec3::from_array(add_mesh.vertices[tri[0] as usize].position);
            let p1 = Vec3::from_array(add_mesh.vertices[tri[1] as usize].position);
            let p2 = Vec3::from_array(add_mesh.vertices[tri[2] as usize].position);
            let area2 = (p1 - p0).cross(p2 - p0).length();
            assert!(
                area2.is_finite() && area2 > 1e-6,
                "Horizontal Tekken spark/wedge quad collapsed to zero area: {area2}"
            );
        }

        let dyn_lights = sys.vfx.collect_dynamic_lights(0.05);
        assert!(
            !dyn_lights.is_empty(),
            "Tekken impact flashes must emit dynamic point lights"
        );
    }
}
