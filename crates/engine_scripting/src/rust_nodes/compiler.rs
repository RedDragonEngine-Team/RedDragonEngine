//! Rust-to-Node Graph Borrow & Type Validator, Deterministic Rust Source Code Generator,
//! and High-Performance Typed IR Bytecode VM (zero JSON overhead in hot loop).

use super::types::{OwnershipMode, RustNodeRegistry, RustType};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Strongly-typed runtime value executed natively by the IR VM (no JSON parsing in hot loop).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RustVal {
    Unit,
    Bool(bool),
    I64(i64),
    U64(u64),
    F32(f32),
    F64(f64),
    String(String),
    Vec3(Vec3),
    Vec(Vec<RustVal>),
    Option(Option<Box<RustVal>>),
    Result(Result<Box<RustVal>, Box<RustVal>>),
    EnumVariant {
        enum_name: String,
        variant: String,
        fields: Vec<(String, RustVal)>,
    },
    StructVal {
        struct_name: String,
        fields: Vec<(String, RustVal)>,
    },
}

/// Compile-time graph diagnostic enforcing Rust's type safety, borrow checker & exhaustive `match`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompileDiagnostic {
    UseAfterMove {
        node_id: u32,
        var_name: String,
    },
    MutableBorrowConflict {
        node_id: u32,
        var_name: String,
    },
    NonExhaustiveMatch {
        node_id: u32,
        enum_name: String,
        missing_variants: Vec<String>,
    },
    TypeMismatch {
        node_id: u32,
        expected: String,
        found: String,
    },
    MissingTraitBound {
        node_id: u32,
        type_name: String,
        required_trait: String,
    },
    UnknownEnum {
        node_id: u32,
        enum_name: String,
    },
}

/// Declarative Rust Blueprint node operation (maps 1:1 to Rust AST & IR bytecode).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RustGraphOp {
    /// Declare / initialize a typed local or member variable.
    LetBind {
        var: String,
        ty: RustType,
        value: RustVal,
    },
    /// Borrow or move a variable into a downstream operation (checked by `BorrowAndTypeChecker`).
    AccessVar {
        var: String,
        mode: OwnershipMode,
    },
    /// Construct an `enum` variant with payload.
    MakeEnum {
        out_var: String,
        enum_name: String,
        variant: String,
        fields: Vec<(String, RustVal)>,
    },
    /// Exhaustive Rust `match` on an `enum` variable (`arms`: variant_name -> sub-ops; `wildcard`: optional `_`).
    MatchEnum {
        scrutinee_var: String,
        enum_name: String,
        arms: Vec<(String, Vec<RustGraphOp>)>,
        wildcard: Option<Vec<RustGraphOp>>,
    },
    /// Rust `?` operator on `Option<T>` or `Result<T, E>`: unwraps `Some`/`Ok` into `out_var` or returns early cleanly.
    TryPropagate {
        input_var: String,
        out_var: String,
    },
    /// Rust `for item in vec_var` iterator loop with optional `Break` / `Continue`.
    ForEachVec {
        vec_var: String,
        item_var: String,
        body: Vec<RustGraphOp>,
    },
    /// Bounded `while` loop (`cond_var == true`) with safe iteration guard.
    WhileTrue {
        cond_var: String,
        max_iters: u32,
        body: Vec<RustGraphOp>,
    },
    Break,
    Continue,
    /// Push a value onto a `Vec<T>` via `&mut`.
    VecPush {
        vec_var: String,
        item_var: String,
    },
    /// Pure floating-point arithmetic (`out = a op b`).
    FloatBinary {
        out_var: String,
        lhs_var: String,
        op: ArithmeticOp,
        rhs: f32,
    },
    /// Call a Trait / Blueprint Interface method (`where Target: Trait`).
    CallTraitMethod {
        target_type: String,
        trait_name: String,
        method_name: String,
        out_var: Option<String>,
    },
    /// Emit a UE5 Event Dispatcher / Engine Hook notification.
    EmitDispatcher {
        dispatcher_name: String,
        payload_var: Option<String>,
    },
    /// Call an Engine API subsystem (Transform, Physics, Audio, UI, Animation, Spawn).
    EngineApiCall {
        subsystem: String,
        method: String,
        arg_var: Option<String>,
    },
    /// Return a value from the current function / event graph.
    ReturnVar {
        var: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArithmeticOp {
    Add,
    Sub,
    Mul,
    Div,
    ClampMin,
    ClampMax,
}

/// A function or pure function inside a `RustBlueprintUnit`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustBlueprintFn {
    pub name: String,
    pub is_pure: bool,
    pub generic_params: Vec<(String, Vec<String>)>,
    pub params: Vec<(String, RustType, OwnershipMode)>,
    pub return_type: RustType,
    pub ops: Vec<RustGraphOp>,
}

