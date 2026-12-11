//! Physical & Functional Material System (beyond PBR).
//! Combines modern PBR rendering properties with real-world physical & functional surface data
//! (metal, wood, plastic, iron, paper, dirt, fluid, rock, glass, flesh, rubber).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PhysicalSurfaceType {
    Metal,
    Iron,
    Wood,
    Plastic,
    Paper,
    Dirt,
    Fluid,
    Rock,
    Glass,
    Flesh,
    Rubber,
    Custom,
    // Append new variants to preserve compact binary serialization indices.
    Copper,
    SoftPlastic,
    Cardboard,
    Aluminum,
    Concrete,
    ReinforcedConcrete,
    Brick,
    Stone,
    Marble,
    Tuff,
    TemperedGlass,
    Ceramic,
    WoodLight,
    WoodHard,
    Sand,
    Gravel,
    Asphalt,
    AsphaltWet,
    Grass,
    Mud,
    Snow,
    Ice,
    Water,
    StructuralSteel,
    HighStrengthSteel,
    LaminatedGlass,
    CarbonFiber,
    Fiberglass,
    Polycarbonate,
    Leather,
    FoamPadding,
    TireRubber,
    Fabric,
}

impl PhysicalSurfaceType {
    pub const ALL: [Self; 45] = [
        Self::Metal,
        Self::Iron,
        Self::Wood,
        Self::Plastic,
        Self::Paper,
        Self::Dirt,
        Self::Fluid,
        Self::Rock,
        Self::Glass,
        Self::Flesh,
        Self::Rubber,
        Self::Custom,
        Self::Copper,
        Self::SoftPlastic,
        Self::Cardboard,
        Self::Aluminum,
        Self::Concrete,
        Self::ReinforcedConcrete,
        Self::Brick,
        Self::Stone,
        Self::Marble,
        Self::Tuff,
        Self::TemperedGlass,
        Self::Ceramic,
        Self::WoodLight,
        Self::WoodHard,
        Self::Sand,
        Self::Gravel,
        Self::Asphalt,
        Self::AsphaltWet,
        Self::Grass,
        Self::Mud,
        Self::Snow,
        Self::Ice,
        Self::Water,
        Self::StructuralSteel,
        Self::HighStrengthSteel,
        Self::LaminatedGlass,
        Self::CarbonFiber,
        Self::Fiberglass,
        Self::Polycarbonate,
        Self::Leather,
        Self::FoamPadding,
        Self::TireRubber,
        Self::Fabric,
    ];

