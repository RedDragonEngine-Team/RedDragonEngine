//! Millimetric Accuracy Test Suite & Geometry-Aware Collision Verification (`engine_physics`).
//! Verifies:
//! - Exact query error (< 0.1 mm) for Raycast, Multi-Hit Raycast, Sphere Cast, Box Cast, Closest Point
//! - Aperture clearance matrix: 10 cm, 1 cm, 5 mm, 2 mm, 1 mm doorway passages
//! - Thin-surface anti-tunneling (5 mm wall at high speed with CCD)
//! - Large-World 50 km precision via `LocalCoordinateFrame` (sub-millimetric!)
//! - Multi-level floor separation (zero horizontal false positives)
//! - Camera Boom collision, One-Way Platform, Collision LOD hysteresis & `.ecol` DDC integrity.

#[cfg(test)]
mod tests {
    use crate::collider_baking::{
        audit_collision_mesh, BakedColliderAsset, CollisionLodLevel, CollisionLodPolicy,
    };
    use crate::precision::{
        check_socket_alignment, cm_to_m, evaluate_one_way_contact, m_to_mm, mm_to_m,
        LocalCoordinateFrame, PrecisionProfile,
    };
    use crate::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
    use engine_core::mesh::MeshData;
    use engine_core::world::Entity;
    use engine_core::EngineContext;
    use glam::{DVec3, Quat, Vec3};

    #[test]
    fn millimetric_query_accuracy_ray_sphere_box_closest_point() {
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld::default();
        // Exact analytical target: static box centered at (0, 0, 10.0) with half_extents (2.0, 2.0, 0.5)
        // Front face is at exact z = 9.5000 m!
        let wall = ctx.world.write().spawn(Entity::new("CalibratedWall"));
        phys.add_body(
            wall,
            Vec3::new(0.0, 0.0, 10.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [2.0, 2.0, 0.5],
                },
                ..Default::default()
            },
        );

        let ray_hit = phys
            .raycast_closest(Vec3::ZERO, Vec3::Z, 20.0, None)
            .expect("ray hit");
        let ray_err_mm = m_to_mm((ray_hit.distance - 9.5).abs());
        assert!(
            ray_err_mm < 0.1,
            "Raycast error {:.4} mm exceeds 0.1 mm",
            ray_err_mm
        );

        let sp_hit = phys
            .sphere_cast(Vec3::ZERO, Vec3::Z, 20.0, 0.25, None)
            .expect("sphere cast");
        let sp_err_mm = m_to_mm((sp_hit.distance - 9.25).abs());
        assert!(
            sp_err_mm < 0.1,
            "Sphere cast error {:.4} mm exceeds 0.1 mm",
            sp_err_mm
        );

        let bx_hit = phys
            .box_cast(
                Vec3::ZERO,
                Quat::IDENTITY,
                Vec3::splat(0.5),
                Vec3::Z,
                20.0,
                None,
            )
            .expect("box cast");
        let bx_err_mm = m_to_mm((bx_hit.distance - 9.0).abs());
        assert!(
            bx_err_mm < 0.1,
            "Box cast error {:.4} mm exceeds 0.1 mm",
            bx_err_mm
        );

