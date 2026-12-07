//! Comprehensive VFX Engine Quality Gate Tests (`engine_render::niagara`).

#[cfg(test)]
mod tests {
    use crate::niagara::budget::{ActiveEffectSlot, VfxBudgetManager, VfxLodPolicy, VfxLodTier, VfxPriority};
    use crate::niagara::geometry_vfx::{generate_lightning_bolt, DecalBudgetManager, RibbonTrail, SurfaceDecal};
    use crate::niagara::graph::{VfxEdge, VfxGraph, VfxNode, VfxNodeKind, VfxPortType};
    use crate::niagara::soa_sim::{curl_noise_3d, fbm_3d, sample_lut64, CompactGpuParticle, FastRng, FloatCurve, SoaParticleBuffer, VfxForceField};
    use glam::Vec3;

    #[test]
    fn soa_deterministic_seed_forces_and_gpu_packing() {
        let mut a = SoaParticleBuffer::with_capacity(256);
        let mut b = SoaParticleBuffer::with_capacity(256);
        let mut rng_a = FastRng::new(42);
        let mut rng_b = FastRng::new(42);
        a.spawn_burst(128, Vec3::Y, Vec3::splat(0.5), Vec3::new(0.0, 2.0, 0.0), 1.5, 0.2, &mut rng_a);
        b.spawn_burst(128, Vec3::Y, Vec3::splat(0.5), Vec3::new(0.0, 2.0, 0.0), 1.5, 0.2, &mut rng_b);

        let forces = vec![
            VfxForceField::Gravity(Vec3::new(0.0, -9.81, 0.0)),
            VfxForceField::Vortex { center: Vec3::ZERO, axis: Vec3::Y, strength: 4.0, pull: 1.0 },
            VfxForceField::PlaneBounce { plane_y: 0.0, restitution: 0.5, friction: 0.2 },
        ];
        for _ in 0..30 {
            a.step(1.0 / 60.0, &forces);
            b.step(1.0 / 60.0, &forces);
        }
        assert_eq!(a.len(), b.len());
        assert_eq!(a.pos_x, b.pos_x, "Identical seeds must produce bit-exact trajectories");
        assert!(a.pos_y.iter().all(|y| y.is_finite() && *y >= 0.0));

        let mut gpu = Vec::new();
        a.pack_gpu_particles(&mut gpu);
        assert_eq!(gpu.len(), a.len());
        assert_eq!(std::mem::size_of::<CompactGpuParticle>(), 32);
    }

    #[test]
    fn procedural_noise_and_curve_lut64_accuracy() {
        let n = fbm_3d(Vec3::new(1.5, 2.3, -0.7), 7, 4, 2.0, 0.5);
        assert!(n.is_finite() && n.abs() <= 2.0);
        let c = curl_noise_3d(Vec3::new(0.4, 1.2, 3.1), 19);
        assert!(c.is_finite());

        let curve = FloatCurve { keys: vec![(0.0, 0.1), (0.3, 1.0), (1.0, 0.0)] };
        let lut = curve.bake_lut64();
        let mut max_err = 0.0f32;
        for i in 0..=100 {
            let t = i as f32 / 100.0;
            max_err = max_err.max((curve.sample(t) - sample_lut64(&lut, t)).abs());
        }
        assert!(max_err < 0.02, "Curve LUT64 discretization error {} too high", max_err);
    }

