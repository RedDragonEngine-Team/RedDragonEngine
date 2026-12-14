//! Dragon Humanoid Rig Standard: capability profiles, optional anatomical channels (WS05),
//! and profile-aware rig validation (WS11).

use crate::retarget::{
    classify_semantic_joint, validate_humanoid_rig_import, HumanoidRigValidationReport,
    SemanticJoint,
};
use crate::skinning::validate_skeleton;
use crate::{AnimationClip, Keyframe, Skeleton};
use engine_core::mesh::MeshData;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Capability-based profiles of the Dragon Humanoid Rig Standard (WS08).
/// Profiles are defined by anatomical capabilities rather than fixed bone counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DragonHumanoidProfile {
    /// Core humanoid chain (hips, spine, neck/head, limbs, hands, feet); fingers/twists/clavicles optional.
    Basic,
    /// Full humanoid with clavicles, articulated 5-finger hands (typically 3 phalanges/digit), and toes.
    Standard,
    /// Standard + dedicated forearm/limb twist bones and advanced IK/socket readiness.
    Advanced,
    /// Advanced + facial joints (jaw/eyes) and/or morph-target facial rig support.
    Cinematic,
}

impl DragonHumanoidProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Basic => "Dragon Humanoid Basic",
            Self::Standard => "Dragon Humanoid Standard",
            Self::Advanced => "Dragon Humanoid Advanced",
            Self::Cinematic => "Dragon Humanoid Cinematic",
        }
    }

    pub fn from_cli_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "basic" => Some(Self::Basic),
            "standard" => Some(Self::Standard),
            "advanced" => Some(Self::Advanced),
            "cinematic" => Some(Self::Cinematic),
            _ => None,
        }
    }
}

/// Semantic channel classification for distinguishing mandatory vs optional rig bones (WS05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BoneChannelClass {
    MandatoryCore,
    OptionalCore,
    FingerPhalanx,
    TwistBone,
    Facial,
    Accessory,
    NonExportableControl,
}

/// Classifies a bone name into its Dragon Humanoid channel category without inventing bones.
pub fn classify_bone_channel_class(bone_name: &str) -> BoneChannelClass {
    let raw = bone_name.rsplit([':', '|']).next().unwrap_or(bone_name);
    let n = raw.to_ascii_lowercase();

    // Blender/DCC control rigs & leaf end markers that should never override deform tracks.
    if n.starts_with("ctrl_")
        || n.starts_with("ik_")
        || n.starts_with("mch-")
        || n.starts_with("org-")
        || n.starts_with("wgt-")
        || n.contains("pole")
        || n.ends_with("_end")
        || n.ends_with("top_end")
        || n.ends_with("_target")
    {
        return BoneChannelClass::NonExportableControl;
    }

    if n.contains("twist") || n.contains("roll") {
        return BoneChannelClass::TwistBone;
    }

    if ["thumb", "index", "middle", "ring", "pinky", "little", "finger"]
        .iter()
        .any(|part| n.contains(part))
    {
        return BoneChannelClass::FingerPhalanx;
    }

    if ["jaw", "eye", "brow", "lid", "lip", "cheek", "mouth", "headfront", "tongue"]
        .iter()
        .any(|part| n.contains(part))
    {
        return BoneChannelClass::Facial;
    }

    if ["weapon", "socket", "prop", "cape", "coat", "hair", "skirt", "bag", "guitar"]
        .iter()
        .any(|part| n.contains(part))
    {
        return BoneChannelClass::Accessory;
    }

    match classify_semantic_joint(bone_name) {
        Some(
            SemanticJoint::Hips
            | SemanticJoint::Spine
            | SemanticJoint::Neck
            | SemanticJoint::Head
            | SemanticJoint::LeftUpperArm
            | SemanticJoint::LeftForearm
            | SemanticJoint::LeftHand
            | SemanticJoint::RightUpperArm
            | SemanticJoint::RightForearm
            | SemanticJoint::RightHand
            | SemanticJoint::LeftThigh
            | SemanticJoint::LeftShin
            | SemanticJoint::LeftFoot
            | SemanticJoint::RightThigh
            | SemanticJoint::RightShin
            | SemanticJoint::RightFoot,
        ) => BoneChannelClass::MandatoryCore,
        Some(
            SemanticJoint::Root
            | SemanticJoint::Chest
            | SemanticJoint::UpperChest
            | SemanticJoint::LeftClavicle
            | SemanticJoint::RightClavicle
            | SemanticJoint::LeftToe
            | SemanticJoint::RightToe,
        ) => BoneChannelClass::OptionalCore,
        Some(SemanticJoint::Jaw | SemanticJoint::LeftEye | SemanticJoint::RightEye) => {
            BoneChannelClass::Facial
        }
        None => BoneChannelClass::Accessory,
    }
}

/// Context-appropriate fallback finger posture when a clip lacks finger tracks on an articulated rig (WS05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NeutralHandPose {
    /// Keep the rig's authored bind transforms untouched.
    BindPose,
    /// Gentle natural curl for Idle / Walk / Run / Dialogue.
    Relaxed,
    /// Closed guard fist for unarmed combat / impact / block clips.
    CombatFist,
    /// Light grip curvature suitable for carrying or instrument readiness.
    InstrumentReady,
}