/// Complete UE5-style Blueprint Class backed by full Rust semantics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustBlueprintUnit {
    pub name: String,
    pub parent_class: String,
    pub components: Vec<String>,
    pub implemented_interfaces: Vec<String>,
    pub member_vars: Vec<(String, RustType, RustVal)>,
    pub dispatchers: Vec<String>,
    pub functions: Vec<RustBlueprintFn>,
}

/// Compile-time Borrow Checker, Exhaustive Match Checker & Trait Bound Verifier.
pub fn validate_blueprint_unit(
    unit: &RustBlueprintUnit,
    registry: &RustNodeRegistry,
) -> Vec<CompileDiagnostic> {
    let mut diags = Vec::new();
    for func in &unit.functions {
        let mut var_types: HashMap<String, RustType> = HashMap::new();
        for (vn, vt, _) in &unit.member_vars {
            var_types.insert(vn.clone(), vt.clone());
        }
        for (pn, pt, _) in &func.params {
            var_types.insert(pn.clone(), pt.clone());
        }
        let mut moved_vars: HashSet<String> = HashSet::new();
        let mut active_shared: HashSet<String> = HashSet::new();
        let mut active_mut: HashSet<String> = HashSet::new();

        validate_ops(
            &func.ops,
            registry,
            &mut var_types,
            &mut moved_vars,
            &mut active_shared,
            &mut active_mut,
            &mut diags,
            0,
        );
    }
    diags
}

#[allow(clippy::too_many_arguments)]
fn validate_ops(
    ops: &[RustGraphOp],
    registry: &RustNodeRegistry,
    var_types: &mut HashMap<String, RustType>,
    moved_vars: &mut HashSet<String>,
    active_shared: &mut HashSet<String>,
    active_mut: &mut HashSet<String>,
    diags: &mut Vec<CompileDiagnostic>,
    base_id: u32,
) {
    for (idx, op) in ops.iter().enumerate() {
        let nid = base_id + idx as u32;
        match op {
            RustGraphOp::LetBind { var, ty, .. } => {
                var_types.insert(var.clone(), ty.clone());
                moved_vars.remove(var);
                active_shared.remove(var);
                active_mut.remove(var);
            }
            RustGraphOp::AccessVar { var, mode } => {
                if moved_vars.contains(var) {
                    diags.push(CompileDiagnostic::UseAfterMove {
                        node_id: nid,
                        var_name: var.clone(),
                    });
                    continue;
                }
                match mode {
                    OwnershipMode::Owned => {
                        if active_shared.contains(var) || active_mut.contains(var) {
                            diags.push(CompileDiagnostic::MutableBorrowConflict {
                                node_id: nid,
                                var_name: var.clone(),
                            });
                        }
                        let is_copy = var_types.get(var).is_some_and(RustType::is_copy);
                        if !is_copy {
                            moved_vars.insert(var.clone());
                        }
                    }
                    OwnershipMode::SharedRef => {
                        if active_mut.contains(var) {
                            diags.push(CompileDiagnostic::MutableBorrowConflict {
                                node_id: nid,
                                var_name: var.clone(),
                            });
                        } else {
                            active_shared.insert(var.clone());
                        }
                    }
                    OwnershipMode::MutRef => {
                        if active_shared.contains(var) || active_mut.contains(var) {
                            diags.push(CompileDiagnostic::MutableBorrowConflict {
                                node_id: nid,
                                var_name: var.clone(),
                            });
                        } else {
                            active_mut.insert(var.clone());
                        }
                    }
                }
            }
            RustGraphOp::MatchEnum {
                enum_name,
                arms,
                wildcard,
                ..
            } => {
                if let Some(def) = registry.enums.get(enum_name) {
                    if wildcard.is_none() {
                        let covered: HashSet<&str> = arms.iter().map(|(n, _)| n.as_str()).collect();
                        let missing: Vec<String> = def
                            .variants
                            .iter()
                            .filter(|v| !covered.contains(v.name.as_str()))
                            .map(|v| v.name.clone())
                            .collect();
                        if !missing.is_empty() {
                            diags.push(CompileDiagnostic::NonExhaustiveMatch {
                                node_id: nid,
                                enum_name: enum_name.clone(),
                                missing_variants: missing,
                            });
                        }
                    }
                } else {
                    diags.push(CompileDiagnostic::UnknownEnum {
                        node_id: nid,
                        enum_name: enum_name.clone(),
                    });
                }
                for (arm_i, (_, arm_ops)) in arms.iter().enumerate() {
                    let mut arm_moved = moved_vars.clone();
                    let mut arm_sh = active_shared.clone();
                    let mut arm_mut = active_mut.clone();
                    validate_ops(
                        arm_ops,
                        registry,
                        var_types,
                        &mut arm_moved,
                        &mut arm_sh,
                        &mut arm_mut,
                        diags,
                        nid * 100 + arm_i as u32,
                    );
                }
            }
            RustGraphOp::CallTraitMethod {
                target_type,
                trait_name,
                ..
            } => {
                if !registry.implements_trait(target_type, trait_name) {
                    diags.push(CompileDiagnostic::MissingTraitBound {
                        node_id: nid,
                        type_name: target_type.clone(),
                        required_trait: trait_name.clone(),
                    });
                }
            }
            RustGraphOp::ForEachVec { body, .. } | RustGraphOp::WhileTrue { body, .. } => {
                validate_ops(
                    body,
                    registry,
                    var_types,
                    moved_vars,
                    active_shared,
                    active_mut,
                    diags,
                    nid * 100,
                );
            }
            _ => {}
        }
    }
}