    #[test]
    fn vfx_graph_validation_dead_node_elimination_and_real_spirv_codegen() {
        let g = VfxGraph {
            name: "VortexSparksCompute".into(),
            nodes: vec![
                VfxNode { id: 1, label: "Gravity".into(), kind: VfxNodeKind::Gravity { accel: [0.0, -9.81, 0.0] }, output_type: VfxPortType::Vec3 },
                VfxNode { id: 2, label: "Drag".into(), kind: VfxNodeKind::Drag { coefficient: 0.25 }, output_type: VfxPortType::Vec3 },
                VfxNode { id: 3, label: "Vortex".into(), kind: VfxNodeKind::Vortex { strength: 5.0, pull: 1.5 }, output_type: VfxPortType::Vec3 },
                VfxNode { id: 4, label: "Bounce".into(), kind: VfxNodeKind::PlaneBounce { plane_y: 0.0, restitution: 0.6 }, output_type: VfxPortType::Vec3 },
                VfxNode { id: 5, label: "Output".into(), kind: VfxNodeKind::OutputUpdate, output_type: VfxPortType::Vec3 },
                VfxNode { id: 99, label: "DeadUnusedNode".into(), kind: VfxNodeKind::ConstFloat(123.0), output_type: VfxPortType::Float },
            ],
            edges: vec![
                VfxEdge { from_node: 1, to_node: 2, port_type: VfxPortType::Vec3 },
                VfxEdge { from_node: 2, to_node: 3, port_type: VfxPortType::Vec3 },
                VfxEdge { from_node: 3, to_node: 4, port_type: VfxPortType::Vec3 },
                VfxEdge { from_node: 4, to_node: 5, port_type: VfxPortType::Vec3 },
            ],
        };
        let compiled = g.compile_to_compute_spirv().expect("WGSL -> SPIR-V compilation must succeed");
        assert_eq!(compiled.live_node_count, 5);
        assert_eq!(compiled.dead_nodes_eliminated, 1);
        assert!(compiled.spirv_words.len() > 64, "Compiled SPIR-V compute shader must be non-empty");
        assert_eq!(compiled.spirv_words[0], 0x0723_0203, "Valid SPIR-V magic word");

        // Cycle detection gate
        let cyclic = VfxGraph {
            name: "BadCycle".into(),
            nodes: vec![
                VfxNode { id: 1, label: "A".into(), kind: VfxNodeKind::MathAdd, output_type: VfxPortType::Float },
                VfxNode { id: 2, label: "B".into(), kind: VfxNodeKind::MathMul, output_type: VfxPortType::Float },
            ],
            edges: vec![
                VfxEdge { from_node: 1, to_node: 2, port_type: VfxPortType::Float },
                VfxEdge { from_node: 2, to_node: 1, port_type: VfxPortType::Float },
            ],
        };
        assert!(cyclic.validate_and_topo_sort().is_err());
    }

    #[test]
    fn ribbon_trail_lightning_decal_budget_and_priority_lod() {
        let mut trail = RibbonTrail::new(16, 1.0, 0.05);
        for i in 0..10 {
            trail.push_sample(Vec3::new(i as f32 * 0.2, 1.0, 0.0), 0.3);
        }
        let mesh = trail.build_ribbon_mesh(Vec3::new(1.0, 2.0, 5.0));
        assert_eq!(mesh.triangle_count(), 18);

        let bolt = generate_lightning_bolt(Vec3::ZERO, Vec3::new(0.0, 8.0, 0.0), 4, 0.8, 0.25, 1337);
        assert!(bolt.len() >= 16);

        let mut decals = DecalBudgetManager { max_decals: 4, ..Default::default() };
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

        let mut budget = VfxBudgetManager { max_particles: 1000, max_emitters: 2, max_dynamic_lights: 4, slots: Vec::new() };
        assert!(budget.admit(ActiveEffectSlot { id: 1, name: "Dust".into(), priority: VfxPriority::Cosmetic, particle_count: 600, dynamic_lights: 0 }).is_some());
        let evicted = budget.admit(ActiveEffectSlot { id: 2, name: "BossExplosion".into(), priority: VfxPriority::GameplayCritical, particle_count: 800, dynamic_lights: 1 }).expect("Critical must evict cosmetic");
        assert_eq!(evicted, vec![1]);

        let lod = VfxLodPolicy::default();
        assert_eq!(lod.select(120.0, VfxLodTier::Ultra, VfxPriority::GameplayCritical), VfxLodTier::Ultra);
        assert_eq!(lod.select(50.0, VfxLodTier::Ultra, VfxPriority::Ambient), VfxLodTier::Medium);
    }
}