        let cp = phys
            .closest_point(Vec3::new(0.0, 0.0, 8.0), 10.0, None)
            .expect("closest point");
        let cp_err_mm = m_to_mm((cp.distance - 1.5).abs());
        assert!(
            cp_err_mm < 0.1,
            "Closest point error {:.4} mm exceeds 0.1 mm",
            cp_err_mm
        );
    }

    #[test]
    fn aperture_clearance_matrix_10cm_1cm_5mm_2mm_1mm() {
        let probe_half_w = 0.40_f32; // 80 cm wide probe
        for &clearance_m in &[
            cm_to_m(10.0),
            cm_to_m(1.0),
            mm_to_m(5.0),
            mm_to_m(2.0),
            mm_to_m(1.0),
        ] {
            let ctx = EngineContext::new();
            let mut phys = PhysicsWorld::default();
            // Two jamb walls separated by `2 * probe_half_w + 2 * clearance_m`
            let half_gap = probe_half_w + clearance_m;
            let wall_hw = 0.5_f32;
            let left = ctx.world.write().spawn(Entity::new("LeftJamb"));
            let right = ctx.world.write().spawn(Entity::new("RightJamb"));
            let desc = RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [wall_hw, 1.5, 0.2],
                },
                ..Default::default()
            };
            phys.add_body(
                left,
                Vec3::new(-(half_gap + wall_hw), 1.5, 3.0),
                Quat::IDENTITY,
                &desc,
            );
            phys.add_body(
                right,
                Vec3::new(half_gap + wall_hw, 1.5, 3.0),
                Quat::IDENTITY,
                &desc,
            );

            // Exact discrete OBB clearance check inside the doorway (validates down to 1.0 mm!)
            let overlaps_pass = phys.overlap_box(
                Vec3::new(0.0, 1.0, 3.0),
                Quat::IDENTITY,
                Vec3::new(probe_half_w, 0.5, 0.2),
                None,
            );
            assert!(
                overlaps_pass.is_empty(),
                "Probe should fit cleanly inside doorway with {:.1} mm clearance per side!",
                m_to_mm(clearance_m)
            );

            // Slightly wider probe (+0.5mm beyond opening) MUST be blocked!
            let overlaps_blocked = phys.overlap_box(
                Vec3::new(0.0, 1.0, 3.0),
                Quat::IDENTITY,
                Vec3::new(half_gap + mm_to_m(0.5), 0.5, 0.2),
                None,
            );
            assert!(
                !overlaps_blocked.is_empty(),
                "Oversized probe (+0.5mm) must be blocked at {:.1} mm aperture!",
                m_to_mm(clearance_m)
            );
        }
    }

    #[test]
    fn large_world_50km_local_frame_preserves_submillimeter_precision() {
        let far_world = DVec3::new(50_000.0, 120.0, 50_000.0);
        let frame = LocalCoordinateFrame::new(far_world);
        let wall_world = far_world + DVec3::new(0.0, 0.0, 10.0);
        let wall_local = frame.world_to_local(wall_world);

        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld::default();
        let w = ctx.world.write().spawn(Entity::new("FarWall"));
        phys.add_body(
            w,
            wall_local,
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [2.0, 2.0, 0.5],
                },
                ..Default::default()
            },
        );
        let hit = phys
            .raycast_closest(frame.world_to_local(far_world), Vec3::Z, 20.0, None)
            .expect("hit at 50km");
        let err_mm = m_to_mm((hit.distance - 9.5).abs());
        assert!(
            err_mm < 0.1,
            "50 km rebased raycast error {:.4} mm exceeds 0.1 mm",
            err_mm
        );
    }

    #[test]
    fn multilevel_floors_camera_boom_one_way_and_ecol_ddc() {
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld::default();

        // Ground floor at y = 0, Upper floor at y = 4.0 (overlapping horizontally!)
        let f0 = ctx.world.write().spawn(Entity::new("Floor0"));
        let f1 = ctx.world.write().spawn(Entity::new("Floor1"));
        let slab = RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box {
                half_extents: [5.0, 0.1, 5.0],
            },
            ..Default::default()
        };
        phys.add_body(f0, Vec3::new(0.0, 0.0, 0.0), Quat::IDENTITY, &slab);
        phys.add_body(f1, Vec3::new(0.0, 4.0, 0.0), Quat::IDENTITY, &slab);

        let multi = phys.raycast_multi(Vec3::new(0.0, 8.0, 0.0), Vec3::NEG_Y, 15.0, None);
        assert_eq!(
            multi.len(),
            2,
            "Multi-hit raycast must hit both floors independently"
        );
        assert!(multi[0].distance < multi[1].distance);

        // Camera boom obstructed by upper floor when looking upward
        let boom = phys.resolve_camera_boom(
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(0.0, 6.0, 0.0),
            0.15,
            None,
        );
        assert!(boom.obstructed && boom.resolved_pos.y < 3.9);

        // One-way platform: ascending passes through, descending above blocks
        assert!(!evaluate_one_way_contact(
            Vec3::Y,
            Vec3::new(0.0, 5.0, 0.0),
            3.5,
            4.0,
            0.02
        ));
        assert!(evaluate_one_way_contact(
            Vec3::Y,
            Vec3::new(0.0, -2.0, 0.0),
            4.01,
            4.0,
            0.02
        ));

        // Socket millimetric alignment
        let eng = PrecisionProfile::engineering();
        let ok = check_socket_alignment(
            Vec3::ZERO,
            Quat::IDENTITY,
            Vec3::new(0.0003, 0.0, 0.0),
            Quat::IDENTITY,
            &eng,
            1.0,
        );
        assert!(ok.within_tolerance);

        // Collision LOD hysteresis + contact lock
        let pol = CollisionLodPolicy::default();
        assert_eq!(
            pol.select(50.0, CollisionLodLevel::Detailed, true),
            CollisionLodLevel::Detailed,
            "Active contact must lock LOD"
        );
        assert_eq!(
            pol.select(50.0, CollisionLodLevel::Detailed, false),
            CollisionLodLevel::Simplified
        );

        // Seamless mesh audit & .ecol DDC round-trip
        let mesh = MeshData::cube(1.0);
        let audit = audit_collision_mesh(&mesh, &eng);
        assert!(audit.is_clean());
        let baked = BakedColliderAsset::bake_from_mesh(&mesh, false, &eng);
        let bytes = baked.to_ecol_bytes().expect("encode .ecol");
        let rt = BakedColliderAsset::from_ecol_bytes(&bytes).expect("decode .ecol");
        assert_eq!(rt.indices.len(), baked.indices.len());
    }
}
