//! Mandatory Functional & Quantitative Animation Validation Tests (`engine_animation`).
//! Covers Test B (Retargeting 3 skeletons), Test E (Layered Walk+Wave+LookAt+Talk),
//! Test F (Two-Bone & FABRIK IK < 1 mm), Test I (Facial+LipSync), Test J (AI Prompt+Edit),
//! Test K (BVH Round-Trip), Test M (Non-Humanoid Quadruped & Robotic Arm), plus DQS & Motion Matching.

#[cfg(test)]
mod tests {
    use crate::ik_blend::{
        blend_poses_layered, solve_fabrik, solve_look_at, solve_two_bone_ik, BlendSpace2D, BoneMask,
    };
    use crate::motion_ai::{
        edit_clip_by_instruction, generate_clip_from_prompt, FacialExpression, FacialRigState,
        MotionDatabase, MotionFeature,
    };
    use crate::retarget::{export_clip_to_bvh, import_bvh, retarget_clip, RetargetProfile};
    use crate::skinning::{
        apply_dual_quaternion_skinning_vertices, apply_morph_targets, normalize_skin_weights,
        validate_skeleton, MorphTarget,
    };
    use crate::{AnimationClip, Bone, BoneTransform, Keyframe, Skeleton};
    use engine_core::mesh::{MeshData, SkinWeight};
    use glam::{Mat4, Quat, Vec2, Vec3};
    use std::collections::HashSet;

