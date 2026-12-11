//! Declarative Complex Object Construction (`ObjectRecipe` RON/JSON) & Typed `SocketSet` (`engine_core::recipe`).
//!
//! Strictly separates declarative data descriptions (buildings, vehicles, modular props, machinery)
//! from geometric construction algorithms:
//! - Versioned schema (`RECIPE_SCHEMA_VERSION`)
//! - Dual serialization: human-editable **RON** (with comments) & MCP/AI-friendly **JSON**
//! - Compositional modifiers (`Repeat`, `Mirror`, `SocketBind`) without turning data into a scripting language
//! - Typed `SocketSet` with compatibility tags for snapping doors into openings, wheels onto axles, or weapons into hands

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

pub const RECIPE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MirrorAxis {
    X,
    Y,
    Z,
}

/// Typed attachment point (Anchor / Socket / Mount Point) on any procedural or static asset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocketDef {
    pub name: String,
    pub local_position: [f32; 3],
    /// Local Euler rotation in degrees `(yaw_y, pitch_x, roll_z)`.
    #[serde(default)]
    pub local_rotation_deg: [f32; 3],
    /// Semantic socket category (e.g. `"WheelMount"`, `"DoorFrame"`, `"HandGrip"`, `"RoofAnchor"`).
    pub socket_type: String,
    #[serde(default)]
    pub compatibility_tags: Vec<String>,
    #[serde(default = "default_socket_tol")]
    pub tolerance_m: f32,
}

fn default_socket_tol() -> f32 {
    0.05
}

impl SocketDef {
    pub fn local_pos(&self) -> Vec3 {
        Vec3::from_array(self.local_position)
    }

    pub fn local_rot(&self) -> Quat {
        Quat::from_euler(
            glam::EulerRot::YXZ,
            self.local_rotation_deg[0].to_radians(),
            self.local_rotation_deg[1].to_radians(),
            self.local_rotation_deg[2].to_radians(),
        )
    }

    pub fn is_compatible_with(&self, other: &SocketDef) -> bool {
        if self.socket_type == other.socket_type {
            return true;
        }
        self.compatibility_tags
            .iter()
            .any(|t| other.compatibility_tags.contains(t) || other.socket_type == *t)
    }
}

/// Collection of named sockets attached to an asset or `ObjectRecipe`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SocketSet {
    pub sockets: Vec<SocketDef>,
}

impl SocketSet {
    pub fn add(&mut self, socket: SocketDef) {
        self.sockets.push(socket);
    }

