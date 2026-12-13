use engine_animation::instrument_grip::InstrumentGrip;
use glam::{Quat, Vec3};

fn profile() -> InstrumentGrip {
    serde_json::from_str(r#"{"mesh":"instrument","right_palm":[0,0.1,0],"left_palm":[0,0.1,0],"neck_start":0.27,"neck_end":0.88,"body_contact":-0.04}"#).unwrap()
}

#[test]
fn scaled_neck_passes_through_both_palms_and_slides_for_wide_poses() {
    let p = profile();
    for axis in [
        Vec3::X,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::new(1., 2., 3.).normalize(),
    ] {
        for gap in [0.12, 0.45, 0.78] {
            let right = Vec3::new(0.1, 1.3, -1.2);
            let left = right + axis * gap;
            let (origin, rot) = p.fit(
                [right, left],
                (Vec3::ZERO, Quat::IDENTITY),
                0.92,
                1.,
                1.,
                false,
            );
            for hand in [right, left] {
                let local = rot.inverse() * (hand - origin) / 0.92;
                assert!(local.x.abs() < 1e-5 && local.z.abs() < 1e-5);
                assert!((-0.041..=0.881).contains(&local.y));
            }
        }
    }
}

#[test]
fn releasing_secondary_hand_preserves_roll_and_holstering_restores_authored_pose() {
    let profile = profile();
    let original = (Vec3::Y, Quat::from_rotation_x(1.));
    let palms = [Vec3::X, Vec3::Z];
    let (pos, rot) = profile.fit(palms, original, 1., 1., 0., false);
    assert!(rot.abs_diff_eq(original.1, 1e-6));
    assert!((pos + rot * Vec3::Y * 0.27).abs_diff_eq(palms[0], 1e-6));
    assert_eq!(profile.fit(palms, original, 1., 0., 1., false), original);
    let (_, rot) = profile.fit([Vec3::X; 2], original, 1., 1., 1., true);
    assert!(rot.is_finite());
}
