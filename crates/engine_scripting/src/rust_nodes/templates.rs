//! Complete Ready-to-Use Rust Blueprint Library (UE5 Style):
//! 1. `BP_RustInventorySystem` — `enum ItemKind` + `Option<ItemKind>` + `Try (?)` + exhaustive `match`
//! 2. `BP_RustDamageStateSystem` — `trait IDamageable` + `enum DamageType` + `&mut` borrow + Event Dispatcher
//! 3. `BP_RustUniversalEntityController` — Multi-genre controller (`ForEach` over buffs + Pure math + Engine APIs)

use super::compiler::{ArithmeticOp, RustBlueprintFn, RustBlueprintUnit, RustGraphOp, RustVal};
use super::types::{OwnershipMode, RustType};

/// Blueprint 1: Complete Inventory System using `enum ItemKind`, `Option<T>`, `Try (?)`, and exhaustive `match`.
pub fn make_bp_rust_inventory_system() -> RustBlueprintUnit {
    RustBlueprintUnit {
        name: "BP_RustInventorySystem".into(),
        parent_class: "ActorComponent".into(),
        components: vec![
            "InventoryStorageComponent".into(),
            "AudioFeedbackComponent".into(),
        ],
        implemented_interfaces: vec!["IInteractable".into()],
        member_vars: vec![
            ("player_hp".into(), RustType::F32, RustVal::F32(65.0)),
            ("ammo_reserve".into(), RustType::U32, RustVal::U64(12)),
            (
                "items".into(),
                RustType::Vec(Box::new(RustType::Enum("ItemKind".into()))),
                RustVal::Vec(vec![]),
            ),
        ],
        dispatchers: vec!["OnItemUsed".into(), "OnDoorUnlocked".into()],
        functions: vec![RustBlueprintFn {
            name: "use_selected_item".into(),
            is_pure: false,
            generic_params: vec![],
            params: vec![(
                "maybe_item".into(),
                RustType::Option(Box::new(RustType::Enum("ItemKind".into()))),
                OwnershipMode::Owned,
            )],
            return_type: RustType::Option(Box::new(RustType::F32)),
            ops: vec![
                // Safe `?` propagation: returns Option::None immediately without panic if slot is empty!
                RustGraphOp::TryPropagate {
                    input_var: "maybe_item".into(),
                    out_var: "item".into(),
                },
                // Exhaustive Rust `match` covering Weapon, Herb, Key
                RustGraphOp::MatchEnum {
                    scrutinee_var: "item".into(),
                    enum_name: "ItemKind".into(),
                    arms: vec![
                        (
                            "Weapon".into(),
                            vec![
                                RustGraphOp::EngineApiCall {
                                    subsystem: "audio".into(),
                                    method: "play_reload_sfx".into(),
                                    arg_var: None,
                                },
                                RustGraphOp::EmitDispatcher {
                                    dispatcher_name: "OnItemUsed".into(),
                                    payload_var: None,
                                },
                                RustGraphOp::ReturnVar {
                                    var: "player_hp".into(),
                                },
                            ],
                        ),
                        (
                            "Herb".into(),
                            vec![
                                RustGraphOp::FloatBinary {
                                    out_var: "player_hp".into(),
                                    lhs_var: "player_hp".into(),
                                    op: ArithmeticOp::Add,
                                    rhs: 35.0,
                                },
                                RustGraphOp::FloatBinary {
                                    out_var: "player_hp".into(),
                                    lhs_var: "player_hp".into(),
                                    op: ArithmeticOp::ClampMax,
                                    rhs: 100.0,
                                },
                                RustGraphOp::EngineApiCall {
                                    subsystem: "ui".into(),
                                    method: "refresh_health_bar".into(),
                                    arg_var: Some("player_hp".into()),
                                },
                                RustGraphOp::EmitDispatcher {
                                    dispatcher_name: "OnItemUsed".into(),
                                    payload_var: None,
                                },
                                RustGraphOp::ReturnVar {
                                    var: "player_hp".into(),
                                },
                            ],
                        ),
                        (
                            "Key".into(),
                            vec![
                                RustGraphOp::EmitDispatcher {
                                    dispatcher_name: "OnDoorUnlocked".into(),
                                    payload_var: Some("door_id".into()),
                                },
                                RustGraphOp::ReturnVar {
                                    var: "player_hp".into(),
                                },
                            ],
                        ),
                    ],
                    wildcard: None,
                },
            ],
        }],
    }
}

