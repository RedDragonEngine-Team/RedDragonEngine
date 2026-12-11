//! Full Rust Type System, Ownership/Borrowing Semantics, Pin Color Coding (UE5 Style),
//! and Extensible Rust-to-Node Reflection Registry.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Full representation of Rust types exposed as Blueprint data pins.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RustType {
    Unit,
    Bool,
    I8,
    I16,
    I32,
    I64,
    I128,
    Isize,
    U8,
    U16,
    U32,
    U64,
    U128,
    Usize,
    F32,
    F64,
    Char,
    String,
    StrRef,
    Vec(Box<RustType>),
    Option(Box<RustType>),
    Result(Box<RustType>, Box<RustType>),
    HashMap(Box<RustType>, Box<RustType>),
    Tuple(Vec<RustType>),
    // Engine math & core handles
    Vec2,
    Vec3,
    Vec4,
    Quat,
    Mat4,
    Transform,
    EntityId,
    // Reflected user / engine types & generics
    Struct(String),
    Enum(String),
    TraitObject(String),
    GenericParam { name: String, bounds: Vec<String> },
}

impl RustType {
    /// Returns `true` if this Rust type implements `Copy` (moving does not invalidate source).
    pub fn is_copy(&self) -> bool {
        matches!(
            self,
            Self::Unit
                | Self::Bool
                | Self::I8
                | Self::I16
                | Self::I32
                | Self::I64
                | Self::I128
                | Self::Isize
                | Self::U8
                | Self::U16
                | Self::U32
                | Self::U64
                | Self::U128
                | Self::Usize
                | Self::F32
                | Self::F64
                | Self::Char
                | Self::StrRef
                | Self::Vec2
                | Self::Vec3
                | Self::Vec4
                | Self::Quat
                | Self::Mat4
                | Self::Transform
                | Self::EntityId
        ) || matches!(self, Self::Option(inner) if inner.is_copy())
            || matches!(self, Self::Result(ok, err) if ok.is_copy() && err.is_copy())
            || matches!(self, Self::Tuple(elems) if elems.iter().all(Self::is_copy))
    }

    /// Canonical Rust syntax for deterministic code generation.
    pub fn to_rust_syntax(&self) -> String {
        match self {
            Self::Unit => "()".into(),
            Self::Bool => "bool".into(),
            Self::I8 => "i8".into(),
            Self::I16 => "i16".into(),
            Self::I32 => "i32".into(),
            Self::I64 => "i64".into(),
            Self::I128 => "i128".into(),
            Self::Isize => "isize".into(),
            Self::U8 => "u8".into(),
            Self::U16 => "u16".into(),
            Self::U32 => "u32".into(),
            Self::U64 => "u64".into(),
            Self::U128 => "u128".into(),
            Self::Usize => "usize".into(),
            Self::F32 => "f32".into(),
            Self::F64 => "f64".into(),
            Self::Char => "char".into(),
            Self::String => "String".into(),
            Self::StrRef => "&str".into(),
            Self::Vec(t) => format!("Vec<{}>", t.to_rust_syntax()),
            Self::Option(t) => format!("Option<{}>", t.to_rust_syntax()),
            Self::Result(ok, err) => {
                format!("Result<{}, {}>", ok.to_rust_syntax(), err.to_rust_syntax())
            }
            Self::HashMap(k, v) => {
                format!("HashMap<{}, {}>", k.to_rust_syntax(), v.to_rust_syntax())
            }
            Self::Tuple(ts) => {
                let inner: Vec<String> = ts.iter().map(Self::to_rust_syntax).collect();
                format!("({})", inner.join(", "))
            }
            Self::Vec2 => "Vec2".into(),
            Self::Vec3 => "Vec3".into(),
            Self::Vec4 => "Vec4".into(),
            Self::Quat => "Quat".into(),
            Self::Mat4 => "Mat4".into(),
            Self::Transform => "Transform".into(),
            Self::EntityId => "EntityId".into(),
            Self::Struct(n) | Self::Enum(n) => n.clone(),
            Self::TraitObject(t) => format!("&dyn {t}"),
            Self::GenericParam { name, .. } => name.clone(),
        }
    }

