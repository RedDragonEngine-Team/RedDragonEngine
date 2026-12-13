use engine_animation::player_skin::StrainLimiter;
use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;

fn strip() -> MeshData {
    let vertices = [
        [0., 0., 0.],
        [0.01, 0., 0.],
        [0., 1., 0.],
        [0., 0., 0.],
        [0., 0., 1.],
    ]
    .map(|position| Vertex {
        position,
        normal: [0., 0., 1.],
        uv: [0., 0.],
        color: [1.; 4],
    });
    MeshData::new("split", vertices.to_vec(), vec![0, 1, 2, 3, 2, 4])
}

#[test]
fn stretch_and_compression_are_bounded_and_seams_remain_closed() {
    let mesh = strip();
    let mut limiter = StrainLimiter::new(&mesh);
    for x in [0.001, 0.035, 0.3] {
        let mut pose = mesh.vertices.clone();
        pose[1].position[0] = x;
        let before = pose.clone();
        limiter.apply(&mut pose);
        let length = pose[1].position[0] - pose[0].position[0];
        assert!((length - 0.01).abs() < (x - 0.01).abs());
        assert_eq!(pose[0].position, pose[3].position);
        for (v, w) in pose.iter().zip(before) {
            assert!(
                Vec3::from_array(v.position).distance(Vec3::from_array(w.position)) <= 0.010001
            );
            assert_eq!(v.uv, w.uv);
        }
    }
}

#[test]
fn seek_back_to_rest_has_no_residual_displacement() {
    let mesh = strip();
    let mut limiter = StrainLimiter::new(&mesh);
    let mut bent = mesh.vertices.clone();
    bent[1].position[0] = 0.2;
    limiter.apply(&mut bent);
    let mut rest = mesh.vertices.clone();
    limiter.apply(&mut rest);
    for (a, b) in rest.iter().zip(&mesh.vertices) {
        assert_eq!(a.position, b.position);
    }
}

#[test]
fn thigh_motion_does_not_drag_the_palm_or_remove_forearm_blending() {
    use engine_animation::{
        player_skin::separate_hands_from_legs, skin_vertices_into, Bone, Skeleton,
    };
    use engine_core::mesh::SkinWeight;
    use glam::Mat4;
    let rig = Skeleton {
        name: "test".into(),
        root_transform: Mat4::IDENTITY,
        bones: ["LeftHand", "LeftUpLeg", "LeftForeArm", "Hips"]
            .map(|name| Bone {
                name: format!("mixamorig:{name}"),
                parent: None,
                local_bind_pose: Default::default(),
                inverse_bind_matrix: Mat4::IDENTITY,
            })
            .to_vec(),
    };
    let mut mesh = strip();
    mesh.skin_weights = vec![
        SkinWeight {
            joints: [0, 1, 2, 3],
            weights: [0.6, 0.2, 0.2, 0.]
        };
        5
    ];
    mesh.skin_weights[1].weights = [0.1, 0.7, 0., 0.2];
    mesh.skin_weights[2].weights = [0.1, 0., 0.9, 0.];
    assert_eq!(separate_hands_from_legs(&mut mesh, &rig), 4);
    assert_eq!(separate_hands_from_legs(&mut mesh, &rig), 0);
    assert_eq!(mesh.skin_weights[1].weights[0], 0.);
    assert_eq!(mesh.skin_weights[2].weights, [0.1, 0., 0.9, 0.]);
    for sw in &mesh.skin_weights {
        assert!((sw.weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
    }
    let mut out = mesh.vertices.clone();
    skin_vertices_into(
        &mesh,
        &[
            Mat4::IDENTITY,
            Mat4::from_translation(Vec3::Y),
            Mat4::from_translation(Vec3::X),
            Mat4::IDENTITY,
        ],
        &mut out,
    );
    assert!(Vec3::from_array(out[0].position).abs_diff_eq(Vec3::X * 0.25, 1e-6));
}