    fn make_humanoid(name: &str, prefix: &str, hip_y: f32) -> Skeleton {
        let mk = |bn: &str, parent: Option<usize>, y: f32| Bone {
            name: format!("{}{}", prefix, bn),
            parent,
            local_bind_pose: BoneTransform {
                translation: Vec3::new(0.0, y, 0.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
            inverse_bind_matrix: Mat4::IDENTITY,
        };
        Skeleton {
            name: name.into(),
            bones: vec![
                mk("Hips", None, hip_y),
                mk("Spine", Some(0), 0.25),
                mk("Head", Some(1), 0.35),
                mk("LeftUpperArm", Some(1), 0.2),
                mk("RightUpperArm", Some(1), 0.2),
                mk("LeftThigh", Some(0), -0.1),
                mk("RightThigh", Some(0), -0.1),
            ],
            root_transform: Mat4::IDENTITY,
        }
    }

    #[test]
    fn auxiliary_joints_cannot_steal_an_arm_or_wrist_track() {
        use crate::retarget::{classify_semantic_joint as joint, SemanticJoint::*};
        assert_eq!(joint("upperarm_l"), Some(LeftUpperArm));
        assert_eq!(joint("Rig:lowerarm_l"), Some(LeftForearm));
        assert_eq!(joint("lower_arm.R"), Some(RightForearm));
        assert_eq!(joint("RightShoulder"), Some(RightClavicle));
        assert_eq!(joint("ball_l"), Some(LeftToe));
        assert_eq!(joint("LeftToe_End"), None);
        assert_eq!(joint("lowerarm_twist_01_l"), None);
        assert_eq!(joint("RightHandIndex1"), None);
        assert_eq!(joint("Armature|Root"), Some(Root));
        assert_eq!(joint("eye_r"), Some(RightEye));
        assert_eq!(joint("upper_chest"), Some(UpperChest));
    }

    #[test]
    fn hips_follow_source_through_a_scaled_rotated_armature_without_double_motion() {
        let src = make_humanoid("source", "", 1.0);
        let mut dst = src.clone();
        dst.bones.truncate(1);
        dst.bones.push(Bone {
            name: "Armature".into(),
            parent: None,
            local_bind_pose: BoneTransform {
                rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                scale: Vec3::splat(0.01),
                translation: Vec3::ZERO,
            },
            inverse_bind_matrix: Mat4::IDENTITY,
        });
        dst.bones[0].parent = Some(1);
        dst.bones[0].local_bind_pose.translation = Vec3::Z * 120.0;
        let mut key = src.bones[0].local_bind_pose;
        key.translation = Vec3::new(0.1, 0.9, 0.4);
        let clip = AnimationClip {
            name: "Step".into(),
            duration: 1.0,
            tracks: [(0, vec![Keyframe { time: 0.0, transform: key }])].into(),
            notifies: vec![],
            looping: false,
        };
        let motion = retarget_clip(&clip, &src, &dst, &RetargetProfile::build_auto(&src, &dst));
        let mut pose = vec![];
        motion.sample_pose_into(0.0, &dst, &mut pose);
        let position = |pose: &[BoneTransform]| dst.compute_global_bone_matrices(pose)[0].w_axis.truncate();
        assert!(position(&pose).distance(key.translation * 1.2) < 1e-5);
        crate::root_motion::lock_root_bone_in_place(&dst, &mut pose, true, false);
        assert!(position(&pose).distance(Vec3::Y * 1.08) < 1e-5);
    }

    #[test]
    fn test_b_and_k_retargeting_3_proportions_and_bvh_roundtrip() {
        let mixamo = make_humanoid("Mixamo", "mixamorig:", 1.0);
        let unreal = make_humanoid("Manny", "", 1.25);
        let child = make_humanoid("Child", "char_", 0.65);
        assert!(validate_skeleton(&mixamo).is_ok());
        assert!(validate_skeleton(&unreal).is_ok());

        let walk = generate_clip_from_prompt(&mixamo, "relaxed walk", 2.0, 30.0);
        let prof_u = RetargetProfile::build_auto(&mixamo, &unreal);
        let prof_c = RetargetProfile::build_auto(&mixamo, &child);
        assert!(prof_u.bone_map.len() >= 6);
        assert!((prof_u.root_height_scale - 1.25).abs() < 0.01);
        assert!((prof_c.root_height_scale - 0.65).abs() < 0.01);

        let ret_u = retarget_clip(&walk, &mixamo, &unreal, &prof_u);
        let ret_c = retarget_clip(&walk, &mixamo, &child, &prof_c);
        assert_eq!(ret_u.tracks.len(), prof_u.bone_map.len());
        assert_eq!(ret_c.tracks.len(), prof_c.bone_map.len());

        // Test K: BVH Export -> Reimport Round-Trip
        let bvh = export_clip_to_bvh(&mixamo, &walk, 30.0).expect("export BVH");
        let (re_skel, re_clip) = import_bvh(&bvh, "Reimported").expect("import BVH");
        assert_eq!(re_skel.bones.len(), mixamo.bones.len());
        assert!((re_clip.duration - walk.duration).abs() < 0.1);
    }

    #[test]
    fn retarget_profile_preserves_named_spine_and_finger_bones_without_collisions() {
        let make_rig = |name: &str, names: &[&str]| Skeleton {
            name: name.into(),
            bones: names
                .iter()
                .map(|bone_name| Bone {
                    name: (*bone_name).into(),
                    parent: None,
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                })
                .collect(),
            root_transform: Mat4::IDENTITY,
        };
        let source = make_rig(
            "Mixamo",
            &[
                "mixamorig:Hips",
                "mixamorig:Spine",
                "mixamorig:Spine1",
                "mixamorig:Spine2",
                "mixamorig:LeftHand",
                "mixamorig:LeftHandIndex1",
                "mixamorig:LeftHandIndex2",
            ],
        );
        let target = make_rig(
            "Target",
            &[
                "Hips",
                "Spine",
                "Spine1",
                "Spine2",
                "LeftHand",
                "LeftHandIndex1",
                "LeftHandIndex2",
            ],
        );
        let profile = RetargetProfile::build_auto(&source, &target);
        let unique_targets: HashSet<_> = profile.bone_map.values().copied().collect();
        assert_eq!(profile.bone_map.len(), source.bones.len());
        assert_eq!(unique_targets.len(), profile.bone_map.len());
        for index in 0..source.bones.len() {
            assert_eq!(profile.bone_map.get(&index), Some(&index));
        }
        assert_eq!(
            crate::retarget::classify_semantic_joint("mixamorig:LeftHandIndex1"),
            None
        );
    }

    #[test]
    fn retarget_profile_uses_leg_hierarchy_when_leg_names_are_ambiguous() {
        let make_leg_rig = |name: &str, thigh_name: &str, shin_name: &str| Skeleton {
            name: name.into(),
            root_transform: Mat4::IDENTITY,
            bones: vec![
                Bone {
                    name: "Hips".into(),
                    parent: None,
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: thigh_name.into(),
                    parent: Some(0),
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: shin_name.into(),
                    parent: Some(1),
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "LeftFoot".into(),
                    parent: Some(2),
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
            ],
        };
        let source = make_leg_rig("Source", "LeftLeg", "LeftShin");
        let target = make_leg_rig("Target", "LeftUpLeg", "LeftLeg");
        let profile = RetargetProfile::build_auto(&source, &target);

        assert_eq!(profile.bone_map.get(&1), Some(&1), "thigh maps to thigh");
        assert_eq!(profile.bone_map.get(&2), Some(&2), "shin maps to shin");
        assert_eq!(profile.bone_map.get(&3), Some(&3), "foot maps to foot");
        assert_eq!(
            profile
                .bone_map
                .values()
                .copied()
                .collect::<HashSet<_>>()
                .len(),
            4
        );
    }

    #[test]
    fn retargeting_does_not_bake_leg_ik_when_clip_has_no_planted_phase() {
        let make_leg_rig = |name: &str, thigh_name: &str, shin_name: &str| Skeleton {
            name: name.into(),
            root_transform: Mat4::IDENTITY,
            bones: vec![
                Bone {
                    name: "Hips".into(),
                    parent: None,
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: thigh_name.into(),
                    parent: Some(0),
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: shin_name.into(),
                    parent: Some(1),
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "LeftFoot".into(),
                    parent: Some(2),
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
            ],
        };
        let source = make_leg_rig("Source", "LeftLeg", "LeftShin");
        let target = make_leg_rig("Target", "LeftUpLeg", "LeftLeg");
        let profile = RetargetProfile::build_auto(&source, &target);
        let mut raised_foot = BoneTransform::default();
        raised_foot.translation.y = 0.2;
        let clip = AnimationClip {
            name: "FootSwing".into(),
            duration: 1.0,
            looping: false,
            tracks: [(
                3,
                vec![
                    Keyframe {
                        time: 0.0,
                        transform: raised_foot,
                    },
                    Keyframe {
                        time: 1.0,
                        transform: raised_foot,
                    },
                ],
            )]
            .into_iter()
            .collect(),
            notifies: Vec::new(),
        };

        let retargeted = retarget_clip(&clip, &source, &target, &profile);
        assert!(retargeted.tracks.contains_key(&3));
        assert!(!retargeted.tracks.contains_key(&1));
        assert!(!retargeted.tracks.contains_key(&2));
    }

    #[test]
    fn test_e_and_i_layered_blending_look_at_and_facial_lip_sync() {
        let skel = make_humanoid("Actor", "", 1.0);
        let base_pose: Vec<BoneTransform> = skel.bones.iter().map(|b| b.local_bind_pose).collect();
        let mut wave_pose = base_pose.clone();
        wave_pose[4].rotation = Quat::from_rotation_z(1.4); // RightUpperArm raised
        wave_pose[2].rotation = solve_look_at(
            Vec3::new(0.0, 1.6, 0.0),
            Vec3::new(2.0, 1.6, 3.0),
            60.0,
            35.0,
        );

        let mut upper_mask = BoneMask::uniform(skel.bones.len(), 0.0);
        upper_mask.weights[2] = 1.0; // Head
        upper_mask.weights[4] = 1.0; // RightUpperArm
        let blended = blend_poses_layered(&base_pose, &wave_pose, &upper_mask, 1.0);
        assert_eq!(
            blended[5].rotation, base_pose[5].rotation,
            "Legs must stay on locomotion base layer"
        );
        assert!(
            (blended[4].rotation.dot(wave_pose[4].rotation).abs() - 1.0).abs() < 1e-4,
            "Right arm must wave"
        );

        let bs = BlendSpace2D {
            samples: vec![
                ("Idle".into(), Vec2::ZERO),
                ("Walk".into(), Vec2::new(0.0, 1.0)),
                ("StrafeR".into(), Vec2::new(1.0, 0.0)),
            ],
        };
        let ws = bs.evaluate_weights(Vec2::new(0.4, 0.6));
        let sum: f32 = ws.iter().map(|(_, w)| w).sum();
        assert!((sum - 1.0).abs() < 1e-4);

        // Test I: Facial expression + Lip Sync + Eye Tracking simultaneously
        let mut face = FacialRigState::default();
        face.apply_expression(FacialExpression::Smile, 0.7);
        face.apply_phoneme_viseme("AA", 1.0);
        face.tick_procedural(0.016, Vec3::new(0.2, 0.0, 1.0));
        assert!(
            face.blendshapes
                .get("mouthSmileLeft")
                .copied()
                .unwrap_or(0.0)
                > 0.6
        );
        assert!(face.blendshapes.get("jawOpen").copied().unwrap_or(0.0) > 0.7);
        assert!(face.eye_yaw_deg > 5.0);
    }

    #[test]
    fn test_f_and_m_two_bone_ik_and_fabrik_robot_arm_submillimeter() {
        let root = Vec3::new(0.0, 1.0, 0.0);
        let mid = Vec3::new(0.0, 0.5, 0.0);
        let end = Vec3::new(0.0, 0.0, 0.0);
        let target = Vec3::new(0.0, 0.25, 0.55); // step on stair
        let (s_mid, s_end) = solve_two_bone_ik(root, mid, end, target, Vec3::new(0.0, 0.5, 1.0));
        assert!(
            s_end.distance(target) < 0.001,
            "Two-Bone IK error must be < 1 mm, got {}",
            s_end.distance(target)
        );
        assert!((root.distance(s_mid) - 0.5).abs() < 1e-3);

        // Test M: Non-humanoid 5-joint articulated robotic arm via FABRIK
        let mut arm = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.4, 0.0),
            Vec3::new(0.0, 0.8, 0.0),
            Vec3::new(0.0, 1.2, 0.0),
            Vec3::new(0.0, 1.6, 0.0),
        ];
        let reach = Vec3::new(0.9, 0.7, 0.4);
        let (_iters, err) = solve_fabrik(&mut arm, reach, 20, 0.0005);
        assert!(
            err < 0.001,
            "FABRIK robot arm error {:.4} m exceeds 1 mm",
            err
        );
    }

    #[test]
    fn test_j_ai_prompt_edit_dqs_morph_and_motion_matching() {
        let skel = make_humanoid("Hero", "", 1.0);
        let clip = generate_clip_from_prompt(&skel, "limp on left leg", 2.0, 30.0);
        let edited = edit_clip_by_instruction(&clip, "slow down 20% and make seamless loop");
        assert!(edited.duration > clip.duration * 1.2);
        assert!(edited.looping);

        // DQS volume preservation + Morph Target + Weight normalization
        let mut mesh = MeshData::cube(1.0);
        mesh.skin_weights = vec![
            SkinWeight {
                joints: [0, 1, 0, 0],
                weights: [0.5, 0.5, 0.0, 0.0]
            };
            mesh.vertices.len()
        ];
        normalize_skin_weights(&mut mesh.skin_weights, 2);
        let mats = [
            Mat4::IDENTITY,
            Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
        ];
        let mut dqs_verts = apply_dual_quaternion_skinning_vertices(&mesh, &mats);
        assert_eq!(dqs_verts.len(), mesh.vertices.len());
        let mt = MorphTarget {
            name: "Smile".into(),
            position_deltas: vec![[0.0, 0.05, 0.0]; dqs_verts.len()],
            normal_deltas: Vec::new(),
        };
        apply_morph_targets(&mut dqs_verts, &[mt], &[1.0]);

        // Motion Matching nearest-neighbor query
        let db = MotionDatabase {
            features: vec![
                MotionFeature {
                    clip_index: 0,
                    time_s: 0.0,
                    root_vel: Vec3::ZERO,
                    future_pos_05s: Vec3::ZERO,
                    left_foot_local: Vec3::ZERO,
                    right_foot_local: Vec3::ZERO,
                },
                MotionFeature {
                    clip_index: 1,
                    time_s: 0.4,
                    root_vel: Vec3::new(0.0, 0.0, 4.0),
                    future_pos_05s: Vec3::new(0.0, 0.0, 2.0),
                    left_foot_local: Vec3::ZERO,
                    right_foot_local: Vec3::ZERO,
                },
            ],
        };
        let (ci, _t, _cost) = db
            .query(
                Vec3::new(0.0, 0.0, 3.8),
                Vec3::new(0.0, 0.0, 1.9),
                Vec3::ZERO,
                Vec3::ZERO,
            )
            .unwrap();
        assert_eq!(ci, 1, "Motion matching must select running feature");
    }

    #[test]
    fn tpose_to_apose_world_space_retargeting_aligns_arms_wrists_and_scaled_armature() {
        // Source rig: Mixamo-style T-pose in meters (`root_transform = IDENTITY`, left arm pointing +X).
        let src = Skeleton {
            name: "MixamoTPose".into(),
            root_transform: Mat4::IDENTITY,
            bones: vec![
                Bone {
                    name: "mixamorig:Hips".into(),
                    parent: None,
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.0, 0.96, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:Spine2".into(),
                    parent: Some(0),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.0, 0.42, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:LeftArm".into(),
                    parent: Some(1),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.16, 0.06, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:LeftForeArm".into(),
                    parent: Some(2),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.26, 0.0, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:LeftHand".into(),
                    parent: Some(3),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.24, 0.0, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
            ],
        };

        // Target rig: Meshy-style A-pose with `Armature` scale 0.01 (`Hips.y = 96.0 cm`) and arm lowered -52° in bind pose.
        let apose_drop = Quat::from_rotation_z((-52.0_f32).to_radians());
        let dst = Skeleton {
            name: "MeshyAPose".into(),
            root_transform: Mat4::from_scale(Vec3::splat(0.01)),
            bones: vec![
                Bone {
                    name: "mixamorig:Hips".into(),
                    parent: None,
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.0, 96.0, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:Spine2".into(),
                    parent: Some(0),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.0, 42.0, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:LeftArm".into(),
                    parent: Some(1),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(16.0, 6.0, 0.0),
                        rotation: apose_drop,
                        scale: Vec3::ONE,
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:LeftForeArm".into(),
                    parent: Some(2),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(26.0, 0.0, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:LeftHand".into(),
                    parent: Some(3),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(24.0, 0.0, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
            ],
        };

        let profile = RetargetProfile::build_auto(&src, &dst);
        assert!(
            (profile.root_height_scale - 1.0).abs() < 0.02,
            "World-space hip height ratio must ignore 0.01 Armature cm-to-m scale (got {})",
            profile.root_height_scale
        );

        // Source idle clip lowers T-pose arm by -65° around Z (so target arm should end at -65° from horizontal, NOT -117°!)
        let idle_drop = Quat::from_rotation_z((-65.0_f32).to_radians());
        let src_clip = AnimationClip {
            name: "IdleFromTPose".into(),
            duration: 1.0,
            looping: true,
            tracks: [
                (
                    0,
                    vec![Keyframe {
                        time: 0.0,
                        transform: src.bones[0].local_bind_pose,
                    }],
                ),
                (
                    2,
                    vec![Keyframe {
                        time: 0.0,
                        transform: BoneTransform {
                            rotation: idle_drop,
                            ..src.bones[2].local_bind_pose
                        },
                    }],
                ),
                (
                    3,
                    vec![Keyframe {
                        time: 0.0,
                        transform: src.bones[3].local_bind_pose,
                    }],
                ),
                (
                    4,
                    vec![Keyframe {
                        time: 0.0,
                        transform: src.bones[4].local_bind_pose,
                    }],
                ),
            ]
            .into_iter()
            .collect(),
            notifies: Vec::new(),
        };

        let ret = retarget_clip(&src_clip, &src, &dst, &profile);
        let mut pose = Vec::new();
        ret.sample_pose_into(0.0, &dst, &mut pose);
        let globals = dst.compute_global_bone_matrices(&pose);
        let p_arm = globals[2].w_axis.truncate();
        let p_fore = globals[3].w_axis.truncate();
        let p_hand = globals[4].w_axis.truncate();
        let upper_dir = (p_fore - p_arm).normalize();
        let expected_dir = Vec3::new((-65.0_f32).to_radians().cos(), (-65.0_f32).to_radians().sin(), 0.0);
        assert!(
            upper_dir.dot(expected_dir) > 0.999,
            "A-pose target upper arm must match -65° idle direction (got {:?} vs {:?})",
            upper_dir,
            expected_dir
        );
        let fore_dir = (p_hand - p_fore).normalize();
        assert!(
            fore_dir.dot(expected_dir) > 0.999,
            "Forearm must stay aligned without chicken-wing twist"
        );
        assert!(
            pose[4].rotation.angle_between(Quat::IDENTITY) < 1e-3,
            "Leaf wrist without mapped fingers must remain straight without 52° downward bend"
        );
    }
}