    /// UE5-inspired RGB pin color convention for visual graph clarity.
    pub fn ue5_pin_color_rgb(&self) -> [u8; 3] {
        match self {
            Self::Unit => [255, 255, 255],
            Self::Bool => [180, 26, 26],
            Self::I8
            | Self::I16
            | Self::I32
            | Self::I64
            | Self::I128
            | Self::Isize
            | Self::U8
            | Self::U16
            | Self::U32
            | Self::U64
            | Self::U128
            | Self::Usize => [32, 212, 166],
            Self::F32 | Self::F64 => [138, 224, 52],
            Self::Char | Self::String | Self::StrRef => [236, 78, 178],
            Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Quat => [248, 198, 36],
            Self::Mat4 | Self::Transform => [236, 122, 32],
            Self::EntityId => [52, 168, 245],
            Self::Vec(_) | Self::HashMap(_, _) => [164, 108, 245],
            Self::Option(_) => [64, 196, 255],
            Self::Result(_, _) => [255, 132, 64],
            Self::Struct(_) | Self::Tuple(_) => [58, 132, 228],
            Self::Enum(_) => [28, 162, 118],
            Self::TraitObject(_) => [212, 168, 64],
            Self::GenericParam { .. } => [175, 185, 200],
        }
    }
}

/// Visual ownership / borrowing mode on every Blueprint data pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OwnershipMode {
    /// Owned value (`T`: Move for non-Copy, Copy for Copy types).
    Owned,
    /// Immutable shared borrow (`&T`, multiple readers allowed simultaneously).
    SharedRef,
    /// Exclusive mutable borrow (`&mut T`, diamond/aliasing forbidden at compile-time).
    MutRef,
}

impl OwnershipMode {
    pub fn badge(&self) -> &'static str {
        match self {
            Self::Owned => "move",
            Self::SharedRef => "&",
            Self::MutRef => "&mut",
        }
    }

    pub fn format_type(&self, ty: &RustType) -> String {
        let base = ty.to_rust_syntax();
        match self {
            Self::Owned => base,
            Self::SharedRef => format!("&{base}"),
            Self::MutRef => format!("&mut {base}"),
        }
    }
}

/// Typed data pin specification for reflected Rust nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RustPinSpec {
    pub name: String,
    pub ty: RustType,
    pub ownership: OwnershipMode,
    pub tooltip: String,
}

impl RustPinSpec {
    pub fn owned(name: impl Into<String>, ty: RustType) -> Self {
        Self {
            name: name.into(),
            ty,
            ownership: OwnershipMode::Owned,
            tooltip: String::new(),
        }
    }
    pub fn shared(name: impl Into<String>, ty: RustType) -> Self {
        Self {
            name: name.into(),
            ty,
            ownership: OwnershipMode::SharedRef,
            tooltip: String::new(),
        }
    }
    pub fn mut_ref(name: impl Into<String>, ty: RustType) -> Self {
        Self {
            name: name.into(),
            ty,
            ownership: OwnershipMode::MutRef,
            tooltip: String::new(),
        }
    }
}

/// Reflected Rust `struct` definition exposed to Make/Break/Field nodes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustStructDef {
    pub name: String,
    pub fields: Vec<(String, RustType)>,
    pub generic_params: Vec<String>,
    pub derives: Vec<String>,
    pub doc: String,
}

/// Reflected Rust `enum` variant with optional typed payload fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustEnumVariant {
    pub name: String,
    pub fields: Vec<(String, RustType)>,
}

/// Reflected Rust `enum` definition exposed to MakeVariant & exhaustive `Match` nodes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustEnumDef {
    pub name: String,
    pub variants: Vec<RustEnumVariant>,
    pub generic_params: Vec<String>,
    pub doc: String,
}

/// Reflected Rust `trait` (also acts as a UE5 `BlueprintInterface` contract!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustTraitMethod {
    pub name: String,
    pub self_mode: OwnershipMode,
    pub is_pure: bool,
    pub inputs: Vec<RustPinSpec>,
    pub outputs: Vec<RustPinSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustTraitDef {
    pub name: String,
    pub methods: Vec<RustTraitMethod>,
    pub doc: String,
}

/// Signature of any reflected Rust function or Engine API method exposed in the Node Palette.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustNodeSignature {
    pub id: String,
    pub title: String,
    pub category: String,
    pub is_pure: bool,
    pub generic_params: Vec<(String, Vec<String>)>,
    pub inputs: Vec<RustPinSpec>,
    pub outputs: Vec<RustPinSpec>,
    pub doc: String,
}

/// Extensible Reflection Registry mapping Rust structs, enums, traits, std/iter/math ops,
/// and Engine subsystem APIs into Blueprint nodes.
#[derive(Debug, Clone, Default)]
pub struct RustNodeRegistry {
    pub structs: HashMap<String, RustStructDef>,
    pub enums: HashMap<String, RustEnumDef>,
    pub traits: HashMap<String, RustTraitDef>,
    pub functions: HashMap<String, RustNodeSignature>,
    /// Tracks which types implement which traits: `(type_name, trait_name)`.
    pub trait_impls: HashMap<String, Vec<String>>,
}

