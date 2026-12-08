//! UE5-Style Free-Form Animation Blueprint Editor (`animation/abp_graph.rs`).
//! Supports dual interactive graphs (`AnimGraph` + `EventGraph`) modeled directly on UE5:
//! - Left: Live 3D Skeletal Preview Viewport + `My Blueprint` (Graphs, AnimGraphs, Layers, Functions, Variables)
//! - Center: Free-form node graph canvas with drag/pan/zoom, right-click node spawner, bezier wire linking
//! - Right: `Details / Preview Settings` + `Anim Preview Editor` & `Asset Browser` (filtered by Target Skeletal Mesh).

use super::skeletal_mesh::{draw_skeletal_preview_viewport, PreviewPoseParams, SkeletalMeshAsset};
use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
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
    pub category: String, // "StateMachine", "Slot", "Cache", "Blend", "Pose", "Math", "Event", "Function", "Var", "Comment"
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
    pub category: String, // "Velocity Data", "Locomotion Data", "Rotation Data", "Default"
    pub kind: String,     // "Float", "Bool", "Int", "Vector3"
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

fn default_sk_name() -> String { "SK_Mannequin_UE5".into() }
fn default_parent_class() -> String { "AnimInstance".into() }
fn default_upper_bone() -> String { "spine_01".into() }
fn default_true() -> bool { true }
fn default_one() -> f32 { 1.0 }
fn default_next_id() -> u32 { 50 }

