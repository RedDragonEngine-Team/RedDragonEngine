//! Full Rust-to-Node UE5 Blueprint System (`engine_scripting::rust_nodes`).
//!
//! Exposes Rust's complete type system, ownership/borrowing rules, exhaustive `match`,
//! `Option`/`Result` `?` propagation, `trait` Interfaces, Generics, deterministic Rust
//! code generation, and a high-performance typed IR VM.

pub mod compiler;
pub mod templates;
pub mod types;

#[cfg(test)]
mod tests_rust_nodes;

pub use compiler::{
    compile_to_rust_source, validate_blueprint_unit, ArithmeticOp, CompileDiagnostic, IrVm,
    RustBlueprintFn, RustBlueprintUnit, RustGraphOp, RustVal, VmExecResult,
};
pub use templates::{
    make_bp_rust_damage_state_system, make_bp_rust_inventory_system,
    make_bp_rust_universal_controller,
};
pub use types::{
    OwnershipMode, RustEnumDef, RustEnumVariant, RustNodeRegistry, RustNodeSignature, RustPinSpec,
    RustStructDef, RustTraitDef, RustTraitMethod, RustType,
};