/// Blueprint 2: Complete Damage & Status System implementing `trait IDamageable` with exhaustive `match` on `DamageType`.
pub fn make_bp_rust_damage_state_system() -> RustBlueprintUnit {
    RustBlueprintUnit {
        name: "BP_RustDamageStateSystem".into(),
        parent_class: "ActorComponent".into(),
        components: vec!["HealthComponent".into(), "VfxFeedbackComponent".into()],
        implemented_interfaces: vec!["IDamageable".into()],
        member_vars: vec![
            ("health".into(), RustType::F32, RustVal::F32(100.0)),
            ("armor_mult".into(), RustType::F32, RustVal::F32(0.8)),
        ],
        dispatchers: vec!["OnDamaged".into(), "OnEntityDied".into()],
        functions: vec![RustBlueprintFn {
            name: "apply_damage".into(),
            is_pure: false,
            generic_params: vec![],
            params: vec![(
                "damage".into(),
                RustType::Enum("DamageType".into()),
                OwnershipMode::Owned,
            )],
            return_type: RustType::F32,
            ops: vec![
                RustGraphOp::MatchEnum {
                    scrutinee_var: "damage".into(),
                    enum_name: "DamageType".into(),
                    arms: vec![
                        (
                            "Physical".into(),
                            vec![
                                RustGraphOp::FloatBinary {
                                    out_var: "health".into(),
                                    lhs_var: "health".into(),
                                    op: ArithmeticOp::Sub,
                                    rhs: 25.0,
                                },
                                RustGraphOp::EngineApiCall {
                                    subsystem: "audio".into(),
                                    method: "play_impact_hit".into(),
                                    arg_var: None,
                                },
                            ],
                        ),
                        (
                            "Fire".into(),
                            vec![
                                RustGraphOp::FloatBinary {
                                    out_var: "health".into(),
                                    lhs_var: "health".into(),
                                    op: ArithmeticOp::Sub,
                                    rhs: 40.0,
                                },
                                RustGraphOp::EngineApiCall {
                                    subsystem: "vfx".into(),
                                    method: "spawn_burn_embers".into(),
                                    arg_var: None,
                                },
                            ],
                        ),
                        (
                            "Poison".into(),
                            vec![RustGraphOp::FloatBinary {
                                out_var: "health".into(),
                                lhs_var: "health".into(),
                                op: ArithmeticOp::Sub,
                                rhs: 15.0,
                            }],
                        ),
                    ],
                    wildcard: None,
                },
                RustGraphOp::FloatBinary {
                    out_var: "health".into(),
                    lhs_var: "health".into(),
                    op: ArithmeticOp::ClampMin,
                    rhs: 0.0,
                },
                RustGraphOp::EmitDispatcher {
                    dispatcher_name: "OnDamaged".into(),
                    payload_var: Some("health".into()),
                },
                RustGraphOp::ReturnVar {
                    var: "health".into(),
                },
            ],
        }],
    }
}

/// Blueprint 3: Multi-Genre Reusable Entity Controller (`ForEach` over speed modifiers + Pure math + Engine APIs).
pub fn make_bp_rust_universal_controller() -> RustBlueprintUnit {
    RustBlueprintUnit {
        name: "BP_RustUniversalEntityController".into(),
        parent_class: "Character".into(),
        components: vec![
            "CapsuleComponent".into(),
            "CharacterMovementComponent".into(),
            "CameraComponent".into(),
        ],
        implemented_interfaces: vec!["IDamageable".into(), "IInteractable".into()],
        member_vars: vec![
            ("base_speed".into(), RustType::F32, RustVal::F32(5.0)),
            (
                "speed_multipliers".into(),
                RustType::Vec(Box::new(RustType::F32)),
                RustVal::Vec(vec![RustVal::F32(1.2), RustVal::F32(1.1)]),
            ),
        ],
        dispatchers: vec!["OnSpeedChanged".into()],
        functions: vec![RustBlueprintFn {
            name: "compute_effective_speed".into(),
            is_pure: true,
            generic_params: vec![],
            params: vec![],
            return_type: RustType::F32,
            ops: vec![
                RustGraphOp::LetBind {
                    var: "eff_speed".into(),
                    ty: RustType::F32,
                    value: RustVal::F32(5.0),
                },
                RustGraphOp::ForEachVec {
                    vec_var: "speed_multipliers".into(),
                    item_var: "mult".into(),
                    body: vec![RustGraphOp::FloatBinary {
                        out_var: "eff_speed".into(),
                        lhs_var: "eff_speed".into(),
                        op: ArithmeticOp::Add,
                        rhs: 0.75,
                    }],
                },
                RustGraphOp::EngineApiCall {
                    subsystem: "physics".into(),
                    method: "set_max_walk_speed".into(),
                    arg_var: Some("eff_speed".into()),
                },
                RustGraphOp::ReturnVar {
                    var: "eff_speed".into(),
                },
            ],
        }],
    }
}