pub fn default_abp_variables() -> Vec<AbpVariable> {
    vec![
        AbpVariable { name: "Forward Speed".into(), category: "Locomotion Data".into(), kind: "Float".into(), float_val: 0.0, bool_val: false },
        AbpVariable { name: "Direction".into(), category: "Locomotion Data".into(), kind: "Float".into(), float_val: 0.0, bool_val: false },
        AbpVariable { name: "IsInAir".into(), category: "Locomotion Data".into(), kind: "Bool".into(), float_val: 0.0, bool_val: false },
        AbpVariable { name: "Injured".into(), category: "Locomotion Data".into(), kind: "Bool".into(), float_val: 0.0, bool_val: false },
        AbpVariable { name: "Character Turn Value".into(), category: "Rotation Data".into(), kind: "Float".into(), float_val: 0.0, bool_val: false },
        AbpVariable { name: "Head Rotation Yaw".into(), category: "Rotation Data".into(), kind: "Float".into(), float_val: 0.0, bool_val: false },
        AbpVariable { name: "Head Rotation Roll".into(), category: "Rotation Data".into(), kind: "Float".into(), float_val: 0.0, bool_val: false },
        AbpVariable { name: "IsAiming".into(), category: "Default".into(), kind: "Bool".into(), float_val: 0.0, bool_val: false },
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
    vec!["Default Shared Group".into(), "UpperBodySlot".into(), "FullBodySlot".into()]
}

/// Default UE5 AnimGraph matching the user's reference screenshot 1:
/// `MainStateMachine -> Slot 'DefaultSlot' -> Save Cached Pose 'MainSM'`
/// `Use Cached Pose 'MainSM' + Slot 'UpperBody' -> Layered blend per bone -> Local To Component -> Output Pose`
pub fn default_anim_nodes() -> Vec<AbpNode> {
    vec![
        AbpNode {
            id: 1, title: "MainStateMachine".into(), subtitle: "State Machine".into(), category: "StateMachine".into(),
            pos: [40.0, 48.0], size: [175.0, 74.0], header_rgb: [52, 92, 138],
            inputs: vec![], outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
            param_text: "Idle / Walk / Run / Jump / Fall".into(), param_float: 1.0,
        },
        AbpNode {
            id: 2, title: "Slot 'DefaultSlot'".into(), subtitle: "Group 'DefaultGroup'".into(), category: "Slot".into(),
            pos: [270.0, 48.0], size: [175.0, 74.0], header_rgb: [48, 108, 128],
            inputs: vec![AbpPin { name: "Source".into(), kind: AbpPinKind::Pose }],
            outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
            param_text: "DefaultSlot".into(), param_float: 1.0,
        },
        AbpNode {
            id: 3, title: "MainSM".into(), subtitle: "Save Cached Pose".into(), category: "Cache".into(),
            pos: [500.0, 54.0], size: [140.0, 66.0], header_rgb: [64, 72, 86],
            inputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
            outputs: vec![],
            param_text: "MainSM".into(), param_float: 1.0,
        },
        AbpNode {
            id: 4, title: "Use cached pose 'MainSM'".into(), subtitle: "Cached Pose".into(), category: "Cache".into(),
            pos: [40.0, 185.0], size: [185.0, 62.0], header_rgb: [58, 66, 78],
            inputs: vec![], outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
            param_text: "MainSM".into(), param_float: 1.0,
        },
        AbpNode {
            id: 5, title: "Use cached pose 'MainSM'".into(), subtitle: "Cached Pose".into(), category: "Cache".into(),
            pos: [40.0, 290.0], size: [185.0, 62.0], header_rgb: [58, 66, 78],
            inputs: vec![], outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
            param_text: "MainSM".into(), param_float: 1.0,
        },
        AbpNode {
            id: 6, title: "Slot 'UpperBody'".into(), subtitle: "Group 'DefaultGroup'".into(), category: "Slot".into(),
            pos: [265.0, 290.0], size: [165.0, 72.0], header_rgb: [48, 108, 128],
            inputs: vec![AbpPin { name: "Source".into(), kind: AbpPinKind::Pose }],
            outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
            param_text: "UpperBodySlot".into(), param_float: 1.0,
        },
        AbpNode {
            id: 7, title: "Layered blend per bone".into(), subtitle: "Branch Filter: spine_01".into(), category: "Blend".into(),
            pos: [480.0, 185.0], size: [195.0, 104.0], header_rgb: [52, 132, 78],
            inputs: vec![
                AbpPin { name: "Base Pose".into(), kind: AbpPinKind::Pose },
                AbpPin { name: "Blend Poses 0".into(), kind: AbpPinKind::Pose },
                AbpPin { name: "Blend Weight 0".into(), kind: AbpPinKind::Float },
            ],
            outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
            param_text: "spine_01".into(), param_float: 1.0,
        },
        AbpNode {
            id: 8, title: "Local To Component".into(), subtitle: "Space Conversion".into(), category: "Pose".into(),
            pos: [725.0, 195.0], size: [165.0, 68.0], header_rgb: [72, 86, 118],
            inputs: vec![AbpPin { name: "Local".into(), kind: AbpPinKind::Pose }],
            outputs: vec![AbpPin { name: "Component".into(), kind: AbpPinKind::Pose }],
            param_text: "ComponentSpace".into(), param_float: 1.0,
        },
        AbpNode {
            id: 9, title: "Output Pose".into(), subtitle: "AnimGraph Final Result".into(), category: "Output".into(),
            pos: [935.0, 195.0], size: [155.0, 68.0], header_rgb: [152, 54, 54],
            inputs: vec![AbpPin { name: "Result".into(), kind: AbpPinKind::Pose }],
            outputs: vec![],
            param_text: "FinalPose".into(), param_float: 1.0,
        },
    ]
}

pub fn default_anim_links() -> Vec<AbpLink> {
    vec![
        AbpLink { from_node: 1, from_pin: 0, to_node: 2, to_pin: 0, kind: AbpPinKind::Pose },
        AbpLink { from_node: 2, from_pin: 0, to_node: 3, to_pin: 0, kind: AbpPinKind::Pose },
        AbpLink { from_node: 4, from_pin: 0, to_node: 7, to_pin: 0, kind: AbpPinKind::Pose },
        AbpLink { from_node: 5, from_pin: 0, to_node: 6, to_pin: 0, kind: AbpPinKind::Pose },
        AbpLink { from_node: 6, from_pin: 0, to_node: 7, to_pin: 1, kind: AbpPinKind::Pose },
        AbpLink { from_node: 7, from_pin: 0, to_node: 8, to_pin: 0, kind: AbpPinKind::Pose },
        AbpLink { from_node: 8, from_pin: 0, to_node: 9, to_pin: 0, kind: AbpPinKind::Pose },
    ]
}

/// Default UE5 EventGraph matching the user's reference screenshot 2 (`Update per tick`).
pub fn default_event_nodes() -> Vec<AbpNode> {
    vec![
        AbpNode {
            id: 20, title: "Event BlueprintUpdateAnimation".into(), subtitle: "Tick Event".into(), category: "Event".into(),
            pos: [40.0, 75.0], size: [210.0, 74.0], header_rgb: [158, 42, 42],
            inputs: vec![],
            outputs: vec![
                AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec },
                AbpPin { name: "DeltaTimeX".into(), kind: AbpPinKind::Float },
            ],
            param_text: "OnTick".into(), param_float: 0.016,
        },
        AbpNode {
            id: 21, title: "Update Player Injured State".into(), subtitle: "Target is Self".into(), category: "Function".into(),
            pos: [305.0, 70.0], size: [195.0, 78.0], header_rgb: [46, 102, 152],
            inputs: vec![AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec }],
            outputs: vec![AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec }],
            param_text: "UpdatePlayerInjuredState".into(), param_float: 0.0,
        },
        AbpNode {
            id: 22, title: "SET Forward Speed".into(), subtitle: "Locomotion Data".into(), category: "Var".into(),
            pos: [555.0, 70.0], size: [175.0, 82.0], header_rgb: [46, 128, 72],
            inputs: vec![
                AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec },
                AbpPin { name: "Value".into(), kind: AbpPinKind::Float },
            ],
            outputs: vec![AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec }],
            param_text: "Forward Speed".into(), param_float: 0.0,
        },
        AbpNode {
            id: 23, title: "Update Head Rotation".into(), subtitle: "Target is Self".into(), category: "Function".into(),
            pos: [785.0, 70.0], size: [185.0, 78.0], header_rgb: [46, 102, 152],
            inputs: vec![AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec }],
            outputs: vec![AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec }],
            param_text: "UpdateHeadRotation".into(), param_float: 0.0,
        },
        AbpNode {
            id: 24, title: "Get Pawn Velocity".into(), subtitle: "Character Movement".into(), category: "Function".into(),
            pos: [305.0, 195.0], size: [185.0, 68.0], header_rgb: [52, 118, 92],
            inputs: vec![],
            outputs: vec![AbpPin { name: "Speed".into(), kind: AbpPinKind::Float }],
            param_text: "Velocity2D".into(), param_float: 0.0,
        },
    ]
}