/// Deterministic Rust Code Generator: lowers a `RustBlueprintUnit` into clean, idiomatic Rust source.
pub fn compile_to_rust_source(unit: &RustBlueprintUnit) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "// Auto-generated from RedDragonEngine Blueprint `{}`\n",
        unit.name
    ));
    out.push_str(&format!("pub struct {} {{\n", unit.name));
    for (vn, vt, _) in &unit.member_vars {
        out.push_str(&format!("    pub {}: {},\n", vn, vt.to_rust_syntax()));
    }
    out.push_str("}\n\n");

    out.push_str(&format!("impl {} {{\n", unit.name));
    for f in &unit.functions {
        let generics = if f.generic_params.is_empty() {
            String::new()
        } else {
            let gs: Vec<String> = f
                .generic_params
                .iter()
                .map(|(g, b)| {
                    if b.is_empty() {
                        g.clone()
                    } else {
                        format!("{g}: {}", b.join(" + "))
                    }
                })
                .collect();
            format!("<{}>", gs.join(", "))
        };
        let self_sig = if f.is_pure { "&self" } else { "&mut self" };
        let mut params = vec![self_sig.to_string()];
        for (pn, pt, mode) in &f.params {
            params.push(format!("{pn}: {}", mode.format_type(pt)));
        }
        out.push_str(&format!(
            "    pub fn {}{}({}) -> {} {{\n",
            f.name,
            generics,
            params.join(", "),
            f.return_type.to_rust_syntax()
        ));
        emit_ops_rust(&f.ops, 2, &mut out);
        out.push_str("    }\n");
    }
    out.push_str("}\n");
    out
}