impl NeutralHandPose {
    pub fn recommended_for_clip_tag(tag: &str) -> Self {
        let tl = tag.to_ascii_lowercase();
        if tl.contains("punch")
            || tl.contains("hook")
            || tl.contains("uppercut")
            || tl.contains("jab")
            || tl.contains("cross")
            || tl.contains("combat")
            || tl.contains("block")
        {
            Self::CombatFist
        } else if tl.contains("guitar") || tl.contains("weapon") || tl.contains("drum") {
            Self::InstrumentReady
        } else {
            Self::Relaxed
        }
    }
}

/// Diagnostic summary of animated vs optional channels on a clip bound to a skeleton (WS05).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClipChannelDiagnostics {
    pub clip_name: String,
    pub total_tracks: usize,
    pub mandatory_core_tracks: usize,
    pub optional_core_tracks: usize,
    pub finger_tracks_present: usize,
    pub rig_finger_bones: usize,
    pub twist_tracks_present: usize,
    pub rig_twist_bones: usize,
    pub facial_tracks_present: usize,
    pub rig_facial_bones: usize,
    pub neutral_finger_fallback_applied: bool,
    pub missing_optional_channels: Vec<String>,
}

/// Inspects a clip against a skeleton and reports present vs missing optional channels (WS05).
pub fn diagnose_clip_channels(skeleton: &Skeleton, clip: &AnimationClip) -> ClipChannelDiagnostics {
    let mut diag = ClipChannelDiagnostics {
        clip_name: clip.name.clone(),
        total_tracks: clip.tracks.len(),
        ..Default::default()
    };

    let mut missing_finger_sample = false;
    let mut missing_twist_sample = false;
    let mut missing_facial_sample = false;

    for (bi, bone) in skeleton.bones.iter().enumerate() {
        let has_track = clip.tracks.get(&bi).is_some_and(|k| !k.is_empty());
        match classify_bone_channel_class(&bone.name) {
            BoneChannelClass::MandatoryCore => {
                if has_track {
                    diag.mandatory_core_tracks += 1;
                }
            }
            BoneChannelClass::OptionalCore => {
                if has_track {
                    diag.optional_core_tracks += 1;
                }
            }
            BoneChannelClass::FingerPhalanx => {
                diag.rig_finger_bones += 1;
                if has_track {
                    diag.finger_tracks_present += 1;
                } else {
                    missing_finger_sample = true;
                }
            }
            BoneChannelClass::TwistBone => {
                diag.rig_twist_bones += 1;
                if has_track {
                    diag.twist_tracks_present += 1;
                } else {
                    missing_twist_sample = true;
                }
            }
            BoneChannelClass::Facial => {
                diag.rig_facial_bones += 1;
                if has_track {
                    diag.facial_tracks_present += 1;
                } else {
                    missing_facial_sample = true;
                }
            }
            BoneChannelClass::Accessory | BoneChannelClass::NonExportableControl => {}
        }
    }

    if missing_finger_sample {
        diag.missing_optional_channels
            .push("FingerPhalanges".into());
    }
    if missing_twist_sample {
        diag.missing_optional_channels.push("TwistBones".into());
    }
    if missing_facial_sample {
        diag.missing_optional_channels.push("Facial".into());
    }
    diag
}