    /// Parses enum labels and asset-friendly spellings such as `asphalt_wet` or `Tire Rubber`.
    pub fn from_name(name: &str) -> Option<Self> {
        let mut normalized = [0u8; 32];
        let mut len = 0;
        for byte in name.bytes().filter(u8::is_ascii_alphanumeric) {
            if len == normalized.len() {
                return None;
            }
            normalized[len] = byte.to_ascii_lowercase();
            len += 1;
        }
        Some(match &normalized[..len] {
            b"metal" => Self::Metal,
            b"iron" => Self::Iron,
            b"wood" => Self::Wood,
            b"plastic" => Self::Plastic,
            b"paper" => Self::Paper,
            b"dirt" => Self::Dirt,
            b"fluid" => Self::Fluid,
            b"rock" => Self::Rock,
            b"glass" => Self::Glass,
            b"flesh" => Self::Flesh,
            b"rubber" => Self::Rubber,
            b"custom" => Self::Custom,
            b"copper" => Self::Copper,
            b"softplastic" => Self::SoftPlastic,
            b"cardboard" => Self::Cardboard,
            b"aluminum" => Self::Aluminum,
            b"concrete" => Self::Concrete,
            b"reinforcedconcrete" => Self::ReinforcedConcrete,
            b"brick" => Self::Brick,
            b"stone" => Self::Stone,
            b"marble" => Self::Marble,
            b"tuff" => Self::Tuff,
            b"temperedglass" => Self::TemperedGlass,
            b"ceramic" => Self::Ceramic,
            b"woodlight" => Self::WoodLight,
            b"woodhard" => Self::WoodHard,
            b"sand" => Self::Sand,
            b"gravel" => Self::Gravel,
            b"asphalt" => Self::Asphalt,
            b"asphaltwet" => Self::AsphaltWet,
            b"grass" => Self::Grass,
            b"mud" => Self::Mud,
            b"snow" => Self::Snow,
            b"ice" => Self::Ice,
            b"water" => Self::Water,
            b"structuralsteel" => Self::StructuralSteel,
            b"highstrengthsteel" => Self::HighStrengthSteel,
            b"laminatedglass" => Self::LaminatedGlass,
            b"carbonfiber" => Self::CarbonFiber,
            b"fiberglass" => Self::Fiberglass,
            b"polycarbonate" => Self::Polycarbonate,
            b"leather" => Self::Leather,
            b"foampadding" => Self::FoamPadding,
            b"tirerubber" => Self::TireRubber,
            b"fabric" => Self::Fabric,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicalSurfaceProperties {
    pub surface_type: PhysicalSurfaceType,
    /// Density in kg/m^3 (e.g. Water=1000, Wood=700, Iron=7874, Rock=2600).
    pub density_kg_m3: f32,
    /// Coulomb friction coefficient (0.0..2.0).
    pub friction: f32,
    /// Bounciness / restitution (0.0..1.0).
    pub restitution: f32,
    /// 0.0 = fireproof, 1.0 = highly flammable (e.g. paper/dry wood).
    pub flammability: f32,
    /// Electrical conductivity (0.0..1.0).
    pub conductivity: f32,
    /// Structural hardness / bullet & impact penetration resistance (0.0..1.0).
    pub penetration_resistance: f32,
    /// Fluid viscosity (only meaningful for `Fluid`, 0.0 = air, 0.001 = water, 1.0 = mud/lava).
    pub viscosity: f32,
    /// Surface wetness (0.0..1.0) - dynamically lowers roughness and friction.
    pub wetness: f32,
    /// Acoustic/MetaSound impact & footstep tag (e.g. "impact_metal", "footstep_wood").
    pub acoustic_tag: String,
}

pub type MatNodeId = Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MaterialBlendMode {
    #[default]
    Opaque,
    Masked,
    Translucent,
    Additive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MaterialShadingModel {
    #[default]
    DefaultLit,
    Unlit,
    Subsurface,
    ClearCoat,
    TwoSidedFoliage,
    /// Generic stylized anime/cel-shaded PBR shading model (quantized bands, colored shadows, rim light, ink edge).
    StylizedAnime,
    /// Procedural atmospheric Sky Dome (day/night Rayleigh gradient, twinkling starfield, moon/sun disc & clouds).
    SkyDome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatPinType {
    Scalar,
    Color,
    Uv,
    Any,
}

#[derive(Debug, Clone)]
pub struct MatPinDef {
    pub name: &'static str,
    pub label: &'static str,
    pub pin_type: MatPinType,
}

impl MatPinDef {
    pub const fn new(name: &'static str, label: &'static str, pin_type: MatPinType) -> Self {
        Self {
            name,
            label,
            pin_type,
        }
    }
}

/// Unreal Engine 5-style Material Expression Nodes (evaluated live into PBR + Physical properties).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MatNodeKind {
    // Master Output Node
    MasterOutput,

    // Constants & Exposed Parameters (Material Instance overridable!)
    ConstantScalar(f32),
    Constant2Vector([f32; 2]),
    Constant3Color([f32; 3]),
    Constant4Vector([f32; 4]),
    ScalarParam {
        name: String,
        value: f32,
    },
    VectorParam {
        name: String,
        value: [f32; 3],
    },
    StaticSwitchParam {
        name: String,
        value: bool,
    },
    TextureSample {
        path: String,
        uv_tiling: f32,
    },

    // Math, Vector & Color Operations
    Add,
    Subtract,
    Multiply,
    Divide,
    Lerp,
    OneMinus,
    Abs,
    Frac,
    Floor,
    Ceil,
    Min,
    Max,
    Saturate,
    SmoothStep {
        min: f32,
        max: f32,
    },
    Clamp {
        min: f32,
        max: f32,
    },
    Power,
    DotProduct,
    Normalize,
    AppendVector,
    ComponentMask {
        r: bool,
        g: bool,
        b: bool,
    },
    Fresnel {
        exponent: f32,
        base_reflect: f32,
    },
    Desaturate {
        fraction: f32,
    },
    HueShift {
        degrees: f32,
    },
    FlattenNormal {
        flatness: f32,
    },
    BlackBody {
        temperature_k: f32,
    },

    // Procedural, Coordinates, World & Animated Expressions
    Time {
        speed: f32,
    },
    Sine,
    Cosine,
    Noise {
        scale: f32,
    },
    VoronoiNoise {
        scale: f32,
    },
    CheckerPattern {
        scale: f32,
    },
    Panner {
        speed_u: f32,
        speed_v: f32,
    },
    Rotator {
        speed: f32,
        center_u: f32,
        center_v: f32,
    },
    TexCoord {
        u_tiling: f32,
        v_tiling: f32,
    },
    WorldPosition,
    VertexNormalWS,
    CameraVectorWS,
}

impl MatNodeKind {
    pub fn pins(&self) -> (Vec<MatPinDef>, Vec<MatPinDef>) {
        use MatPinType::*;
        match self {
            Self::MasterOutput => (
                vec![
                    MatPinDef::new("base_color", "Base Color", Color),
                    MatPinDef::new("metallic", "Metallic", Scalar),
                    MatPinDef::new("roughness", "Roughness", Scalar),
                    MatPinDef::new("emissive", "Emissive Color", Color),
                    MatPinDef::new("emissive_str", "Emissive Str", Scalar),
                    MatPinDef::new("opacity", "Opacity", Scalar),
                    MatPinDef::new("normal", "Normal", Color),
                    MatPinDef::new("wpo", "World Position Offset", Color),
                    MatPinDef::new("ao", "Ambient Occlusion", Scalar),
                    MatPinDef::new("wetness", "Wetness (Phys)", Scalar),
                ],
                vec![],
            ),
            Self::ConstantScalar(_) | Self::ScalarParam { .. } | Self::Time { .. } => {
                (vec![], vec![MatPinDef::new("out", "Out", Scalar)])
            }
            Self::Constant2Vector(_) => (
                vec![],
                vec![
                    MatPinDef::new("uv", "RG", Uv),
                    MatPinDef::new("r", "R", Scalar),
                    MatPinDef::new("g", "G", Scalar),
                ],
            ),
            Self::Constant3Color(_)
            | Self::VectorParam { .. }
            | Self::WorldPosition
            | Self::VertexNormalWS
            | Self::CameraVectorWS => (
                vec![],
                vec![
                    MatPinDef::new("rgb", "RGB", Color),
                    MatPinDef::new("r", "R", Scalar),
                    MatPinDef::new("g", "G", Scalar),
                    MatPinDef::new("b", "B", Scalar),
                ],
            ),
            Self::Constant4Vector(_) => (
                vec![],
                vec![
                    MatPinDef::new("rgb", "RGB", Color),
                    MatPinDef::new("r", "R", Scalar),
                    MatPinDef::new("g", "G", Scalar),
                    MatPinDef::new("b", "B", Scalar),
                    MatPinDef::new("a", "A", Scalar),
                ],
            ),
            Self::StaticSwitchParam { .. } => (
                vec![
                    MatPinDef::new("true_in", "True", Any),
                    MatPinDef::new("false_in", "False", Any),
                ],
                vec![MatPinDef::new("out", "Out", Any)],
            ),
            Self::TextureSample { .. } => (
                vec![MatPinDef::new("uv", "UVs", Uv)],
                vec![
                    MatPinDef::new("rgb", "RGB", Color),
                    MatPinDef::new("r", "R", Scalar),
                    MatPinDef::new("a", "A", Scalar),
                ],
            ),
            Self::TexCoord { .. } => (vec![], vec![MatPinDef::new("uv", "UV", Uv)]),
            Self::Panner { .. } | Self::Rotator { .. } => (
                vec![
                    MatPinDef::new("uv", "Coord", Uv),
                    MatPinDef::new("time", "Time", Scalar),
                ],
                vec![MatPinDef::new("uv", "UV", Uv)],
            ),
            Self::Add
            | Self::Subtract
            | Self::Multiply
            | Self::Divide
            | Self::Min
            | Self::Max
            | Self::AppendVector => (
                vec![MatPinDef::new("a", "A", Any), MatPinDef::new("b", "B", Any)],
                vec![MatPinDef::new("out", "Out", Any)],
            ),
            Self::DotProduct => (
                vec![
                    MatPinDef::new("a", "A", Color),
                    MatPinDef::new("b", "B", Color),
                ],
                vec![MatPinDef::new("out", "Dot", Scalar)],
            ),
            Self::Lerp => (
                vec![
                    MatPinDef::new("a", "A", Any),
                    MatPinDef::new("b", "B", Any),
                    MatPinDef::new("alpha", "Alpha", Scalar),
                ],
                vec![MatPinDef::new("out", "Out", Any)],
            ),
            Self::OneMinus
            | Self::Abs
            | Self::Frac
            | Self::Floor
            | Self::Ceil
            | Self::Saturate
            | Self::SmoothStep { .. }
            | Self::Clamp { .. }
            | Self::Sine
            | Self::Cosine
            | Self::Normalize
            | Self::ComponentMask { .. } => (
                vec![MatPinDef::new("a", "In", Any)],
                vec![MatPinDef::new("out", "Out", Any)],
            ),
            Self::Power => (
                vec![
                    MatPinDef::new("base", "Base", Any),
                    MatPinDef::new("exp", "Exp", Scalar),
                ],
                vec![MatPinDef::new("out", "Out", Any)],
            ),
            Self::Fresnel { .. } => (
                vec![MatPinDef::new("exp", "Exp", Scalar)],
                vec![MatPinDef::new("out", "Fresnel", Scalar)],
            ),
            Self::Desaturate { .. } | Self::HueShift { .. } | Self::FlattenNormal { .. } => (
                vec![
                    MatPinDef::new("rgb", "Color", Color),
                    MatPinDef::new("amount", "Amount", Scalar),
                ],
                vec![MatPinDef::new("rgb", "RGB", Color)],
            ),
            Self::BlackBody { .. } => (
                vec![MatPinDef::new("temp", "Temp (K)", Scalar)],
                vec![MatPinDef::new("rgb", "RGB", Color)],
            ),
            Self::Noise { .. } | Self::VoronoiNoise { .. } | Self::CheckerPattern { .. } => (
                vec![MatPinDef::new("uv", "UV", Uv)],
                vec![MatPinDef::new("out", "Mask", Scalar)],
            ),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatNode {
    pub id: Uuid,
    pub title: String,
    pub position: [f32; 2],
    pub kind: MatNodeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatLink {
    pub from_node: Uuid,
    pub from_pin: String,
    pub to_node: Uuid,
    pub to_pin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatComment {
    pub id: Uuid,
    pub title: String,
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub color: [u8; 3],
}

/// Complete serializable & evaluatable UE5 Material Node Graph.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MaterialGraph {
    pub nodes: Vec<MatNode>,
    pub links: Vec<MatLink>,
    #[serde(default)]
    pub comments: Vec<MatComment>,
}

impl MaterialGraph {
    pub fn add_node(&mut self, title: impl Into<String>, pos: [f32; 2], kind: MatNodeKind) -> Uuid {
        let id = Uuid::new_v4();
        self.nodes.push(MatNode {
            id,
            title: title.into(),
            position: pos,
            kind,
        });
        id
    }

    pub fn connect(&mut self, from_node: Uuid, from_pin: &str, to_node: Uuid, to_pin: &str) {
        if from_node == to_node {
            return;
        }
        // Single input connection per target pin (UE5 behavior)
        self.links
            .retain(|l| !(l.to_node == to_node && l.to_pin == to_pin));
        self.links.push(MatLink {
            from_node,
            from_pin: from_pin.to_string(),
            to_node,
            to_pin: to_pin.to_string(),
        });
    }

    pub fn disconnect_pin(&mut self, node_id: Uuid, pin_name: &str) {
        self.links.retain(|l| {
            !((l.from_node == node_id && l.from_pin == pin_name)
                || (l.to_node == node_id && l.to_pin == pin_name))
        });
    }

    pub fn add_comment(
        &mut self,
        title: impl Into<String>,
        pos: [f32; 2],
        size: [f32; 2],
        color: [u8; 3],
    ) -> Uuid {
        let id = Uuid::new_v4();
        self.comments.push(MatComment {
            id,
            title: title.into(),
            position: pos,
            size,
            color,
        });
        id
    }

    /// Creates a clean default UE5 Material Graph wired to `MasterOutput` matching the Material's current values.
    pub fn default_for_material(m: &Material) -> Self {
        let mut g = Self::default();
        let master = g.add_node(m.name.clone(), [320.0, 40.0], MatNodeKind::MasterOutput);
        let c_base = g.add_node(
            "BaseColor",
            [40.0, 20.0],
            MatNodeKind::VectorParam {
                name: "BaseColor".into(),
                value: [m.base_color[0], m.base_color[1], m.base_color[2]],
            },
        );
        let c_met = g.add_node(
            "Metallic",
            [40.0, 130.0],
            MatNodeKind::ScalarParam {
                name: "Metallic".into(),
                value: m.metallic,
            },
        );
        let c_rgh = g.add_node(
            "Roughness",
            [40.0, 210.0],
            MatNodeKind::ScalarParam {
                name: "Roughness".into(),
                value: m.roughness,
            },
        );
        g.connect(c_base, "rgb", master, "base_color");
        g.connect(c_met, "out", master, "metallic");
        g.connect(c_rgh, "out", master, "roughness");
        if m.emissive_strength > 0.01 {
            let c_em = g.add_node(
                "EmissiveColor",
                [40.0, 290.0],
                MatNodeKind::VectorParam {
                    name: "EmissiveColor".into(),
                    value: m.emissive,
                },
            );
            let c_es = g.add_node(
                "EmissiveStrength",
                [40.0, 390.0],
                MatNodeKind::ScalarParam {
                    name: "EmissiveStrength".into(),
                    value: m.emissive_strength,
                },
            );
            g.connect(c_em, "rgb", master, "emissive");
            g.connect(c_es, "out", master, "emissive_str");
        }
        g.add_comment(
            "Base PBR Parameters",
            [22.0, -14.0],
            [225.0, 290.0],
            [46, 118, 82],
        );
        g
    }

    fn eval_node_rgb(
        &self,
        node_id: Uuid,
        pin: &str,
        time_secs: f32,
        depth: usize,
    ) -> Option<[f32; 3]> {
        if depth > 24 {
            return None;
        }
        let node = self.nodes.iter().find(|n| n.id == node_id)?;
        match &node.kind {
            MatNodeKind::ConstantScalar(v) => Some([*v, *v, *v]),
            MatNodeKind::Constant2Vector(rg) => match pin {
                "r" => Some([rg[0]; 3]),
                "g" => Some([rg[1]; 3]),
                _ => Some([rg[0], rg[1], 0.0]),
            },
            MatNodeKind::ScalarParam { value, .. } => Some([*value, *value, *value]),
            MatNodeKind::Constant3Color(rgb) | MatNodeKind::VectorParam { value: rgb, .. } => {
                match pin {
                    "r" => Some([rgb[0], rgb[0], rgb[0]]),
                    "g" => Some([rgb[1], rgb[1], rgb[1]]),
                    "b" => Some([rgb[2], rgb[2], rgb[2]]),
                    _ => Some(*rgb),
                }
            }
            MatNodeKind::Constant4Vector(rgba) => match pin {
                "r" => Some([rgba[0]; 3]),
                "g" => Some([rgba[1]; 3]),
                "b" => Some([rgba[2]; 3]),
                "a" => Some([rgba[3]; 3]),
                _ => Some([rgba[0], rgba[1], rgba[2]]),
            },
            MatNodeKind::StaticSwitchParam { value, .. } => {
                if *value {
                    self.eval_input_rgb(node_id, "true_in", time_secs, depth + 1)
                } else {
                    self.eval_input_rgb(node_id, "false_in", time_secs, depth + 1)
                }
            }
            MatNodeKind::WorldPosition => Some([0.0, 1.0, 0.0]),
            MatNodeKind::VertexNormalWS => Some([0.0, 1.0, 0.0]),
            MatNodeKind::CameraVectorWS => Some([0.0, 0.0, -1.0]),
            MatNodeKind::TextureSample { .. } => {
                // Procedural preview tint when sampled inside graph
                let uv = self
                    .eval_input_rgb(node_id, "uv", time_secs, depth + 1)
                    .unwrap_or([0.5, 0.5, 0.0]);
                let p = ((uv[0] * 6.0).sin() * (uv[1] * 6.0).cos() * 0.12 + 0.88).clamp(0.0, 1.0);
                Some([p, p, p])
            }
            MatNodeKind::TexCoord { u_tiling, v_tiling } => {
                Some([*u_tiling * 0.5, *v_tiling * 0.5, 0.0])
            }
            MatNodeKind::Panner { speed_u, speed_v } => {
                let uv = self
                    .eval_input_rgb(node_id, "uv", time_secs, depth + 1)
                    .unwrap_or([0.5, 0.5, 0.0]);
                let t = self
                    .eval_input_scalar(node_id, "time", time_secs, depth + 1)
                    .unwrap_or(time_secs);
                Some([
                    (uv[0] + speed_u * t).fract(),
                    (uv[1] + speed_v * t).fract(),
                    0.0,
                ])
            }
            MatNodeKind::Time { speed } => {
                let t = time_secs * *speed;
                Some([t, t, t])
            }
            MatNodeKind::Sine => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([time_secs; 3]);
                Some([
                    a[0].sin() * 0.5 + 0.5,
                    a[1].sin() * 0.5 + 0.5,
                    a[2].sin() * 0.5 + 0.5,
                ])
            }
            MatNodeKind::Noise { scale } => {
                let uv = self
                    .eval_input_rgb(node_id, "uv", time_secs, depth + 1)
                    .unwrap_or([0.5, 0.5, 0.0]);
                let v =
                    (((uv[0] * scale).sin() * (uv[1] * scale).cos()) * 0.5 + 0.5).clamp(0.0, 1.0);
                Some([v, v, v])
            }
            MatNodeKind::CheckerPattern { scale } => {
                let uv = self
                    .eval_input_rgb(node_id, "uv", time_secs, depth + 1)
                    .unwrap_or([0.5, 0.5, 0.0]);
                let c =
                    (((uv[0] * scale).floor() as i32 + (uv[1] * scale).floor() as i32) & 1) as f32;
                Some([c, c, c])
            }
            MatNodeKind::Add => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                let b = self
                    .eval_input_rgb(node_id, "b", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([a[0] + b[0], a[1] + b[1], a[2] + b[2]])
            }
            MatNodeKind::Subtract => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                let b = self
                    .eval_input_rgb(node_id, "b", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
            }
            MatNodeKind::Multiply => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([1.0; 3]);
                let b = self
                    .eval_input_rgb(node_id, "b", time_secs, depth + 1)
                    .unwrap_or([1.0; 3]);
                Some([a[0] * b[0], a[1] * b[1], a[2] * b[2]])
            }
            MatNodeKind::Divide => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                let b = self
                    .eval_input_rgb(node_id, "b", time_secs, depth + 1)
                    .unwrap_or([1.0; 3]);
                Some([
                    if b[0].abs() > 1e-5 { a[0] / b[0] } else { 0.0 },
                    if b[1].abs() > 1e-5 { a[1] / b[1] } else { 0.0 },
                    if b[2].abs() > 1e-5 { a[2] / b[2] } else { 0.0 },
                ])
            }
            MatNodeKind::Lerp => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                let b = self
                    .eval_input_rgb(node_id, "b", time_secs, depth + 1)
                    .unwrap_or([1.0; 3]);
                let t = self
                    .eval_input_scalar(node_id, "alpha", time_secs, depth + 1)
                    .unwrap_or(0.5)
                    .clamp(0.0, 1.0);
                Some([
                    a[0] + (b[0] - a[0]) * t,
                    a[1] + (b[1] - a[1]) * t,
                    a[2] + (b[2] - a[2]) * t,
                ])
            }
            MatNodeKind::OneMinus => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([1.0 - a[0], 1.0 - a[1], 1.0 - a[2]])
            }
            MatNodeKind::Clamp { min, max } => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([
                    a[0].clamp(*min, *max),
                    a[1].clamp(*min, *max),
                    a[2].clamp(*min, *max),
                ])
            }
            MatNodeKind::Power => {
                let a = self
                    .eval_input_rgb(node_id, "base", time_secs, depth + 1)
                    .unwrap_or([0.5; 3]);
                let e = self
                    .eval_input_scalar(node_id, "exp", time_secs, depth + 1)
                    .unwrap_or(2.0);
                Some([
                    a[0].max(0.0).powf(e),
                    a[1].max(0.0).powf(e),
                    a[2].max(0.0).powf(e),
                ])
            }
            MatNodeKind::Fresnel {
                exponent,
                base_reflect,
            } => {
                let exp = self
                    .eval_input_scalar(node_id, "exp", time_secs, depth + 1)
                    .unwrap_or(*exponent);
                let f = (base_reflect + (1.0 - base_reflect) * 0.45_f32.powf(exp.max(0.1)))
                    .clamp(0.0, 1.0);
                Some([f, f, f])
            }
            MatNodeKind::Desaturate { fraction } => {
                let c = self
                    .eval_input_rgb(node_id, "rgb", time_secs, depth + 1)
                    .unwrap_or([0.5; 3]);
                let f = self
                    .eval_input_scalar(node_id, "amount", time_secs, depth + 1)
                    .unwrap_or(*fraction)
                    .clamp(0.0, 1.0);
                let luma = c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114;
                Some([
                    c[0] + (luma - c[0]) * f,
                    c[1] + (luma - c[1]) * f,
                    c[2] + (luma - c[2]) * f,
                ])
            }
            MatNodeKind::HueShift { degrees } => {
                let c = self
                    .eval_input_rgb(node_id, "rgb", time_secs, depth + 1)
                    .unwrap_or([0.8, 0.2, 0.2]);
                let deg = self
                    .eval_input_scalar(node_id, "amount", time_secs, depth + 1)
                    .unwrap_or(*degrees);
                let rad = deg.to_radians();
                let cos_a = rad.cos();
                let sin_a = rad.sin();
                let r = (c[0] * (cos_a + (1.0 - cos_a) / 3.0)
                    + c[1] * ((1.0 - cos_a) / 3.0 - (1.0 / 3.0_f32).sqrt() * sin_a)
                    + c[2] * ((1.0 - cos_a) / 3.0 + (1.0 / 3.0_f32).sqrt() * sin_a))
                    .clamp(0.0, 1.0);
                let g = (c[0] * ((1.0 - cos_a) / 3.0 + (1.0 / 3.0_f32).sqrt() * sin_a)
                    + c[1] * (cos_a + (1.0 - cos_a) / 3.0)
                    + c[2] * ((1.0 - cos_a) / 3.0 - (1.0 / 3.0_f32).sqrt() * sin_a))
                    .clamp(0.0, 1.0);
                let b = (c[0] * ((1.0 - cos_a) / 3.0 - (1.0 / 3.0_f32).sqrt() * sin_a)
                    + c[1] * ((1.0 - cos_a) / 3.0 + (1.0 / 3.0_f32).sqrt() * sin_a)
                    + c[2] * (cos_a + (1.0 - cos_a) / 3.0))
                    .clamp(0.0, 1.0);
                Some([r, g, b])
            }
            MatNodeKind::Cosine => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([time_secs; 3]);
                Some([
                    a[0].cos() * 0.5 + 0.5,
                    a[1].cos() * 0.5 + 0.5,
                    a[2].cos() * 0.5 + 0.5,
                ])
            }
            MatNodeKind::Abs => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([a[0].abs(), a[1].abs(), a[2].abs()])
            }
            MatNodeKind::Frac => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([a[0].fract().abs(), a[1].fract().abs(), a[2].fract().abs()])
            }
            MatNodeKind::Floor => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([a[0].floor(), a[1].floor(), a[2].floor()])
            }
            MatNodeKind::Ceil => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([a[0].ceil(), a[1].ceil(), a[2].ceil()])
            }
            MatNodeKind::Min => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                let b = self
                    .eval_input_rgb(node_id, "b", time_secs, depth + 1)
                    .unwrap_or([1.0; 3]);
                Some([a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])])
            }
            MatNodeKind::Max => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                let b = self
                    .eval_input_rgb(node_id, "b", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])])
            }
            MatNodeKind::Saturate => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([
                    a[0].clamp(0.0, 1.0),
                    a[1].clamp(0.0, 1.0),
                    a[2].clamp(0.0, 1.0),
                ])
            }
            MatNodeKind::SmoothStep { min, max } => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.5; 3]);
                let denom = (max - min).max(1e-5);
                let ss = |x: f32| {
                    let t = ((x - min) / denom).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                };
                Some([ss(a[0]), ss(a[1]), ss(a[2])])
            }
            MatNodeKind::DotProduct => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0, 1.0, 0.0]);
                let b = self
                    .eval_input_rgb(node_id, "b", time_secs, depth + 1)
                    .unwrap_or([0.0, 1.0, 0.0]);
                let d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                Some([d, d, d])
            }
            MatNodeKind::Normalize => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0, 1.0, 0.0]);
                let len = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-5);
                Some([a[0] / len, a[1] / len, a[2] / len])
            }
            MatNodeKind::AppendVector => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                let b = self
                    .eval_input_rgb(node_id, "b", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([a[0], a[1], b[0]])
            }
            MatNodeKind::ComponentMask { r, g, b } => {
                let a = self
                    .eval_input_rgb(node_id, "a", time_secs, depth + 1)
                    .unwrap_or([0.0; 3]);
                Some([
                    if *r { a[0] } else { 0.0 },
                    if *g { a[1] } else { 0.0 },
                    if *b { a[2] } else { 0.0 },
                ])
            }
            MatNodeKind::Rotator {
                speed,
                center_u,
                center_v,
            } => {
                let uv = self
                    .eval_input_rgb(node_id, "uv", time_secs, depth + 1)
                    .unwrap_or([0.5, 0.5, 0.0]);
                let t = self
                    .eval_input_scalar(node_id, "time", time_secs, depth + 1)
                    .unwrap_or(time_secs)
                    * *speed;
                let du = uv[0] - center_u;
                let dv = uv[1] - center_v;
                let (s, c) = t.sin_cos();
                Some([center_u + du * c - dv * s, center_v + du * s + dv * c, 0.0])
            }
            MatNodeKind::FlattenNormal { flatness } => {
                let n = self
                    .eval_input_rgb(node_id, "rgb", time_secs, depth + 1)
                    .unwrap_or([0.5, 0.5, 1.0]);
                let f = self
                    .eval_input_scalar(node_id, "amount", time_secs, depth + 1)
                    .unwrap_or(*flatness)
                    .clamp(0.0, 1.0);
                Some([
                    n[0] + (0.5 - n[0]) * f,
                    n[1] + (0.5 - n[1]) * f,
                    n[2] + (1.0 - n[2]) * f,
                ])
            }
            MatNodeKind::BlackBody { temperature_k } => {
                let k = self
                    .eval_input_scalar(node_id, "temp", time_secs, depth + 1)
                    .unwrap_or(*temperature_k)
                    .clamp(800.0, 12000.0)
                    / 100.0;
                let r = if k <= 66.0 {
                    1.0
                } else {
                    (1.292936 * (k - 60.0).powf(-0.133205)).clamp(0.0, 1.0)
                };
                let g = if k <= 66.0 {
                    (0.39008 * k.ln() - 0.63184).clamp(0.0, 1.0)
                } else {
                    (1.12989 * (k - 60.0).powf(-0.075515)).clamp(0.0, 1.0)
                };
                let b = if k >= 66.0 {
                    1.0
                } else if k <= 19.0 {
                    0.0
                } else {
                    (0.54321 * (k - 10.0).ln() - 1.19625).clamp(0.0, 1.0)
                };
                Some([r, g, b])
            }
            MatNodeKind::VoronoiNoise { scale } => {
                let uv = self
                    .eval_input_rgb(node_id, "uv", time_secs, depth + 1)
                    .unwrap_or([0.5, 0.5, 0.0]);
                let fx = (uv[0] * scale).fract() - 0.5;
                let fy = (uv[1] * scale).fract() - 0.5;
                let cell = ((fx * fx + fy * fy).sqrt() * 1.414).clamp(0.0, 1.0);
                Some([cell, cell, cell])
            }
            MatNodeKind::MasterOutput => None,
        }
    }

    fn eval_input_rgb(
        &self,
        to_node: Uuid,
        to_pin: &str,
        time_secs: f32,
        depth: usize,
    ) -> Option<[f32; 3]> {
        let link = self
            .links
            .iter()
            .find(|l| l.to_node == to_node && l.to_pin == to_pin)?;
        self.eval_node_rgb(link.from_node, &link.from_pin, time_secs, depth)
    }

    fn eval_input_scalar(
        &self,
        to_node: Uuid,
        to_pin: &str,
        time_secs: f32,
        depth: usize,
    ) -> Option<f32> {
        self.eval_input_rgb(to_node, to_pin, time_secs, depth)
            .map(|c| c[0])
    }

    /// Evaluates the Material Graph into the target `Material` PBR + Physical properties!
    pub fn evaluate_into_material(&self, mat: &mut Material, time_secs: f32) {
        let Some(master) = self
            .nodes
            .iter()
            .find(|n| matches!(n.kind, MatNodeKind::MasterOutput))
        else {
            return;
        };
        let mid = master.id;
        if let Some(rgb) = self.eval_input_rgb(mid, "base_color", time_secs, 0) {
            mat.base_color = [
                rgb[0].clamp(0.0, 1.0),
                rgb[1].clamp(0.0, 1.0),
                rgb[2].clamp(0.0, 1.0),
                mat.opacity,
            ];
        }
        // If BaseColor is directly linked from a TextureSample, also sync `albedo_texture`!
        if let Some(link) = self
            .links
            .iter()
            .find(|l| l.to_node == mid && l.to_pin == "base_color")
        {
            if let Some(MatNodeKind::TextureSample { path, .. }) = self
                .nodes
                .iter()
                .find(|n| n.id == link.from_node)
                .map(|n| &n.kind)
            {
                if !path.is_empty() {
                    mat.albedo_texture = Some(path.clone());
                }
            }
        }
        if let Some(v) = self.eval_input_scalar(mid, "metallic", time_secs, 0) {
            mat.metallic = v.clamp(0.0, 1.0);
        }
        if let Some(v) = self.eval_input_scalar(mid, "roughness", time_secs, 0) {
            mat.roughness = v.clamp(0.04, 1.0);
        }
        if let Some(rgb) = self.eval_input_rgb(mid, "emissive", time_secs, 0) {
            mat.emissive = [
                rgb[0].clamp(0.0, 1.0),
                rgb[1].clamp(0.0, 1.0),
                rgb[2].clamp(0.0, 1.0),
            ];
            if mat.emissive_strength <= 0.01 && (rgb[0] + rgb[1] + rgb[2]) > 0.02 {
                mat.emissive_strength = 1.0;
            }
        }
        if let Some(v) = self.eval_input_scalar(mid, "emissive_str", time_secs, 0) {
            mat.emissive_strength = v.clamp(0.0, 16.0);
        }
        if let Some(v) = self.eval_input_scalar(mid, "opacity", time_secs, 0) {
            mat.opacity = v.clamp(0.02, 1.0);
            mat.base_color[3] = mat.opacity;
        }
        if let Some(v) = self.eval_input_scalar(mid, "ao", time_secs, 0) {
            mat.ambient_occlusion = v.clamp(0.0, 1.0);
        }
        if let Some(v) = self.eval_input_scalar(mid, "wetness", time_secs, 0) {
            mat.physical.wetness = v.clamp(0.0, 1.0);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StructuralMaterialProperties {
    /// Approximate yield strength in MPa; used by deformation and damage models.
    pub yield_strength_mpa: f32,
    /// Impact energy in joules at which fracture behavior begins.
    pub fracture_energy_j: f32,
    /// 0 = ductile/elastic, 1 = brittle.
    pub brittleness: f32,
    /// Fraction of impact energy absorbed instead of returned to the other body.
    pub energy_absorption: f32,
}

impl Default for StructuralMaterialProperties {
    fn default() -> Self {
        Self {
            yield_strength_mpa: 40.0,
            fracture_energy_j: 220.0,
            brittleness: 0.3,
            energy_absorption: 0.45,
        }
    }
}

impl StructuralMaterialProperties {
    fn preset(surface: PhysicalSurfaceType) -> Self {
        let (yield_strength_mpa, fracture_energy_j, brittleness, energy_absorption) = match surface
        {
            PhysicalSurfaceType::Metal => (250.0, 4500.0, 0.10, 0.25),
            PhysicalSurfaceType::Iron => (210.0, 3200.0, 0.25, 0.30),
            PhysicalSurfaceType::Copper => (70.0, 1300.0, 0.12, 0.32),
            PhysicalSurfaceType::Wood => (50.0, 420.0, 0.40, 0.50),
            PhysicalSurfaceType::Plastic => (40.0, 220.0, 0.30, 0.45),
            PhysicalSurfaceType::SoftPlastic => (12.0, 180.0, 0.12, 0.68),
            PhysicalSurfaceType::Paper => (4.0, 18.0, 0.35, 0.88),
            PhysicalSurfaceType::Cardboard => (7.0, 45.0, 0.40, 0.82),
            PhysicalSurfaceType::Dirt => (4.0, 120.0, 0.60, 0.82),
            PhysicalSurfaceType::Fluid => (0.0, 0.0, 0.0, 0.98),
            PhysicalSurfaceType::Rock => (45.0, 1400.0, 0.78, 0.50),
            PhysicalSurfaceType::Glass => (33.0, 35.0, 0.98, 0.15),
            PhysicalSurfaceType::Flesh => (18.0, 250.0, 0.10, 0.80),
            PhysicalSurfaceType::Rubber => (15.0, 600.0, 0.05, 0.35),
            PhysicalSurfaceType::Aluminum => (95.0, 1800.0, 0.15, 0.35),
            PhysicalSurfaceType::Concrete => (30.0, 900.0, 0.82, 0.55),
            PhysicalSurfaceType::ReinforcedConcrete => (55.0, 2600.0, 0.55, 0.50),
            PhysicalSurfaceType::Brick => (18.0, 420.0, 0.85, 0.60),
            PhysicalSurfaceType::Stone => (45.0, 1400.0, 0.78, 0.50),
            PhysicalSurfaceType::Marble => (40.0, 1100.0, 0.80, 0.45),
            PhysicalSurfaceType::Tuff => (10.0, 260.0, 0.88, 0.68),
            PhysicalSurfaceType::TemperedGlass => (120.0, 140.0, 0.95, 0.18),
            PhysicalSurfaceType::Ceramic => (28.0, 55.0, 0.95, 0.25),
            PhysicalSurfaceType::WoodLight => (25.0, 160.0, 0.45, 0.58),
            PhysicalSurfaceType::WoodHard => (50.0, 420.0, 0.40, 0.50),
            PhysicalSurfaceType::Sand => (2.0, 80.0, 0.70, 0.92),
            PhysicalSurfaceType::Gravel => (5.0, 140.0, 0.75, 0.84),
            PhysicalSurfaceType::Asphalt | PhysicalSurfaceType::AsphaltWet => {
                (25.0, 750.0, 0.72, 0.58)
            }
            PhysicalSurfaceType::Grass => (3.0, 80.0, 0.20, 0.80),
            PhysicalSurfaceType::Mud => (1.5, 50.0, 0.10, 0.95),
            PhysicalSurfaceType::Snow => (1.0, 40.0, 0.35, 0.92),
            PhysicalSurfaceType::Ice => (6.0, 95.0, 0.90, 0.30),
            PhysicalSurfaceType::Water => (0.0, 0.0, 0.0, 0.98),
            PhysicalSurfaceType::StructuralSteel => (355.0, 6200.0, 0.08, 0.28),
            PhysicalSurfaceType::HighStrengthSteel => (690.0, 8800.0, 0.12, 0.24),
            PhysicalSurfaceType::LaminatedGlass => (95.0, 380.0, 0.72, 0.48),
            PhysicalSurfaceType::CarbonFiber => (600.0, 3400.0, 0.65, 0.38),
            PhysicalSurfaceType::Fiberglass => (310.0, 2100.0, 0.58, 0.42),
            PhysicalSurfaceType::Polycarbonate => (65.0, 950.0, 0.18, 0.52),
            PhysicalSurfaceType::Leather => (18.0, 240.0, 0.08, 0.80),
            PhysicalSurfaceType::FoamPadding => (0.8, 110.0, 0.04, 0.94),
            PhysicalSurfaceType::TireRubber => (22.0, 850.0, 0.04, 0.42),
            PhysicalSurfaceType::Fabric => (8.0, 90.0, 0.10, 0.85),
            PhysicalSurfaceType::Custom => (40.0, 220.0, 0.30, 0.45),
        };
        Self {
            yield_strength_mpa,
            fracture_energy_j,
            brittleness,
            energy_absorption,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextureWrap {
    #[default]
    Repeat,
    ClampToEdge,
    MirroredRepeat,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextureFilter {
    Nearest,
    #[default]
    Linear,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextureMipFilter {
    Disabled,
    Nearest,
    #[default]
    Linear,
}

/// Sampler state for a texture reference. None on a material uses the legacy sampler.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MaterialSampler {
    pub wrap_u: TextureWrap,
    pub wrap_v: TextureWrap,
    pub mag_filter: TextureFilter,
    pub min_filter: TextureFilter,
    pub mip_filter: TextureMipFilter,
}

/// Extended glTF 2.0 & AAA PBR Material Parameters (`WS03` / `WS07`).
/// Persisted with `#[serde(default)]` for 100% backward compatibility with legacy scenes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PbrMaterialExtensions {
    pub normal_scale: f32,
    pub occlusion_strength: f32,
    pub occlusion_texture: Option<String>,
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
    pub transmission: f32,
    pub ior: f32,
    pub thickness: f32,
    pub attenuation_color: [f32; 3],
    pub attenuation_distance: f32,
    pub anisotropy: f32,
    pub anisotropy_rotation: f32,
    pub sheen_color: [f32; 3],
    pub sheen_roughness: f32,
    pub iridescence: f32,
    pub iridescence_ior: f32,
    pub iridescence_thickness_nm: f32,
    /// Mandato 35 WS07/WS12: glTF `KHR_materials_specular` dielectric F0 multiplier & tint.
    pub specular_factor: f32,
    pub specular_color: [f32; 3],
    /// Mandato 35 WS18: Optional secondary high-frequency detail normal map & strength.
    pub detail_normal_texture: Option<String>,
    pub detail_normal_scale: f32,
    /// Mandato 35 WS18: Marks materials referencing user-local textures (`USER_LOCAL / LICENSE_UNKNOWN`),
    /// keeping them strictly distinct from distributable engine presets.
    pub is_user_local_asset: bool,
    pub uv_offset: [f32; 2],
    pub uv_scale: [f32; 2],
    pub uv_rotation: f32,
}

impl Default for PbrMaterialExtensions {
    fn default() -> Self {
        Self {
            normal_scale: 1.0,
            occlusion_strength: 1.0,
            occlusion_texture: None,
            clearcoat: 0.0,
            clearcoat_roughness: 0.08,
            transmission: 0.0,
            ior: 1.5,
            thickness: 0.0,
            attenuation_color: [1.0, 1.0, 1.0],
            attenuation_distance: 1_000_000.0,
            anisotropy: 0.0,
            anisotropy_rotation: 0.0,
            sheen_color: [0.0, 0.0, 0.0],
            sheen_roughness: 0.5,
            iridescence: 0.0,
            iridescence_ior: 1.3,
            iridescence_thickness_nm: 400.0,
            specular_factor: 1.0,
            specular_color: [1.0, 1.0, 1.0],
            detail_normal_texture: None,
            detail_normal_scale: 1.0,
            is_user_local_asset: false,
            uv_offset: [0.0, 0.0],
            uv_scale: [1.0, 1.0],
            uv_rotation: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(from = "MaterialSerde")]
pub struct Material {
    pub id: Uuid,
    pub name: String,
    /// RGBA base color. See `linear_color_factors` for the RGB convention.
    pub base_color: [f32; 4],
    /// glTF-style linear RGB factors and vertex colors with sRGB color maps.
    /// Older materials default to the legacy encoded color convention.
    #[serde(default)]
    pub linear_color_factors: bool,
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub emissive_strength: f32,
    pub ambient_occlusion: f32,
    pub opacity: f32,
    /// Alpha threshold used by `MaterialBlendMode::Masked` after combining material,
    /// vertex, and albedo-texture alpha. Defaults to glTF's standard 0.5 cutoff.
    #[serde(default = "default_material_alpha_cutoff")]
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    /// UE5 Blend Mode & Shading Model
    #[serde(default)]
    pub blend_mode: MaterialBlendMode,
    #[serde(default)]
    pub shading_model: MaterialShadingModel,
    /// If set, this Material is a UE5 Material Instance (`MI_*`) inheriting from `parent_material`.
    #[serde(default)]
    pub parent_material: Option<String>,
    /// Optional texture asset paths/IDs.
    pub albedo_texture: Option<String>,
    pub normal_texture: Option<String>,
    pub metallic_roughness_texture: Option<String>,
    pub emissive_texture: Option<String>,
    /// Base color, normal, metallic/roughness and emissive, in this order.
    #[serde(default)]
    pub texture_samplers: [Option<MaterialSampler>; 4],
    /// Physical & functional properties beyond visual PBR.
    pub physical: PhysicalSurfaceProperties,
    /// Structural response profile used by SI impact and destruction systems.
    #[serde(default)]
    pub structural: StructuralMaterialProperties,
    /// Optional nearest-neighbor filtering for this material.
    pub retro_nearest_filter: bool,
    /// Interactive UE5 Material Expression Graph.
    #[serde(default)]
    pub graph: MaterialGraph,
    /// Extended glTF 2.0 / AAA PBR parameters (clearcoat, transmission, IOR, volume, sheen, iridescence, anisotropy, AO, UV transform).
    #[serde(default)]
    pub pbr_ext: PbrMaterialExtensions,
}

const fn default_material_alpha_cutoff() -> f32 {
    0.5
}

#[derive(Deserialize)]
struct MaterialSerde {
    id: Uuid,
    name: String,
    base_color: [f32; 4],
    #[serde(default)]
    linear_color_factors: bool,
    metallic: f32,
    roughness: f32,
    emissive: [f32; 3],
    emissive_strength: f32,
    ambient_occlusion: f32,
    opacity: f32,
    #[serde(default = "default_material_alpha_cutoff")]
    alpha_cutoff: f32,
    double_sided: bool,
    #[serde(default)]
    blend_mode: MaterialBlendMode,
    #[serde(default)]
    shading_model: MaterialShadingModel,
    #[serde(default)]
    parent_material: Option<String>,
    albedo_texture: Option<String>,
    normal_texture: Option<String>,
    metallic_roughness_texture: Option<String>,
    emissive_texture: Option<String>,
    #[serde(default)]
    texture_samplers: [Option<MaterialSampler>; 4],
    physical: PhysicalSurfaceProperties,
    #[serde(default)]
    structural: Option<StructuralMaterialProperties>,
    retro_nearest_filter: bool,
    #[serde(default)]
    graph: MaterialGraph,
    #[serde(default)]
    pbr_ext: PbrMaterialExtensions,
}

impl From<MaterialSerde> for Material {
    fn from(value: MaterialSerde) -> Self {
        let structural = value
            .structural
            .unwrap_or_else(|| StructuralMaterialProperties::preset(value.physical.surface_type));
        Self {
            id: value.id,
            name: value.name,
            base_color: value.base_color,
            linear_color_factors: value.linear_color_factors,
            metallic: value.metallic,
            roughness: value.roughness,
            emissive: value.emissive,
            emissive_strength: value.emissive_strength,
            ambient_occlusion: value.ambient_occlusion,
            opacity: value.opacity,
            alpha_cutoff: value.alpha_cutoff.clamp(0.0, 1.0),
            double_sided: value.double_sided,
            blend_mode: value.blend_mode,
            shading_model: value.shading_model,
            parent_material: value.parent_material,
            albedo_texture: value.albedo_texture,
            normal_texture: value.normal_texture,
            metallic_roughness_texture: value.metallic_roughness_texture,
            emissive_texture: value.emissive_texture,
            texture_samplers: value.texture_samplers,
            physical: value.physical,
            structural,
            retro_nearest_filter: value.retro_nearest_filter,
            graph: value.graph,
            pbr_ext: value.pbr_ext,
        }
    }
}

impl Material {
    /// Preserve project-local texture references when saving or moving a project.
    pub fn with_project_relative_textures(&self, project_root: &std::path::Path) -> Self {
        let mut saved = self.clone();
        for slot in [
            &mut saved.albedo_texture,
            &mut saved.normal_texture,
            &mut saved.metallic_roughness_texture,
            &mut saved.emissive_texture,
            &mut saved.pbr_ext.occlusion_texture,
        ] {
            if let Some(relative) = slot
                .as_deref()
                .and_then(|path| std::path::Path::new(path).strip_prefix(project_root).ok())
            {
                *slot = Some(relative.to_string_lossy().replace('\\', "/"));
            }
        }
        saved
    }

    pub fn preset(name: impl Into<String>, surface: PhysicalSurfaceType) -> Self {
        let name = name.into();
        match surface {
            PhysicalSurfaceType::Metal => Self::build(
                name,
                [0.78, 0.80, 0.84, 1.0],
                0.95,
                0.25,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 7800.0,
                    friction: 0.42,
                    restitution: 0.35,
                    flammability: 0.0,
                    conductivity: 0.95,
                    penetration_resistance: 0.9,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "metal".into(),
                },
            ),
            PhysicalSurfaceType::Iron => Self::build(
                name,
                [0.42, 0.43, 0.45, 1.0],
                0.90,
                0.48,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 7874.0,
                    friction: 0.50,
                    restitution: 0.25,
                    flammability: 0.0,
                    conductivity: 0.85,
                    penetration_resistance: 0.95,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "iron".into(),
                },
            ),
            PhysicalSurfaceType::Copper => Self::build(
                name,
                [0.72, 0.38, 0.20, 1.0],
                0.92,
                0.38,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 8960.0,
                    friction: 0.47,
                    restitution: 0.28,
                    flammability: 0.0,
                    conductivity: 0.95,
                    penetration_resistance: 0.62,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "copper".into(),
                },
            ),
            PhysicalSurfaceType::Wood => Self::build(
                name,
                [0.48, 0.31, 0.17, 1.0],
                0.0,
                0.72,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 700.0,
                    friction: 0.62,
                    restitution: 0.22,
                    flammability: 0.75,
                    conductivity: 0.02,
                    penetration_resistance: 0.45,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "wood".into(),
                },
            ),
            PhysicalSurfaceType::Plastic => Self::build(
                name,
                [0.85, 0.22, 0.22, 1.0],
                0.0,
                0.35,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 1150.0,
                    friction: 0.38,
                    restitution: 0.45,
                    flammability: 0.60,
                    conductivity: 0.0,
                    penetration_resistance: 0.30,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "plastic".into(),
                },
            ),
            PhysicalSurfaceType::SoftPlastic => Self::build(
                name,
                [0.72, 0.34, 0.38, 1.0],
                0.0,
                0.62,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 950.0,
                    friction: 0.36,
                    restitution: 0.48,
                    flammability: 0.62,
                    conductivity: 0.0,
                    penetration_resistance: 0.12,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "soft_plastic".into(),
                },
            ),
            PhysicalSurfaceType::Paper => Self::build(
                name,
                [0.93, 0.91, 0.85, 1.0],
                0.0,
                0.92,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 800.0,
                    friction: 0.42,
                    restitution: 0.05,
                    flammability: 0.98,
                    conductivity: 0.0,
                    penetration_resistance: 0.02,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "paper".into(),
                },
            ),
            PhysicalSurfaceType::Cardboard => Self::build(
                name,
                [0.58, 0.43, 0.27, 1.0],
                0.0,
                0.84,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 650.0,
                    friction: 0.44,
                    restitution: 0.08,
                    flammability: 0.88,
                    conductivity: 0.0,
                    penetration_resistance: 0.08,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "cardboard".into(),
                },
            ),
            PhysicalSurfaceType::Dirt => Self::build(
                name,
                [0.36, 0.27, 0.19, 1.0],
                0.0,
                0.95,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 1500.0,
                    friction: 0.85,
                    restitution: 0.05,
                    flammability: 0.0,
                    conductivity: 0.05,
                    penetration_resistance: 0.35,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "dirt".into(),
                },
            ),
            PhysicalSurfaceType::Fluid => {
                let mut m = Self::build(
                    name,
                    [0.12, 0.45, 0.68, 0.72],
                    0.0,
                    0.06,
                    PhysicalSurfaceProperties {
                        surface_type: surface,
                        density_kg_m3: 1000.0,
                        friction: 0.05,
                        restitution: 0.0,
                        flammability: 0.0,
                        conductivity: 0.40,
                        penetration_resistance: 0.05,
                        viscosity: 0.01,
                        wetness: 1.0,
                        acoustic_tag: "fluid".into(),
                    },
                );
                m.opacity = 0.72;
                m
            }
            PhysicalSurfaceType::Rock => Self::build(
                name,
                [0.46, 0.45, 0.43, 1.0],
                0.0,
                0.86,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 2650.0,
                    friction: 0.78,
                    restitution: 0.15,
                    flammability: 0.0,
                    conductivity: 0.01,
                    penetration_resistance: 0.92,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "rock".into(),
                },
            ),
            PhysicalSurfaceType::Glass => {
                let mut m = Self::build(
                    name,
                    [0.85, 0.94, 0.98, 0.35],
                    0.0,
                    0.05,
                    PhysicalSurfaceProperties {
                        surface_type: surface,
                        density_kg_m3: 2500.0,
                        friction: 0.25,
                        restitution: 0.20,
                        flammability: 0.0,
                        conductivity: 0.0,
                        penetration_resistance: 0.18,
                        viscosity: 0.0,
                        wetness: 0.0,
                        acoustic_tag: "glass".into(),
                    },
                );
                m.opacity = 0.35;
                m
            }
            PhysicalSurfaceType::Flesh => Self::build(
                name,
                [0.76, 0.56, 0.47, 1.0],
                0.0,
                0.58,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 1050.0,
                    friction: 0.65,
                    restitution: 0.10,
                    flammability: 0.20,
                    conductivity: 0.25,
                    penetration_resistance: 0.15,
                    viscosity: 0.0,
                    wetness: 0.1,
                    acoustic_tag: "flesh".into(),
                },
            ),
            PhysicalSurfaceType::Rubber => Self::build(
                name,
                [0.14, 0.14, 0.15, 1.0],
                0.0,
                0.65,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 1100.0,
                    friction: 1.15,
                    restitution: 0.82,
                    flammability: 0.45,
                    conductivity: 0.0,
                    penetration_resistance: 0.35,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "rubber".into(),
                },
            ),
            PhysicalSurfaceType::Custom => Self::build(
                name,
                [0.75, 0.75, 0.75, 1.0],
                0.0,
                0.5,
                PhysicalSurfaceProperties {
                    surface_type: surface,
                    density_kg_m3: 1000.0,
                    friction: 0.5,
                    restitution: 0.2,
                    flammability: 0.0,
                    conductivity: 0.0,
                    penetration_resistance: 0.5,
                    viscosity: 0.0,
                    wetness: 0.0,
                    acoustic_tag: "default".into(),
                },
            ),
            _ => {
                let (
                    color,
                    metallic,
                    roughness,
                    density,
                    friction,
                    restitution,
                    flammability,
                    conductivity,
                    penetration,
                    viscosity,
                    acoustic,
                ) = match surface {
                    PhysicalSurfaceType::Aluminum => (
                        [0.72, 0.74, 0.77, 1.0],
                        0.92,
                        0.30,
                        2700.0,
                        0.61,
                        0.38,
                        0.0,
                        0.90,
                        0.62,
                        0.0,
                        "aluminum",
                    ),
                    PhysicalSurfaceType::Concrete => (
                        [0.52, 0.53, 0.54, 1.0],
                        0.0,
                        0.84,
                        2400.0,
                        0.85,
                        0.15,
                        0.0,
                        0.02,
                        0.70,
                        0.0,
                        "concrete",
                    ),
                    PhysicalSurfaceType::ReinforcedConcrete => (
                        [0.43, 0.45, 0.47, 1.0],
                        0.04,
                        0.82,
                        2500.0,
                        0.85,
                        0.15,
                        0.0,
                        0.12,
                        0.88,
                        0.0,
                        "reinforced_concrete",
                    ),
                    PhysicalSurfaceType::Brick => (
                        [0.58, 0.26, 0.20, 1.0],
                        0.0,
                        0.82,
                        1920.0,
                        0.80,
                        0.12,
                        0.0,
                        0.02,
                        0.48,
                        0.0,
                        "brick",
                    ),
                    PhysicalSurfaceType::Stone => (
                        [0.46, 0.45, 0.43, 1.0],
                        0.0,
                        0.78,
                        2650.0,
                        0.82,
                        0.18,
                        0.0,
                        0.01,
                        0.92,
                        0.0,
                        "stone",
                    ),
                    PhysicalSurfaceType::Marble => (
                        [0.78, 0.77, 0.74, 1.0],
                        0.0,
                        0.28,
                        2710.0,
                        0.65,
                        0.25,
                        0.0,
                        0.01,
                        0.88,
                        0.0,
                        "marble",
                    ),
                    PhysicalSurfaceType::Tuff => (
                        [0.68, 0.60, 0.49, 1.0],
                        0.0,
                        0.91,
                        1600.0,
                        0.78,
                        0.10,
                        0.0,
                        0.01,
                        0.42,
                        0.0,
                        "tuff",
                    ),
                    PhysicalSurfaceType::TemperedGlass => (
                        [0.84, 0.94, 0.98, 0.34],
                        0.02,
                        0.08,
                        2500.0,
                        0.25,
                        0.28,
                        0.0,
                        0.0,
                        0.45,
                        0.0,
                        "tempered_glass",
                    ),
                    PhysicalSurfaceType::Ceramic => (
                        [0.88, 0.85, 0.80, 1.0],
                        0.0,
                        0.24,
                        2300.0,
                        0.50,
                        0.32,
                        0.0,
                        0.0,
                        0.45,
                        0.0,
                        "ceramic",
                    ),
                    PhysicalSurfaceType::WoodLight => (
                        [0.68, 0.48, 0.29, 1.0],
                        0.0,
                        0.72,
                        450.0,
                        0.55,
                        0.22,
                        0.75,
                        0.02,
                        0.28,
                        0.0,
                        "wood_light",
                    ),
                    PhysicalSurfaceType::WoodHard => (
                        [0.42, 0.25, 0.12, 1.0],
                        0.0,
                        0.62,
                        780.0,
                        0.62,
                        0.25,
                        0.70,
                        0.02,
                        0.52,
                        0.0,
                        "wood_hard",
                    ),
                    PhysicalSurfaceType::Sand => (
                        [0.78, 0.69, 0.51, 1.0],
                        0.0,
                        0.9,
                        1600.0,
                        0.62,
                        0.03,
                        0.0,
                        0.02,
                        0.25,
                        0.0,
                        "sand",
                    ),
                    PhysicalSurfaceType::Gravel => (
                        [0.48, 0.46, 0.42, 1.0],
                        0.0,
                        0.92,
                        1750.0,
                        0.68,
                        0.08,
                        0.0,
                        0.01,
                        0.35,
                        0.0,
                        "gravel",
                    ),
                    PhysicalSurfaceType::Asphalt => (
                        [0.17, 0.17, 0.19, 1.0],
                        0.0,
                        0.88,
                        2350.0,
                        0.92,
                        0.14,
                        0.0,
                        0.01,
                        0.58,
                        0.0,
                        "asphalt",
                    ),
                    PhysicalSurfaceType::AsphaltWet => (
                        [0.12, 0.14, 0.17, 1.0],
                        0.0,
                        0.52,
                        2350.0,
                        0.58,
                        0.10,
                        0.0,
                        0.01,
                        0.55,
                        0.0,
                        "asphalt_wet",
                    ),
                    PhysicalSurfaceType::Grass => (
                        [0.22, 0.40, 0.16, 1.0],
                        0.0,
                        0.85,
                        900.0,
                        0.56,
                        0.08,
                        0.0,
                        0.02,
                        0.20,
                        0.0,
                        "grass",
                    ),
                    PhysicalSurfaceType::Mud => (
                        [0.30, 0.22, 0.14, 1.0],
                        0.0,
                        0.96,
                        1730.0,
                        0.36,
                        0.02,
                        0.0,
                        0.03,
                        0.18,
                        0.10,
                        "mud",
                    ),
                    PhysicalSurfaceType::Snow => (
                        [0.90, 0.94, 0.98, 1.0],
                        0.0,
                        0.78,
                        400.0,
                        0.30,
                        0.04,
                        0.0,
                        0.0,
                        0.08,
                        0.0,
                        "snow",
                    ),
                    PhysicalSurfaceType::Ice => (
                        [0.70, 0.84, 0.91, 0.85],
                        0.0,
                        0.12,
                        917.0,
                        0.09,
                        0.22,
                        0.0,
                        0.0,
                        0.12,
                        0.0,
                        "ice",
                    ),
                    PhysicalSurfaceType::Water => (
                        [0.12, 0.38, 0.52, 0.62],
                        0.0,
                        0.05,
                        1000.0,
                        0.02,
                        0.0,
                        0.0,
                        0.40,
                        0.05,
                        0.001,
                        "water",
                    ),
                    PhysicalSurfaceType::StructuralSteel => (
                        [0.56, 0.59, 0.63, 1.0],
                        0.90,
                        0.31,
                        7850.0,
                        0.57,
                        0.32,
                        0.0,
                        0.95,
                        0.96,
                        0.0,
                        "structural_steel",
                    ),
                    PhysicalSurfaceType::HighStrengthSteel => (
                        [0.43, 0.46, 0.50, 1.0],
                        0.92,
                        0.28,
                        7860.0,
                        0.58,
                        0.34,
                        0.0,
                        0.95,
                        0.98,
                        0.0,
                        "high_strength_steel",
                    ),
                    PhysicalSurfaceType::LaminatedGlass => (
                        [0.82, 0.92, 0.97, 0.58],
                        0.02,
                        0.10,
                        2520.0,
                        0.28,
                        0.30,
                        0.0,
                        0.0,
                        0.62,
                        0.0,
                        "laminated_glass",
                    ),
                    PhysicalSurfaceType::CarbonFiber => (
                        [0.08, 0.09, 0.10, 1.0],
                        0.36,
                        0.38,
                        1600.0,
                        0.55,
                        0.35,
                        0.0,
                        0.18,
                        0.82,
                        0.0,
                        "carbon_fiber",
                    ),
                    PhysicalSurfaceType::Fiberglass => (
                        [0.72, 0.74, 0.72, 1.0],
                        0.05,
                        0.42,
                        1850.0,
                        0.52,
                        0.32,
                        0.0,
                        0.05,
                        0.70,
                        0.0,
                        "fiberglass",
                    ),
                    PhysicalSurfaceType::Polycarbonate => (
                        [0.72, 0.85, 0.88, 0.72],
                        0.0,
                        0.24,
                        1200.0,
                        0.45,
                        0.44,
                        0.0,
                        0.0,
                        0.30,
                        0.0,
                        "polycarbonate",
                    ),
                    PhysicalSurfaceType::Leather => (
                        [0.34, 0.21, 0.13, 1.0],
                        0.0,
                        0.58,
                        860.0,
                        0.65,
                        0.08,
                        0.0,
                        0.02,
                        0.22,
                        0.0,
                        "leather",
                    ),
                    PhysicalSurfaceType::FoamPadding => (
                        [0.24, 0.29, 0.31, 1.0],
                        0.0,
                        0.88,
                        85.0,
                        0.70,
                        0.12,
                        0.0,
                        0.0,
                        0.05,
                        0.0,
                        "foam",
                    ),
                    PhysicalSurfaceType::TireRubber => (
                        [0.10, 0.10, 0.11, 1.0],
                        0.0,
                        0.78,
                        1180.0,
                        1.15,
                        0.62,
                        0.45,
                        0.0,
                        0.35,
                        0.0,
                        "tire_rubber",
                    ),
                    PhysicalSurfaceType::Fabric => (
                        [0.48, 0.45, 0.40, 1.0],
                        0.0,
                        0.92,
                        320.0,
                        0.68,
                        0.05,
                        0.0,
                        0.0,
                        0.08,
                        0.0,
                        "fabric",
                    ),
                    _ => unreachable!("legacy surface variants are handled above"),
                };
                let mut material = Self::build(
                    name,
                    color,
                    metallic,
                    roughness,
                    PhysicalSurfaceProperties {
                        surface_type: surface,
                        density_kg_m3: density,
                        friction,
                        restitution,
                        flammability,
                        conductivity,
                        penetration_resistance: penetration,
                        viscosity,
                        wetness: 0.0,
                        acoustic_tag: acoustic.into(),
                    },
                );
                if matches!(
                    surface,
                    PhysicalSurfaceType::TemperedGlass
                        | PhysicalSurfaceType::LaminatedGlass
                        | PhysicalSurfaceType::Polycarbonate
                ) {
                    material.blend_mode = MaterialBlendMode::Translucent;
                }
                material
            }
        }
    }

    fn build(
        name: String,
        base_color: [f32; 4],
        metallic: f32,
        roughness: f32,
        physical: PhysicalSurfaceProperties,
    ) -> Self {
        let structural = StructuralMaterialProperties::preset(physical.surface_type);
        Self {
            id: Uuid::new_v4(),
            name,
            base_color,
            linear_color_factors: false,
            metallic,
            roughness,
            emissive: [0.0, 0.0, 0.0],
            emissive_strength: 0.0,
            ambient_occlusion: 1.0,
            opacity: base_color[3],
            alpha_cutoff: default_material_alpha_cutoff(),
            double_sided: false,
            blend_mode: if base_color[3] < 0.99 {
                MaterialBlendMode::Translucent
            } else {
                MaterialBlendMode::Opaque
            },
            shading_model: MaterialShadingModel::DefaultLit,
            parent_material: None,
            albedo_texture: None,
            normal_texture: None,
            metallic_roughness_texture: None,
            emissive_texture: None,
            texture_samplers: [None; 4],
            physical,
            structural,
            retro_nearest_filter: false,
            graph: MaterialGraph::default(),
            pbr_ext: PbrMaterialExtensions::default(),
        }
    }

    /// Ensures this Material has a populated UE5 Material Expression Graph.
    pub fn ensure_default_graph(&mut self) {
        if self.graph.nodes.is_empty() {
            self.graph = MaterialGraph::default_for_material(self);
        }
    }

    /// Evaluates the Material's node graph live into its PBR + Physical properties.
    pub fn evaluate_graph(&mut self, time_secs: f32) {
        if !self.graph.nodes.is_empty() {
            let g = self.graph.clone();
            g.evaluate_into_material(self, time_secs);
        }
    }

    /// Creates a UE5 Material Instance (`MI_*`) inheriting this Material's graph and properties.
    pub fn create_instance(&self, instance_name: impl Into<String>) -> Self {
        let mut inst = self.clone();
        inst.id = Uuid::new_v4();
        inst.name = instance_name.into();
        inst.parent_material = Some(self.name.clone());
        inst.ensure_default_graph();
        inst
    }

    /// Effective roughness adjusted for dynamic wetness.
    pub fn effective_roughness(&self) -> f32 {
        (self.roughness * (1.0 - 0.75 * self.physical.wetness)).clamp(0.04, 1.0)
    }

    /// Effective friction adjusted for dynamic wetness.
    pub fn effective_friction(&self) -> f32 {
        (self.physical.friction * (1.0 - 0.5 * self.physical.wetness)).max(0.02)
    }
}