impl RustNodeRegistry {
    /// Builds the default Engine-Wide Rust Registry (std primitives, Option/Result, Vec,
    /// Math, Transform, Physics, Input, Audio, UI, Animation, AI, Spawn/Despawn, Timer).
    pub fn with_engine_defaults() -> Self {
        let mut reg = Self::default();

        // Core Engine & Gameplay Enums
        reg.register_enum(RustEnumDef {
            name: "DamageType".into(),
            variants: vec![
                RustEnumVariant {
                    name: "Physical".into(),
                    fields: vec![("amount".into(), RustType::F32)],
                },
                RustEnumVariant {
                    name: "Fire".into(),
                    fields: vec![
                        ("dps".into(), RustType::F32),
                        ("duration".into(), RustType::F32),
                    ],
                },
                RustEnumVariant {
                    name: "Poison".into(),
                    fields: vec![("stacks".into(), RustType::U32)],
                },
            ],
            generic_params: vec![],
            doc: "Typed damage payload enum for exhaustive Match dispatch.".into(),
        });

        reg.register_enum(RustEnumDef {
            name: "ItemKind".into(),
            variants: vec![
                RustEnumVariant {
                    name: "Weapon".into(),
                    fields: vec![("ammo".into(), RustType::U32)],
                },
                RustEnumVariant {
                    name: "Herb".into(),
                    fields: vec![("heal".into(), RustType::F32)],
                },
                RustEnumVariant {
                    name: "Key".into(),
                    fields: vec![("door_id".into(), RustType::String)],
                },
            ],
            generic_params: vec![],
            doc: "Typed inventory item enum with per-variant payloads.".into(),
        });

        // Core UE5-style Blueprint Interfaces (Rust Traits)
        reg.register_trait(RustTraitDef {
            name: "IDamageable".into(),
            methods: vec![RustTraitMethod {
                name: "apply_damage".into(),
                self_mode: OwnershipMode::MutRef,
                is_pure: false,
                inputs: vec![RustPinSpec::owned(
                    "damage",
                    RustType::Enum("DamageType".into()),
                )],
                outputs: vec![RustPinSpec::owned("remaining_hp", RustType::F32)],
            }],
            doc: "Decoupled combat interface implemented by players, enemies, and destructibles."
                .into(),
        });

        reg.register_trait(RustTraitDef {
            name: "IInteractable".into(),
            methods: vec![RustTraitMethod {
                name: "on_interact".into(),
                self_mode: OwnershipMode::MutRef,
                is_pure: false,
                inputs: vec![RustPinSpec::owned("instigator", RustType::EntityId)],
                outputs: vec![RustPinSpec::owned(
                    "result",
                    RustType::Result(Box::new(RustType::String), Box::new(RustType::String)),
                )],
            }],
            doc: "Universal interaction interface for doors, pickups, NPCs, and vehicles.".into(),
        });

        // Engine-wide reflected API nodes (multi-genre coverage)
        let engine_nodes = [
            RustNodeSignature {
                id: "rust.option.try".into(),
                title: "Try (?) Option / Result".into(),
                category: "Rust | Control Flow".into(),
                is_pure: false,
                generic_params: vec![("T".into(), vec![])],
                inputs: vec![RustPinSpec::owned(
                    "input",
                    RustType::Option(Box::new(RustType::GenericParam {
                        name: "T".into(),
                        bounds: vec![],
                    })),
                )],
                outputs: vec![RustPinSpec::owned(
                    "value",
                    RustType::GenericParam {
                        name: "T".into(),
                        bounds: vec![],
                    },
                )],
                doc: "Propagates None/Err cleanly without panicking.".into(),
            },
            RustNodeSignature {
                id: "rust.vec.push".into(),
                title: "Vec::push (&mut Vec<T>)".into(),
                category: "Rust | Collections".into(),
                is_pure: false,
                generic_params: vec![("T".into(), vec![])],
                inputs: vec![
                    RustPinSpec::mut_ref(
                        "vec",
                        RustType::Vec(Box::new(RustType::GenericParam {
                            name: "T".into(),
                            bounds: vec![],
                        })),
                    ),
                    RustPinSpec::owned(
                        "item",
                        RustType::GenericParam {
                            name: "T".into(),
                            bounds: vec![],
                        },
                    ),
                ],
                outputs: vec![],
                doc: "Appends an owned element to a mutable Vec borrow.".into(),
            },
            RustNodeSignature {
                id: "engine.transform.set_location".into(),
                title: "Transform::SetLocation".into(),
                category: "Engine | Transform".into(),
                is_pure: false,
                generic_params: vec![],
                inputs: vec![
                    RustPinSpec::owned("entity", RustType::EntityId),
                    RustPinSpec::owned("location", RustType::Vec3),
                ],
                outputs: vec![],
                doc: "Moves an entity to a new world-space location.".into(),
            },
            RustNodeSignature {
                id: "engine.physics.raycast".into(),
                title: "Physics::RaycastClosest".into(),
                category: "Engine | Physics".into(),
                is_pure: true,
                generic_params: vec![],
                inputs: vec![
                    RustPinSpec::owned("origin", RustType::Vec3),
                    RustPinSpec::owned("direction", RustType::Vec3),
                    RustPinSpec::owned("max_dist", RustType::F32),
                ],
                outputs: vec![RustPinSpec::owned(
                    "hit",
                    RustType::Option(Box::new(RustType::Vec3)),
                )],
                doc: "Casts a ray through Rapier3D BVH and returns Option<Vec3> hit point.".into(),
            },
            RustNodeSignature {
                id: "engine.audio.play_3d".into(),
                title: "Audio::PlaySoundAtLocation".into(),
                category: "Engine | Audio".into(),
                is_pure: false,
                generic_params: vec![],
                inputs: vec![
                    RustPinSpec::shared("cue_id", RustType::String),
                    RustPinSpec::owned("location", RustType::Vec3),
                ],
                outputs: vec![],
                doc: "Triggers a spatialized 3D audio cue through the AcousticWorld.".into(),
            },
            RustNodeSignature {
                id: "engine.ui.set_widget_text".into(),
                title: "UI::SetWidgetText".into(),
                category: "Engine | UI".into(),
                is_pure: false,
                generic_params: vec![],
                inputs: vec![
                    RustPinSpec::shared("widget", RustType::String),
                    RustPinSpec::shared("text", RustType::String),
                ],
                outputs: vec![],
                doc: "Updates a UMG widget text label at runtime.".into(),
            },
            RustNodeSignature {
                id: "engine.anim.play_montage".into(),
                title: "Animation::PlayClip".into(),
                category: "Engine | Animation".into(),
                is_pure: false,
                generic_params: vec![],
                inputs: vec![
                    RustPinSpec::owned("entity", RustType::EntityId),
                    RustPinSpec::shared("clip_name", RustType::String),
                ],
                outputs: vec![],
                doc: "Plays a skeletal animation clip or ABP state.".into(),
            },
            RustNodeSignature {
                id: "engine.world.spawn".into(),
                title: "World::SpawnActor".into(),
                category: "Engine | World".into(),
                is_pure: false,
                generic_params: vec![],
                inputs: vec![
                    RustPinSpec::shared("class_name", RustType::String),
                    RustPinSpec::owned("transform", RustType::Transform),
                ],
                outputs: vec![RustPinSpec::owned("entity", RustType::EntityId)],
                doc: "Spawns a Blueprint or Actor class instance in the active World.".into(),
            },
        ];
        for n in engine_nodes {
            reg.register_function(n);
        }
        reg
    }

