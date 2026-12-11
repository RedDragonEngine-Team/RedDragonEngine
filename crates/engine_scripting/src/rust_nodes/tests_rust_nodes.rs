//! Comprehensive Unit & Integration Tests for Full Rust-to-Node Blueprints:
//! Borrow Checker, Exhaustive Match, Trait Bounds, Codegen, IR VM & 3 Complete Templates.

use super::*;

#[test]
fn test_rust_type_system_copy_rules_and_ue5_pin_colors() {
    assert!(RustType::F32.is_copy());
    assert!(RustType::Vec3.is_copy());
    assert!(RustType::Option(Box::new(RustType::I32)).is_copy());
    assert!(!RustType::String.is_copy());
    assert!(!RustType::Vec(Box::new(RustType::F32)).is_copy());
    assert_eq!(
        RustType::Result(Box::new(RustType::F32), Box::new(RustType::String)).to_rust_syntax(),
        "Result<f32, String>"
    );
    assert_eq!(
        OwnershipMode::MutRef.format_type(&RustType::Vec3),
        "&mut Vec3"
    );
    assert_ne!(
        RustType::Bool.ue5_pin_color_rgb(),
        RustType::String.ue5_pin_color_rgb()
    );
}

#[test]
fn test_borrow_checker_catches_use_after_move_and_mut_aliasing_and_non_exhaustive_match() {
    let mut reg = RustNodeRegistry::with_engine_defaults();
    reg.register_trait_impl("BP_RustDamageStateSystem", "IDamageable");

    // 1. Use-after-move on non-Copy String
    let bad_move = RustBlueprintUnit {
        name: "BP_BadMove".into(),
        parent_class: "Actor".into(),
        components: vec![],
        implemented_interfaces: vec![],
        member_vars: vec![],
        dispatchers: vec![],
        functions: vec![RustBlueprintFn {
            name: "test".into(),
            is_pure: false,
            generic_params: vec![],
            params: vec![("label".into(), RustType::String, OwnershipMode::Owned)],
            return_type: RustType::Unit,
            ops: vec![
                RustGraphOp::AccessVar {
                    var: "label".into(),
                    mode: OwnershipMode::Owned,
                },
                RustGraphOp::AccessVar {
                    var: "label".into(),
                    mode: OwnershipMode::SharedRef,
                },
            ],
        }],
    };
    let diags = validate_blueprint_unit(&bad_move, &reg);
    assert!(diags.iter().any(
        |d| matches!(d, CompileDiagnostic::UseAfterMove { var_name, .. } if var_name == "label")
    ));

    // 2. Mutable borrow conflict (&T + &mut T simultaneously)
    let bad_borrow = RustBlueprintUnit {
        name: "BP_BadBorrow".into(),
        parent_class: "Actor".into(),
        components: vec![],
        implemented_interfaces: vec![],
        member_vars: vec![],
        dispatchers: vec![],
        functions: vec![RustBlueprintFn {
            name: "test".into(),
            is_pure: false,
            generic_params: vec![],
            params: vec![(
                "buf".into(),
                RustType::Vec(Box::new(RustType::F32)),
                OwnershipMode::Owned,
            )],
            return_type: RustType::Unit,
            ops: vec![
                RustGraphOp::AccessVar {
                    var: "buf".into(),
                    mode: OwnershipMode::SharedRef,
                },
                RustGraphOp::AccessVar {
                    var: "buf".into(),
                    mode: OwnershipMode::MutRef,
                },
            ],
        }],
    };
    let diags2 = validate_blueprint_unit(&bad_borrow, &reg);
    assert!(diags2.iter().any(|d| matches!(d, CompileDiagnostic::MutableBorrowConflict { var_name, .. } if var_name == "buf")));

    // 3. Non-exhaustive enum match + missing trait bound
    let bad_match = RustBlueprintUnit {
        name: "BP_BadMatch".into(),
        parent_class: "Actor".into(),
        components: vec![],
        implemented_interfaces: vec![],
        member_vars: vec![],
        dispatchers: vec![],
        functions: vec![RustBlueprintFn {
            name: "test".into(),
            is_pure: false,
            generic_params: vec![],
            params: vec![],
            return_type: RustType::Unit,
            ops: vec![
                RustGraphOp::MatchEnum {
                    scrutinee_var: "d".into(),
                    enum_name: "DamageType".into(),
                    arms: vec![("Physical".into(), vec![])],
                    wildcard: None,
                },
                RustGraphOp::CallTraitMethod {
                    target_type: "StaticRock".into(),
                    trait_name: "IDamageable".into(),
                    method_name: "apply_damage".into(),
                    out_var: None,
                },
            ],
        }],
    };
    let diags3 = validate_blueprint_unit(&bad_match, &reg);
    assert!(diags3.iter().any(|d| matches!(d, CompileDiagnostic::NonExhaustiveMatch { missing_variants, .. } if missing_variants.len() == 2)));
    assert!(diags3.iter().any(|d| matches!(d, CompileDiagnostic::MissingTraitBound { required_trait, .. } if required_trait == "IDamageable")));
}