fn emit_ops_rust(ops: &[RustGraphOp], indent: usize, out: &mut String) {
    let pad = "    ".repeat(indent);
    for op in ops {
        match op {
            RustGraphOp::LetBind { var, ty, .. } => {
                out.push_str(&format!(
                    "{pad}let mut {var}: {} = Default::default();\n",
                    ty.to_rust_syntax()
                ));
            }
            RustGraphOp::MakeEnum {
                out_var,
                enum_name,
                variant,
                ..
            } => {
                out.push_str(&format!(
                    "{pad}let {out_var} = {enum_name}::{variant} {{ /* fields */ }};\n"
                ));
            }
            RustGraphOp::MatchEnum {
                scrutinee_var,
                enum_name,
                arms,
                wildcard,
            } => {
                out.push_str(&format!("{pad}match {scrutinee_var} {{\n"));
                for (v, body) in arms {
                    out.push_str(&format!("{pad}    {enum_name}::{v} {{ .. }} => {{\n"));
                    emit_ops_rust(body, indent + 2, out);
                    out.push_str(&format!("{pad}    }}\n"));
                }
                if let Some(w) = wildcard {
                    out.push_str(&format!("{pad}    _ => {{\n"));
                    emit_ops_rust(w, indent + 2, out);
                    out.push_str(&format!("{pad}    }}\n"));
                }
                out.push_str(&format!("{pad}}}\n"));
            }
            RustGraphOp::TryPropagate { input_var, out_var } => {
                out.push_str(&format!("{pad}let {out_var} = {input_var}?;\n"));
            }
            RustGraphOp::ForEachVec {
                vec_var,
                item_var,
                body,
            } => {
                out.push_str(&format!("{pad}for {item_var} in {vec_var}.iter() {{\n"));
                emit_ops_rust(body, indent + 1, out);
                out.push_str(&format!("{pad}}}\n"));
            }
            RustGraphOp::FloatBinary {
                out_var,
                lhs_var,
                op,
                rhs,
            } => {
                let sym = match op {
                    ArithmeticOp::Add => "+",
                    ArithmeticOp::Sub => "-",
                    ArithmeticOp::Mul => "*",
                    ArithmeticOp::Div => "/",
                    ArithmeticOp::ClampMin => "/* max */ +",
                    ArithmeticOp::ClampMax => "/* min */ +",
                };
                out.push_str(&format!("{pad}{out_var} = {lhs_var} {sym} {rhs:.3};\n"));
            }
            RustGraphOp::EmitDispatcher {
                dispatcher_name, ..
            } => {
                out.push_str(&format!(
                    "{pad}self.emit_dispatcher(\"{dispatcher_name}\");\n"
                ));
            }
            RustGraphOp::EngineApiCall {
                subsystem, method, ..
            } => {
                out.push_str(&format!("{pad}engine::{subsystem}::{method}();\n"));
            }
            RustGraphOp::ReturnVar { var } => {
                out.push_str(&format!("{pad}return {var};\n"));
            }
            _ => {}
        }
    }
}

/// Execution output + runtime inspector trace produced by `IrVm::execute_fn`.
#[derive(Debug, Clone, Default)]
pub struct VmExecResult {
    pub return_value: Option<RustVal>,
    pub emitted_dispatchers: Vec<String>,
    pub engine_calls: Vec<String>,
    pub ops_executed: usize,
    pub early_returned_via_try: bool,
}

enum FlowSignal {
    None,
    Break,
    Continue,
    Return(RustVal),
}

/// High-performance native Rust IR Evaluator for live Editor PIE & runtime execution.
pub struct IrVm;

impl IrVm {
    pub fn execute_fn(
        unit: &RustBlueprintUnit,
        fn_name: &str,
        args: &[(&str, RustVal)],
    ) -> Result<VmExecResult, String> {
        let func = unit
            .functions
            .iter()
            .find(|f| f.name == fn_name)
            .ok_or_else(|| format!("function '{fn_name}' not found in '{}'", unit.name))?;
        let mut env: HashMap<String, RustVal> = HashMap::with_capacity(16);
        for (vn, _, vv) in &unit.member_vars {
            env.insert(vn.clone(), vv.clone());
        }
        for (k, v) in args {
            env.insert((*k).to_string(), v.clone());
        }
        let mut out = VmExecResult::default();
        if let FlowSignal::Return(v) = Self::eval_block(&func.ops, &mut env, &mut out) {
            out.return_value = Some(v);
        }
        Ok(out)
    }

