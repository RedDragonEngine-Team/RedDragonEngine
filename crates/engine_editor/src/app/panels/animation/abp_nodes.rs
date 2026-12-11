//! UE5 Animation Blueprint Graph Data Model & Full Node Catalog (`animation/abp_nodes.rs`).
//! Holds serializable `AnimBlueprintAsset`, `AbpNode`, `AbpLink`, `AbpVariable`,
//! default UE5 AnimGraph & EventGraph presets, and the complete searchable Action Catalog.

use super::skeletal_mesh::SkeletalMeshAsset;
use egui::Color32;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AbpSubGraph {
    AnimGraph,
    EventGraph,
}

impl Default for AbpSubGraph {
    fn default() -> Self {
        Self::AnimGraph
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AbpPinKind {
    Pose,
    Exec,
    Float,
    Bool,
    Vector,
}

impl AbpPinKind {
    pub fn color(self) -> Color32 {
        match self {
            Self::Pose => Color32::from_rgb(235, 238, 245),
            Self::Exec => Color32::from_rgb(245, 118, 48),
            Self::Float => Color32::from_rgb(112, 214, 96),
            Self::Bool => Color32::from_rgb(218, 66, 78),
            Self::Vector => Color32::from_rgb(238, 198, 66),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbpPin {
    pub name: String,
    pub kind: AbpPinKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbpNode {
    pub id: u32,
    pub title: String,
    pub subtitle: String,
    pub category: String,
    pub pos: [f32; 2],
    pub size: [f32; 2],
    pub header_rgb: [u8; 3],
    pub inputs: Vec<AbpPin>,
    pub outputs: Vec<AbpPin>,
    #[serde(default)]
    pub param_text: String,
    #[serde(default)]
    pub param_float: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbpLink {
    pub from_node: u32,
    pub from_pin: usize,
    pub to_node: u32,
    pub to_pin: usize,
    pub kind: AbpPinKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbpVariable {
    pub name: String,
    pub category: String,
    pub kind: String, // "Float", "Bool", "Vector3"
    pub float_val: f32,
    pub bool_val: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimBlueprintAsset {
    pub name: String,
    #[serde(default = "default_sk_name")]
    pub target_skeletal_mesh: String,
    #[serde(default = "default_parent_class")]
    pub parent_class: String,
    #[serde(default)]
    pub active_layer: String,
    #[serde(default = "default_upper_bone")]
    pub upper_body_root_bone: String,
    #[serde(default = "default_true")]
    pub orientation_warping: bool,
    #[serde(default = "default_true")]
    pub stride_warping: bool,
    #[serde(default = "default_true")]
    pub slope_warping: bool,
    #[serde(default)]
    pub breathing: f32,
    #[serde(default = "default_one")]
    pub lean_scale: f32,
    #[serde(default)]
    pub aim_offset_alpha: f32,
    #[serde(default = "default_anim_nodes")]
    pub anim_nodes: Vec<AbpNode>,
    #[serde(default = "default_anim_links")]
    pub anim_links: Vec<AbpLink>,
    #[serde(default = "default_event_nodes")]
    pub event_nodes: Vec<AbpNode>,
    #[serde(default = "default_event_links")]
    pub event_links: Vec<AbpLink>,
    #[serde(default = "default_abp_variables")]
    pub variables: Vec<AbpVariable>,
    #[serde(default = "default_abp_functions")]
    pub functions: Vec<String>,
    #[serde(default = "default_abp_layers")]
    pub anim_layers: Vec<String>,
    #[serde(default = "default_next_id")]
    pub next_node_id: u32,
}

fn default_sk_name() -> String {
    "SK_Mannequin_UE5".into()
}
fn default_parent_class() -> String {
    "AnimInstance".into()
}
fn default_upper_bone() -> String {
    "spine_01".into()
}
fn default_true() -> bool {
    true
}
fn default_one() -> f32 {
    1.0
}
fn default_next_id() -> u32 {
    50
}

pub fn default_abp_variables() -> Vec<AbpVariable> {
    vec![
        AbpVariable {
            name: "Forward Speed".into(),
            category: "Locomotion Data".into(),
            kind: "Float".into(),
            float_val: 0.0,
            bool_val: false,
        },
        AbpVariable {
            name: "Direction".into(),
            category: "Locomotion Data".into(),
            kind: "Float".into(),
            float_val: 0.0,
            bool_val: false,
        },
        AbpVariable {
            name: "IsInAir".into(),
            category: "Locomotion Data".into(),
            kind: "Bool".into(),
            float_val: 0.0,
            bool_val: false,
        },
        AbpVariable {
            name: "Injured".into(),
            category: "Locomotion Data".into(),
            kind: "Bool".into(),
            float_val: 0.0,
            bool_val: false,
        },
        AbpVariable {
            name: "Character Turn Value".into(),
            category: "Rotation Data".into(),
            kind: "Float".into(),
            float_val: 0.0,
            bool_val: false,
        },
        AbpVariable {
            name: "Head Rotation Yaw".into(),
            category: "Rotation Data".into(),
            kind: "Float".into(),
            float_val: 0.0,
            bool_val: false,
        },
        AbpVariable {
            name: "Head Rotation Roll".into(),
            category: "Rotation Data".into(),
            kind: "Float".into(),
            float_val: 0.0,
            bool_val: false,
        },
        AbpVariable {
            name: "IsAiming".into(),
            category: "Default".into(),
            kind: "Bool".into(),
            float_val: 0.0,
            bool_val: false,
        },
    ]
}

pub fn default_abp_functions() -> Vec<String> {
    vec![
        "BlueprintThreadSafeUpdateAnimation".into(),
        "UpdateVelocityData".into(),
        "UpdateLocomotionData".into(),
        "UpdatePlayerInjuredState".into(),
        "UpdateHeadRotation".into(),
    ]
}

pub fn default_abp_layers() -> Vec<String> {
    vec![
        "Default Shared Group".into(),
        "UpperBodySlot".into(),
        "FullBodySlot".into(),
    ]
}

pub fn default_anim_nodes() -> Vec<AbpNode> {
    vec![
        AbpNode {
            id: 1,
            title: "MainStateMachine".into(),
            subtitle: "State Machine".into(),
            category: "StateMachine".into(),
            pos: [40.0, 48.0],
            size: [175.0, 74.0],
            header_rgb: [52, 92, 138],
            inputs: vec![],
            outputs: vec![AbpPin {
                name: "Pose".into(),
                kind: AbpPinKind::Pose,
            }],
            param_text: "Idle / Walk / Run / Jump / Fall".into(),
            param_float: 1.0,
        },
        AbpNode {
            id: 2,
            title: "Slot 'DefaultSlot'".into(),
            subtitle: "Group 'DefaultGroup'".into(),
            category: "Slot".into(),
            pos: [270.0, 48.0],
            size: [175.0, 74.0],
            header_rgb: [48, 108, 128],
            inputs: vec![AbpPin {
                name: "Source".into(),
                kind: AbpPinKind::Pose,
            }],
            outputs: vec![AbpPin {
                name: "Pose".into(),
                kind: AbpPinKind::Pose,
            }],
            param_text: "DefaultSlot".into(),
            param_float: 1.0,
        },
        AbpNode {
            id: 3,
            title: "MainSM".into(),
            subtitle: "Save Cached Pose".into(),
            category: "Cache".into(),
            pos: [500.0, 54.0],
            size: [140.0, 66.0],
            header_rgb: [64, 72, 86],
            inputs: vec![AbpPin {
                name: "Pose".into(),
                kind: AbpPinKind::Pose,
            }],
            outputs: vec![],
            param_text: "MainSM".into(),
            param_float: 1.0,
        },
        AbpNode {
            id: 4,
            title: "Use cached pose 'MainSM'".into(),
            subtitle: "Cached Pose".into(),
            category: "Cache".into(),
            pos: [40.0, 185.0],
            size: [185.0, 62.0],
            header_rgb: [58, 66, 78],
            inputs: vec![],
            outputs: vec![AbpPin {
                name: "Pose".into(),
                kind: AbpPinKind::Pose,
            }],
            param_text: "MainSM".into(),
            param_float: 1.0,
        },
        AbpNode {
            id: 5,
            title: "Use cached pose 'MainSM'".into(),
            subtitle: "Cached Pose".into(),
            category: "Cache".into(),
            pos: [40.0, 290.0],
            size: [185.0, 62.0],
            header_rgb: [58, 66, 78],
            inputs: vec![],
            outputs: vec![AbpPin {
                name: "Pose".into(),
                kind: AbpPinKind::Pose,
            }],
            param_text: "MainSM".into(),
            param_float: 1.0,
        },
        AbpNode {
            id: 6,
            title: "Slot 'UpperBody'".into(),
            subtitle: "Group 'DefaultGroup'".into(),
            category: "Slot".into(),
            pos: [265.0, 290.0],
            size: [165.0, 72.0],
            header_rgb: [48, 108, 128],
            inputs: vec![AbpPin {
                name: "Source".into(),
                kind: AbpPinKind::Pose,
            }],
            outputs: vec![AbpPin {
                name: "Pose".into(),
                kind: AbpPinKind::Pose,
            }],
            param_text: "UpperBodySlot".into(),
            param_float: 1.0,
        },
        AbpNode {
            id: 7,
            title: "Layered blend per bone".into(),
            subtitle: "Branch Filter: spine_01".into(),
            category: "Blend".into(),
            pos: [480.0, 185.0],
            size: [195.0, 104.0],
            header_rgb: [52, 132, 78],
            inputs: vec![
                AbpPin {
                    name: "Base Pose".into(),
                    kind: AbpPinKind::Pose,
                },
                AbpPin {
                    name: "Blend Poses 0".into(),
                    kind: AbpPinKind::Pose,
                },
                AbpPin {
                    name: "Blend Weight 0".into(),
                    kind: AbpPinKind::Float,
                },
            ],
            outputs: vec![AbpPin {
                name: "Pose".into(),
                kind: AbpPinKind::Pose,
            }],
            param_text: "spine_01".into(),
            param_float: 1.0,
        },
        AbpNode {
            id: 8,
            title: "Local To Component".into(),
            subtitle: "Space Conversion".into(),
            category: "Pose".into(),
            pos: [725.0, 195.0],
            size: [165.0, 68.0],
            header_rgb: [72, 86, 118],
            inputs: vec![AbpPin {
                name: "Local".into(),
                kind: AbpPinKind::Pose,
            }],
            outputs: vec![AbpPin {
                name: "Component".into(),
                kind: AbpPinKind::Pose,
            }],
            param_text: "ComponentSpace".into(),
            param_float: 1.0,
        },
        AbpNode {
            id: 9,
            title: "Output Pose".into(),
            subtitle: "AnimGraph Final Result".into(),
            category: "Output".into(),
            pos: [935.0, 195.0],
            size: [155.0, 68.0],
            header_rgb: [152, 54, 54],
            inputs: vec![AbpPin {
                name: "Result".into(),
                kind: AbpPinKind::Pose,
            }],
            outputs: vec![],
            param_text: "FinalPose".into(),
            param_float: 1.0,
        },
    ]
}

pub fn default_anim_links() -> Vec<AbpLink> {
    vec![
        AbpLink {
            from_node: 1,
            from_pin: 0,
            to_node: 2,
            to_pin: 0,
            kind: AbpPinKind::Pose,
        },
        AbpLink {
            from_node: 2,
            from_pin: 0,
            to_node: 3,
            to_pin: 0,
            kind: AbpPinKind::Pose,
        },
        AbpLink {
            from_node: 4,
            from_pin: 0,
            to_node: 7,
            to_pin: 0,
            kind: AbpPinKind::Pose,
        },
        AbpLink {
            from_node: 5,
            from_pin: 0,
            to_node: 6,
            to_pin: 0,
            kind: AbpPinKind::Pose,
        },
        AbpLink {
            from_node: 6,
            from_pin: 0,
            to_node: 7,
            to_pin: 1,
            kind: AbpPinKind::Pose,
        },
        AbpLink {
            from_node: 7,
            from_pin: 0,
            to_node: 8,
            to_pin: 0,
            kind: AbpPinKind::Pose,
        },
        AbpLink {
            from_node: 8,
            from_pin: 0,
            to_node: 9,
            to_pin: 0,
            kind: AbpPinKind::Pose,
        },
    ]
}

pub fn default_event_nodes() -> Vec<AbpNode> {
    vec![
        AbpNode {
            id: 20,
            title: "Event BlueprintUpdateAnimation".into(),
            subtitle: "Tick Event".into(),
            category: "Event".into(),
            pos: [40.0, 75.0],
            size: [215.0, 78.0],
            header_rgb: [158, 42, 42],
            inputs: vec![],
            outputs: vec![
                AbpPin {
                    name: "Exec".into(),
                    kind: AbpPinKind::Exec,
                },
                AbpPin {
                    name: "DeltaTimeX".into(),
                    kind: AbpPinKind::Float,
                },
            ],
            param_text: "OnTick".into(),
            param_float: 0.016,
        },
        AbpNode {
            id: 21,
            title: "Update Player Injured State".into(),
            subtitle: "Target is Self".into(),
            category: "Function".into(),
            pos: [305.0, 70.0],
            size: [195.0, 78.0],
            header_rgb: [46, 102, 152],
            inputs: vec![AbpPin {
                name: "Exec".into(),
                kind: AbpPinKind::Exec,
            }],
            outputs: vec![AbpPin {
                name: "Exec".into(),
                kind: AbpPinKind::Exec,
            }],
            param_text: "UpdatePlayerInjuredState".into(),
            param_float: 0.0,
        },
        AbpNode {
            id: 22,
            title: "SET Forward Speed".into(),
            subtitle: "Locomotion Data".into(),
            category: "Var".into(),
            pos: [555.0, 70.0],
            size: [175.0, 82.0],
            header_rgb: [46, 128, 72],
            inputs: vec![
                AbpPin {
                    name: "Exec".into(),
                    kind: AbpPinKind::Exec,
                },
                AbpPin {
                    name: "Value".into(),
                    kind: AbpPinKind::Float,
                },
            ],
            outputs: vec![AbpPin {
                name: "Exec".into(),
                kind: AbpPinKind::Exec,
            }],
            param_text: "Forward Speed".into(),
            param_float: 0.0,
        },
        AbpNode {
            id: 23,
            title: "Update Head Rotation".into(),
            subtitle: "Target is Self".into(),
            category: "Function".into(),
            pos: [785.0, 70.0],
            size: [185.0, 78.0],
            header_rgb: [46, 102, 152],
            inputs: vec![AbpPin {
                name: "Exec".into(),
                kind: AbpPinKind::Exec,
            }],
            outputs: vec![AbpPin {
                name: "Exec".into(),
                kind: AbpPinKind::Exec,
            }],
            param_text: "UpdateHeadRotation".into(),
            param_float: 0.0,
        },
        AbpNode {
            id: 24,
            title: "Get Pawn Velocity".into(),
            subtitle: "Character Movement".into(),
            category: "Function".into(),
            pos: [305.0, 195.0],
            size: [185.0, 68.0],
            header_rgb: [52, 118, 92],
            inputs: vec![],
            outputs: vec![AbpPin {
                name: "Speed".into(),
                kind: AbpPinKind::Float,
            }],
            param_text: "Velocity2D".into(),
            param_float: 0.0,
        },
    ]
}

pub fn default_event_links() -> Vec<AbpLink> {
    vec![
        AbpLink {
            from_node: 20,
            from_pin: 0,
            to_node: 21,
            to_pin: 0,
            kind: AbpPinKind::Exec,
        },
        AbpLink {
            from_node: 21,
            from_pin: 0,
            to_node: 22,
            to_pin: 0,
            kind: AbpPinKind::Exec,
        },
        AbpLink {
            from_node: 24,
            from_pin: 0,
            to_node: 22,
            to_pin: 1,
            kind: AbpPinKind::Float,
        },
        AbpLink {
            from_node: 22,
            from_pin: 0,
            to_node: 23,
            to_pin: 0,
            kind: AbpPinKind::Exec,
        },
    ]
}

impl Default for AnimBlueprintAsset {
    fn default() -> Self {
        Self {
            name: "ABP_Base".into(),
            target_skeletal_mesh: default_sk_name(),
            parent_class: default_parent_class(),
            active_layer: "ALI_Unarmed".into(),
            upper_body_root_bone: default_upper_bone(),
            orientation_warping: true,
            stride_warping: true,
            slope_warping: true,
            breathing: 0.25,
            lean_scale: 1.0,
            aim_offset_alpha: 0.0,
            anim_nodes: default_anim_nodes(),
            anim_links: default_anim_links(),
            event_nodes: default_event_nodes(),
            event_links: default_event_links(),
            variables: default_abp_variables(),
            functions: default_abp_functions(),
            anim_layers: default_abp_layers(),
            next_node_id: 50,
        }
    }
}

/// Entry in the searchable UE5 Right-Click Context Menu ("All Actions for this Blueprint").
pub struct ActionMenuEntry {
    pub category: String,
    pub label: String,
    pub preset_key: String,
    pub accent: Color32,
}

pub fn build_action_catalog(
    sub: AbpSubGraph,
    asset: &AnimBlueprintAsset,
    sk: &SkeletalMeshAsset,
) -> Vec<ActionMenuEntry> {
    let mut out = Vec::new();
    let mut add = |cat: &str, lbl: &str, key: &str, rgb: [u8; 3]| {
        out.push(ActionMenuEntry {
            category: cat.into(),
            label: lbl.into(),
            preset_key: key.into(),
            accent: Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
        });
    };

    match sub {
        AbpSubGraph::AnimGraph => {
            add(
                "State Machines",
                "Add New State Machine...",
                "StateMachine",
                [52, 92, 138],
            );
            add(
                "Animation Slots",
                "Slot 'DefaultSlot'",
                "Slot:DefaultSlot",
                [48, 108, 128],
            );
            add(
                "Animation Slots",
                "Slot 'UpperBody'",
                "Slot:UpperBody",
                [48, 108, 128],
            );
            add(
                "Animation Slots",
                "Slot 'FullBody'",
                "Slot:FullBody",
                [48, 108, 128],
            );
            add(
                "Cached Poses",
                "Save Cached Pose",
                "SaveCache",
                [64, 72, 86],
            );
            add(
                "Cached Poses",
                "Use Cached Pose 'MainSM'",
                "UseCache",
                [58, 66, 78],
            );
            add(
                "Blending",
                "Layered blend per bone",
                "LayeredBlend",
                [52, 132, 78],
            );
            add(
                "Blending",
                "Blend Poses by bool",
                "BlendBool",
                [132, 82, 52],
            );
            add("Blending", "Apply Additive", "ApplyAdditive", [122, 92, 54]);
            add(
                "Blending",
                "Inertialization",
                "Inertialization",
                [96, 74, 148],
            );
            add(
                "Skeletal Controls (IK)",
                "Local To Component",
                "LocalToComp",
                [72, 86, 118],
            );
            add(
                "Skeletal Controls (IK)",
                "Component To Local",
                "CompToLocal",
                [72, 86, 118],
            );
            add(
                "Skeletal Controls (IK)",
                "Two Bone IK",
                "TwoBoneIK",
                [58, 122, 152],
            );
            add(
                "Skeletal Controls (IK)",
                "Transform (Modify) Bone",
                "ModifyBone",
                [64, 112, 148],
            );
            add(
                "Skeletal Controls (IK)",
                "Look At (Head Tracking)",
                "LookAt",
                [64, 112, 148],
            );
            add(
                "Blend Spaces",
                "BlendSpace Player (BS_Locomotion)",
                "BlendSpace",
                [164, 122, 42],
            );
            add(
                "Blend Spaces",
                "Aim Offset Player",
                "AimOffset",
                [164, 122, 42],
            );
            add("Math", "Float + Float", "MathAdd", [82, 158, 86]);
            add("Math", "Float * Float", "MathMul", [82, 158, 86]);
            add("Math", "Float / Float", "MathDiv", [82, 158, 86]);
            add("Math", "Clamp (Float)", "MathClamp", [82, 158, 86]);
            add("Math", "Make Rotator", "MakeRotator", [188, 148, 56]);
            add("Output", "Output Pose", "OutputPose", [152, 54, 54]);
            for anim in &sk.animations {
                add(
                    "Animations (Skeletal Mesh)",
                    &format!("Play {}", anim.name),
                    &format!("Anim:{}", anim.name),
                    [48, 124, 88],
                );
            }
            for v in &asset.variables {
                add(
                    "Variables",
                    &format!("Get {}", v.name),
                    &format!("GetVar:{}", v.name),
                    [68, 148, 88],
                );
            }
        }
        AbpSubGraph::EventGraph => {
            add(
                "Events",
                "Event BlueprintUpdateAnimation",
                "EvtUpdate",
                [158, 42, 42],
            );
            add(
                "Events",
                "Event BlueprintInitializeAnimation",
                "EvtInit",
                [158, 42, 42],
            );
            add("Events", "Custom Event", "CustomEvent", [158, 42, 42]);
            add("Flow Control", "Branch (If/Else)", "Branch", [96, 98, 108]);
            add("Flow Control", "Sequence", "Sequence", [96, 98, 108]);
            add("Flow Control", "Do Once", "DoOnce", [96, 98, 108]);
            add("Flow Control", "Delay", "Delay", [96, 98, 108]);
            add(
                "Character / Pawn",
                "Try Get Pawn Owner",
                "TryGetPawn",
                [52, 118, 92],
            );
            add(
                "Character / Pawn",
                "Get Pawn Velocity",
                "GetVelocity",
                [52, 118, 92],
            );
            add(
                "Character / Pawn",
                "Get Actor Rotation",
                "GetRotation",
                [52, 118, 92],
            );
            add("Character / Pawn", "Is Falling", "IsFalling", [52, 118, 92]);
            add(
                "Montage & Anim",
                "Montage Play",
                "PlayMontage",
                [178, 104, 42],
            );
            add(
                "Montage & Anim",
                "Montage Stop",
                "StopMontage",
                [178, 104, 42],
            );
            add(
                "Montage & Anim",
                "Link Anim Class Layers",
                "LinkLayers",
                [178, 104, 42],
            );
            add("Math", "Vector Length", "VecLen", [82, 158, 86]);
            add("Math", "Float > Float", "FloatGt", [82, 158, 86]);
            add("Math", "Float * Float", "MathMul", [82, 158, 86]);
            add("Utilities", "Print String", "PrintString", [68, 104, 158]);
            for f in &asset.functions {
                add(
                    "Functions",
                    &format!("Call {}", f),
                    &format!("Func:{}", f),
                    [46, 102, 152],
                );
            }
            for v in &asset.variables {
                add(
                    "Variables",
                    &format!("Get {}", v.name),
                    &format!("GetVar:{}", v.name),
                    [68, 148, 88],
                );
                add(
                    "Variables",
                    &format!("Set {}", v.name),
                    &format!("SetVar:{}", v.name),
                    [46, 128, 72],
                );
            }
        }
    }
    out
}

impl AnimBlueprintAsset {
    pub fn spawn_node(&mut self, sub: AbpSubGraph, preset: &str, pos: [f32; 2]) -> u32 {
        let id = self.next_node_id;
        self.next_node_id += 1;

        let pin = |n: &str, k: AbpPinKind| AbpPin {
            name: n.into(),
            kind: k,
        };
        let var_kind = |vname: &str, vars: &[AbpVariable]| -> AbpPinKind {
            match vars
                .iter()
                .find(|v| v.name == vname)
                .map(|v| v.kind.as_str())
            {
                Some("Bool") => AbpPinKind::Bool,
                Some("Vector3") => AbpPinKind::Vector,
                _ => AbpPinKind::Float,
            }
        };

        let node = if let Some(slot) = preset.strip_prefix("Slot:") {
            AbpNode {
                id,
                title: format!("Slot '{}'", slot),
                subtitle: "Group 'DefaultGroup'".into(),
                category: "Slot".into(),
                pos,
                size: [170.0, 72.0],
                header_rgb: [48, 108, 128],
                inputs: vec![pin("Source", AbpPinKind::Pose)],
                outputs: vec![pin("Pose", AbpPinKind::Pose)],
                param_text: slot.into(),
                param_float: 1.0,
            }
        } else if let Some(aname) = preset.strip_prefix("Anim:") {
            AbpNode {
                id,
                title: format!("Play {}", aname),
                subtitle: "Sequence Player".into(),
                category: "Pose".into(),
                pos,
                size: [190.0, 74.0],
                header_rgb: [48, 124, 88],
                inputs: vec![pin("PlayRate", AbpPinKind::Float)],
                outputs: vec![pin("Pose", AbpPinKind::Pose)],
                param_text: aname.into(),
                param_float: 1.0,
            }
        } else if let Some(vname) = preset.strip_prefix("GetVar:") {
            let pk = var_kind(vname, &self.variables);
            AbpNode {
                id,
                title: format!("Get {}", vname),
                subtitle: "Variable".into(),
                category: "Var".into(),
                pos,
                size: [165.0, 58.0],
                header_rgb: [52, 118, 72],
                inputs: vec![],
                outputs: vec![pin(vname, pk)],
                param_text: vname.into(),
                param_float: 0.0,
            }
        } else if let Some(vname) = preset.strip_prefix("SetVar:") {
            let pk = var_kind(vname, &self.variables);
            AbpNode {
                id,
                title: format!("SET {}", vname),
                subtitle: "Write Property".into(),
                category: "Var".into(),
                pos,
                size: [175.0, 82.0],
                header_rgb: [46, 128, 72],
                inputs: vec![pin("Exec", AbpPinKind::Exec), pin("Value", pk)],
                outputs: vec![pin("Exec", AbpPinKind::Exec), pin("Out", pk)],
                param_text: vname.into(),
                param_float: 0.0,
            }
        } else if let Some(fname) = preset.strip_prefix("Func:") {
            AbpNode {
                id,
                title: fname.into(),
                subtitle: "Target is Self".into(),
                category: "Function".into(),
                pos,
                size: [195.0, 76.0],
                header_rgb: [46, 102, 152],
                inputs: vec![pin("Exec", AbpPinKind::Exec)],
                outputs: vec![pin("Exec", AbpPinKind::Exec)],
                param_text: fname.into(),
                param_float: 0.0,
            }
        } else {
            match preset {
                "StateMachine" => AbpNode {
                    id,
                    title: "NewStateMachine".into(),
                    subtitle: "State Machine".into(),
                    category: "StateMachine".into(),
                    pos,
                    size: [175.0, 74.0],
                    header_rgb: [52, 92, 138],
                    inputs: vec![],
                    outputs: vec![pin("Pose", AbpPinKind::Pose)],
                    param_text: "Idle / Move".into(),
                    param_float: 1.0,
                },
                "LayeredBlend" => AbpNode {
                    id,
                    title: "Layered blend per bone".into(),
                    subtitle: "Branch Filter: spine_01".into(),
                    category: "Blend".into(),
                    pos,
                    size: [195.0, 104.0],
                    header_rgb: [52, 132, 78],
                    inputs: vec![
                        pin("Base Pose", AbpPinKind::Pose),
                        pin("Blend Poses 0", AbpPinKind::Pose),
                        pin("Blend Weight 0", AbpPinKind::Float),
                    ],
                    outputs: vec![pin("Pose", AbpPinKind::Pose)],
                    param_text: "spine_01".into(),
                    param_float: 1.0,
                },
                "BlendBool" => AbpNode {
                    id,
                    title: "Blend Poses by bool".into(),
                    subtitle: "Conditional Blend".into(),
                    category: "Blend".into(),
                    pos,
                    size: [185.0, 96.0],
                    header_rgb: [132, 82, 52],
                    inputs: vec![
                        pin("True Pose", AbpPinKind::Pose),
                        pin("False Pose", AbpPinKind::Pose),
                        pin("Active Value", AbpPinKind::Bool),
                    ],
                    outputs: vec![pin("Pose", AbpPinKind::Pose)],
                    param_text: "Injured".into(),
                    param_float: 0.2,
                },
                "ApplyAdditive" => AbpNode {
                    id,
                    title: "Apply Additive".into(),
                    subtitle: "Additive Pose".into(),
                    category: "Blend".into(),
                    pos,
                    size: [175.0, 96.0],
                    header_rgb: [122, 92, 54],
                    inputs: vec![
                        pin("Base", AbpPinKind::Pose),
                        pin("Additive", AbpPinKind::Pose),
                        pin("Alpha", AbpPinKind::Float),
                    ],
                    outputs: vec![pin("Pose", AbpPinKind::Pose)],
                    param_text: "Additive".into(),
                    param_float: 1.0,
                },
                "SaveCache" => AbpNode {
                    id,
                    title: "Save Cached Pose".into(),
                    subtitle: "Cache 'Locomotion'".into(),
                    category: "Cache".into(),
                    pos,
                    size: [165.0, 66.0],
                    header_rgb: [64, 72, 86],
                    inputs: vec![pin("Pose", AbpPinKind::Pose)],
                    outputs: vec![],
                    param_text: "Locomotion".into(),
                    param_float: 1.0,
                },
                "UseCache" => AbpNode {
                    id,
                    title: "Use cached pose 'MainSM'".into(),
                    subtitle: "Cached Pose".into(),
                    category: "Cache".into(),
                    pos,
                    size: [185.0, 62.0],
                    header_rgb: [58, 66, 78],
                    inputs: vec![],
                    outputs: vec![pin("Pose", AbpPinKind::Pose)],
                    param_text: "MainSM".into(),
                    param_float: 1.0,
                },
                "BlendSpace" => AbpNode {
                    id,
                    title: "BlendSpace Player".into(),
                    subtitle: "BS_Locomotion".into(),
                    category: "Pose".into(),
                    pos,
                    size: [185.0, 92.0],
                    header_rgb: [164, 122, 42],
                    inputs: vec![
                        pin("Direction", AbpPinKind::Float),
                        pin("Speed", AbpPinKind::Float),
                    ],
                    outputs: vec![pin("Pose", AbpPinKind::Pose)],
                    param_text: "BS_Locomotion".into(),
                    param_float: 1.0,
                },
                "AimOffset" => AbpNode {
                    id,
                    title: "Aim Offset Player".into(),
                    subtitle: "AO_UpperBody".into(),
                    category: "Pose".into(),
                    pos,
                    size: [185.0, 92.0],
                    header_rgb: [164, 122, 42],
                    inputs: vec![
                        pin("Base Pose", AbpPinKind::Pose),
                        pin("Yaw", AbpPinKind::Float),
                        pin("Pitch", AbpPinKind::Float),
                    ],
                    outputs: vec![pin("Pose", AbpPinKind::Pose)],
                    param_text: "AO_UpperBody".into(),
                    param_float: 1.0,
                },
                "LocalToComp" => AbpNode {
                    id,
                    title: "Local To Component".into(),
                    subtitle: "Space Conversion".into(),
                    category: "Pose".into(),
                    pos,
                    size: [165.0, 68.0],
                    header_rgb: [72, 86, 118],
                    inputs: vec![pin("Local", AbpPinKind::Pose)],
                    outputs: vec![pin("Component", AbpPinKind::Pose)],
                    param_text: "ComponentSpace".into(),
                    param_float: 1.0,
                },
                "CompToLocal" => AbpNode {
                    id,
                    title: "Component To Local".into(),
                    subtitle: "Space Conversion".into(),
                    category: "Pose".into(),
                    pos,
                    size: [165.0, 68.0],
                    header_rgb: [72, 86, 118],
                    inputs: vec![pin("Component", AbpPinKind::Pose)],
                    outputs: vec![pin("Local", AbpPinKind::Pose)],
                    param_text: "LocalSpace".into(),
                    param_float: 1.0,
                },
                "TwoBoneIK" => AbpNode {
                    id,
                    title: "Two Bone IK".into(),
                    subtitle: "Component Space".into(),
                    category: "Pose".into(),
                    pos,
                    size: [180.0, 88.0],
                    header_rgb: [58, 122, 152],
                    inputs: vec![
                        pin("Component", AbpPinKind::Pose),
                        pin("Alpha", AbpPinKind::Float),
                    ],
                    outputs: vec![pin("Component", AbpPinKind::Pose)],
                    param_text: "foot_l".into(),
                    param_float: 1.0,
                },
                "ModifyBone" | "LookAt" => AbpNode {
                    id,
                    title: if preset == "LookAt" {
                        "Look At (Head)".into()
                    } else {
                        "Transform (Modify) Bone".into()
                    },
                    subtitle: "Bone: head".into(),
                    category: "Pose".into(),
                    pos,
                    size: [195.0, 88.0],
                    header_rgb: [64, 112, 148],
                    inputs: vec![
                        pin("Component", AbpPinKind::Pose),
                        pin("Rotation", AbpPinKind::Vector),
                    ],
                    outputs: vec![pin("Component", AbpPinKind::Pose)],
                    param_text: "head".into(),
                    param_float: 1.0,
                },
                "Inertialization" => AbpNode {
                    id,
                    title: "Inertialization".into(),
                    subtitle: "Smooth Pose Blending".into(),
                    category: "Blend".into(),
                    pos,
                    size: [165.0, 68.0],
                    header_rgb: [96, 74, 148],
                    inputs: vec![pin("Source", AbpPinKind::Pose)],
                    outputs: vec![pin("Pose", AbpPinKind::Pose)],
                    param_text: "0.20s".into(),
                    param_float: 0.2,
                },
                "OutputPose" => AbpNode {
                    id,
                    title: "Output Pose".into(),
                    subtitle: "Final Result".into(),
                    category: "Output".into(),
                    pos,
                    size: [155.0, 68.0],
                    header_rgb: [152, 54, 54],
                    inputs: vec![pin("Result", AbpPinKind::Pose)],
                    outputs: vec![],
                    param_text: "FinalPose".into(),
                    param_float: 1.0,
                },
                "MathAdd" | "MathMul" | "MathDiv" | "MathClamp" => {
                    let sym = match preset {
                        "MathAdd" => "+",
                        "MathMul" => "×",
                        "MathDiv" => "÷",
                        _ => "Clamp",
                    };
                    AbpNode {
                        id,
                        title: format!("Float {} Float", sym),
                        subtitle: "Math".into(),
                        category: "Math".into(),
                        pos,
                        size: [145.0, 80.0],
                        header_rgb: [72, 138, 76],
                        inputs: vec![pin("A", AbpPinKind::Float), pin("B", AbpPinKind::Float)],
                        outputs: vec![pin("Result", AbpPinKind::Float)],
                        param_text: sym.into(),
                        param_float: 1.0,
                    }
                }
                "MakeRotator" => AbpNode {
                    id,
                    title: "Make Rotator".into(),
                    subtitle: "Math".into(),
                    category: "Math".into(),
                    pos,
                    size: [155.0, 96.0],
                    header_rgb: [168, 132, 48],
                    inputs: vec![
                        pin("Roll", AbpPinKind::Float),
                        pin("Pitch", AbpPinKind::Float),
                        pin("Yaw", AbpPinKind::Float),
                    ],
                    outputs: vec![pin("Rotator", AbpPinKind::Vector)],
                    param_text: "Rotator".into(),
                    param_float: 0.0,
                },
                "EvtUpdate" | "EvtInit" | "CustomEvent" => AbpNode {
                    id,
                    title: match preset {
                        "EvtInit" => "Event BlueprintInitializeAnimation".into(),
                        "CustomEvent" => "Custom Event".into(),
                        _ => "Event BlueprintUpdateAnimation".into(),
                    },
                    subtitle: "Event".into(),
                    category: "Event".into(),
                    pos,
                    size: [215.0, 74.0],
                    header_rgb: [158, 42, 42],
                    inputs: vec![],
                    outputs: vec![
                        pin("Exec", AbpPinKind::Exec),
                        pin("DeltaTimeX", AbpPinKind::Float),
                    ],
                    param_text: preset.into(),
                    param_float: 0.016,
                },
                "Branch" => AbpNode {
                    id,
                    title: "Branch".into(),
                    subtitle: "Flow Control".into(),
                    category: "Event".into(),
                    pos,
                    size: [160.0, 86.0],
                    header_rgb: [96, 98, 108],
                    inputs: vec![
                        pin("Exec", AbpPinKind::Exec),
                        pin("Condition", AbpPinKind::Bool),
                    ],
                    outputs: vec![
                        pin("True", AbpPinKind::Exec),
                        pin("False", AbpPinKind::Exec),
                    ],
                    param_text: "Branch".into(),
                    param_float: 0.0,
                },
                "Sequence" | "DoOnce" | "Delay" => AbpNode {
                    id,
                    title: preset.into(),
                    subtitle: "Flow Control".into(),
                    category: "Event".into(),
                    pos,
                    size: [160.0, 84.0],
                    header_rgb: [96, 98, 108],
                    inputs: vec![pin("Exec", AbpPinKind::Exec)],
                    outputs: vec![
                        pin("Then 0", AbpPinKind::Exec),
                        pin("Then 1", AbpPinKind::Exec),
                    ],
                    param_text: preset.into(),
                    param_float: 0.2,
                },
                "TryGetPawn" | "GetVelocity" | "GetRotation" | "IsFalling" => {
                    let (t, ok) = match preset {
                        "TryGetPawn" => ("Try Get Pawn Owner", AbpPinKind::Vector),
                        "GetRotation" => ("Get Actor Rotation", AbpPinKind::Vector),
                        "IsFalling" => ("Is Falling", AbpPinKind::Bool),
                        _ => ("Get Pawn Velocity", AbpPinKind::Vector),
                    };
                    AbpNode {
                        id,
                        title: t.into(),
                        subtitle: "Character Movement".into(),
                        category: "Function".into(),
                        pos,
                        size: [185.0, 68.0],
                        header_rgb: [52, 118, 92],
                        inputs: vec![],
                        outputs: vec![pin("Return", ok)],
                        param_text: t.into(),
                        param_float: 0.0,
                    }
                }
                "PlayMontage" | "StopMontage" | "LinkLayers" => AbpNode {
                    id,
                    title: match preset {
                        "StopMontage" => "Montage Stop".into(),
                        "LinkLayers" => "Link Anim Class Layers".into(),
                        _ => "Montage Play".into(),
                    },
                    subtitle: "AnimInstance".into(),
                    category: "Function".into(),
                    pos,
                    size: [185.0, 84.0],
                    header_rgb: [178, 104, 42],
                    inputs: vec![
                        pin("Exec", AbpPinKind::Exec),
                        pin("PlayRate", AbpPinKind::Float),
                    ],
                    outputs: vec![pin("Exec", AbpPinKind::Exec)],
                    param_text: "AM_CombatAction".into(),
                    param_float: 1.0,
                },
                "VecLen" => AbpNode {
                    id,
                    title: "Vector Length".into(),
                    subtitle: "Math".into(),
                    category: "Math".into(),
                    pos,
                    size: [155.0, 66.0],
                    header_rgb: [72, 138, 76],
                    inputs: vec![pin("Vector", AbpPinKind::Vector)],
                    outputs: vec![pin("Length", AbpPinKind::Float)],
                    param_text: "Length".into(),
                    param_float: 0.0,
                },
                "FloatGt" => AbpNode {
                    id,
                    title: "Float > Float".into(),
                    subtitle: "Compare".into(),
                    category: "Math".into(),
                    pos,
                    size: [150.0, 80.0],
                    header_rgb: [72, 138, 76],
                    inputs: vec![pin("A", AbpPinKind::Float), pin("B", AbpPinKind::Float)],
                    outputs: vec![pin("Result", AbpPinKind::Bool)],
                    param_text: ">".into(),
                    param_float: 0.1,
                },
                "PrintString" => AbpNode {
                    id,
                    title: "Print String".into(),
                    subtitle: "Debug".into(),
                    category: "Function".into(),
                    pos,
                    size: [170.0, 74.0],
                    header_rgb: [68, 104, 158],
                    inputs: vec![pin("Exec", AbpPinKind::Exec)],
                    outputs: vec![pin("Exec", AbpPinKind::Exec)],
                    param_text: "Hello AnimBP".into(),
                    param_float: 2.0,
                },
                other => AbpNode {
                    id,
                    title: format!("Play {}", other),
                    subtitle: "Sequence Player".into(),
                    category: "Pose".into(),
                    pos,
                    size: [185.0, 72.0],
                    header_rgb: [48, 124, 88],
                    inputs: vec![pin("PlayRate", AbpPinKind::Float)],
                    outputs: vec![pin("Pose", AbpPinKind::Pose)],
                    param_text: other.to_string(),
                    param_float: 1.0,
                },
            }
        };

        match sub {
            AbpSubGraph::AnimGraph => self.anim_nodes.push(node),
            AbpSubGraph::EventGraph => self.event_nodes.push(node),
        }
        id
    }
}