/// Central material library supporting deduplication, revision tracking, and fast lookup by name.
#[derive(Clone, Default)]
pub struct MaterialLibrary {
    materials: HashMap<String, Material>,
    revision: u64,
}

impl MaterialLibrary {
    pub fn with_defaults() -> Self {
        let mut lib = Self::default();
        for (name, st) in [
            ("default", PhysicalSurfaceType::Custom),
            ("metal", PhysicalSurfaceType::Metal),
            ("iron", PhysicalSurfaceType::Iron),
            ("copper", PhysicalSurfaceType::Copper),
            ("wood", PhysicalSurfaceType::Wood),
            ("plastic", PhysicalSurfaceType::Plastic),
            ("soft_plastic", PhysicalSurfaceType::SoftPlastic),
            ("paper", PhysicalSurfaceType::Paper),
            ("cardboard", PhysicalSurfaceType::Cardboard),
            ("dirt", PhysicalSurfaceType::Dirt),
            ("fluid", PhysicalSurfaceType::Fluid),
            ("rock", PhysicalSurfaceType::Rock),
            ("glass", PhysicalSurfaceType::Glass),
            ("flesh", PhysicalSurfaceType::Flesh),
            ("rubber", PhysicalSurfaceType::Rubber),
            ("aluminum", PhysicalSurfaceType::Aluminum),
            ("concrete", PhysicalSurfaceType::Concrete),
            (
                "reinforced_concrete",
                PhysicalSurfaceType::ReinforcedConcrete,
            ),
            ("brick", PhysicalSurfaceType::Brick),
            ("stone", PhysicalSurfaceType::Stone),
            ("marble", PhysicalSurfaceType::Marble),
            ("tuff", PhysicalSurfaceType::Tuff),
            ("tempered_glass", PhysicalSurfaceType::TemperedGlass),
            ("ceramic", PhysicalSurfaceType::Ceramic),
            ("wood_light", PhysicalSurfaceType::WoodLight),
            ("wood_hard", PhysicalSurfaceType::WoodHard),
            ("sand", PhysicalSurfaceType::Sand),
            ("gravel", PhysicalSurfaceType::Gravel),
            ("asphalt", PhysicalSurfaceType::Asphalt),
            ("asphalt_wet", PhysicalSurfaceType::AsphaltWet),
            ("grass", PhysicalSurfaceType::Grass),
            ("mud", PhysicalSurfaceType::Mud),
            ("snow", PhysicalSurfaceType::Snow),
            ("ice", PhysicalSurfaceType::Ice),
            ("water", PhysicalSurfaceType::Water),
            ("structural_steel", PhysicalSurfaceType::StructuralSteel),
            (
                "high_strength_steel",
                PhysicalSurfaceType::HighStrengthSteel,
            ),
            ("laminated_glass", PhysicalSurfaceType::LaminatedGlass),
            ("carbon_fiber", PhysicalSurfaceType::CarbonFiber),
            ("fiberglass", PhysicalSurfaceType::Fiberglass),
            ("polycarbonate", PhysicalSurfaceType::Polycarbonate),
            ("leather", PhysicalSurfaceType::Leather),
            ("foam_padding", PhysicalSurfaceType::FoamPadding),
            ("tire_rubber", PhysicalSurfaceType::TireRubber),
            ("fabric", PhysicalSurfaceType::Fabric),
        ] {
            lib.insert(Material::preset(name, st));
        }
        crate::material_packs::register_engine_packs(&mut lib);
        lib
    }