pub fn default_event_links() -> Vec<AbpLink> {
    vec![
        AbpLink { from_node: 20, from_pin: 0, to_node: 21, to_pin: 0, kind: AbpPinKind::Exec },
        AbpLink { from_node: 21, from_pin: 0, to_node: 22, to_pin: 0, kind: AbpPinKind::Exec },
        AbpLink { from_node: 24, from_pin: 0, to_node: 22, to_pin: 1, kind: AbpPinKind::Float },
        AbpLink { from_node: 22, from_pin: 0, to_node: 23, to_pin: 0, kind: AbpPinKind::Exec },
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

impl AnimBlueprintAsset {
    pub fn spawn_node(&mut self, sub: AbpSubGraph, preset: &str, pos: [f32; 2]) -> u32 {
        let id = self.next_node_id;
        self.next_node_id += 1;
        let node = match preset {
            "StateMachine" => AbpNode {
                id, title: "NewStateMachine".into(), subtitle: "State Machine".into(), category: "StateMachine".into(),
                pos, size: [175.0, 74.0], header_rgb: [52, 92, 138],
                inputs: vec![], outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
                param_text: "Idle / Move".into(), param_float: 1.0,
            },
            "Slot" => AbpNode {
                id, title: "Slot 'DefaultSlot'".into(), subtitle: "Group 'DefaultGroup'".into(), category: "Slot".into(),
                pos, size: [170.0, 72.0], header_rgb: [48, 108, 128],
                inputs: vec![AbpPin { name: "Source".into(), kind: AbpPinKind::Pose }],
                outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
                param_text: "DefaultSlot".into(), param_float: 1.0,
            },
            "LayeredBlend" => AbpNode {
                id, title: "Layered blend per bone".into(), subtitle: "Branch Filter: spine_01".into(), category: "Blend".into(),
                pos, size: [195.0, 104.0], header_rgb: [52, 132, 78],
                inputs: vec![
                    AbpPin { name: "Base Pose".into(), kind: AbpPinKind::Pose },
                    AbpPin { name: "Blend Poses 0".into(), kind: AbpPinKind::Pose },
                    AbpPin { name: "Blend Weight 0".into(), kind: AbpPinKind::Float },
                ],
                outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
                param_text: "spine_01".into(), param_float: 1.0,
            },
            "BlendBool" => AbpNode {
                id, title: "Blend Poses by bool".into(), subtitle: "Conditional Blend".into(), category: "Blend".into(),
                pos, size: [185.0, 96.0], header_rgb: [132, 82, 52],
                inputs: vec![
                    AbpPin { name: "True Pose".into(), kind: AbpPinKind::Pose },
                    AbpPin { name: "False Pose".into(), kind: AbpPinKind::Pose },
                    AbpPin { name: "Active Value".into(), kind: AbpPinKind::Bool },
                ],
                outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
                param_text: "Injured".into(), param_float: 0.2,
            },
            "SaveCache" => AbpNode {
                id, title: "Save Cached Pose".into(), subtitle: "Cache 'Locomotion'".into(), category: "Cache".into(),
                pos, size: [165.0, 66.0], header_rgb: [64, 72, 86],
                inputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
                outputs: vec![],
                param_text: "Locomotion".into(), param_float: 1.0,
            },
            "UseCache" => AbpNode {
                id, title: "Use cached pose 'MainSM'".into(), subtitle: "Cached Pose".into(), category: "Cache".into(),
                pos, size: [185.0, 62.0], header_rgb: [58, 66, 78],
                inputs: vec![], outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
                param_text: "MainSM".into(), param_float: 1.0,
            },
            "BlendSpace" => AbpNode {
                id, title: "BlendSpace Player".into(), subtitle: "BS_Locomotion".into(), category: "Pose".into(),
                pos, size: [185.0, 92.0], header_rgb: [164, 122, 42],
                inputs: vec![
                    AbpPin { name: "Direction".into(), kind: AbpPinKind::Float },
                    AbpPin { name: "Speed".into(), kind: AbpPinKind::Float },
                ],
                outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
                param_text: "BS_Locomotion".into(), param_float: 1.0,
            },
            "TwoBoneIK" => AbpNode {
                id, title: "Two Bone IK".into(), subtitle: "Component Space".into(), category: "Pose".into(),
                pos, size: [180.0, 88.0], header_rgb: [58, 122, 152],
                inputs: vec![
                    AbpPin { name: "Component".into(), kind: AbpPinKind::Pose },
                    AbpPin { name: "Alpha".into(), kind: AbpPinKind::Float },
                ],
                outputs: vec![AbpPin { name: "Component".into(), kind: AbpPinKind::Pose }],
                param_text: "foot_l".into(), param_float: 1.0,
            },
            "ModifyBone" => AbpNode {
                id, title: "Transform (Modify) Bone".into(), subtitle: "Bone: head".into(), category: "Pose".into(),
                pos, size: [195.0, 88.0], header_rgb: [64, 112, 148],
                inputs: vec![
                    AbpPin { name: "Component".into(), kind: AbpPinKind::Pose },
                    AbpPin { name: "Rotation".into(), kind: AbpPinKind::Vector },
                ],
                outputs: vec![AbpPin { name: "Component".into(), kind: AbpPinKind::Pose }],
                param_text: "head".into(), param_float: 1.0,
            },
            "Inertialization" => AbpNode {
                id, title: "Inertialization".into(), subtitle: "Smooth Pose Blending".into(), category: "Blend".into(),
                pos, size: [165.0, 68.0], header_rgb: [96, 74, 148],
                inputs: vec![AbpPin { name: "Source".into(), kind: AbpPinKind::Pose }],
                outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
                param_text: "0.20s".into(), param_float: 0.2,
            },
            "Branch" => AbpNode {
                id, title: "Branch".into(), subtitle: "Flow Control".into(), category: "Event".into(),
                pos, size: [160.0, 86.0], header_rgb: [96, 98, 108],
                inputs: vec![
                    AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec },
                    AbpPin { name: "Condition".into(), kind: AbpPinKind::Bool },
                ],
                outputs: vec![
                    AbpPin { name: "True".into(), kind: AbpPinKind::Exec },
                    AbpPin { name: "False".into(), kind: AbpPinKind::Exec },
                ],
                param_text: "Branch".into(), param_float: 0.0,
            },
            "PlayMontage" => AbpNode {
                id, title: "Montage Play".into(), subtitle: "AnimInstance".into(), category: "Function".into(),
                pos, size: [185.0, 86.0], header_rgb: [178, 104, 42],
                inputs: vec![
                    AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec },
                    AbpPin { name: "PlayRate".into(), kind: AbpPinKind::Float },
                ],
                outputs: vec![AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec }],
                param_text: "AM_CombatAction".into(), param_float: 1.0,
            },
            "SetVar" => AbpNode {
                id, title: "SET Variable".into(), subtitle: "Write Property".into(), category: "Var".into(),
                pos, size: [170.0, 82.0], header_rgb: [46, 128, 72],
                inputs: vec![
                    AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec },
                    AbpPin { name: "Value".into(), kind: AbpPinKind::Float },
                ],
                outputs: vec![AbpPin { name: "Exec".into(), kind: AbpPinKind::Exec }],
                param_text: "Forward Speed".into(), param_float: 0.0,
            },
            other => AbpNode {
                id,
                title: format!("Play {}", other),
                subtitle: "Sequence Player".into(),
                category: "Pose".into(),
                pos,
                size: [185.0, 72.0],
                header_rgb: [48, 124, 88],
                inputs: vec![AbpPin { name: "PlayRate".into(), kind: AbpPinKind::Float }],
                outputs: vec![AbpPin { name: "Pose".into(), kind: AbpPinKind::Pose }],
                param_text: other.to_string(),
                param_float: 1.0,
            },
        };
        match sub {
            AbpSubGraph::AnimGraph => self.anim_nodes.push(node),
            AbpSubGraph::EventGraph => self.event_nodes.push(node),
        }
        id
    }
}