/// Preserves authored finger tracks when present; when a clip lacks finger tracks on an
/// articulated rig, applies a clean context-appropriate neutral hand curl to existing finger bones
/// without inventing joints or altering simplified Basic rigs (WS05).
pub fn apply_optional_finger_fallback(
    skeleton: &Skeleton,
    clip: &mut AnimationClip,
    pose: NeutralHandPose,
) -> ClipChannelDiagnostics {
    let mut diag = diagnose_clip_channels(skeleton, clip);
    if diag.rig_finger_bones == 0 || diag.finger_tracks_present > 0 || pose == NeutralHandPose::BindPose
    {
        return diag;
    }

    let (base_deg, mid_deg, tip_deg, thumb_deg) = match pose {
        NeutralHandPose::BindPose => return diag,
        NeutralHandPose::Relaxed => (13.0_f32, 16.0_f32, 10.0_f32, 8.0_f32),
        NeutralHandPose::CombatFist => (46.0_f32, 54.0_f32, 36.0_f32, 24.0_f32),
        NeutralHandPose::InstrumentReady => (20.0_f32, 26.0_f32, 16.0_f32, 16.0_f32),
    };

    let bind_pose: Vec<_> = skeleton.bones.iter().map(|b| b.local_bind_pose).collect();
    let bind_globals = skeleton.compute_global_bone_matrices(&bind_pose);

    // Derive the inward palm direction per hand from bind-pose geometry so curls bend toward the palm
    // on both Mixamo and non-Mixamo rigs without assuming hardcoded sign conventions.
    let mut hand_palm_inward: HashMap<usize, Vec3> = HashMap::new();
    for (hi, hb) in skeleton.bones.iter().enumerate() {
        if !matches!(
            classify_semantic_joint(&hb.name),
            Some(SemanticJoint::LeftHand | SemanticJoint::RightHand)
        ) {
            continue;
        }
        let side_is_left = classify_semantic_joint(&hb.name) == Some(SemanticJoint::LeftHand);
        let find_finger_pos = |kw: &str| -> Option<Vec3> {
            skeleton.bones.iter().enumerate().find_map(|(bi, b)| {
                let nl = b.name.to_ascii_lowercase();
                let same_side = if side_is_left {
                    nl.contains("left") || nl.ends_with("_l") || nl.ends_with(".l")
                } else {
                    nl.contains("right") || nl.ends_with("_r") || nl.ends_with(".r")
                };
                (same_side && nl.contains(kw) && nl.contains('1'))
                    .then(|| bind_globals[bi].w_axis.truncate())
            })
        };
        let hand_pos = bind_globals[hi].w_axis.truncate();
        let palm_dir = if let (Some(idx_p), Some(pnk_p), Some(mid_p)) = (
            find_finger_pos("index"),
            find_finger_pos("pinky").or_else(|| find_finger_pos("ring")),
            find_finger_pos("middle"),
        ) {
            let along = (mid_p - hand_pos).normalize_or_zero();
            let across = (pnk_p - idx_p).normalize_or_zero();
            let normal = if side_is_left {
                along.cross(across)
            } else {
                across.cross(along)
            };
            let mut n = normal.normalize_or_zero();
            if let Some(thumb_p) = find_finger_pos("thumb") {
                if n.dot(thumb_p - hand_pos) < 0.0 {
                    n = -n;
                }
            } else if n.y > 0.2 {
                n = -n;
            }
            if n.length_squared() > 0.25 {
                n
            } else {
                Vec3::NEG_Y
            }
        } else {
            Vec3::NEG_Y
        };
        hand_palm_inward.insert(hi, palm_dir);
    }

    // Walk ancestor chain up to LeftHand/RightHand for each finger bone.
    let find_owning_hand = |mut bi: usize| -> Option<usize> {
        let mut steps = 0usize;
        while let Some(p) = skeleton.bones.get(bi).and_then(|b| b.parent) {
            if hand_palm_inward.contains_key(&p) {
                return Some(p);
            }
            bi = p;
            steps += 1;
            if steps > 12 {
                break;
            }
        }
        None
    };

    let mut applied = 0usize;
    for (bi, bone) in skeleton.bones.iter().enumerate() {
        if classify_bone_channel_class(&bone.name) != BoneChannelClass::FingerPhalanx {
            continue;
        }
        if clip.tracks.get(&bi).is_some_and(|k| !k.is_empty()) {
            continue;
        }
        let nl = bone.name.to_ascii_lowercase();
        let is_thumb = nl.contains("thumb");
        let angle_deg = if is_thumb {
            if nl.contains('1') {
                thumb_deg * 0.75
            } else if nl.contains('2') {
                thumb_deg
            } else {
                thumb_deg * 0.65
            }
        } else if nl.contains('1') {
            base_deg
        } else if nl.contains('2') {
            mid_deg
        } else {
            tip_deg
        };

        let palm_inward = find_owning_hand(bi)
            .and_then(|hi| hand_palm_inward.get(&hi).copied())
            .unwrap_or(Vec3::NEG_Y);

        let (_, g_rot, _) = bind_globals[bi].to_scale_rotation_translation();
        let child_pos = skeleton
            .bones
            .iter()
            .enumerate()
            .find(|(_, c)| c.parent == Some(bi))
            .map(|(ci, _)| bind_globals[ci].w_axis.truncate())
            .unwrap_or_else(|| {
                bind_globals[bi].w_axis.truncate() + (g_rot * Vec3::Y) * 0.03
            });
        let finger_dir_w = (child_pos - bind_globals[bi].w_axis.truncate()).normalize_or_zero();
        let world_curl_axis = finger_dir_w.cross(palm_inward).normalize_or_zero();
        let local_axis = if world_curl_axis.length_squared() > 0.25 {
            (g_rot.inverse() * world_curl_axis).normalize_or_zero()
        } else {
            Vec3::NEG_X
        };
        let curl_axis = if local_axis.length_squared() > 0.25 {
            local_axis
        } else {
            Vec3::NEG_X
        };
        let mut tf = bone.local_bind_pose;
        tf.rotation = (tf.rotation * Quat::from_axis_angle(curl_axis, angle_deg.to_radians())).normalize();
        clip.tracks.insert(
            bi,
            vec![Keyframe {
                time: 0.0,
                transform: tf,
            }],
        );
        applied += 1;
    }

    if applied > 0 {
        diag.neutral_finger_fallback_applied = true;
        diag.finger_tracks_present += applied;
        diag.missing_optional_channels
            .retain(|c| c != "FingerPhalanges");
    }
    diag
}

/// Applies optional-channel finger fallbacks + wrist/twist locomotion preparation across a rig's
/// clip map and returns a concise diagnostic summary of the detected rig profile and channels.
pub fn prepare_rig_clips_with_optional_channels<'a>(
    skeleton: &Skeleton,
    clips: impl IntoIterator<Item = (&'a String, &'a mut AnimationClip)>,
) -> String {
    let mut finger_authored_clips = 0usize;
    let mut finger_fallback_clips = 0usize;
    let mut twist_unkeyed_clips = 0usize;
    for (tag, clip) in clips {
        let ch_diag = apply_optional_finger_fallback(
            skeleton,
            clip,
            NeutralHandPose::recommended_for_clip_tag(tag),
        );
        if ch_diag.neutral_finger_fallback_applied {
            finger_fallback_clips += 1;
        } else if ch_diag.finger_tracks_present > 0 {
            finger_authored_clips += 1;
        }
        if ch_diag.rig_twist_bones > 0 && ch_diag.twist_tracks_present == 0 {
            twist_unkeyed_clips += 1;
        }
        crate::wrist::prepare_locomotion(skeleton, tag, clip);
    }
    let rig_rep = validate_dragon_humanoid_rig(skeleton, &[], &[], None);
    format!(
        "Rig profile {:?} (bones={}, fingers={}, twists={}, facial={}); optional channels: {} authored fingers, {} neutral-finger fallback, {} procedural twist-follow",
        rig_rep.detected_profile,
        rig_rep.bone_count,
        rig_rep.finger_bone_count,
        rig_rep.twist_bone_count,
        rig_rep.facial_bone_count,
        finger_authored_clips,
        finger_fallback_clips,
        twist_unkeyed_clips,
    )
}