    #[inline]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.materials.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.materials.is_empty()
    }

    pub fn insert(&mut self, mat: Material) {
        self.revision = self.revision.wrapping_add(1);
        self.materials.insert(mat.name.clone(), mat);
    }

    pub fn get(&self, name: &str) -> Option<&Material> {
        self.materials.get(name)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Material> {
        if self.materials.contains_key(name) {
            self.revision = self.revision.wrapping_add(1);
        }
        self.materials.get_mut(name)
    }

    pub fn remove(&mut self, name: &str) -> Option<Material> {
        let removed = self.materials.remove(name);
        if removed.is_some() {
            self.revision = self.revision.wrapping_add(1);
        }
        removed
    }

    pub fn list(&self) -> Vec<&Material> {
        let mut v: Vec<_> = self.materials.values().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn si_surface_presets_are_available_from_the_editor_material_library() {
        let materials = MaterialLibrary::with_defaults();
        for (name, surface, density) in [
            ("copper", PhysicalSurfaceType::Copper, 8960.0),
            ("soft_plastic", PhysicalSurfaceType::SoftPlastic, 950.0),
            ("paper", PhysicalSurfaceType::Paper, 800.0),
            ("cardboard", PhysicalSurfaceType::Cardboard, 650.0),
        ] {
            let material = materials
                .get(name)
                .expect("preset should be editor-visible");
            assert_eq!(material.physical.surface_type, surface);
            assert_eq!(material.physical.density_kg_m3, density);
        }
    }

    #[test]
    fn material_library_has_a_preset_for_every_assignable_physical_surface() {
        let library = MaterialLibrary::with_defaults();
        for surface in PhysicalSurfaceType::ALL {
            assert!(
                library
                    .list()
                    .iter()
                    .any(|material| material.physical.surface_type == surface),
                "no default material preset for {surface:?}"
            );
        }
        assert_eq!(
            PhysicalSurfaceType::from_name("asphalt_wet"),
            Some(PhysicalSurfaceType::AsphaltWet)
        );
        assert_eq!(
            PhysicalSurfaceType::from_name("Tire Rubber"),
            Some(PhysicalSurfaceType::TireRubber)
        );
    }

    #[test]
    fn older_material_documents_load_with_structural_defaults() {
        let material = Material::preset("legacy", PhysicalSurfaceType::Glass);
        let expected_structural = material.structural.clone();
        let mut serialized = serde_json::to_value(material).unwrap();
        serialized.as_object_mut().unwrap().remove("structural");
        let restored: Material = serde_json::from_value(serialized).unwrap();
        assert_eq!(restored.structural, expected_structural);
        assert_eq!(restored.structural.brittleness, 0.98);
    }

    #[test]
    fn test_ue5_material_graph_evaluation_and_instances() {
        let mut mat = Material::preset("M_HeroArmor", PhysicalSurfaceType::Metal);
        let mut g = MaterialGraph::default();
        let master = g.add_node("M_HeroArmor", [360.0, 40.0], MatNodeKind::MasterOutput);
        let col_a = g.add_node(
            "Red",
            [20.0, 20.0],
            MatNodeKind::Constant3Color([1.0, 0.0, 0.0]),
        );
        let col_b = g.add_node(
            "Blue",
            [20.0, 100.0],
            MatNodeKind::Constant3Color([0.0, 0.0, 1.0]),
        );
        let alpha = g.add_node(
            "Mix",
            [20.0, 180.0],
            MatNodeKind::ScalarParam {
                name: "Mix".into(),
                value: 0.5,
            },
        );
        let lerp = g.add_node("Lerp", [180.0, 60.0], MatNodeKind::Lerp);
        let r_in = g.add_node(
            "Smoothness",
            [20.0, 260.0],
            MatNodeKind::ConstantScalar(0.8),
        );
        let one_minus = g.add_node("1-x", [180.0, 260.0], MatNodeKind::OneMinus);

        g.connect(col_a, "rgb", lerp, "a");
        g.connect(col_b, "rgb", lerp, "b");
        g.connect(alpha, "out", lerp, "alpha");
        g.connect(lerp, "out", master, "base_color");
        g.connect(r_in, "out", one_minus, "a");
        g.connect(one_minus, "out", master, "roughness");
        mat.graph = g;

        mat.evaluate_graph(0.0);
        assert!((mat.base_color[0] - 0.5).abs() < 1e-4);
        assert!((mat.base_color[2] - 0.5).abs() < 1e-4);
        assert!((mat.roughness - 0.2).abs() < 1e-4);

        let inst = mat.create_instance("MI_HeroArmor_Gold");
        assert_eq!(inst.parent_material.as_deref(), Some("M_HeroArmor"));
        assert!(!inst.graph.nodes.is_empty());
    }
}

/// Mandato 35 WS18: 27 physically calibrated, distributable engine presets (linear working space).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProfessionalMaterialPreset {
    NaturalWood,
    Parquet,
    Marble,
    Granite,
    Concrete,
    Bricks,
    Stone,
    Plaster,
    Ceramic,
    Fabric,
    Velvet,
    Leather,
    Rubber,
    Plastic,
    Aluminum,
    Steel,
    Chrome,
    Copper,
    Gold,
    BrushedMetal,
    CarPaint,
    ClearGlass,
    ColoredGlass,
    Water,
    Foliage,
    EmissivePanel,
    AnimeStylized,
}

