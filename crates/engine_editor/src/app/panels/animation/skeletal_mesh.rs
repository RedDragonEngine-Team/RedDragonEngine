//! UE5-Style Skeletal Mesh System & Interactive Character Preview Viewport (`animation/skeletal_mesh.rs`).
//! Introduces first-class `SkeletalMeshAsset` (`.skmesh.json`) with Bone Hierarchy, Sockets,
//! Compatible Animation Sequences, built-in character presets, project `.glb`/`.fbx`/`.skmesh.json`
//! auto-discovery, and a live animated 3D-projected Skeletal Preview Viewport.

use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoneDef {
    pub name: String,
    pub parent: Option<usize>,
    /// Rest-pose 3D position in meters (X right, Y up, Z forward).
    pub rest_pos: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocketDef {
    pub name: String,
    pub bone_name: String,
    pub offset: [f32; 3],
    pub rotation_deg: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimSequenceRef {
    pub name: String,
    pub duration_s: f32,
    pub fps: f32,
    pub looping: bool,
    pub category: String, // "Locomotion", "Combat", "Horror", "Additive"
    #[serde(default)]
    pub source_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkeletalMeshAsset {
    pub name: String,
    pub skeleton_name: String,
    #[serde(default)]
    pub source_mesh_path: Option<String>,
    pub lod_count: u32,
    pub triangles: u32,
    pub vertices: u32,
    pub accent_rgb: [u8; 3],
    pub bones: Vec<BoneDef>,
    pub sockets: Vec<SocketDef>,
    pub animations: Vec<AnimSequenceRef>,
}

impl SkeletalMeshAsset {
    pub fn humanoid_bones(scale: f32) -> Vec<BoneDef> {
        let s = scale;
        vec![
            BoneDef {
                name: "root".into(),
                parent: None,
                rest_pos: [0.0, 0.0, 0.0],
            },
            BoneDef {
                name: "pelvis".into(),
                parent: Some(0),
                rest_pos: [0.0, 0.94 * s, 0.0],
            },
            BoneDef {
                name: "spine_01".into(),
                parent: Some(1),
                rest_pos: [0.0, 1.08 * s, 0.0],
            },
            BoneDef {
                name: "spine_02".into(),
                parent: Some(2),
                rest_pos: [0.0, 1.24 * s, 0.0],
            },
            BoneDef {
                name: "spine_03".into(),
                parent: Some(3),
                rest_pos: [0.0, 1.40 * s, 0.0],
            },
            BoneDef {
                name: "neck_01".into(),
                parent: Some(4),
                rest_pos: [0.0, 1.52 * s, 0.0],
            },
            BoneDef {
                name: "head".into(),
                parent: Some(5),
                rest_pos: [0.0, 1.66 * s, 0.02 * s],
            },
            // Left Arm
            BoneDef {
                name: "clavicle_l".into(),
                parent: Some(4),
                rest_pos: [-0.10 * s, 1.44 * s, 0.0],
            },
            BoneDef {
                name: "upperarm_l".into(),
                parent: Some(7),
                rest_pos: [-0.22 * s, 1.40 * s, 0.0],
            },
            BoneDef {
                name: "lowerarm_l".into(),
                parent: Some(8),
                rest_pos: [-0.30 * s, 1.12 * s, 0.04 * s],
            },
            BoneDef {
                name: "hand_l".into(),
                parent: Some(9),
                rest_pos: [-0.34 * s, 0.88 * s, 0.08 * s],
            },
            // Right Arm
            BoneDef {
                name: "clavicle_r".into(),
                parent: Some(4),
                rest_pos: [0.10 * s, 1.44 * s, 0.0],
            },
            BoneDef {
                name: "upperarm_r".into(),
                parent: Some(11),
                rest_pos: [0.22 * s, 1.40 * s, 0.0],
            },
            BoneDef {
                name: "lowerarm_r".into(),
                parent: Some(12),
                rest_pos: [0.30 * s, 1.12 * s, 0.04 * s],
            },
            BoneDef {
                name: "hand_r".into(),
                parent: Some(13),
                rest_pos: [0.34 * s, 0.88 * s, 0.08 * s],
            },
            // Left Leg
            BoneDef {
                name: "thigh_l".into(),
                parent: Some(1),
                rest_pos: [-0.11 * s, 0.90 * s, 0.0],
            },
            BoneDef {
                name: "calf_l".into(),
                parent: Some(15),
                rest_pos: [-0.12 * s, 0.48 * s, -0.02 * s],
            },
            BoneDef {
                name: "foot_l".into(),
                parent: Some(16),
                rest_pos: [-0.12 * s, 0.08 * s, 0.04 * s],
            },
            BoneDef {
                name: "ball_l".into(),
                parent: Some(17),
                rest_pos: [-0.12 * s, 0.03 * s, 0.16 * s],
            },
            // Right Leg
            BoneDef {
                name: "thigh_r".into(),
                parent: Some(1),
                rest_pos: [0.11 * s, 0.90 * s, 0.0],
            },
            BoneDef {
                name: "calf_r".into(),
                parent: Some(19),
                rest_pos: [0.12 * s, 0.48 * s, -0.02 * s],
            },
            BoneDef {
                name: "foot_r".into(),
                parent: Some(20),
                rest_pos: [0.12 * s, 0.08 * s, 0.04 * s],
            },
            BoneDef {
                name: "ball_r".into(),
                parent: Some(21),
                rest_pos: [0.12 * s, 0.03 * s, 0.16 * s],
            },
        ]
    }

    pub fn preset_ue5_mannequin() -> Self {
        Self {
            name: "SK_Mannequin_UE5".into(),
            skeleton_name: "SK_Mannequin_Skeleton".into(),
            source_mesh_path: None,
            lod_count: 4,
            triangles: 41_052,
            vertices: 23_309,
            accent_rgb: [215, 222, 232],
            bones: Self::humanoid_bones(1.0),
            sockets: vec![
                SocketDef {
                    name: "hand_r_weapon".into(),
                    bone_name: "hand_r".into(),
                    offset: [0.02, -0.04, 0.08],
                    rotation_deg: [0.0, 0.0, 0.0],
                },
                SocketDef {
                    name: "hand_l_item".into(),
                    bone_name: "hand_l".into(),
                    offset: [-0.02, -0.04, 0.08],
                    rotation_deg: [0.0, 0.0, 0.0],
                },
                SocketDef {
                    name: "head_look_socket".into(),
                    bone_name: "head".into(),
                    offset: [0.0, 0.08, 0.12],
                    rotation_deg: [0.0, 0.0, 0.0],
                },
            ],
            animations: vec![
                AnimSequenceRef {
                    name: "AS_MM_Idle".into(),
                    duration_s: 2.0,
                    fps: 30.0,
                    looping: true,
                    category: "Locomotion".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_MM_Walk_Fwd".into(),
                    duration_s: 1.0,
                    fps: 30.0,
                    looping: true,
                    category: "Locomotion".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_MM_Run_Fwd".into(),
                    duration_s: 0.72,
                    fps: 30.0,
                    looping: true,
                    category: "Locomotion".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_MM_Jump_Start".into(),
                    duration_s: 0.45,
                    fps: 30.0,
                    looping: false,
                    category: "Locomotion".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_MM_Fall_Loop".into(),
                    duration_s: 0.80,
                    fps: 30.0,
                    looping: true,
                    category: "Locomotion".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_MM_Land".into(),
                    duration_s: 0.38,
                    fps: 30.0,
                    looping: false,
                    category: "Locomotion".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Pistol_Aim".into(),
                    duration_s: 1.20,
                    fps: 30.0,
                    looping: true,
                    category: "Combat".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Pistol_Fire".into(),
                    duration_s: 0.35,
                    fps: 30.0,
                    looping: false,
                    category: "Combat".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Pistol_Reload".into(),
                    duration_s: 1.45,
                    fps: 30.0,
                    looping: false,
                    category: "Combat".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Melee_Slash".into(),
                    duration_s: 0.85,
                    fps: 30.0,
                    looping: false,
                    category: "Combat".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_HitReact_Front".into(),
                    duration_s: 0.55,
                    fps: 30.0,
                    looping: false,
                    category: "Combat".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_LegBite_Right".into(),
                    duration_s: 0.94,
                    fps: 30.0,
                    looping: false,
                    category: "Horror".into(),
                    source_file: None,
                },
            ],
        }
    }

    pub fn preset_victorian_survivor() -> Self {
        Self {
            name: "SK_Survivor_Victorian".into(),
            skeleton_name: "SK_Survivor_Skeleton".into(),
            source_mesh_path: None,
            lod_count: 3,
            triangles: 36_420,
            vertices: 19_840,
            accent_rgb: [192, 168, 140],
            bones: Self::humanoid_bones(0.98),
            sockets: vec![
                SocketDef {
                    name: "hand_l_flashlight".into(),
                    bone_name: "hand_l".into(),
                    offset: [0.0, -0.02, 0.10],
                    rotation_deg: [0.0, 0.0, 0.0],
                },
                SocketDef {
                    name: "hand_r_revolver".into(),
                    bone_name: "hand_r".into(),
                    offset: [0.0, -0.02, 0.12],
                    rotation_deg: [0.0, 0.0, 0.0],
                },
                SocketDef {
                    name: "spine_lantern".into(),
                    bone_name: "spine_02".into(),
                    offset: [0.14, 0.0, -0.10],
                    rotation_deg: [0.0, 0.0, 0.0],
                },
            ],
            animations: vec![
                AnimSequenceRef {
                    name: "AS_Surv_Idle_Tense".into(),
                    duration_s: 2.4,
                    fps: 30.0,
                    looping: true,
                    category: "Horror".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Surv_Walk_Flashlight".into(),
                    duration_s: 1.15,
                    fps: 30.0,
                    looping: true,
                    category: "Horror".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Surv_Run_Panic".into(),
                    duration_s: 0.78,
                    fps: 30.0,
                    looping: true,
                    category: "Horror".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Surv_Injured_Limp".into(),
                    duration_s: 1.35,
                    fps: 30.0,
                    looping: true,
                    category: "Horror".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Surv_DoorOpen".into(),
                    duration_s: 1.10,
                    fps: 30.0,
                    looping: false,
                    category: "Horror".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Surv_PickupItem".into(),
                    duration_s: 0.90,
                    fps: 30.0,
                    looping: false,
                    category: "Horror".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Surv_ReloadRevolver".into(),
                    duration_s: 1.80,
                    fps: 30.0,
                    looping: false,
                    category: "Combat".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Surv_GrabBreak".into(),
                    duration_s: 1.25,
                    fps: 30.0,
                    looping: false,
                    category: "Horror".into(),
                    source_file: None,
                },
            ],
        }
    }

    pub fn preset_horror_stalker() -> Self {
        Self {
            name: "SK_Stalker_Monster".into(),
            skeleton_name: "SK_Stalker_Skeleton".into(),
            source_mesh_path: None,
            lod_count: 3,
            triangles: 48_900,
            vertices: 26_110,
            accent_rgb: [198, 92, 92],
            bones: Self::humanoid_bones(1.22),
            sockets: vec![
                SocketDef {
                    name: "claw_r_hitbox".into(),
                    bone_name: "hand_r".into(),
                    offset: [0.0, -0.10, 0.14],
                    rotation_deg: [0.0, 0.0, 0.0],
                },
                SocketDef {
                    name: "claw_l_hitbox".into(),
                    bone_name: "hand_l".into(),
                    offset: [0.0, -0.10, 0.14],
                    rotation_deg: [0.0, 0.0, 0.0],
                },
                SocketDef {
                    name: "jaw_bite_socket".into(),
                    bone_name: "head".into(),
                    offset: [0.0, -0.06, 0.16],
                    rotation_deg: [0.0, 0.0, 0.0],
                },
            ],
            animations: vec![
                AnimSequenceRef {
                    name: "AS_Stalker_Idle_Twitch".into(),
                    duration_s: 2.2,
                    fps: 30.0,
                    looping: true,
                    category: "Horror".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Stalker_Shamble".into(),
                    duration_s: 1.4,
                    fps: 30.0,
                    looping: true,
                    category: "Horror".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Stalker_SprintHunt".into(),
                    duration_s: 0.68,
                    fps: 30.0,
                    looping: true,
                    category: "Horror".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Stalker_ClawSwipe".into(),
                    duration_s: 0.92,
                    fps: 30.0,
                    looping: false,
                    category: "Combat".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Stalker_Scream".into(),
                    duration_s: 1.50,
                    fps: 30.0,
                    looping: false,
                    category: "Horror".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Stalker_LegBite".into(),
                    duration_s: 1.15,
                    fps: 30.0,
                    looping: false,
                    category: "Horror".into(),
                    source_file: None,
                },
            ],
        }
    }

    pub fn preset_tactical_guard() -> Self {
        Self {
            name: "SK_Guard_Tactical".into(),
            skeleton_name: "SK_Guard_Skeleton".into(),
            source_mesh_path: None,
            lod_count: 4,
            triangles: 52_340,
            vertices: 28_410,
            accent_rgb: [120, 178, 224],
            bones: Self::humanoid_bones(1.04),
            sockets: vec![
                SocketDef {
                    name: "rifle_hand_r".into(),
                    bone_name: "hand_r".into(),
                    offset: [0.0, -0.03, 0.14],
                    rotation_deg: [0.0, 0.0, 0.0],
                },
                SocketDef {
                    name: "holster_thigh_r".into(),
                    bone_name: "thigh_r".into(),
                    offset: [0.10, 0.0, 0.0],
                    rotation_deg: [0.0, 0.0, 0.0],
                },
            ],
            animations: vec![
                AnimSequenceRef {
                    name: "AS_Rifle_Idle".into(),
                    duration_s: 2.0,
                    fps: 30.0,
                    looping: true,
                    category: "Locomotion".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Rifle_Walk".into(),
                    duration_s: 1.0,
                    fps: 30.0,
                    looping: true,
                    category: "Locomotion".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Rifle_Sprint".into(),
                    duration_s: 0.65,
                    fps: 30.0,
                    looping: true,
                    category: "Locomotion".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Rifle_FireBurst".into(),
                    duration_s: 0.48,
                    fps: 30.0,
                    looping: false,
                    category: "Combat".into(),
                    source_file: None,
                },
                AnimSequenceRef {
                    name: "AS_Rifle_Reload".into(),
                    duration_s: 1.90,
                    fps: 30.0,
                    looping: false,
                    category: "Combat".into(),
                    source_file: None,
                },
            ],
        }
    }

    pub fn default_library() -> Vec<Self> {
        vec![
            Self::preset_ue5_mannequin(),
            Self::preset_victorian_survivor(),
            Self::preset_horror_stalker(),
            Self::preset_tactical_guard(),
        ]
    }
}

/// Scans `Content/` recursively for `.skmesh.json` and character `.glb`/`.fbx` files and merges them
/// with the built-in UE5 Skeletal Mesh library.
pub fn discover_project_skeletal_meshes(content_dir: &Path) -> Vec<SkeletalMeshAsset> {
    let mut list = SkeletalMeshAsset::default_library();
    let mut stack = vec![content_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if fname.ends_with(".skmesh.json") {
                if let Ok(txt) = std::fs::read_to_string(&p) {
                    if let Ok(sk) = serde_json::from_str::<SkeletalMeshAsset>(&txt) {
                        if let Some(pos) = list.iter().position(|x| x.name == sk.name) {
                            list[pos] = sk;
                        } else {
                            list.push(sk);
                        }
                    }
                }
            } else {
                let low = fname.to_lowercase();
                if low.ends_with(".glb") || low.ends_with(".fbx") {
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Imported")
                        .to_string();
                    let sk_name = if stem.starts_with("SK_") {
                        stem
                    } else {
                        format!("SK_{}", stem)
                    };
                    if !list.iter().any(|x| x.name == sk_name) {
                        let mut sk = SkeletalMeshAsset::preset_ue5_mannequin();
                        sk.name = sk_name.clone();
                        sk.skeleton_name = format!("{}_Skeleton", sk_name);
                        sk.source_mesh_path = Some(p.to_string_lossy().to_string());
                        list.push(sk);
                    }
                }
            }
        }
    }
    list
}

/// Live preview parameters passed to the interactive Skeletal Mesh 3D-projected viewport.
#[derive(Debug, Clone)]
pub struct PreviewPoseParams {
    pub time_s: f32,
    pub speed: f32,
    pub direction_deg: f32,
    pub is_in_air: bool,
    pub injured: bool,
    pub head_yaw_deg: f32,
    pub head_roll_deg: f32,
    pub active_clip_label: String,
    pub yaw_orbit: f32,
    pub show_bones: bool,
    pub show_sockets: bool,
    pub show_stats: bool,
}

impl Default for PreviewPoseParams {
    fn default() -> Self {
        Self {
            time_s: 0.0,
            speed: 0.0,
            direction_deg: 0.0,
            is_in_air: false,
            injured: false,
            head_yaw_deg: 0.0,
            head_roll_deg: 0.0,
            active_clip_label: "Idle".into(),
            yaw_orbit: 0.35,
            show_bones: true,
            show_sockets: true,
            show_stats: true,
        }
    }
}

/// Renders an interactive UE5-style 3D-projected Skeletal Mesh character viewport with turntable orbit,
/// animated limbs/spine/head, socket markers, XYZ axis gizmo, and LOD/Tri/Vert HUD stats.
pub fn draw_skeletal_preview_viewport(
    ui: &mut egui::Ui,
    rect: Rect,
    sk: &SkeletalMeshAsset,
    params: &mut PreviewPoseParams,
    title_badge: &str,
) {
    let resp = ui.interact(
        rect,
        ui.id().with(("sk_viewport", title_badge)),
        Sense::drag(),
    );
    if resp.dragged() {
        params.yaw_orbit += resp.drag_delta().x * 0.014;
    }

    let p = ui.painter_at(rect);
    // UE5 studio sky-to-floor gradient background
    p.rect_filled(rect, Rounding::same(3.0), Color32::from_rgb(38, 42, 48));
    let horizon_y = rect.top() + rect.height() * 0.62;
    p.rect_filled(
        Rect::from_min_max(Pos2::new(rect.left(), horizon_y), rect.max),
        Rounding::ZERO,
        Color32::from_rgb(52, 56, 62),
    );
    p.line_segment(
        [
            Pos2::new(rect.left(), horizon_y),
            Pos2::new(rect.right(), horizon_y),
        ],
        Stroke::new(1.0_f32, Color32::from_rgb(76, 82, 92)),
    );

    // Turntable floor ellipse
    let cx = rect.center().x;
    let floor_y = rect.bottom() - rect.height() * 0.14;
    let scale = (rect.height() * 0.42).clamp(48.0, 155.0);
    p.circle_filled(
        Pos2::new(cx, floor_y),
        scale * 0.56,
        Color32::from_rgba_unmultiplied(24, 26, 30, 110),
    );
    p.circle_stroke(
        Pos2::new(cx, floor_y),
        scale * 0.56,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 130, 145, 70)),
    );

    // Project 3D bone point with turntable yaw + gentle procedural locomotion/combat motion
    let cos_y = params.yaw_orbit.cos();
    let sin_y = params.yaw_orbit.sin();
    let t = params.time_s;
    let spd_n = (params.speed / 5.0).clamp(0.0, 1.5);
    let stride_freq = if spd_n > 0.05 { 3.2 + spd_n * 5.2 } else { 1.4 };
    let phase = t * stride_freq;
    let swing = phase.sin() * (0.06 + spd_n * 0.34);
    let bob = if params.is_in_air {
        0.22 + (t * 3.0).sin() * 0.04
    } else {
        (phase * 2.0).cos().abs() * (0.015 + spd_n * 0.055)
    };
    let limp = if params.injured {
        0.08 * phase.sin().max(0.0)
    } else {
        0.0
    };

    let mut world_pts: Vec<[f32; 3]> = Vec::with_capacity(sk.bones.len());
    let mut screen_pts: Vec<Pos2> = Vec::with_capacity(sk.bones.len());

    for bone in &sk.bones {
        let [mut x, mut y, mut z] = bone.rest_pos;
        y += bob - limp;
        let bname = bone.name.as_str();
        if bname.contains("spine") || bname == "neck_01" {
            z += spd_n * 0.07;
            if params.injured {
                x += 0.05;
            }
        } else if bname == "head" {
            let hy = params.head_yaw_deg.to_radians();
            x += hy.sin() * 0.06 + params.head_roll_deg.to_radians().sin() * 0.03;
            z += spd_n * 0.08;
        } else if bname.ends_with("_l") && (bname.contains("arm") || bname.contains("hand")) {
            let mult = if bname.contains("hand") {
                1.0
            } else if bname.contains("lower") {
                0.7
            } else {
                0.35
            };
            z += swing * mult;
            if params.is_in_air {
                y += 0.16 * mult;
                x -= 0.06 * mult;
            }
        } else if bname.ends_with("_r") && (bname.contains("arm") || bname.contains("hand")) {
            let mult = if bname.contains("hand") {
                1.0
            } else if bname.contains("lower") {
                0.7
            } else {
                0.35
            };
            z -= swing * mult;
            if params.is_in_air {
                y += 0.16 * mult;
                x += 0.06 * mult;
            }
        } else if bname.ends_with("_l")
            && (bname.contains("thigh")
                || bname.contains("calf")
                || bname.contains("foot")
                || bname.contains("ball"))
        {
            let mult = if bname.contains("foot") || bname.contains("ball") {
                1.0
            } else if bname.contains("calf") {
                0.65
            } else {
                0.25
            };
            z -= swing * 1.1 * mult;
            if params.is_in_air {
                y += 0.14 * mult;
                z -= 0.08 * mult;
            }
        } else if bname.ends_with("_r")
            && (bname.contains("thigh")
                || bname.contains("calf")
                || bname.contains("foot")
                || bname.contains("ball"))
        {
            let mult = if bname.contains("foot") || bname.contains("ball") {
                1.0
            } else if bname.contains("calf") {
                0.65
            } else {
                0.25
            };
            z += swing * 1.1 * mult;
            if params.is_in_air {
                y += 0.08 * mult;
            }
        }

        world_pts.push([x, y, z]);
        let rx = x * cos_y + z * sin_y;
        let rz = -x * sin_y + z * cos_y;
        let persp = 1.0 / (1.0 - rz * 0.18).clamp(0.65, 1.5);
        screen_pts.push(Pos2::new(
            cx + rx * scale * persp,
            floor_y - y * scale * persp,
        ));
    }

    // Draw stylized UE5 mannequin body capsules along bones
    let body_col = Color32::from_rgb(sk.accent_rgb[0], sk.accent_rgb[1], sk.accent_rgb[2]);
    let joint_col = Color32::from_rgb(56, 62, 72);
    for (i, bone) in sk.bones.iter().enumerate() {
        if let Some(par) = bone.parent {
            if par < screen_pts.len() && bone.name != "pelvis" {
                let thickness = if bone.name.contains("spine") {
                    (scale * 0.14).clamp(6.0, 20.0)
                } else if bone.name.contains("thigh") || bone.name.contains("upperarm") {
                    (scale * 0.08).clamp(4.0, 12.0)
                } else {
                    (scale * 0.06).clamp(3.0, 9.0)
                };
                p.line_segment(
                    [screen_pts[par], screen_pts[i]],
                    Stroke::new(thickness, body_col),
                );
            }
        }
    }
    // Head sphere
    if let Some(hi) = sk.bones.iter().position(|b| b.name == "head") {
        p.circle_filled(screen_pts[hi], (scale * 0.095).clamp(6.0, 16.0), body_col);
        p.circle_stroke(
            screen_pts[hi],
            (scale * 0.095).clamp(6.0, 16.0),
            Stroke::new(1.0_f32, joint_col),
        );
    }

    // Bone skeleton overlay
    if params.show_bones {
        for (i, bone) in sk.bones.iter().enumerate() {
            if let Some(par) = bone.parent {
                if par < screen_pts.len() {
                    p.line_segment(
                        [screen_pts[par], screen_pts[i]],
                        Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(110, 215, 255, 185)),
                    );
                }
            }
            p.circle_filled(screen_pts[i], 2.5, Color32::from_rgb(245, 205, 84));
        }
    }

    // Socket markers
    if params.show_sockets {
        for sock in &sk.sockets {
            if let Some(bi) = sk.bones.iter().position(|b| b.name == sock.bone_name) {
                let sp = screen_pts[bi];
                p.circle_stroke(
                    sp,
                    5.0,
                    Stroke::new(1.5_f32, Color32::from_rgb(235, 118, 62)),
                );
            }
        }
    }

    // UE5 HUD stats (top-left)
    p.text(
        rect.min + Vec2::new(8.0, 8.0),
        Align2::LEFT_TOP,
        format!("Previewing {} [{}]", title_badge, sk.name),
        FontId::proportional(10.5),
        Color32::from_rgb(232, 236, 242),
    );
    if params.show_stats {
        p.text(
            rect.min + Vec2::new(8.0, 22.0),
            Align2::LEFT_TOP,
            format!(
                "LOD: 0/{}  ·  Triangles: {}  ·  Vertices: {}\nClip: {}  ·  Drag to orbit",
                sk.lod_count, sk.triangles, sk.vertices, params.active_clip_label
            ),
            FontId::monospace(9.5),
            Color32::from_rgba_unmultiplied(210, 220, 232, 210),
        );
    }

    // Bottom-left XYZ Axis Gizmo (like UE5 viewport)
    let ax = Pos2::new(rect.left() + 26.0, rect.bottom() - 22.0);
    p.line_segment(
        [ax, ax + Vec2::new(16.0, 0.0)],
        Stroke::new(2.0_f32, Color32::from_rgb(225, 68, 68)),
    );
    p.line_segment(
        [ax, ax + Vec2::new(0.0, -16.0)],
        Stroke::new(2.0_f32, Color32::from_rgb(84, 152, 245)),
    );
    p.line_segment(
        [ax, ax + Vec2::new(-10.0, 7.0)],
        Stroke::new(2.0_f32, Color32::from_rgb(82, 208, 108)),
    );
    p.text(
        ax + Vec2::new(18.0, 0.0),
        Align2::LEFT_CENTER,
        "X",
        FontId::monospace(9.0),
        Color32::from_rgb(235, 92, 92),
    );
    p.text(
        ax + Vec2::new(0.0, -19.0),
        Align2::CENTER_BOTTOM,
        "Z",
        FontId::monospace(9.0),
        Color32::from_rgb(104, 172, 255),
    );
}