// ============================================================================
// WS11 — PROFILE-AWARE DRAGON HUMANOID RIG VALIDATOR
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigValidationFinding {
    pub severity: ValidationSeverity,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonRigValidationReport {
    pub rig_name: String,
    pub requested_profile: Option<DragonHumanoidProfile>,
    pub detected_profile: DragonHumanoidProfile,
    pub bone_count: usize,
    pub weighted_joint_count: usize,
    pub unused_joints: Vec<String>,
    pub duplicate_joint_names: Vec<String>,
    pub ambiguous_semantic_mappings: Vec<String>,
    pub finger_bone_count: usize,
    pub weighted_finger_bone_count: usize,
    pub twist_bone_count: usize,
    pub weighted_twist_bone_count: usize,
    pub facial_bone_count: usize,
    pub accessory_bone_count: usize,
    pub control_bone_count: usize,
    pub has_clavicles: bool,
    pub has_toes: bool,
    pub has_morph_targets: bool,
    pub max_influences_per_vertex: usize,
    pub max_inverse_bind_origin_error_m: f32,
    pub stature_height_m: Option<f32>,
    pub base_import_report: HumanoidRigValidationReport,
    pub clip_diagnostics: Vec<ClipChannelDiagnostics>,
    pub findings: Vec<RigValidationFinding>,
}

impl DragonRigValidationReport {
    pub fn error_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == ValidationSeverity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == ValidationSeverity::Warning)
            .count()
    }

    pub fn passes_profile(&self) -> bool {
        self.error_count() == 0
    }
}

