//! Repeatable Release Benchmark for the Full Rust-to-Node UE5 Blueprint System (`engine-cli bench-bp`).

use engine_scripting::rust_nodes::*;
use std::time::Instant;

pub fn run_rust_blueprint_benchmark() {
    println!("=== FULL RUST-TO-NODE UE5 BLUEPRINT BENCHMARK ===");
    println!("Target: Windows x86_64 | Pure Rust | Borrow Checker + Codegen + Typed IR VM\n");

    let reg = RustNodeRegistry::with_engine_defaults();
    let inv = make_bp_rust_inventory_system();
    let dmg = make_bp_rust_damage_state_system();
    let ctrl = make_bp_rust_universal_controller();

    // 1. Borrow Checker & Exhaustive Match Validation on a 1,000-node Blueprint graph
    let mut big_ops = Vec::with_capacity(1_000);
    for i in 0..500 {
        big_ops.push(RustGraphOp::LetBind {
            var: format!("v_{i}"),
            ty: RustType::F32,
            value: RustVal::F32(i as f32),
        });
        big_ops.push(RustGraphOp::AccessVar {
            var: format!("v_{i}"),
            mode: OwnershipMode::Owned,
        });
    }
    let big_bp = RustBlueprintUnit {
        name: "BP_Scale1000".into(),
        parent_class: "Actor".into(),
        components: vec![],
        implemented_interfaces: vec![],
        member_vars: vec![],
        dispatchers: vec![],
        functions: vec![RustBlueprintFn {
            name: "tick".into(),
            is_pure: false,
            generic_params: vec![],
            params: vec![],
            return_type: RustType::Unit,
            ops: big_ops,
        }],
    };
    let t_val = Instant::now();
    let diags = validate_blueprint_unit(&big_bp, &reg);
    let val_us = t_val.elapsed().as_secs_f64() * 1_000_000.0;
    println!(
        "1. Borrow & Type Validator (1,000 nodes): {:.2} us | diagnostics={}",
        val_us,
        diags.len()
    );

    // 2. Deterministic Rust Source Codegen for all 3 complete Blueprints
    let t_cg = Instant::now();
    let mut total_bytes = 0usize;
    for _ in 0..1_000 {
        total_bytes += compile_to_rust_source(&inv).len()
            + compile_to_rust_source(&dmg).len()
            + compile_to_rust_source(&ctrl).len();
    }
    let cg_us = t_cg.elapsed().as_secs_f64() * 1_000_000.0 / 1_000.0;
    println!(
        "2. Rust Codegen (3 complete Blueprints): {:.2} us/batch | avg_bytes={}",
        cg_us,
        total_bytes / 1_000
    );

    // 3. Typed IR VM Throughput (50,000 calls: Try(?) + Match + ForEach)
    let herb = RustVal::Option(Some(Box::new(RustVal::EnumVariant {
        enum_name: "ItemKind".into(),
        variant: "Herb".into(),
        fields: vec![("heal".into(), RustVal::F32(35.0))],
    })));
    let t_vm = Instant::now();
    let mut ops_total = 0usize;
    for _ in 0..50_000 {
        let r1 =
            IrVm::execute_fn(&inv, "use_selected_item", &[("maybe_item", herb.clone())]).unwrap();
        let r2 = IrVm::execute_fn(&ctrl, "compute_effective_speed", &[]).unwrap();
        ops_total += r1.ops_executed + r2.ops_executed;
    }
    let vm_ms = t_vm.elapsed().as_secs_f64() * 1_000.0;
    println!(
        "3. Typed IR VM (100,000 Blueprint fn calls): {:.2} ms | {:.3} us/call | ops={}",
        vm_ms,
        (vm_ms * 1_000.0) / 100_000.0,
        ops_total
    );
}