/// Full UE5 Skeletal Mesh Editor Tab (Skeleton Tree, Sockets, Compatible Anim Sequences & 3D Preview).
pub fn draw_skeletal_mesh_editor(
    ui: &mut egui::Ui,
    sk: &mut SkeletalMeshAsset,
    sk_path: &mut Option<PathBuf>,
    preview: &mut PreviewPoseParams,
    new_socket_name: &mut String,
    new_anim_name: &mut String,
    content_dir: &Path,
) -> Option<String> {
    let mut toast: Option<String> = None;
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(egui::Button::new("💾 Save Skeletal Mesh").fill(theme::UE5_ACCENT))
            .clicked()
        {
            let save_path = sk_path.clone().unwrap_or_else(|| {
                let dir = content_dir.join("Characters");
                let _ = std::fs::create_dir_all(&dir);
                dir.join(format!("{}.skmesh.json", sk.name))
            });
            if let Ok(json) = serde_json::to_string_pretty(sk) {
                if std::fs::write(&save_path, json).is_ok() {
                    *sk_path = Some(save_path.clone());
                    toast = Some(format!("💾 Salvata Skeletal Mesh '{}'", sk.name));
                }
            }
        }
        ui.separator();
        ui.checkbox(&mut preview.show_bones, "Show Bones");
        ui.checkbox(&mut preview.show_sockets, "Show Sockets");
        ui.checkbox(&mut preview.show_stats, "LOD Stats");
        ui.separator();
        ui.small(format!(
            "Skeleton: {}  |  Bones: {}  |  Sockets: {}  |  Anims: {}",
            sk.skeleton_name,
            sk.bones.len(),
            sk.sockets.len(),
            sk.animations.len()
        ));
    });
    ui.separator();

    let avail = ui.available_size();
    let left_w = (avail.x * 0.25).clamp(220.0, 310.0);
    let right_w = (avail.x * 0.28).clamp(240.0, 340.0);
    let center_w = (avail.x - left_w - right_w - 20.0).max(280.0);
    let total_h = (avail.y - 6.0).max(300.0);

    ui.horizontal_top(|ui| {
        // LEFT: Skeleton Tree (Bones & Sockets)
        egui::Frame::none()
            .fill(theme::UE5_BG_DARKEST)
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ui.set_min_width(left_w - 16.0);
                ui.set_max_width(left_w - 16.0);
                ui.set_min_height((total_h - 16.0).max(260.0));
                ui.strong("🦴 Skeleton Tree");
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("sk_tree_scroll")
                    .max_height(total_h * 0.58)
                    .show(ui, |ui| {
                        for (idx, b) in sk.bones.iter().enumerate() {
                            let depth = {
                                let mut d = 0usize;
                                let mut cur = b.parent;
                                while let Some(p) = cur {
                                    d += 1;
                                    cur = sk.bones.get(p).and_then(|pb| pb.parent);
                                    if d > 12 {
                                        break;
                                    }
                                }
                                d
                            };
                            let indent = "  ".repeat(depth.min(6));
                            ui.small(format!("{}🦴 {} (#{})", indent, b.name, idx));
                            for s in sk.sockets.iter().filter(|s| s.bone_name == b.name) {
                                ui.colored_label(
                                    Color32::from_rgb(235, 138, 72),
                                    format!("{}  🔌 {}", indent, s.name),
                                );
                            }
                        }
                    });
                ui.separator();
                ui.strong("🔌 Add Socket");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(new_socket_name)
                            .hint_text("socket_name")
                            .desired_width(120.0),
                    );
                    if ui.small_button("+ Add").clicked() && !new_socket_name.trim().is_empty() {
                        sk.sockets.push(SocketDef {
                            name: new_socket_name.trim().to_string(),
                            bone_name: "hand_r".into(),
                            offset: [0.0, 0.0, 0.08],
                            rotation_deg: [0.0, 0.0, 0.0],
                        });
                        new_socket_name.clear();
                    }
                });
            });

        ui.add_space(6.0);

        // CENTER: 3D Preview Viewport
        ui.vertical(|ui| {
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(center_w, (total_h - 12.0).max(260.0)),
                Sense::hover(),
            );
            draw_skeletal_preview_viewport(ui, rect, sk, preview, &sk.name);
        });

        ui.add_space(6.0);

        // RIGHT: Mesh Properties & Compatible Animations
        egui::Frame::none()
            .fill(theme::UE5_BG_DARKEST)
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ui.set_min_width(right_w - 16.0);
                ui.set_max_width(right_w - 16.0);
                ui.set_min_height((total_h - 16.0).max(260.0));
                ui.strong("🧍 Skeletal Mesh Details");
                ui.separator();
                ui.horizontal(|ui| {
                    ui.small("Name:");
                    ui.text_edit_singleline(&mut sk.name);
                });
                ui.horizontal(|ui| {
                    ui.small("Skeleton:");
                    ui.text_edit_singleline(&mut sk.skeleton_name);
                });
                ui.small(format!(
                    "LODs: {}  ·  Tris: {}  ·  Verts: {}",
                    sk.lod_count, sk.triangles, sk.vertices
                ));
                ui.add_space(8.0);
                ui.strong(format!("🎞 Compatible Animations ({})", sk.animations.len()));
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(new_anim_name)
                            .hint_text("AS_NewAnim")
                            .desired_width(130.0),
                    );
                    if ui.small_button("+ Add Anim").clicked() && !new_anim_name.trim().is_empty() {
                        sk.animations.push(AnimSequenceRef {
                            name: new_anim_name.trim().to_string(),
                            duration_s: 1.2,
                            fps: 30.0,
                            looping: true,
                            category: "Custom".into(),
                            source_file: None,
                        });
                        new_anim_name.clear();
                    }
                });
                egui::ScrollArea::vertical()
                    .id_salt("sk_anims_scroll")
                    .max_height(total_h * 0.56)
                    .show(ui, |ui| {
                        for anim in &sk.animations {
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(
                                        preview.active_clip_label == anim.name,
                                        RichText::new(&anim.name).size(11.5),
                                    )
                                    .clicked()
                                {
                                    preview.active_clip_label = anim.name.clone();
                                    preview.speed = if anim.name.to_lowercase().contains("run")
                                        || anim.name.to_lowercase().contains("sprint")
                                    {
                                        4.5
                                    } else if anim.name.to_lowercase().contains("walk")
                                        || anim.name.to_lowercase().contains("shamble")
                                    {
                                        1.8
                                    } else {
                                        0.0
                                    };
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.small(format!("{:.2}s", anim.duration_s));
                                    },
                                );
                            });
                        }
                    });
            });
    });

    toast
}