    pub fn register_struct(&mut self, def: RustStructDef) {
        self.structs.insert(def.name.clone(), def);
    }

    pub fn register_enum(&mut self, def: RustEnumDef) {
        self.enums.insert(def.name.clone(), def);
    }

    pub fn register_trait(&mut self, def: RustTraitDef) {
        self.traits.insert(def.name.clone(), def);
    }

    pub fn register_function(&mut self, sig: RustNodeSignature) {
        self.functions.insert(sig.id.clone(), sig);
    }

    pub fn register_trait_impl(
        &mut self,
        type_name: impl Into<String>,
        trait_name: impl Into<String>,
    ) {
        self.trait_impls
            .entry(type_name.into())
            .or_default()
            .push(trait_name.into());
    }

    pub fn implements_trait(&self, type_name: &str, trait_name: &str) -> bool {
        self.trait_impls
            .get(type_name)
            .is_some_and(|list| list.iter().any(|t| t == trait_name))
    }

    pub fn search_functions(&self, query: &str) -> Vec<&RustNodeSignature> {
        let q = query.to_ascii_lowercase();
        let mut res: Vec<&RustNodeSignature> = self
            .functions
            .values()
            .filter(|f| {
                q.is_empty()
                    || f.title.to_ascii_lowercase().contains(&q)
                    || f.category.to_ascii_lowercase().contains(&q)
                    || f.id.to_ascii_lowercase().contains(&q)
            })
            .collect();
        res.sort_by(|a, b| a.category.cmp(&b.category).then(a.title.cmp(&b.title)));
        res
    }
}