    pub fn find(&self, name: &str) -> Option<&SocketDef> {
        self.sockets.iter().find(|s| s.name == name)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RecipePrimitive {
    Box {
        size: [f32; 3],
    },
    Sphere {
        radius: f32,
        rings: u32,
        sectors: u32,
    },
    Extrude2D {
        outer_xz: Vec<[f32; 2]>,
        #[serde(default)]
        holes_xz: Vec<Vec<[f32; 2]>>,
        height: f32,
    },
    Lathe {
        profile_ry: Vec<[f32; 2]>,
        segments: u32,
    },
    Sweep {
        profile_2d: Vec<[f32; 2]>,
        path: Vec<[f32; 3]>,
        closed_profile: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RecipeModifier {
    Repeat {
        count: u32,
        step_pos: [f32; 3],
        #[serde(default)]
        step_rot_deg: [f32; 3],
    },
    Mirror {
        axis: MirrorAxis,
    },
    SocketBind {
        target_socket: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipePart {
    pub id: String,
    pub primitive: RecipePrimitive,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default = "default_scale_one")]
    pub scale: [f32; 3],
    #[serde(default)]
    pub material_override: Option<String>,
    #[serde(default)]
    pub modifiers: Vec<RecipeModifier>,
}

fn default_scale_one() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeDiagnostic {
    pub part_id: String,
    pub message: String,
    pub is_error: bool,
}

/// Complete declarative, versioned description of a complex 3D object (building, vehicle, prop).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectRecipe {
    pub schema_version: u32,
    pub name: String,
    pub category: String,
    pub default_material: String,
    pub parts: Vec<RecipePart>,
    #[serde(default)]
    pub sockets: SocketSet,
    #[serde(default)]
    pub box_uv_scale: Option<f32>,
}

impl ObjectRecipe {
    pub fn to_ron_pretty(&self) -> anyhow::Result<String> {
        Ok(ron::ser::to_string_pretty(
            self,
            ron::ser::PrettyConfig::default(),
        )?)
    }

    pub fn from_ron(src: &str) -> anyhow::Result<Self> {
        Ok(ron::from_str(src)?)
    }

    pub fn to_json_pretty(&self) -> anyhow::Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(src: &str) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(src)?)
    }

    /// Validates schema version, non-empty geometry, finite transforms, and valid socket references.
    pub fn validate(&self) -> Vec<RecipeDiagnostic> {
        let mut diags = Vec::new();
        if self.schema_version != RECIPE_SCHEMA_VERSION {
            diags.push(RecipeDiagnostic {
                part_id: self.name.clone(),
                message: format!(
                    "Schema version {} != supported {}",
                    self.schema_version, RECIPE_SCHEMA_VERSION
                ),
                is_error: true,
            });
        }
        if self.parts.is_empty() {
            diags.push(RecipeDiagnostic {
                part_id: self.name.clone(),
                message: "Recipe has zero parts".into(),
                is_error: true,
            });
        }
        for p in &self.parts {
            if !p.position.iter().all(|v| v.is_finite())
                || !p.scale.iter().all(|v| v.is_finite() && *v != 0.0)
            {
                diags.push(RecipeDiagnostic {
                    part_id: p.id.clone(),
                    message: "Invalid non-finite position or zero scale".into(),
                    is_error: true,
                });
            }
            for m in &p.modifiers {
                if let RecipeModifier::SocketBind { target_socket } = m {
                    if self.sockets.find(target_socket).is_none() {
                        diags.push(RecipeDiagnostic {
                            part_id: p.id.clone(),
                            message: format!(
                                "SocketBind references missing socket '{}'",
                                target_socket
                            ),
                            is_error: true,
                        });
                    }
                }
                if let RecipeModifier::Repeat { count, .. } = m {
                    if *count == 0 || *count > 256 {
                        diags.push(RecipeDiagnostic {
                            part_id: p.id.clone(),
                            message: format!("Repeat count {} outside safe range 1..=256", count),
                            is_error: true,
                        });
                    }
                }
            }
        }
        diags
    }

    /// Built-in declarative preset: modular urban building with repeated classical columns and roof cornice.
    pub fn preset_modular_building() -> Self {
        let mut sockets = SocketSet::default();
        sockets.add(SocketDef {
            name: "EntranceDoor".into(),
            local_position: [0.0, 0.0, 3.05],
            local_rotation_deg: [0.0, 0.0, 0.0],
            socket_type: "DoorFrame".into(),
            compatibility_tags: vec!["ArchitecturalOpening".into()],
            tolerance_m: 0.05,
        });
        Self {
            schema_version: RECIPE_SCHEMA_VERSION,
            name: "Modular_Palazzo_Facade".into(),
            category: "Architecture".into(),
            default_material: "stone".into(),
            sockets,
            box_uv_scale: Some(0.5),
            parts: vec![
                RecipePart {
                    id: "MainShell".into(),
                    primitive: RecipePrimitive::Extrude2D {
                        outer_xz: vec![[-4.0, -3.0], [4.0, -3.0], [4.0, 3.0], [-4.0, 3.0]],
                        holes_xz: vec![],
                        height: 8.0,
                    },
                    position: [0.0, 0.0, 0.0],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    material_override: None,
                    modifiers: vec![],
                },
                RecipePart {
                    id: "FrontColumns".into(),
                    primitive: RecipePrimitive::Lathe {
                        profile_ry: vec![[0.32, 0.0], [0.24, 0.25], [0.22, 3.6], [0.34, 3.9]],
                        segments: 14,
                    },
                    position: [-3.0, 0.0, 3.4],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    material_override: Some("marble".into()),
                    modifiers: vec![RecipeModifier::Repeat {
                        count: 4,
                        step_pos: [2.0, 0.0, 0.0],
                        step_rot_deg: [0.0, 0.0, 0.0],
                    }],
                },
            ],
        }
    }

    /// Built-in declarative preset: modular vehicle chassis with mirrored wheel mounts & cabin.
    pub fn preset_modular_vehicle() -> Self {
        let mut sockets = SocketSet::default();
        for (name, pos) in [
            ("Wheel_FL", [-0.95, 0.36, 1.35]),
            ("Wheel_FR", [0.95, 0.36, 1.35]),
            ("Wheel_RL", [-0.95, 0.36, -1.35]),
            ("Wheel_RR", [0.95, 0.36, -1.35]),
        ] {
            sockets.add(SocketDef {
                name: name.into(),
                local_position: pos,
                local_rotation_deg: [0.0, 0.0, 0.0],
                socket_type: "WheelMount".into(),
                compatibility_tags: vec!["VehicleAxle".into()],
                tolerance_m: 0.02,
            });
        }
        Self {
            schema_version: RECIPE_SCHEMA_VERSION,
            name: "Modular_Sedan_Chassis".into(),
            category: "Vehicle".into(),
            default_material: "car_paint".into(),
            sockets,
            box_uv_scale: Some(1.0),
            parts: vec![
                RecipePart {
                    id: "LowerBody".into(),
                    primitive: RecipePrimitive::Box {
                        size: [1.85, 0.62, 4.35],
                    },
                    position: [0.0, 0.62, 0.0],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    material_override: None,
                    modifiers: vec![],
                },
                RecipePart {
                    id: "Cabin".into(),
                    primitive: RecipePrimitive::Box {
                        size: [1.56, 0.56, 2.15],
                    },
                    position: [0.0, 1.18, -0.22],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    material_override: None,
                    modifiers: vec![],
                },
                RecipePart {
                    id: "Wheels_LeftSide".into(),
                    primitive: RecipePrimitive::Lathe {
                        profile_ry: vec![[0.36, -0.11], [0.36, 0.11]],
                        segments: 16,
                    },
                    position: [-0.95, 0.36, 1.35],
                    rotation_deg: [0.0, 0.0, 90.0],
                    scale: [1.0, 1.0, 1.0],
                    material_override: Some("rubber".into()),
                    modifiers: vec![
                        RecipeModifier::Repeat {
                            count: 2,
                            step_pos: [0.0, 0.0, -2.70],
                            step_rot_deg: [0.0, 0.0, 0.0],
                        },
                        RecipeModifier::Mirror {
                            axis: MirrorAxis::X,
                        },
                    ],
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_recipe_ron_and_json_roundtrip_and_validation() {
        let building = ObjectRecipe::preset_modular_building();
        assert!(building.validate().is_empty());

        let ron_str = building.to_ron_pretty().expect("serialize RON");
        let parsed_ron = ObjectRecipe::from_ron(&ron_str).expect("parse RON");
        assert_eq!(parsed_ron.name, building.name);
        assert_eq!(parsed_ron.parts.len(), 2);

        let vehicle = ObjectRecipe::preset_modular_vehicle();
        assert!(vehicle.validate().is_empty());
        let json_str = vehicle.to_json_pretty().expect("serialize JSON");
        let parsed_json = ObjectRecipe::from_json(&json_str).expect("parse JSON");
        assert_eq!(parsed_json.sockets.sockets.len(), 4);
    }
}