/// Interactive UI state for the UE5 Animation Blueprint Graph Editor.
#[derive(Clone)]
pub struct AbpGraphUiState {
    pub sub_graph: AbpSubGraph,
    pub pan: Vec2,
    pub zoom: f32,
    pub selected_node: Option<u32>,
    pub connecting_from: Option<(u32, usize, AbpPinKind)>,
    pub right_bottom_tab: usize, // 0 = Anim Preview Editor, 1 = Asset Browser
    pub new_var_name: String,
    pub new_var_kind: String,
    pub new_func_name: String,
    pub compile_status: String,
}

impl Default for AbpGraphUiState {
    fn default() -> Self {
        Self {
            sub_graph: AbpSubGraph::AnimGraph,
            pan: Vec2::ZERO,
            zoom: 1.0,
            selected_node: None,
            connecting_from: None,
            right_bottom_tab: 0,
            new_var_name: String::new(),
            new_var_kind: "Float".into(),
            new_func_name: String::new(),
            compile_status: "Compiled (Fast Path ✓ · 0 Warnings)".into(),
        }
    }
}

/// Renders the full 3-column UE5 Animation Blueprint workspace (Preview + My Blueprint | AnimGraph/EventGraph Canvas | Details + Anim Preview / Asset Browser).
pub fn draw_abp_workspace(
    ui: &mut egui::Ui,
    asset: &mut AnimBlueprintAsset,
    graph_ui: &mut AbpGraphUiState,
    sk: &SkeletalMeshAsset,
    all_sks: &[SkeletalMeshAsset],
    preview: &mut PreviewPoseParams,
    playing: &mut bool,
    play_rate: &mut f32,
) -> Option<String> {
    let mut toast: Option<String> = None;

    // Sync live preview variables -> PreviewPoseParams
    for v in &asset.variables {
        match v.name.as_str() {
            "Forward Speed" => preview.speed = v.float_val,
            "Direction" => preview.direction_deg = v.float_val,
            "IsInAir" => preview.is_in_air = v.bool_val,
            "Injured" => preview.injured = v.bool_val,
            "Head Rotation Yaw" => preview.head_yaw_deg = v.float_val,
            "Head Rotation Roll" => preview.head_roll_deg = v.float_val,
            _ => {}
        }
    }

    let avail = ui.available_size();
    let left_w = (avail.x * 0.24).clamp(235.0, 320.0);
    let right_w = (avail.x * 0.24).clamp(235.0, 320.0);
    let center_w = (avail.x - left_w - right_w - 16.0).max(340.0);
    let total_h = (avail.y - 4.0).max(340.0);

    ui.horizontal_top(|ui| {
        // ═══════════════════════════════════════════════════════════════
        // LEFT COLUMN: 3D Preview Viewport (top) + My Blueprint (bottom)
        // ═══════════════════════════════════════════════════════════════
        ui.vertical(|ui| {
            ui.set_min_width(left_w);
            ui.set_max_width(left_w);

            // Top: Skeletal Preview Viewport
            let vp_h = (total_h * 0.42).clamp(165.0, 270.0);
            let (vp_rect, _) = ui.allocate_exact_size(Vec2::new(left_w, vp_h), Sense::hover());
            draw_skeletal_preview_viewport(ui, vp_rect, sk, preview, &asset.name);

            // Transport bar directly beneath Preview Viewport (like UE5!)
            ui.horizontal(|ui| {
                if ui.small_button(if *playing { "❚❚" } else { "▶" }).clicked() {
                    *playing = !*playing;
                }
                if ui.small_button("⟲").on_hover_text("Reset Orbit").clicked() {
                    preview.yaw_orbit = 0.35;
                }
                ui.add(egui::DragValue::new(play_rate).range(0.1..=3.0).speed(0.05).prefix("x"));
                ui.checkbox(&mut preview.show_bones, "Bones");
            });

            // Bottom: My Blueprint panel
            let mb_h = (total_h - vp_h - 32.0).max(140.0);
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(6.0))
                .show(ui, |ui| {
                    ui.set_min_width(left_w - 12.0);
                    ui.set_max_width(left_w - 12.0);
                    ui.set_min_height(mb_h - 12.0);
                    ui.strong("📋 My Blueprint");
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("abp_my_blueprint_scroll").max_height(mb_h - 36.0).show(ui, |ui| {
                        ui.small(RichText::new("GRAPHS").color(Color32::from_gray(145)));
                        if ui.selectable_label(graph_ui.sub_graph == AbpSubGraph::EventGraph, "  ⚡ EventGraph").clicked() {
                            graph_ui.sub_graph = AbpSubGraph::EventGraph;
                            graph_ui.selected_node = None;
                            graph_ui.connecting_from = None;
                        }
                        ui.add_space(4.0);
                        ui.small(RichText::new("ANIMATION GRAPHS").color(Color32::from_gray(145)));
                        if ui.selectable_label(graph_ui.sub_graph == AbpSubGraph::AnimGraph, "  🏃 AnimGraph").clicked() {
                            graph_ui.sub_graph = AbpSubGraph::AnimGraph;
                            graph_ui.selected_node = None;
                            graph_ui.connecting_from = None;
                        }
                        ui.add_space(4.0);
                        ui.small(RichText::new("ANIMATION LAYERS").color(Color32::from_gray(145)));
                        for layer in &asset.anim_layers {
                            ui.small(format!("  🎭 {}", layer));
                        }
                        ui.add_space(4.0);
                        ui.small(RichText::new("FUNCTIONS").color(Color32::from_gray(145)));
                        for f in &asset.functions {
                            ui.small(format!("  ƒ {}", f));
                        }
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut graph_ui.new_func_name).hint_text("NewFunc").desired_width(115.0));
                            if ui.small_button("+").clicked() && !graph_ui.new_func_name.trim().is_empty() {
                                asset.functions.push(graph_ui.new_func_name.trim().to_string());
                                graph_ui.new_func_name.clear();
                            }
                        });
                        ui.add_space(4.0);
                        ui.small(RichText::new("VARIABLES").color(Color32::from_gray(145)));
                        let mut del_var: Option<usize> = None;
                        for (idx, v) in asset.variables.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let col = match v.kind.as_str() {
                                    "Bool" => AbpPinKind::Bool.color(),
                                    "Vector3" => AbpPinKind::Vector.color(),
                                    _ => AbpPinKind::Float.color(),
                                };
                                ui.colored_label(col, "●");
                                ui.small(&v.name);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("×").clicked() {
                                        del_var = Some(idx);
                                    }
                                });
                            });
                        }
                        if let Some(di) = del_var {
                            asset.variables.remove(di);
                        }
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut graph_ui.new_var_name).hint_text("NewVar").desired_width(92.0));
                            egui::ComboBox::from_id_salt("abp_new_var_type")
                                .width(55.0)
                                .selected_text(&graph_ui.new_var_kind)
                                .show_ui(ui, |ui| {
                                    for k in ["Float", "Bool", "Vector3"] {
                                        ui.selectable_value(&mut graph_ui.new_var_kind, k.into(), k);
                                    }
                                });
                            if ui.small_button("+").clicked() && !graph_ui.new_var_name.trim().is_empty() {
                                asset.variables.push(AbpVariable {
                                    name: graph_ui.new_var_name.trim().to_string(),
                                    category: "Default".into(),
                                    kind: graph_ui.new_var_kind.clone(),
                                    float_val: 0.0,
                                    bool_val: false,
                                });
                                graph_ui.new_var_name.clear();
                            }
                        });
                    });
                });
        });

        ui.add_space(6.0);

        // ═══════════════════════════════════════════════════════════════
        // CENTER COLUMN: Interactive Free-Form AnimGraph / EventGraph
        // ═══════════════════════════════════════════════════════════════
        ui.vertical(|ui| {
            ui.set_min_width(center_w);
            ui.set_max_width(center_w);

            // Breadcrumb & quick node spawner bar
            ui.horizontal_wrapped(|ui| {
                let gname = match graph_ui.sub_graph {
                    AbpSubGraph::AnimGraph => "AnimGraph",
                    AbpSubGraph::EventGraph => "EventGraph",
                };
                ui.strong(format!("🏃 {}  ›  {}", asset.name, gname));
                ui.separator();
                if graph_ui.sub_graph == AbpSubGraph::AnimGraph {
                    for (lbl, key) in [
                        ("+ StateMachine", "StateMachine"),
                        ("+ Slot", "Slot"),
                        ("+ LayeredBlend", "LayeredBlend"),
                        ("+ BlendBool", "BlendBool"),
                        ("+ BlendSpace", "BlendSpace"),
                        ("+ CachePose", "SaveCache"),
                        ("+ TwoBoneIK", "TwoBoneIK"),
                        ("+ ModifyBone", "ModifyBone"),
                    ] {
                        if ui.small_button(lbl).clicked() {
                            let p = [120.0 + (asset.next_node_id % 6) as f32 * 42.0, 120.0 + (asset.next_node_id % 4) as f32 * 45.0];
                            let nid = asset.spawn_node(AbpSubGraph::AnimGraph, key, p);
                            graph_ui.selected_node = Some(nid);
                        }
                    }
                } else {
                    for (lbl, key) in [
                        ("+ Branch", "Branch"),
                        ("+ SetVar", "SetVar"),
                        ("+ PlayMontage", "PlayMontage"),
                    ] {
                        if ui.small_button(lbl).clicked() {
                            let p = [140.0 + (asset.next_node_id % 6) as f32 * 42.0, 140.0 + (asset.next_node_id % 4) as f32 * 45.0];
                            let nid = asset.spawn_node(AbpSubGraph::EventGraph, key, p);
                            graph_ui.selected_node = Some(nid);
                        }
                    }
                }
                if let Some(sel) = graph_ui.selected_node {
                    if ui.small_button(RichText::new("🗑 Delete Node").color(Color32::from_rgb(235, 92, 92))).clicked() {
                        match graph_ui.sub_graph {
                            AbpSubGraph::AnimGraph => {
                                asset.anim_nodes.retain(|n| n.id != sel);
                                asset.anim_links.retain(|l| l.from_node != sel && l.to_node != sel);
                            }
                            AbpSubGraph::EventGraph => {
                                asset.event_nodes.retain(|n| n.id != sel);
                                asset.event_links.retain(|l| l.from_node != sel && l.to_node != sel);
                            }
                        }
                        graph_ui.selected_node = None;
                    }
                }
            });

            let canvas_h = (total_h - 32.0).max(280.0);
            draw_abp_node_canvas(ui, Vec2::new(center_w, canvas_h), asset, graph_ui);
        });

        ui.add_space(6.0);

        // ═══════════════════════════════════════════════════════════════
        // RIGHT COLUMN: Details (top) + Anim Preview Editor / Asset Browser (bottom)
        // ═══════════════════════════════════════════════════════════════
        ui.vertical(|ui| {
            ui.set_min_width(right_w);
            ui.set_max_width(right_w);

            // Top: Details
            let det_h = (total_h * 0.44).clamp(150.0, 260.0);
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(6.0))
                .show(ui, |ui| {
                    ui.set_min_width(right_w - 12.0);
                    ui.set_max_width(right_w - 12.0);
                    ui.set_min_height(det_h - 12.0);
                    ui.strong("⚙ Details & Target Skeletal Mesh");
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("abp_right_details").max_height(det_h - 36.0).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.small("Skeletal Mesh:");
                            egui::ComboBox::from_id_salt("abp_target_sk_combo")
                                .width(135.0)
                                .selected_text(&asset.target_skeletal_mesh)
                                .show_ui(ui, |ui| {
                                    for s in all_sks {
                                        if ui.selectable_label(asset.target_skeletal_mesh == s.name, &s.name).clicked() {
                                            asset.target_skeletal_mesh = s.name.clone();
                                            toast = Some(format!("🧍 Target Skeletal Mesh -> {}", s.name));
                                        }
                                    }
                                });
                        });
                        ui.small(format!("Parent Class: {}  ·  {}", asset.parent_class, graph_ui.compile_status));
                        ui.separator();
                        if let Some(sel_id) = graph_ui.selected_node {
                            let nodes = match graph_ui.sub_graph {
                                AbpSubGraph::AnimGraph => &mut asset.anim_nodes,
                                AbpSubGraph::EventGraph => &mut asset.event_nodes,
                            };
                            if let Some(n) = nodes.iter_mut().find(|n| n.id == sel_id) {
                                ui.strong(format!("Node: {}", n.title));
                                ui.horizontal(|ui| {
                                    ui.small("Title:");
                                    ui.text_edit_singleline(&mut n.title);
                                });
                                ui.horizontal(|ui| {
                                    ui.small("Param:");
                                    ui.text_edit_singleline(&mut n.param_text);
                                });
                                ui.add(egui::Slider::new(&mut n.param_float, 0.0..=5.0).text("Weight / Value"));
                            }
                        } else {
                            ui.small("Seleziona un nodo nel grafo per modificarne i parametri, oppure usa Anim Preview Editor qui sotto.");
                        }
                    });
                });

            ui.add_space(6.0);

            // Bottom: Anim Preview Editor | Asset Browser
            let bot_h = (total_h - det_h - 12.0).max(160.0);
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(6.0))
                .show(ui, |ui| {
                    ui.set_min_width(right_w - 12.0);
                    ui.set_max_width(right_w - 12.0);
                    ui.set_min_height(bot_h - 12.0);
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut graph_ui.right_bottom_tab, 0, "🎛 Anim Preview Editor");
                        ui.selectable_value(&mut graph_ui.right_bottom_tab, 1, "🎞 Asset Browser");
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("abp_right_bottom").max_height(bot_h - 38.0).show(ui, |ui| {
                        if graph_ui.right_bottom_tab == 0 {
                            for v in &mut asset.variables {
                                match v.kind.as_str() {
                                    "Bool" => {
                                        ui.checkbox(&mut v.bool_val, &v.name);
                                    }
                                    _ => {
                                        let range = if v.name.contains("Direction") || v.name.contains("Yaw") || v.name.contains("Turn") {
                                            -180.0..=180.0
                                        } else if v.name.contains("Roll") {
                                            -45.0..=45.0
                                        } else {
                                            0.0..=6.0
                                        };
                                        ui.add(egui::Slider::new(&mut v.float_val, range).text(&v.name));
                                    }
                                }
                            }
                        } else {
                            ui.small(format!("Animazioni di '{}':", sk.name));
                            for anim in &sk.animations {
                                ui.horizontal(|ui| {
                                    if ui.small_button("+ Node").on_hover_text("Inserisci Sequence Player nel grafo").clicked() {
                                        let p = [110.0 + (asset.next_node_id % 5) as f32 * 40.0, 110.0 + (asset.next_node_id % 4) as f32 * 44.0];
                                        let nid = asset.spawn_node(AbpSubGraph::AnimGraph, &anim.name, p);
                                        graph_ui.sub_graph = AbpSubGraph::AnimGraph;
                                        graph_ui.selected_node = Some(nid);
                                        preview.active_clip_label = anim.name.clone();
                                    }
                                    ui.small(format!("{} ({:.2}s)", anim.name, anim.duration_s));
                                });
                            }
                        }
                    });
                });
        });
    });

    toast
}