#[test]
fn test_all_three_complete_rust_blueprints_validate_codegen_and_execute() {
    let reg = RustNodeRegistry::with_engine_defaults();

    // 1. Inventory Blueprint: Option::None propagates via `?` safely without panic; Herb heals +35 -> 100.0
    let inv = make_bp_rust_inventory_system();
    assert!(validate_blueprint_unit(&inv, &reg).is_empty());
    let src_inv = compile_to_rust_source(&inv);
    assert!(src_inv.contains("let item = maybe_item?;"));
    assert!(src_inv.contains("match item {"));

    let res_none = IrVm::execute_fn(
        &inv,
        "use_selected_item",
        &[("maybe_item", RustVal::Option(None))],
    )
    .unwrap();
    assert!(res_none.early_returned_via_try);
    assert_eq!(res_none.return_value, Some(RustVal::Option(None)));

    let herb = RustVal::EnumVariant {
        enum_name: "ItemKind".into(),
        variant: "Herb".into(),
        fields: vec![("heal".into(), RustVal::F32(35.0))],
    };
    let res_herb = IrVm::execute_fn(
        &inv,
        "use_selected_item",
        &[("maybe_item", RustVal::Option(Some(Box::new(herb))))],
    )
    .unwrap();
    assert_eq!(res_herb.return_value, Some(RustVal::F32(100.0)));
    assert!(res_herb
        .emitted_dispatchers
        .contains(&"OnItemUsed".to_string()));

    // 2. Damage State Blueprint: Fire deals 40 -> 60 HP + spawns embers VFX
    let dmg = make_bp_rust_damage_state_system();
    assert!(validate_blueprint_unit(&dmg, &reg).is_empty());
    let fire = RustVal::EnumVariant {
        enum_name: "DamageType".into(),
        variant: "Fire".into(),
        fields: vec![("dps".into(), RustVal::F32(40.0))],
    };
    let res_fire = IrVm::execute_fn(&dmg, "apply_damage", &[("damage", fire)]).unwrap();
    assert_eq!(res_fire.return_value, Some(RustVal::F32(60.0)));
    assert!(res_fire
        .engine_calls
        .contains(&"vfx::spawn_burn_embers".to_string()));

    // 3. Universal Entity Controller: ForEach over 2 multipliers -> 5.0 + 0.75 * 2 = 6.5
    let ctrl = make_bp_rust_universal_controller();
    assert!(validate_blueprint_unit(&ctrl, &reg).is_empty());
    let res_spd = IrVm::execute_fn(&ctrl, "compute_effective_speed", &[]).unwrap();
    assert_eq!(res_spd.return_value, Some(RustVal::F32(6.5)));
}