fn normalized_name_key(name: &str) -> String {
    name.rsplit([':', '|'])
        .next()
        .unwrap_or(name)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Validates a humanoid rig + meshes + optional clips against the Dragon Humanoid Rig Standard (WS11).
/// Never rejects a `Basic` rig merely for lacking finger or twist bones.
pub fn validate_dragon_humanoid_rig(
    skeleton: &Skeleton,
    meshes: &[MeshData],
    clips: &[AnimationClip],
    requested_profile: Option<DragonHumanoidProfile>,
) -> DragonRigValidationReport {
    let mut findings = Vec::new();
    let base_import_report = validate_humanoid_rig_import(skeleton, meshes);

    if let Err(err) = validate_skeleton(skeleton) {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Error,
            code: "INVALID_HIERARCHY".into(),
            message: err.to_string(),
        });
    }

    if !base_import_report.missing_core_bones.is_empty() {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Error,
            code: "MISSING_CORE_BONES".into(),
            message: format!(
                "Missing mandatory core humanoid joints: {:?}",
                base_import_report.missing_core_bones
            ),
        });
    }
    if base_import_report.non_finite_bind_bones > 0 {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Error,
            code: "NON_FINITE_TRANSFORMS".into(),
            message: format!(
                "{} bones have non-finite local bind pose or inverse bind matrix",
                base_import_report.non_finite_bind_bones
            ),
        });
    }
    if base_import_report.inverted_scale_bones > 0 {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Warning,
            code: "NEGATIVE_BONE_SCALE".into(),
            message: format!(
                "{} bones have negative local bind scale",
                base_import_report.inverted_scale_bones
            ),
        });
    }
    if base_import_report.out_of_range_joint_vertices > 0 {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Error,
            code: "JOINT_INDEX_OOB".into(),
            message: format!(
                "{} vertices reference joint index >= {}",
                base_import_report.out_of_range_joint_vertices, skeleton.bones.len()
            ),
        });
    }
    if base_import_report.unnormalized_weight_vertices > 0 {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Error,
            code: "UNNORMALIZED_WEIGHTS".into(),
            message: format!(
                "{} vertices have non-normalized skin weight sums",
                base_import_report.unnormalized_weight_vertices
            ),
        });
    }
    if base_import_report.hand_leg_leakage_vertices > 0 {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Warning,
            code: "HAND_LEG_WEIGHT_LEAKAGE".into(),
            message: format!(
                "{} vertices blend arm/hand weights with thigh/shin weights",
                base_import_report.hand_leg_leakage_vertices
            ),
        });
    }

    // Duplicate normalized names & ambiguous semantic mappings
    let mut name_counts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut semantic_counts: HashMap<SemanticJoint, Vec<String>> = HashMap::new();
    let mut finger_indices = Vec::new();
    let mut twist_indices = Vec::new();
    let mut facial_count = 0usize;
    let mut accessory_count = 0usize;
    let mut control_count = 0usize;
    let mut has_left_toe = false;
    let mut has_right_toe = false;

    for (bi, b) in skeleton.bones.iter().enumerate() {
        name_counts
            .entry(normalized_name_key(&b.name))
            .or_default()
            .push(b.name.clone());
        if let Some(sj) = classify_semantic_joint(&b.name) {
            semantic_counts.entry(sj).or_default().push(b.name.clone());
            if sj == SemanticJoint::LeftToe {
                has_left_toe = true;
            }
            if sj == SemanticJoint::RightToe {
                has_right_toe = true;
            }
        }
        match classify_bone_channel_class(&b.name) {
            BoneChannelClass::FingerPhalanx => finger_indices.push(bi),
            BoneChannelClass::TwistBone => twist_indices.push(bi),
            BoneChannelClass::Facial => facial_count += 1,
            BoneChannelClass::Accessory => accessory_count += 1,
            BoneChannelClass::NonExportableControl => control_count += 1,
            BoneChannelClass::MandatoryCore | BoneChannelClass::OptionalCore => {}
        }
    }

    let duplicate_joint_names: Vec<String> = name_counts
        .into_iter()
        .filter(|(_, names)| names.len() > 1)
        .map(|(k, names)| format!("{k} ({})", names.join(", ")))
        .collect();
    if !duplicate_joint_names.is_empty() {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Error,
            code: "DUPLICATE_JOINTS".into(),
            message: format!(
                "Duplicate normalized joint names: {}",
                duplicate_joint_names.join("; ")
            ),
        });
    }

    let ambiguous_semantic_mappings: Vec<String> = semantic_counts
        .into_iter()
        .filter(|(sj, names)| names.len() > 1 && *sj != SemanticJoint::Spine)
        .map(|(sj, names)| format!("{sj:?} <- [{}]", names.join(", ")))
        .collect();
    if !ambiguous_semantic_mappings.is_empty() {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Warning,
            code: "AMBIGUOUS_SEMANTIC_MAPPING".into(),
            message: format!(
                "Multiple joints map to same semantic role: {}",
                ambiguous_semantic_mappings.join("; ")
            ),
        });
    }

    if control_count > 0 {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Warning,
            code: "NON_EXPORTABLE_CONTROLS_PRESENT".into(),
            message: format!(
                "{control_count} non-deform control/helper bones present in exported skeleton"
            ),
        });
    }

    // Mesh skin influence census & stature
    let mut joint_vert_counts = vec![0usize; skeleton.bones.len()];
    let mut max_influences_per_vertex = 0usize;
    let mut has_morph_targets = false;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for mesh in meshes {
        if !mesh.morph_targets.is_empty() {
            has_morph_targets = true;
        }
        let aabb = mesh.aabb();
        if aabb.min.y.is_finite() && aabb.max.y.is_finite() {
            min_y = min_y.min(aabb.min.y);
            max_y = max_y.max(aabb.max.y);
        }
        let has_sec = mesh.secondary_skin_weights.len() == mesh.vertices.len();
        for (vi, sw) in mesh.skin_weights.iter().enumerate() {
            let mut active = 0usize;
            for (&j, &w) in sw.joints.iter().zip(&sw.weights) {
                if w > 1e-5 {
                    active += 1;
                    if let Some(c) = joint_vert_counts.get_mut(j as usize) {
                        *c += 1;
                    }
                }
            }
            if has_sec {
                let sw2 = &mesh.secondary_skin_weights[vi];
                for (&j, &w) in sw2.joints.iter().zip(&sw2.weights) {
                    if w > 1e-5 {
                        active += 1;
                        if let Some(c) = joint_vert_counts.get_mut(j as usize) {
                            *c += 1;
                        }
                    }
                }
            }
            max_influences_per_vertex = max_influences_per_vertex.max(active);
        }
    }

    let stature_height_m = (min_y.is_finite() && max_y.is_finite()).then_some(max_y - min_y);
    if let Some(h) = stature_height_m {
        if h < 0.5 || h > 3.5 {
            findings.push(RigValidationFinding {
                severity: ValidationSeverity::Warning,
                code: "UNEXPECTED_STATURE_SCALE".into(),
                message: format!(
                    "Bind mesh height is {h:.3} m (expected humanoid range 0.5..3.5 m)"
                ),
            });
        }
    }
    if max_influences_per_vertex > 4 {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Info,
            code: "EXTENDED_VERTEX_INFLUENCES".into(),
            message: format!(
                "Mesh uses up to {max_influences_per_vertex} influences/vertex (>4 uses secondary weight slots)"
            ),
        });
    }

    let weighted_joint_count = joint_vert_counts.iter().filter(|&&c| c > 0).count();
    let unused_joints: Vec<String> = skeleton
        .bones
        .iter()
        .enumerate()
        .filter(|(i, _)| joint_vert_counts[*i] == 0)
        .map(|(_, b)| b.name.clone())
        .collect();
    if !meshes.is_empty() && !unused_joints.is_empty() {
        let non_end_unused: Vec<&str> = skeleton
            .bones
            .iter()
            .enumerate()
            .filter(|(i, b)| {
                joint_vert_counts[*i] == 0
                    && !b.name.to_ascii_lowercase().contains("end")
                    && !(b.parent.is_none()
                        && classify_semantic_joint(&b.name) != Some(SemanticJoint::Hips))
            })
            .map(|(_, b)| b.name.as_str())
            .collect();
        if !non_end_unused.is_empty() {
            findings.push(RigValidationFinding {
                severity: ValidationSeverity::Warning,
                code: "UNUSED_DEFORM_JOINTS".into(),
                message: format!("Joints with 0 skinned vertices: {}", non_end_unused.join(", ")),
            });
        }
    }

    // Bind pose / IBM consistency & anatomical leg/arm axis sanity
    let bind_pose: Vec<_> = skeleton.bones.iter().map(|b| b.local_bind_pose).collect();
    let bind_globals = skeleton.compute_global_bone_matrices(&bind_pose);
    let mut max_ibm_err = 0.0_f32;
    for (bi, (g, b)) in bind_globals.iter().zip(&skeleton.bones).enumerate() {
        if meshes.is_empty() || joint_vert_counts[bi] > 0 {
            let prod = *g * b.inverse_bind_matrix;
            let err = prod.w_axis.truncate().length();
            if err.is_finite() {
                max_ibm_err = max_ibm_err.max(err);
            }
        }
    }
    if !meshes.is_empty() && max_ibm_err > 0.05 {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Warning,
            code: "IBM_BIND_MISMATCH".into(),
            message: format!(
                "Max bind_global * inverse_bind_matrix origin residual is {max_ibm_err:.4} m"
            ),
        });
    }

    // Check anatomical knee pole direction (knees should not invert backward)
    for (side, up, mid, foot) in [
        ("Left", "LeftUpLeg", "LeftLeg", "LeftFoot"),
        ("Right", "RightUpLeg", "RightLeg", "RightFoot"),
    ] {
        if let (Some(u), Some(m), Some(f)) = (
            skeleton.find_socket_bone(up),
            skeleton.find_socket_bone(mid),
            skeleton.find_socket_bone(foot),
        ) {
            let pu = bind_globals[u].w_axis.truncate();
            let pm = bind_globals[m].w_axis.truncate();
            let pf = bind_globals[f].w_axis.truncate();
            let line_mid = pu.lerp(pf, 0.5);
            if pm.z < line_mid.z - 0.03 {
                findings.push(RigValidationFinding {
                    severity: ValidationSeverity::Warning,
                    code: "ANATOMICAL_KNEE_AXIS".into(),
                    message: format!(
                        "{side} knee bind position ({:.3}) sits behind hip-ankle line ({:.3})",
                        pm.z, line_mid.z
                    ),
                });
            }
        }
    }

    let weighted_finger_bone_count = if meshes.is_empty() {
        finger_indices.len()
    } else {
        finger_indices
            .iter()
            .filter(|&&i| joint_vert_counts[i] > 0)
            .count()
    };
    let weighted_twist_bone_count = if meshes.is_empty() {
        twist_indices.len()
    } else {
        twist_indices
            .iter()
            .filter(|&&i| joint_vert_counts[i] > 0)
            .count()
    };
    let has_toes = has_left_toe && has_right_toe;

    // Auto-classify by capability (never by fixed bone count!)
    let has_standard_hands =
        finger_indices.len() >= 20 && weighted_finger_bone_count >= 20;
    let detected_profile = if base_import_report.has_clavicles
        && has_toes
        && has_standard_hands
        && weighted_twist_bone_count >= 2
        && (facial_count >= 2 || has_morph_targets)
    {
        DragonHumanoidProfile::Cinematic
    } else if base_import_report.has_clavicles
        && has_toes
        && has_standard_hands
        && weighted_twist_bone_count >= 2
    {
        DragonHumanoidProfile::Advanced
    } else if base_import_report.has_clavicles && has_toes && has_standard_hands {
        DragonHumanoidProfile::Standard
    } else {
        DragonHumanoidProfile::Basic
    };

    // Enforce profile-specific requirements when a target profile was explicitly requested
    let target_profile = requested_profile.unwrap_or(detected_profile);
    if matches!(
        target_profile,
        DragonHumanoidProfile::Standard
            | DragonHumanoidProfile::Advanced
            | DragonHumanoidProfile::Cinematic
    ) {
        if !base_import_report.has_clavicles {
            findings.push(RigValidationFinding {
                severity: ValidationSeverity::Error,
                code: "MISSING_CLAVICLES".into(),
                message: format!(
                    "{} requires Left/Right clavicle/shoulder joints",
                    target_profile.as_str()
                ),
            });
        }
        if !has_toes {
            findings.push(RigValidationFinding {
                severity: ValidationSeverity::Error,
                code: "MISSING_TOES".into(),
                message: format!(
                    "{} requires Left/Right toe joints",
                    target_profile.as_str()
                ),
            });
        }
        if finger_indices.len() < 20 {
            findings.push(RigValidationFinding {
                severity: ValidationSeverity::Error,
                code: "MISSING_FINGERS".into(),
                message: format!(
                    "{} requires articulated 5-finger hands (found {} finger bones, expected >= 20, 30 recommended)",
                    target_profile.as_str(),
                    finger_indices.len()
                ),
            });
        } else if !meshes.is_empty() && weighted_finger_bone_count < finger_indices.len() {
            findings.push(RigValidationFinding {
                severity: ValidationSeverity::Error,
                code: "UNWEIGHTED_FINGER_PHALANGES".into(),
                message: format!(
                    "{}/{} finger phalanges have 0 skinned vertices",
                    finger_indices.len() - weighted_finger_bone_count,
                    finger_indices.len()
                ),
            });
        }
    }
    if matches!(
        target_profile,
        DragonHumanoidProfile::Advanced | DragonHumanoidProfile::Cinematic
    ) && weighted_twist_bone_count < 2
    {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Error,
            code: "MISSING_TWIST_BONES".into(),
            message: format!(
                "{} requires forearm/limb twist deformation bones (weighted >= 2, found {})",
                target_profile.as_str(),
                weighted_twist_bone_count
            ),
        });
    }
    if target_profile == DragonHumanoidProfile::Cinematic && facial_count == 0 && !has_morph_targets
    {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Error,
            code: "MISSING_FACIAL_CAPABILITY".into(),
            message: "Dragon Humanoid Cinematic requires facial joints or morph targets".into(),
        });
    }

    // Informational diagnostics on optional features for auto/Standard profiles
    if target_profile == DragonHumanoidProfile::Standard && weighted_twist_bone_count == 0 {
        findings.push(RigValidationFinding {
            severity: ValidationSeverity::Info,
            code: "NO_TWIST_BONES".into(),
            message: "No forearm twist bones detected (recommended for Dragon Humanoid Standard)"
                .into(),
        });
    }

    // Clip compatibility diagnostics
    let mut clip_diagnostics = Vec::with_capacity(clips.len());
    let mut seen_clip_names = HashSet::new();
    for clip in clips {
        if !seen_clip_names.insert(clip.name.clone()) {
            findings.push(RigValidationFinding {
                severity: ValidationSeverity::Warning,
                code: "DUPLICATE_CLIP_NAME".into(),
                message: format!("Duplicate embedded clip name '{}'", clip.name),
            });
        }
        if !clip.duration.is_finite() || clip.duration <= 0.0 || clip.tracks.is_empty() {
            findings.push(RigValidationFinding {
                severity: ValidationSeverity::Error,
                code: "INVALID_CLIP".into(),
                message: format!(
                    "Clip '{}' has invalid duration ({}) or zero tracks",
                    clip.name, clip.duration
                ),
            });
        }
        let has_non_finite_kf = clip.tracks.values().flatten().any(|kf| {
            !kf.time.is_finite()
                || !kf.transform.translation.is_finite()
                || !kf.transform.rotation.is_finite()
                || !kf.transform.scale.is_finite()
        });
        if has_non_finite_kf {
            findings.push(RigValidationFinding {
                severity: ValidationSeverity::Error,
                code: "NON_FINITE_KEYFRAMES".into(),
                message: format!("Clip '{}' contains NaN/Inf keyframes", clip.name),
            });
        }
        let diag = diagnose_clip_channels(skeleton, clip);
        if diag.mandatory_core_tracks == 0 {
            findings.push(RigValidationFinding {
                severity: ValidationSeverity::Warning,
                code: "CLIP_INCOMPATIBLE_WITH_SKELETON".into(),
                message: format!(
                    "Clip '{}' maps 0 mandatory core joints on '{}'",
                    clip.name, skeleton.name
                ),
            });
        }
        clip_diagnostics.push(diag);
    }

    DragonRigValidationReport {
        rig_name: skeleton.name.clone(),
        requested_profile,
        detected_profile,
        bone_count: skeleton.bones.len(),
        weighted_joint_count,
        unused_joints,
        duplicate_joint_names,
        ambiguous_semantic_mappings,
        finger_bone_count: finger_indices.len(),
        weighted_finger_bone_count,
        twist_bone_count: twist_indices.len(),
        weighted_twist_bone_count,
        facial_bone_count: facial_count,
        accessory_bone_count: accessory_count,
        control_bone_count: control_count,
        has_clavicles: base_import_report.has_clavicles,
        has_toes,
        has_morph_targets,
        max_influences_per_vertex,
        max_inverse_bind_origin_error_m: max_ibm_err,
        stature_height_m,
        base_import_report,
        clip_diagnostics,
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bone, BoneTransform};
    use engine_core::mesh::{SkinWeight, Vertex};
    use glam::Mat4;

    fn make_bone(name: &str, parent: Option<usize>, pos: Vec3) -> Bone {
        Bone {
            name: name.into(),
            parent,
            local_bind_pose: BoneTransform {
                translation: pos,
                ..Default::default()
            },
            inverse_bind_matrix: Mat4::IDENTITY,
        }
    }

    fn make_basic_humanoid() -> Skeleton {
        Skeleton {
            name: "BasicTest".into(),
            root_transform: Mat4::IDENTITY,
            bones: vec![
                make_bone("Hips", None, Vec3::new(0.0, 1.0, 0.0)),
                make_bone("Spine", Some(0), Vec3::new(0.0, 0.15, 0.0)),
                make_bone("Neck", Some(1), Vec3::new(0.0, 0.30, 0.0)),
                make_bone("Head", Some(2), Vec3::new(0.0, 0.12, 0.0)),
                make_bone("LeftArm", Some(1), Vec3::new(0.2, 0.25, 0.0)),
                make_bone("LeftForeArm", Some(4), Vec3::new(0.25, 0.0, 0.0)),
                make_bone("LeftHand", Some(5), Vec3::new(0.25, 0.0, 0.0)),
                make_bone("RightArm", Some(1), Vec3::new(-0.2, 0.25, 0.0)),
                make_bone("RightForeArm", Some(7), Vec3::new(-0.25, 0.0, 0.0)),
                make_bone("RightHand", Some(8), Vec3::new(-0.25, 0.0, 0.0)),
                make_bone("LeftUpLeg", Some(0), Vec3::new(0.1, -0.05, 0.0)),
                make_bone("LeftLeg", Some(10), Vec3::new(0.0, -0.42, 0.02)),
                make_bone("LeftFoot", Some(11), Vec3::new(0.0, -0.43, -0.02)),
                make_bone("RightUpLeg", Some(0), Vec3::new(-0.1, -0.05, 0.0)),
                make_bone("RightLeg", Some(13), Vec3::new(0.0, -0.42, 0.02)),
                make_bone("RightFoot", Some(14), Vec3::new(0.0, -0.43, -0.02)),
            ],
        }
    }

    fn make_standard_humanoid_with_fingers_and_twist() -> Skeleton {
        let mut s = make_basic_humanoid();
        s.name = "AdvancedTest".into();
        let spine = 1;
        let lf = 5;
        let lh = 6;
        let rf = 8;
        let rh = 9;
        let lfoot = 12;
        let rfoot = 15;
        s.bones.push(make_bone("LeftShoulder", Some(spine), Vec3::new(0.05, 0.22, 0.0)));
        s.bones.push(make_bone("RightShoulder", Some(spine), Vec3::new(-0.05, 0.22, 0.0)));
        s.bones.push(make_bone("LeftToeBase", Some(lfoot), Vec3::new(0.0, -0.06, 0.12)));
        s.bones.push(make_bone("RightToeBase", Some(rfoot), Vec3::new(0.0, -0.06, 0.12)));
        s.bones.push(make_bone("LeftForeArmTwist", Some(lf), Vec3::new(0.16, 0.0, 0.0)));
        s.bones.push(make_bone("RightForeArmTwist", Some(rf), Vec3::new(-0.16, 0.0, 0.0)));
        for (side, hand) in [("LeftHand", lh), ("RightHand", rh)] {
            for finger in ["Thumb", "Index", "Middle", "Ring", "Pinky"] {
                let b1 = s.bones.len();
                s.bones.push(make_bone(
                    &format!("{side}{finger}1"),
                    Some(hand),
                    Vec3::new(0.0, 0.05, 0.01),
                ));
                let b2 = s.bones.len();
                s.bones.push(make_bone(
                    &format!("{side}{finger}2"),
                    Some(b1),
                    Vec3::new(0.0, 0.03, 0.0),
                ));
                s.bones.push(make_bone(
                    &format!("{side}{finger}3"),
                    Some(b2),
                    Vec3::new(0.0, 0.02, 0.0),
                ));
            }
        }
        s
    }

    #[test]
    fn basic_rig_passes_without_fingers_and_rejects_standard_profile() {
        let basic = make_basic_humanoid();
        let rep_basic = validate_dragon_humanoid_rig(
            &basic,
            &[],
            &[],
            Some(DragonHumanoidProfile::Basic),
        );
        assert_eq!(rep_basic.detected_profile, DragonHumanoidProfile::Basic);
        assert!(rep_basic.passes_profile(), "Basic rig should pass Basic profile: {:?}", rep_basic.findings);

        let rep_std = validate_dragon_humanoid_rig(
            &basic,
            &[],
            &[],
            Some(DragonHumanoidProfile::Standard),
        );
        assert!(!rep_std.passes_profile(), "Basic rig must fail explicit Standard profile");
    }

    #[test]
    fn optional_finger_fallback_preserves_authored_and_skips_basic() {
        let basic = make_basic_humanoid();
        let mut basic_clip = AnimationClip {
            name: "Idle".into(),
            duration: 1.0,
            looping: true,
            tracks: HashMap::from([(0, vec![Keyframe { time: 0.0, transform: BoneTransform::default() }])]),
            notifies: Vec::new(),
        };
        let d_basic = apply_optional_finger_fallback(&basic, &mut basic_clip, NeutralHandPose::Relaxed);
        assert!(!d_basic.neutral_finger_fallback_applied);
        assert_eq!(basic_clip.tracks.len(), 1);

        let adv = make_standard_humanoid_with_fingers_and_twist();
        let mut no_finger_clip = basic_clip.clone();
        let d_applied = apply_optional_finger_fallback(&adv, &mut no_finger_clip, NeutralHandPose::CombatFist);
        assert!(d_applied.neutral_finger_fallback_applied);
        assert_eq!(d_applied.finger_tracks_present, 30);

        // If a clip already has finger tracks, preserve them untouched!
        let f_idx = adv.find_bone("LeftHandIndex1").unwrap();
        let authored_q = Quat::from_rotation_x(0.75);
        let mut authored_clip = AnimationClip {
            name: "AuthoredFingers".into(),
            duration: 1.0,
            looping: false,
            tracks: HashMap::from([
                (0, vec![Keyframe { time: 0.0, transform: BoneTransform::default() }]),
                (f_idx, vec![Keyframe { time: 0.0, transform: BoneTransform { rotation: authored_q, ..Default::default() } }]),
            ]),
            notifies: Vec::new(),
        };
        let d_pres = apply_optional_finger_fallback(&adv, &mut authored_clip, NeutralHandPose::Relaxed);
        assert!(!d_pres.neutral_finger_fallback_applied);
        assert!(
            authored_clip.tracks[&f_idx][0].transform.rotation.abs_diff_eq(authored_q, 1e-6),
            "authored finger track must remain untouched"
        );
    }

    #[test]
    fn validator_detects_advanced_profile_and_unweighted_fingers() {
        let adv = make_standard_humanoid_with_fingers_and_twist();
        let rep = validate_dragon_humanoid_rig(&adv, &[], &[], Some(DragonHumanoidProfile::Advanced));
        assert_eq!(rep.detected_profile, DragonHumanoidProfile::Advanced);
        assert!(rep.passes_profile(), "{:?}", rep.findings);

        // Mesh where finger bones have 0 skinned weights must fail Standard+ validation
        let mut mesh = MeshData::new(
            "m",
            vec![
                Vertex { position: [0.0, 0.0, 0.0], normal: [0.0, 1.0, 0.0], uv: [0.0; 2], color: [1.0; 4] },
                Vertex { position: [0.0, 1.8, 0.0], normal: [0.0, 1.0, 0.0], uv: [0.0; 2], color: [1.0; 4] },
            ],
            vec![],
        );
        mesh.skin_weights = vec![
            SkinWeight { joints: [0, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] },
            SkinWeight { joints: [3, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] },
        ];
        let rep_unweighted = validate_dragon_humanoid_rig(&adv, &[mesh], &[], Some(DragonHumanoidProfile::Standard));
        assert!(!rep_unweighted.passes_profile());
        assert!(rep_unweighted.findings.iter().any(|f| f.code == "UNWEIGHTED_FINGER_PHALANGES"));
    }
}