fn draw_abp_node_canvas(
    ui: &mut egui::Ui,
    size: Vec2,
    asset: &mut AnimBlueprintAsset,
    graph_ui: &mut AbpGraphUiState,
) {
    let (rect, canvas_resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect);

    // UE5 dark blueprint grid
    p.rect_filled(rect, Rounding::same(3.0), Color32::from_rgb(22, 24, 28));
    let step = (24.0 * graph_ui.zoom).clamp(12.0, 64.0);
    let mut gx = rect.left() + (graph_ui.pan.x % step);
    while gx < rect.right() {
        p.line_segment([Pos2::new(gx, rect.top()), Pos2::new(gx, rect.bottom())], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(54, 58, 66, 60)));
        gx += step;
    }
    let mut gy = rect.top() + (graph_ui.pan.y % step);
    while gy < rect.bottom() {
        p.line_segment([Pos2::new(rect.left(), gy), Pos2::new(rect.right(), gy)], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(54, 58, 66, 60)));
        gy += step;
    }

    // Watermark
    let wm = match graph_ui.sub_graph {
        AbpSubGraph::AnimGraph => "ANIMATION",
        AbpSubGraph::EventGraph => "EVENTGRAPH",
    };
    p.text(
        Pos2::new(rect.right() - 16.0, rect.bottom() - 14.0),
        Align2::RIGHT_BOTTOM,
        wm,
        FontId::proportional(26.0),
        Color32::from_rgba_unmultiplied(150, 155, 165, 42),
    );

    // Pan with right/middle drag, zoom with scroll
    if canvas_resp.dragged_by(egui::PointerButton::Secondary) || canvas_resp.dragged_by(egui::PointerButton::Middle) {
        graph_ui.pan += canvas_resp.drag_delta();
    }
    if canvas_resp.hovered() {
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll.abs() > 0.1 {
            graph_ui.zoom = (graph_ui.zoom * (1.0 + scroll * 0.0012)).clamp(0.55, 1.65);
        }
    }

    let origin = rect.min + graph_ui.pan;
    let z = graph_ui.zoom;

    let (nodes, links) = match graph_ui.sub_graph {
        AbpSubGraph::AnimGraph => (&mut asset.anim_nodes, &mut asset.anim_links),
        AbpSubGraph::EventGraph => (&mut asset.event_nodes, &mut asset.event_links),
    };

    // Helper closures to compute pin positions
    let out_pin_pos = |n: &AbpNode, idx: usize| -> Pos2 {
        Pos2::new(origin.x + (n.pos[0] + n.size[0] - 8.0) * z, origin.y + (n.pos[1] + 34.0 + idx as f32 * 18.0) * z)
    };
    let in_pin_pos = |n: &AbpNode, idx: usize| -> Pos2 {
        Pos2::new(origin.x + (n.pos[0] + 8.0) * z, origin.y + (n.pos[1] + 34.0 + idx as f32 * 18.0) * z)
    };

    // 1. Draw bezier links
    for l in links.iter() {
        let Some(from_n) = nodes.iter().find(|n| n.id == l.from_node) else { continue };
        let Some(to_n) = nodes.iter().find(|n| n.id == l.to_node) else { continue };
        let a = out_pin_pos(from_n, l.from_pin);
        let b = in_pin_pos(to_n, l.to_pin);
        let dx = ((b.x - a.x).abs() * 0.48).max(32.0 * z);
        let c1 = Pos2::new(a.x + dx, a.y);
        let c2 = Pos2::new(b.x - dx, b.y);
        let thick = if l.kind == AbpPinKind::Pose || l.kind == AbpPinKind::Exec { 3.0_f32 } else { 2.0_f32 };
        p.add(egui::epaint::CubicBezierShape::from_points_stroke(
            [a, c1, c2, b],
            false,
            Color32::TRANSPARENT,
            Stroke::new(thick, l.kind.color()),
        ));
    }

    // Active drag wire preview
    if let Some((fn_id, fp_idx, kind)) = graph_ui.connecting_from {
        if let Some(from_n) = nodes.iter().find(|n| n.id == fn_id) {
            if let Some(pointer) = ui.ctx().pointer_latest_pos() {
                let a = out_pin_pos(from_n, fp_idx);
                p.line_segment([a, pointer], Stroke::new(2.5_f32, kind.color()));
            }
        }
    }

    // 2. Draw & interact with nodes
    let mut new_link: Option<AbpLink> = None;
    for n in nodes.iter_mut() {
        let nr = Rect::from_min_size(
            Pos2::new(origin.x + n.pos[0] * z, origin.y + n.pos[1] * z),
            Vec2::new(n.size[0] * z, n.size[1] * z),
        );
        let n_resp = ui.interact(nr, ui.id().with(("abp_node", n.id)), Sense::click_and_drag());
        if n_resp.clicked() {
            graph_ui.selected_node = Some(n.id);
        }
        if n_resp.dragged_by(egui::PointerButton::Primary) {
            let d = n_resp.drag_delta() / z;
            n.pos[0] += d.x;
            n.pos[1] += d.y;
            graph_ui.selected_node = Some(n.id);
        }

        let is_sel = graph_ui.selected_node == Some(n.id);
        let h_col = Color32::from_rgb(n.header_rgb[0], n.header_rgb[1], n.header_rgb[2]);
        p.rect_filled(nr, Rounding::same(6.0 * z), Color32::from_rgba_unmultiplied(28, 31, 37, 238));
        let hdr = Rect::from_min_size(nr.min, Vec2::new(nr.width(), 22.0 * z));
        p.rect_filled(hdr, Rounding { nw: 6.0 * z, ne: 6.0 * z, sw: 0.0, se: 0.0 }, h_col);
        p.rect_stroke(
            nr,
            Rounding::same(6.0 * z),
            Stroke::new(if is_sel { 2.2_f32 } else { 1.0_f32 }, if is_sel { Color32::from_rgb(245, 192, 64) } else { Color32::from_rgb(66, 72, 82) }),
        );
        p.text(
            hdr.min + Vec2::new(7.0 * z, 11.0 * z),
            Align2::LEFT_CENTER,
            &n.title,
            FontId::proportional((10.5 * z).clamp(8.0, 16.0)),
            Color32::WHITE,
        );

        // Input pins
        for (pi, pin) in n.inputs.iter().enumerate() {
            let pp = in_pin_pos(n, pi);
            let pr = Rect::from_center_size(pp, Vec2::splat(14.0 * z));
            let presp = ui.interact(pr, ui.id().with(("abp_in", n.id, pi)), Sense::click());
            p.circle_filled(pp, 4.5 * z, pin.kind.color());
            p.text(
                pp + Vec2::new(8.0 * z, 0.0),
                Align2::LEFT_CENTER,
                &pin.name,
                FontId::proportional((9.5 * z).clamp(7.5, 14.0)),
                Color32::from_gray(220),
            );
            if presp.clicked() {
                if let Some((fn_id, fp_idx, kind)) = graph_ui.connecting_from.take() {
                    if fn_id != n.id {
                        new_link = Some(AbpLink {
                            from_node: fn_id,
                            from_pin: fp_idx,
                            to_node: n.id,
                            to_pin: pi,
                            kind,
                        });
                    }
                }
            }
        }

        // Output pins
        for (pi, pin) in n.outputs.iter().enumerate() {
            let pp = out_pin_pos(n, pi);
            let pr = Rect::from_center_size(pp, Vec2::splat(14.0 * z));
            let presp = ui.interact(pr, ui.id().with(("abp_out", n.id, pi)), Sense::click());
            p.circle_filled(pp, 4.5 * z, pin.kind.color());
            p.text(
                pp - Vec2::new(8.0 * z, 0.0),
                Align2::RIGHT_CENTER,
                &pin.name,
                FontId::proportional((9.5 * z).clamp(7.5, 14.0)),
                Color32::from_gray(220),
            );
            if presp.clicked() {
                graph_ui.connecting_from = Some((n.id, pi, pin.kind));
            }
        }
    }

    if let Some(nl) = new_link {
        links.retain(|l| !(l.to_node == nl.to_node && l.to_pin == nl.to_pin));
        links.push(nl);
    }

    if canvas_resp.clicked() {
        graph_ui.connecting_from = None;
    }
}