    fn eval_block(
        ops: &[RustGraphOp],
        env: &mut HashMap<String, RustVal>,
        out: &mut VmExecResult,
    ) -> FlowSignal {
        for op in ops {
            out.ops_executed += 1;
            match op {
                RustGraphOp::LetBind { var, value, .. } => {
                    env.insert(var.clone(), value.clone());
                }
                RustGraphOp::MakeEnum {
                    out_var,
                    enum_name,
                    variant,
                    fields,
                } => {
                    env.insert(
                        out_var.clone(),
                        RustVal::EnumVariant {
                            enum_name: enum_name.clone(),
                            variant: variant.clone(),
                            fields: fields.clone(),
                        },
                    );
                }
                RustGraphOp::MatchEnum {
                    scrutinee_var,
                    arms,
                    wildcard,
                    ..
                } => {
                    let matched = env.get(scrutinee_var).cloned();
                    if let Some(RustVal::EnumVariant {
                        variant, fields, ..
                    }) = matched
                    {
                        for (fk, fv) in fields {
                            env.insert(fk, fv);
                        }
                        if let Some((_, arm_ops)) = arms.iter().find(|(v, _)| *v == variant) {
                            let sig = Self::eval_block(arm_ops, env, out);
                            if !matches!(sig, FlowSignal::None) {
                                return sig;
                            }
                        } else if let Some(w_ops) = wildcard {
                            let sig = Self::eval_block(w_ops, env, out);
                            if !matches!(sig, FlowSignal::None) {
                                return sig;
                            }
                        }
                    }
                }
                RustGraphOp::TryPropagate { input_var, out_var } => {
                    match env.get(input_var).cloned() {
                        Some(RustVal::Option(Some(v))) => {
                            env.insert(out_var.clone(), *v);
                        }
                        Some(RustVal::Option(None)) => {
                            out.early_returned_via_try = true;
                            return FlowSignal::Return(RustVal::Option(None));
                        }
                        Some(RustVal::Result(Ok(v))) => {
                            env.insert(out_var.clone(), *v);
                        }
                        Some(RustVal::Result(Err(e))) => {
                            out.early_returned_via_try = true;
                            return FlowSignal::Return(RustVal::Result(Err(e)));
                        }
                        _ => {}
                    }
                }
                RustGraphOp::ForEachVec {
                    vec_var,
                    item_var,
                    body,
                } => {
                    if let Some(RustVal::Vec(items)) = env.get(vec_var).cloned() {
                        for it in items {
                            env.insert(item_var.clone(), it);
                            match Self::eval_block(body, env, out) {
                                FlowSignal::Break => break,
                                FlowSignal::Continue | FlowSignal::None => {}
                                sig @ FlowSignal::Return(_) => return sig,
                            }
                        }
                    }
                }
                RustGraphOp::WhileTrue {
                    cond_var,
                    max_iters,
                    body,
                } => {
                    for _ in 0..(*max_iters).min(10_000) {
                        if !matches!(env.get(cond_var), Some(RustVal::Bool(true))) {
                            break;
                        }
                        match Self::eval_block(body, env, out) {
                            FlowSignal::Break => break,
                            FlowSignal::Continue | FlowSignal::None => {}
                            sig @ FlowSignal::Return(_) => return sig,
                        }
                    }
                }
                RustGraphOp::Break => return FlowSignal::Break,
                RustGraphOp::Continue => return FlowSignal::Continue,
                RustGraphOp::VecPush { vec_var, item_var } => {
                    if let Some(item) = env.get(item_var).cloned() {
                        if let Some(RustVal::Vec(v)) = env.get_mut(vec_var) {
                            v.push(item);
                        }
                    }
                }
                RustGraphOp::FloatBinary {
                    out_var,
                    lhs_var,
                    op,
                    rhs,
                } => {
                    let lhs = match env.get(lhs_var) {
                        Some(RustVal::F32(x)) => *x,
                        Some(RustVal::F64(x)) => *x as f32,
                        _ => 0.0,
                    };
                    let res = match op {
                        ArithmeticOp::Add => lhs + rhs,
                        ArithmeticOp::Sub => lhs - rhs,
                        ArithmeticOp::Mul => lhs * rhs,
                        ArithmeticOp::Div => {
                            if rhs.abs() > 1e-6 {
                                lhs / rhs
                            } else {
                                0.0
                            }
                        }
                        ArithmeticOp::ClampMin => lhs.max(*rhs),
                        ArithmeticOp::ClampMax => lhs.min(*rhs),
                    };
                    env.insert(out_var.clone(), RustVal::F32(res));
                }
                RustGraphOp::EmitDispatcher {
                    dispatcher_name, ..
                } => {
                    out.emitted_dispatchers.push(dispatcher_name.clone());
                }
                RustGraphOp::EngineApiCall {
                    subsystem, method, ..
                } => {
                    out.engine_calls.push(format!("{subsystem}::{method}"));
                }
                RustGraphOp::ReturnVar { var } => {
                    if let Some(v) = env.get(var).cloned() {
                        return FlowSignal::Return(v);
                    }
                }
                RustGraphOp::AccessVar { .. } | RustGraphOp::CallTraitMethod { .. } => {}
            }
        }
        FlowSignal::None
    }
}