impl ProfessionalMaterialPreset {
    pub const ALL: [Self; 27] = [
        Self::NaturalWood,
        Self::Parquet,
        Self::Marble,
        Self::Granite,
        Self::Concrete,
        Self::Bricks,
        Self::Stone,
        Self::Plaster,
        Self::Ceramic,
        Self::Fabric,
        Self::Velvet,
        Self::Leather,
        Self::Rubber,
        Self::Plastic,
        Self::Aluminum,
        Self::Steel,
        Self::Chrome,
        Self::Copper,
        Self::Gold,
        Self::BrushedMetal,
        Self::CarPaint,
        Self::ClearGlass,
        Self::ColoredGlass,
        Self::Water,
        Self::Foliage,
        Self::EmissivePanel,
        Self::AnimeStylized,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::NaturalWood => "pro_natural_wood",
            Self::Parquet => "pro_parquet",
            Self::Marble => "pro_marble",
            Self::Granite => "pro_granite",
            Self::Concrete => "pro_concrete",
            Self::Bricks => "pro_bricks",
            Self::Stone => "pro_stone",
            Self::Plaster => "pro_plaster",
            Self::Ceramic => "pro_ceramic",
            Self::Fabric => "pro_fabric",
            Self::Velvet => "pro_velvet",
            Self::Leather => "pro_leather",
            Self::Rubber => "pro_rubber",
            Self::Plastic => "pro_plastic",
            Self::Aluminum => "pro_aluminum",
            Self::Steel => "pro_steel",
            Self::Chrome => "pro_chrome",
            Self::Copper => "pro_copper",
            Self::Gold => "pro_gold",
            Self::BrushedMetal => "pro_brushed_metal",
            Self::CarPaint => "pro_car_paint",
            Self::ClearGlass => "pro_clear_glass",
            Self::ColoredGlass => "pro_colored_glass",
            Self::Water => "pro_water",
            Self::Foliage => "pro_foliage",
            Self::EmissivePanel => "pro_emissive_panel",
            Self::AnimeStylized => "pro_anime_stylized",
        }
    }

    pub fn build(self) -> Material {
        let mut m = Material::preset(self.slug(), PhysicalSurfaceType::Custom);
        m.linear_color_factors = true;
        m.pbr_ext.is_user_local_asset = false;
        match self {
            Self::NaturalWood => {
                m.base_color = [0.34, 0.20, 0.10, 1.0];
                m.roughness = 0.62;
                m.pbr_ext.ior = 1.53;
            }
            Self::Parquet => {
                m.base_color = [0.42, 0.25, 0.12, 1.0];
                m.roughness = 0.34;
                m.pbr_ext.clearcoat = 0.45;
                m.pbr_ext.clearcoat_roughness = 0.14;
                m.shading_model = MaterialShadingModel::ClearCoat;
            }
            Self::Marble => {
                m.base_color = [0.76, 0.75, 0.72, 1.0];
                m.roughness = 0.18;
                m.pbr_ext.ior = 1.49;
            }
            Self::Granite => {
                m.base_color = [0.28, 0.28, 0.30, 1.0];
                m.roughness = 0.42;
                m.pbr_ext.ior = 1.54;
            }
            Self::Concrete => {
                m.base_color = [0.38, 0.39, 0.40, 1.0];
                m.roughness = 0.84;
                m.pbr_ext.ior = 1.52;
            }
            Self::Bricks => {
                m.base_color = [0.36, 0.12, 0.08, 1.0];
                m.roughness = 0.82;
            }
            Self::Stone => {
                m.base_color = [0.32, 0.31, 0.29, 1.0];
                m.roughness = 0.78;
            }
            Self::Plaster => {
                m.base_color = [0.78, 0.77, 0.74, 1.0];
                m.roughness = 0.88;
            }
            Self::Ceramic => {
                m.base_color = [0.84, 0.82, 0.78, 1.0];
                m.roughness = 0.14;
                m.pbr_ext.ior = 1.54;
            }
            Self::Fabric => {
                m.base_color = [0.24, 0.28, 0.36, 1.0];
                m.roughness = 0.86;
                m.pbr_ext.sheen_color = [0.35, 0.38, 0.44];
                m.pbr_ext.sheen_roughness = 0.60;
            }
            Self::Velvet => {
                m.base_color = [0.28, 0.05, 0.14, 1.0];
                m.roughness = 0.78;
                m.pbr_ext.sheen_color = [0.75, 0.28, 0.45];
                m.pbr_ext.sheen_roughness = 0.35;
            }
            Self::Leather => {
                m.base_color = [0.18, 0.09, 0.05, 1.0];
                m.roughness = 0.48;
                m.pbr_ext.ior = 1.46;
            }
            Self::Rubber => {
                m.base_color = [0.04, 0.04, 0.045, 1.0];
                m.roughness = 0.72;
                m.pbr_ext.ior = 1.52;
            }
            Self::Plastic => {
                m.base_color = [0.72, 0.12, 0.10, 1.0];
                m.roughness = 0.26;
                m.pbr_ext.ior = 1.46;
            }
            Self::Aluminum => {
                m.base_color = [0.91, 0.92, 0.92, 1.0];
                m.metallic = 1.0;
                m.roughness = 0.24;
            }
            Self::Steel => {
                m.base_color = [0.56, 0.57, 0.58, 1.0];
                m.metallic = 1.0;
                m.roughness = 0.28;
            }
            Self::Chrome => {
                m.base_color = [0.95, 0.95, 0.96, 1.0];
                m.metallic = 1.0;
                m.roughness = 0.045;
            }
            Self::Copper => {
                m.base_color = [0.955, 0.638, 0.538, 1.0];
                m.metallic = 1.0;
                m.roughness = 0.18;
            }
            Self::Gold => {
                m.base_color = [1.000, 0.766, 0.336, 1.0];
                m.metallic = 1.0;
                m.roughness = 0.14;
            }
            Self::BrushedMetal => {
                m.base_color = [0.76, 0.77, 0.79, 1.0];
                m.metallic = 1.0;
                m.roughness = 0.30;
                m.pbr_ext.anisotropy = 0.78;
            }
            Self::CarPaint => {
                m.base_color = [0.48, 0.03, 0.05, 1.0];
                m.metallic = 0.65;
                m.roughness = 0.26;
                m.pbr_ext.clearcoat = 1.0;
                m.pbr_ext.clearcoat_roughness = 0.05;
                m.shading_model = MaterialShadingModel::ClearCoat;
            }
            Self::ClearGlass => {
                m.base_color = [0.96, 0.98, 0.99, 0.25];
                m.opacity = 0.25;
                m.roughness = 0.045;
                m.blend_mode = MaterialBlendMode::Translucent;
                m.pbr_ext.transmission = 0.94;
                m.pbr_ext.ior = 1.52;
                m.pbr_ext.thickness = 0.02;
                m.pbr_ext.attenuation_color = [0.94, 0.98, 0.96];
                m.pbr_ext.attenuation_distance = 0.8;
            }
            Self::ColoredGlass => {
                m.base_color = [0.16, 0.68, 0.52, 0.35];
                m.opacity = 0.35;
                m.roughness = 0.06;
                m.blend_mode = MaterialBlendMode::Translucent;
                m.pbr_ext.transmission = 0.90;
                m.pbr_ext.ior = 1.53;
                m.pbr_ext.thickness = 0.06;
                m.pbr_ext.attenuation_color = [0.12, 0.72, 0.50];
                m.pbr_ext.attenuation_distance = 0.18;
            }
            Self::Water => {
                m.base_color = [0.08, 0.32, 0.44, 0.45];
                m.opacity = 0.45;
                m.roughness = 0.045;
                m.blend_mode = MaterialBlendMode::Translucent;
                m.pbr_ext.transmission = 0.92;
                m.pbr_ext.ior = 1.333;
                m.pbr_ext.thickness = 1.2;
                m.pbr_ext.attenuation_color = [0.18, 0.62, 0.76];
                m.pbr_ext.attenuation_distance = 2.5;
            }
            Self::Foliage => {
                m.base_color = [0.16, 0.34, 0.10, 1.0];
                m.roughness = 0.64;
                m.double_sided = true;
                m.shading_model = MaterialShadingModel::TwoSidedFoliage;
            }
            Self::EmissivePanel => {
                m.base_color = [0.95, 0.92, 0.85, 1.0];
                m.emissive = [1.0, 0.94, 0.84];
                m.emissive_strength = 6.0;
                m.shading_model = MaterialShadingModel::Unlit;
            }
            Self::AnimeStylized => {
                m.base_color = [0.88, 0.42, 0.48, 1.0];
                m.roughness = 0.75;
                m.shading_model = MaterialShadingModel::StylizedAnime;
            }
        }
        m
    }
}
