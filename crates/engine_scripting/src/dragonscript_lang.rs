//! DragonScript Textual Scripting Language & Blueprint 2.0 Interop (§16, §17, §18).
//!
//! Zero-dependency, sandbox-enforced embedded scripting language tightly integrated with
//! `BlueprintGraph` and `EngineContext`:
//! - Variables (`let` / `var`), Functions (`fn`), Event handlers (`on EventName { ... }`),
//!   `if` / `else`, `while`, `return`, arithmetic, comparisons, logical ops
//! - Built-in Engine & Blueprint interop: `bp_get`, `bp_set`, `log`, `spawn`, `damage`, `emit`
//! - Enforces `BlueprintGraph::execution_budget` (step cap, trust level world mutation guard)
//! - Structured line/column diagnostics for the built-in Script Editor
//! - One-click `BlueprintGraph::export_to_dragonscript()` code generator for compatible graphs.

use crate::sandbox::{ExecutionBudget, SandboxViolation, SandboxViolationKind};
use crate::{BlueprintGraph, BlueprintNodeKind, NodeId};
use engine_core::world::{Entity, Transform};
use engine_core::EngineContext;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptDiagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
enum TokenKind {
    Let,
    Fn,
    On,
    If,
    Else,
    While,
    For,
    In,
    Return,
    True,
    False,
    Ident(String),
    Number(f64),
    Str(String),
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Semi,
    DotDot,
    Eq,
    EqEq,
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    AndAnd,
    OrOr,
    Bang,
    Eof,
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokenKind,
    line: usize,
    col: usize,
}

fn tokenize(src: &str) -> Result<Vec<Token>, ScriptDiagnostic> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;

    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            col = 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            col += 1;
            i += 1;
            continue;
        }
        // Line comments `// ...`
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        let start_col = col;
        let next = chars.get(i + 1).copied();
        let two = match (c, next) {
            ('=', Some('=')) => Some(TokenKind::EqEq),
            ('!', Some('=')) => Some(TokenKind::BangEq),
            ('<', Some('=')) => Some(TokenKind::LtEq),
            ('>', Some('=')) => Some(TokenKind::GtEq),
            ('&', Some('&')) => Some(TokenKind::AndAnd),
            ('|', Some('|')) => Some(TokenKind::OrOr),
            ('.', Some('.')) => Some(TokenKind::DotDot),
            _ => None,
        };
        if let Some(kind) = two {
            tokens.push(Token {
                kind,
                line,
                col: start_col,
            });
            i += 2;
            col += 2;
            continue;
        }
        let one = match c {
            '(' => Some(TokenKind::LParen),
            ')' => Some(TokenKind::RParen),
            '{' => Some(TokenKind::LBrace),
            '}' => Some(TokenKind::RBrace),
            ',' => Some(TokenKind::Comma),
            ';' => Some(TokenKind::Semi),
            '=' => Some(TokenKind::Eq),
            '<' => Some(TokenKind::Lt),
            '>' => Some(TokenKind::Gt),
            '+' => Some(TokenKind::Plus),
            '-' => Some(TokenKind::Minus),
            '*' => Some(TokenKind::Star),
            '/' => Some(TokenKind::Slash),
            '%' => Some(TokenKind::Percent),
            '!' => Some(TokenKind::Bang),
            _ => None,
        };
        if let Some(kind) = one {
            tokens.push(Token {
                kind,
                line,
                col: start_col,
            });
            i += 1;
            col += 1;
            continue;
        }
        if c == '"' {
            i += 1;
            col += 1;
            let mut s = String::new();
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\n' {
                    return Err(ScriptDiagnostic {
                        line,
                        column: start_col,
                        message: "Unterminated string literal".into(),
                    });
                }
                s.push(chars[i]);
                i += 1;
                col += 1;
            }
            if i >= chars.len() {
                return Err(ScriptDiagnostic {
                    line,
                    column: start_col,
                    message: "Unterminated string literal".into(),
                });
            }
            i += 1;
            col += 1;
            tokens.push(Token {
                kind: TokenKind::Str(s),
                line,
                col: start_col,
            });
            continue;
        }
        if c.is_ascii_digit() {
            let mut num = String::new();
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || (chars[i] == '.' && chars.get(i + 1) != Some(&'.')))
            {
                num.push(chars[i]);
                i += 1;
                col += 1;
            }
            let parsed = num.parse::<f64>().map_err(|_| ScriptDiagnostic {
                line,
                column: start_col,
                message: format!("Invalid number literal '{num}'"),
            })?;
            tokens.push(Token {
                kind: TokenKind::Number(parsed),
                line,
                col: start_col,
            });
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let mut id = String::new();
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                id.push(chars[i]);
                i += 1;
                col += 1;
            }
            let kind = match id.as_str() {
                "let" | "var" => TokenKind::Let,
                "fn" => TokenKind::Fn,
                "on" => TokenKind::On,
                "if" => TokenKind::If,
                "else" => TokenKind::Else,
                "while" => TokenKind::While,
                "for" => TokenKind::For,
                "in" => TokenKind::In,
                "return" => TokenKind::Return,
                "true" => TokenKind::True,
                "false" => TokenKind::False,
                _ => TokenKind::Ident(id),
            };
            tokens.push(Token {
                kind,
                line,
                col: start_col,
            });
            continue;
        }
        return Err(ScriptDiagnostic {
            line,
            column: start_col,
            message: format!("Unexpected character '{c}'"),
        });
    }
    tokens.push(Token {
        kind: TokenKind::Eof,
        line,
        col,
    });
    Ok(tokens)
}

#[derive(Debug, Clone)]
enum Expr {
    Num(f64),
    Bool(bool),
    Str(String),
    Var(String),
    Unary {
        op: UnaryOp,
        rhs: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Call {
        callee: String,
        args: Vec<Expr>,
    },
}

#[derive(Debug, Clone, Copy)]
enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone)]
enum Stmt {
    Let {
        name: String,
        value: Expr,
    },
    Assign {
        name: String,
        value: Expr,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    ForRange {
        var: String,
        start: Expr,
        end: Expr,
        body: Vec<Stmt>,
    },
    Return(Option<Expr>),
    Expr(Expr),
}

#[derive(Debug, Clone)]
struct FnDef {
    params: Vec<String>,
    body: Vec<Stmt>,
}

/// Compiled DragonScript program ready for sandboxed execution alongside Blueprints (§16–§17).
#[derive(Debug, Clone, Default)]
pub struct DragonScriptProgram {
    functions: HashMap<String, FnDef>,
    events: HashMap<String, Vec<Stmt>>,
    top_level: Vec<Stmt>,
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }
    fn advance(&mut self) -> Token {
        let t = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        t
    }
    fn expect(&mut self, expected: TokenKind, label: &str) -> Result<(), ScriptDiagnostic> {
        let t = self.peek().clone();
        if t.kind == expected {
            self.advance();
            Ok(())
        } else {
            Err(ScriptDiagnostic {
                line: t.line,
                column: t.col,
                message: format!("Expected {label}, found {:?}", t.kind),
            })
        }
    }
    fn expect_ident(&mut self) -> Result<String, ScriptDiagnostic> {
        let t = self.advance();
        match t.kind {
            TokenKind::Ident(s) => Ok(s),
            _ => Err(ScriptDiagnostic {
                line: t.line,
                column: t.col,
                message: format!("Expected identifier, found {:?}", t.kind),
            }),
        }
    }

    fn parse_program(&mut self) -> Result<DragonScriptProgram, ScriptDiagnostic> {
        let mut prog = DragonScriptProgram::default();
        while self.peek().kind != TokenKind::Eof {
            match self.peek().kind {
                TokenKind::Fn => {
                    self.advance();
                    let name = self.expect_ident()?;
                    self.expect(TokenKind::LParen, "'('")?;
                    let mut params = Vec::new();
                    if self.peek().kind != TokenKind::RParen {
                        loop {
                            params.push(self.expect_ident()?);
                            if self.peek().kind == TokenKind::Comma {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect(TokenKind::RParen, "')'")?;
                    let body = self.parse_block()?;
                    prog.functions.insert(name, FnDef { params, body });
                }
                TokenKind::On => {
                    self.advance();
                    let ev_name = self.expect_ident()?;
                    let body = self.parse_block()?;
                    prog.events.insert(ev_name, body);
                }
                _ => prog.top_level.push(self.parse_stmt()?),
            }
        }
        Ok(prog)
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, ScriptDiagnostic> {
        self.expect(TokenKind::LBrace, "'{'")?;
        let mut stmts = Vec::new();
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            stmts.push(self.parse_stmt()?);
        }
        self.expect(TokenKind::RBrace, "'}'")?;
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ScriptDiagnostic> {
        match self.peek().kind.clone() {
            TokenKind::Let => {
                self.advance();
                let name = self.expect_ident()?;
                self.expect(TokenKind::Eq, "'='")?;
                let value = self.parse_expr()?;
                let _ = self.consume_optional_semi();
                Ok(Stmt::Let { name, value })
            }
            TokenKind::If => {
                self.advance();
                let cond = self.parse_expr()?;
                let then_body = self.parse_block()?;
                let else_body = if self.peek().kind == TokenKind::Else {
                    self.advance();
                    self.parse_block()?
                } else {
                    Vec::new()
                };
                Ok(Stmt::If {
                    cond,
                    then_body,
                    else_body,
                })
            }
            TokenKind::While => {
                self.advance();
                let cond = self.parse_expr()?;
                let body = self.parse_block()?;
                Ok(Stmt::While { cond, body })
            }
            TokenKind::For => {
                self.advance();
                let var = self.expect_ident()?;
                self.expect(TokenKind::In, "'in'")?;
                let start = self.parse_expr()?;
                self.expect(TokenKind::DotDot, "'..'")?;
                let end = self.parse_expr()?;
                let body = self.parse_block()?;
                Ok(Stmt::ForRange {
                    var,
                    start,
                    end,
                    body,
                })
            }
            TokenKind::Return => {
                self.advance();
                let val = if matches!(
                    self.peek().kind,
                    TokenKind::Semi | TokenKind::RBrace | TokenKind::Eof
                ) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                let _ = self.consume_optional_semi();
                Ok(Stmt::Return(val))
            }
            TokenKind::Ident(name)
                if self
                    .tokens
                    .get(self.pos + 1)
                    .is_some_and(|t| t.kind == TokenKind::Eq) =>
            {
                self.advance();
                self.advance();
                let value = self.parse_expr()?;
                let _ = self.consume_optional_semi();
                Ok(Stmt::Assign { name, value })
            }
            _ => {
                let expr = self.parse_expr()?;
                let _ = self.consume_optional_semi();
                Ok(Stmt::Expr(expr))
            }
        }
    }

    fn consume_optional_semi(&mut self) -> bool {
        if self.peek().kind == TokenKind::Semi {
            self.advance();
            true
        } else {
            false
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, ScriptDiagnostic> {
        self.parse_or()
    }
    fn parse_or(&mut self) -> Result<Expr, ScriptDiagnostic> {
        let mut lhs = self.parse_and()?;
        while self.peek().kind == TokenKind::OrOr {
            self.advance();
            lhs = Expr::Binary {
                op: BinOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(self.parse_and()?),
            };
        }
        Ok(lhs)
    }
    fn parse_and(&mut self) -> Result<Expr, ScriptDiagnostic> {
        let mut lhs = self.parse_cmp()?;
        while self.peek().kind == TokenKind::AndAnd {
            self.advance();
            lhs = Expr::Binary {
                op: BinOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(self.parse_cmp()?),
            };
        }
        Ok(lhs)
    }
    fn parse_cmp(&mut self) -> Result<Expr, ScriptDiagnostic> {
        let mut lhs = self.parse_add()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::BangEq => BinOp::Ne,
                TokenKind::Lt => BinOp::Lt,
                TokenKind::LtEq => BinOp::Le,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::GtEq => BinOp::Ge,
                _ => break,
            };
            self.advance();
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(self.parse_add()?),
            };
        }
        Ok(lhs)
    }
    fn parse_add(&mut self) -> Result<Expr, ScriptDiagnostic> {
        let mut lhs = self.parse_mul()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(self.parse_mul()?),
            };
        }
        Ok(lhs)
    }
    fn parse_mul(&mut self) -> Result<Expr, ScriptDiagnostic> {
        let mut lhs = self.parse_unary()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                TokenKind::Percent => BinOp::Rem,
                _ => break,
            };
            self.advance();
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(self.parse_unary()?),
            };
        }
        Ok(lhs)
    }
    fn parse_unary(&mut self) -> Result<Expr, ScriptDiagnostic> {
        match self.peek().kind {
            TokenKind::Minus => {
                self.advance();
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    rhs: Box::new(self.parse_unary()?),
                })
            }
            TokenKind::Bang => {
                self.advance();
                Ok(Expr::Unary {
                    op: UnaryOp::Not,
                    rhs: Box::new(self.parse_unary()?),
                })
            }
            _ => self.parse_primary(),
        }
    }
    fn parse_primary(&mut self) -> Result<Expr, ScriptDiagnostic> {
        let t = self.advance();
        match t.kind {
            TokenKind::Number(n) => Ok(Expr::Num(n)),
            TokenKind::True => Ok(Expr::Bool(true)),
            TokenKind::False => Ok(Expr::Bool(false)),
            TokenKind::Str(s) => Ok(Expr::Str(s)),
            TokenKind::Ident(name) => {
                if self.peek().kind == TokenKind::LParen {
                    self.advance();
                    let mut args = Vec::new();
                    if self.peek().kind != TokenKind::RParen {
                        loop {
                            args.push(self.parse_expr()?);
                            if self.peek().kind == TokenKind::Comma {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect(TokenKind::RParen, "')'")?;
                    Ok(Expr::Call { callee: name, args })
                } else {
                    Ok(Expr::Var(name))
                }
            }
            TokenKind::LParen => {
                let inner = self.parse_expr()?;
                self.expect(TokenKind::RParen, "')'")?;
                Ok(inner)
            }
            other => Err(ScriptDiagnostic {
                line: t.line,
                column: t.col,
                message: format!("Unexpected token in expression: {other:?}"),
            }),
        }
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().unwrap_or(0.0).abs() > 1e-9,
        Value::String(s) => !s.is_empty(),
        _ => false,
    }
}

fn as_num(v: &Value) -> f64 {
    v.as_f64()
        .unwrap_or_else(|| if truthy(v) { 1.0 } else { 0.0 })
}

struct ExecEnv<'a> {
    locals: HashMap<String, Value>,
    steps: usize,
    budget: ExecutionBudget,
    bp: &'a mut BlueprintGraph,
    ctx: &'a EngineContext,
    logs: Vec<String>,
}

impl DragonScriptProgram {
    /// Compiles DragonScript source into an executable program, returning structured diagnostics on error.
    pub fn compile(src: &str) -> Result<Self, ScriptDiagnostic> {
        let tokens = tokenize(src)?;
        let mut parser = Parser { tokens, pos: 0 };
        parser.parse_program()
    }

    pub fn event_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.events.keys().cloned().collect();
        v.sort();
        v
    }

    /// Converts compatible DragonScript declarations (`let`, `on Event { bp_set, log, spawn, emit }`)
    /// into a real, laid-out, compiled UE5 `BlueprintGraph` (§17 visual ↔ textual interop).
    pub fn to_blueprint_graph(&self, name: impl Into<String>) -> BlueprintGraph {
        let mut bp = BlueprintGraph::new(name);
        for stmt in &self.top_level {
            if let Stmt::Let {
                name: var_name,
                value,
            } = stmt
            {
                let (pin_ty, default_val) = match value {
                    Expr::Bool(b) => (crate::PinType::Bool, json!(*b)),
                    Expr::Num(n) => (crate::PinType::Float, json!(*n)),
                    Expr::Str(s) => (crate::PinType::String, json!(s)),
                    _ => (crate::PinType::Float, json!(0.0)),
                };
                let mut vd = crate::BlueprintVariable::new(var_name, pin_ty);
                vd.default_value = default_val.clone();
                vd.category = "DragonScript".into();
                bp.var_defs.push(vd);
                bp.variables.insert(var_name.clone(), default_val);
            }
        }

        let mut ev_keys: Vec<&String> = self.events.keys().collect();
        ev_keys.sort();
        for (row_idx, ev_name) in ev_keys.into_iter().enumerate() {
            let y = 40.0 + row_idx as f32 * 220.0;
            let ev_kind = match ev_name.as_str() {
                "BeginPlay" => BlueprintNodeKind::EventBeginPlay,
                "Tick" => BlueprintNodeKind::EventTick,
                other => BlueprintNodeKind::EventCustom {
                    event_name: other.to_string(),
                },
            };
            let ev_node = bp.add_node(format!("Event {ev_name}"), [40.0, y], ev_kind);
            let mut prev = ev_node;
            let mut x = 280.0_f32;
            if let Some(stmts) = self.events.get(ev_name) {
                for s in stmts {
                    if let Stmt::Expr(Expr::Call { callee, args }) = s {
                        match callee.as_str() {
                            "bp_set" => {
                                if let Some(Expr::Str(vname)) = args.first() {
                                    let set_id = bp.add_node(
                                        format!("Set {vname}"),
                                        [x, y],
                                        BlueprintNodeKind::SetVariable {
                                            name: vname.clone(),
                                        },
                                    );
                                    bp.connect(prev, "exec_out", set_id, "exec_in");
                                    if let Some(val_expr) = args.get(1) {
                                        let c_kind = match val_expr {
                                            Expr::Bool(b) => Some(BlueprintNodeKind::ConstBool(*b)),
                                            Expr::Num(n) => Some(BlueprintNodeKind::ConstFloat(*n)),
                                            Expr::Str(s) => {
                                                Some(BlueprintNodeKind::ConstString(s.clone()))
                                            }
                                            _ => None,
                                        };
                                        if let Some(ck) = c_kind {
                                            let cid =
                                                bp.add_node("Value", [x - 40.0, y + 95.0], ck);
                                            bp.connect(cid, "value", set_id, "value");
                                        }
                                    }
                                    prev = set_id;
                                    x += 230.0;
                                }
                            }
                            "log" => {
                                let msg = match args.first() {
                                    Some(Expr::Str(s)) => s.clone(),
                                    _ => "DragonScript Log".into(),
                                };
                                let log_id = bp.add_node(
                                    "Print Log",
                                    [x, y],
                                    BlueprintNodeKind::PrintLog { message: msg },
                                );
                                bp.connect(prev, "exec_out", log_id, "exec_in");
                                prev = log_id;
                                x += 230.0;
                            }
                            "spawn" => {
                                let actor = match args.first() {
                                    Some(Expr::Str(s)) => s.clone(),
                                    _ => "DS_Actor".into(),
                                };
                                let px = match args.get(1) {
                                    Some(Expr::Num(n)) => *n as f32,
                                    _ => 0.0,
                                };
                                let py = match args.get(2) {
                                    Some(Expr::Num(n)) => *n as f32,
                                    _ => 0.0,
                                };
                                let pz = match args.get(3) {
                                    Some(Expr::Num(n)) => *n as f32,
                                    _ => 0.0,
                                };
                                let sp_id = bp.add_node(
                                    format!("Spawn {actor}"),
                                    [x, y],
                                    BlueprintNodeKind::SpawnEntity {
                                        name: actor,
                                        mesh: "cube".into(),
                                        material: "default".into(),
                                        position: [px, py, pz],
                                    },
                                );
                                bp.connect(prev, "exec_out", sp_id, "exec_in");
                                prev = sp_id;
                                x += 240.0;
                            }
                            "emit" => {
                                if let Some(Expr::Str(ev)) = args.first() {
                                    let call_id = bp.add_node(
                                        format!("Call {ev}"),
                                        [x, y],
                                        BlueprintNodeKind::CallCustomEvent {
                                            event_name: ev.clone(),
                                        },
                                    );
                                    bp.connect(prev, "exec_out", call_id, "exec_in");
                                    prev = call_id;
                                    x += 230.0;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            bp.add_comment(
                format!("DragonScript Event: {ev_name}"),
                [16.0, y - 30.0],
                [(x - 10.0).max(320.0), 185.0],
                [46, 98, 158],
            );
        }
        bp.compile();
        bp
    }

    /// Executes top-level statements and (if present) `on <event_name> { ... }` against `bp` and `ctx`,
    /// strictly enforcing `bp.execution_budget` (sandbox step cap & trust permissions).
    pub fn execute_on_blueprint(
        &self,
        event_name: &str,
        bp: &mut BlueprintGraph,
        ctx: &EngineContext,
    ) -> Vec<String> {
        let budget = bp.execution_budget;
        let mut env = ExecEnv {
            locals: HashMap::new(),
            steps: 0,
            budget,
            bp,
            ctx,
            logs: Vec::new(),
        };
        let _ = self.exec_stmts(&self.top_level, &mut env);
        if let Some(ev_stmts) = self.events.get(event_name) {
            let _ = self.exec_stmts(ev_stmts, &mut env);
        }
        env.logs
    }

    fn exec_stmts(&self, stmts: &[Stmt], env: &mut ExecEnv<'_>) -> Option<Value> {
        for s in stmts {
            if env.steps >= env.budget.max_exec_steps.max(1) {
                env.bp.profiler.record_violation(SandboxViolation {
                    node_id: NodeId::nil(),
                    node_title: "DragonScript".into(),
                    kind: SandboxViolationKind::StepBudgetExceeded,
                    detail: format!(
                        "DragonScript exceeded max_exec_steps ({})",
                        env.budget.max_exec_steps
                    ),
                });
                return Some(Value::Null);
            }
            env.steps += 1;
            match s {
                Stmt::Let { name, value } => {
                    let v = self.eval_expr(value, env);
                    env.locals.insert(name.clone(), v);
                }
                Stmt::Assign { name, value } => {
                    let v = self.eval_expr(value, env);
                    if env.locals.contains_key(name) {
                        env.locals.insert(name.clone(), v);
                    } else {
                        env.bp.variables.insert(name.clone(), v);
                    }
                }
                Stmt::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    let c = self.eval_expr(cond, env);
                    if truthy(&c) {
                        if let Some(r) = self.exec_stmts(then_body, env) {
                            return Some(r);
                        }
                    } else if let Some(r) = self.exec_stmts(else_body, env) {
                        return Some(r);
                    }
                }
                Stmt::While { cond, body } => {
                    while env.steps < env.budget.max_exec_steps.max(1) {
                        let c = self.eval_expr(cond, env);
                        if !truthy(&c) {
                            break;
                        }
                        if let Some(r) = self.exec_stmts(body, env) {
                            return Some(r);
                        }
                    }
                    if env.steps >= env.budget.max_exec_steps.max(1) {
                        env.bp.profiler.record_violation(SandboxViolation {
                            node_id: NodeId::nil(),
                            node_title: "DragonScript.while".into(),
                            kind: SandboxViolationKind::StepBudgetExceeded,
                            detail: format!(
                                "DragonScript while loop exceeded max_exec_steps ({})",
                                env.budget.max_exec_steps
                            ),
                        });
                        return Some(Value::Null);
                    }
                }
                Stmt::ForRange {
                    var,
                    start,
                    end,
                    body,
                } => {
                    let s_val = as_num(&self.eval_expr(start, env)).floor() as i64;
                    let e_val = as_num(&self.eval_expr(end, env)).floor() as i64;
                    let mut idx = s_val;
                    while idx < e_val {
                        if env.steps >= env.budget.max_exec_steps.max(1) {
                            env.bp.profiler.record_violation(SandboxViolation {
                                node_id: NodeId::nil(),
                                node_title: "DragonScript.for".into(),
                                kind: SandboxViolationKind::StepBudgetExceeded,
                                detail: format!(
                                    "DragonScript for loop exceeded max_exec_steps ({})",
                                    env.budget.max_exec_steps
                                ),
                            });
                            return Some(Value::Null);
                        }
                        env.locals.insert(var.clone(), json!(idx as f64));
                        if let Some(r) = self.exec_stmts(body, env) {
                            return Some(r);
                        }
                        idx += 1;
                    }
                }
                Stmt::Return(expr) => {
                    return Some(
                        expr.as_ref()
                            .map(|e| self.eval_expr(e, env))
                            .unwrap_or(Value::Null),
                    );
                }
                Stmt::Expr(expr) => {
                    let _ = self.eval_expr(expr, env);
                }
            }
        }
        None
    }

    fn eval_expr(&self, expr: &Expr, env: &mut ExecEnv<'_>) -> Value {
        match expr {
            Expr::Num(n) => json!(*n),
            Expr::Bool(b) => json!(*b),
            Expr::Str(s) => json!(s),
            Expr::Var(name) => env
                .locals
                .get(name)
                .or_else(|| env.bp.variables.get(name))
                .cloned()
                .unwrap_or(Value::Null),
            Expr::Unary { op, rhs } => {
                let r = self.eval_expr(rhs, env);
                match op {
                    UnaryOp::Neg => json!(-as_num(&r)),
                    UnaryOp::Not => json!(!truthy(&r)),
                }
            }
            Expr::Binary { op, lhs, rhs } => {
                let l = self.eval_expr(lhs, env);
                let r = self.eval_expr(rhs, env);
                match op {
                    BinOp::Add => {
                        if l.is_string() || r.is_string() {
                            let ls = l
                                .as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| l.to_string());
                            let rs = r
                                .as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| r.to_string());
                            json!(format!("{ls}{rs}"))
                        } else {
                            json!(as_num(&l) + as_num(&r))
                        }
                    }
                    BinOp::Sub => json!(as_num(&l) - as_num(&r)),
                    BinOp::Mul => json!(as_num(&l) * as_num(&r)),
                    BinOp::Div => {
                        let d = as_num(&r);
                        json!(if d.abs() > 1e-9 { as_num(&l) / d } else { 0.0 })
                    }
                    BinOp::Rem => {
                        let d = as_num(&r);
                        json!(if d.abs() > 1e-9 { as_num(&l) % d } else { 0.0 })
                    }
                    BinOp::Eq => json!(l == r),
                    BinOp::Ne => json!(l != r),
                    BinOp::Lt => json!(as_num(&l) < as_num(&r)),
                    BinOp::Le => json!(as_num(&l) <= as_num(&r)),
                    BinOp::Gt => json!(as_num(&l) > as_num(&r)),
                    BinOp::Ge => json!(as_num(&l) >= as_num(&r)),
                    BinOp::And => json!(truthy(&l) && truthy(&r)),
                    BinOp::Or => json!(truthy(&l) || truthy(&r)),
                }
            }
            Expr::Call { callee, args } => {
                let vals: Vec<Value> = args.iter().map(|a| self.eval_expr(a, env)).collect();
                match callee.as_str() {
                    "bp_get" => {
                        let key = vals.first().and_then(|v| v.as_str()).unwrap_or_default();
                        env.bp.variables.get(key).cloned().unwrap_or(Value::Null)
                    }
                    "bp_set" => {
                        if let (Some(key), Some(val)) =
                            (vals.first().and_then(|v| v.as_str()), vals.get(1))
                        {
                            env.bp.variables.insert(key.to_string(), val.clone());
                            val.clone()
                        } else {
                            Value::Null
                        }
                    }
                    "bp_has" => {
                        let key = vals.first().and_then(|v| v.as_str()).unwrap_or_default();
                        json!(env.bp.variables.contains_key(key))
                    }
                    "bp_inc" => {
                        let key = vals.first().and_then(|v| v.as_str()).unwrap_or_default();
                        let delta = vals.get(1).map(as_num).unwrap_or(1.0);
                        let next = env.bp.variables.get(key).map(as_num).unwrap_or(0.0) + delta;
                        let out = json!(next);
                        env.bp.variables.insert(key.to_string(), out.clone());
                        out
                    }
                    "abs" => json!(vals.first().map(as_num).unwrap_or(0.0).abs()),
                    "sin" => json!(vals.first().map(as_num).unwrap_or(0.0).sin()),
                    "cos" => json!(vals.first().map(as_num).unwrap_or(0.0).cos()),
                    "min" => json!(vals
                        .first()
                        .map(as_num)
                        .unwrap_or(0.0)
                        .min(vals.get(1).map(as_num).unwrap_or(0.0))),
                    "max" => json!(vals
                        .first()
                        .map(as_num)
                        .unwrap_or(0.0)
                        .max(vals.get(1).map(as_num).unwrap_or(0.0))),
                    "clamp" => {
                        let v = vals.first().map(as_num).unwrap_or(0.0);
                        let lo = vals.get(1).map(as_num).unwrap_or(0.0);
                        let hi = vals.get(2).map(as_num).unwrap_or(1.0);
                        json!(v.clamp(lo.min(hi), lo.max(hi)))
                    }
                    "log" => {
                        let msg = vals
                            .first()
                            .map(|v| {
                                v.as_str()
                                    .map(str::to_string)
                                    .unwrap_or_else(|| v.to_string())
                            })
                            .unwrap_or_default();
                        env.ctx.logger.info("DragonScript", &msg);
                        env.logs.push(msg);
                        Value::Null
                    }
                    "emit" => {
                        if let Some(ev) = vals.first().and_then(|v| v.as_str()) {
                            env.bp.execute_event(ev, 0.016, env.ctx);
                        }
                        Value::Null
                    }
                    "spawn" => {
                        if !env.budget.allow_world_mutation {
                            env.bp.profiler.record_violation(SandboxViolation {
                                node_id: NodeId::nil(),
                                node_title: "DragonScript.spawn".into(),
                                kind: SandboxViolationKind::WorldMutationDenied,
                                detail: format!(
                                    "Trust level {:?} forbids world spawn",
                                    env.budget.trust_level
                                ),
                            });
                            return json!(false);
                        }
                        let name = vals.first().and_then(|v| v.as_str()).unwrap_or("DS_Actor");
                        let x = vals.get(1).map(as_num).unwrap_or(0.0) as f32;
                        let y = vals.get(2).map(as_num).unwrap_or(0.0) as f32;
                        let z = vals.get(3).map(as_num).unwrap_or(0.0) as f32;
                        env.ctx.world.write().spawn(
                            Entity::new(name)
                                .with_mesh("cube", "default")
                                .with_transform(Transform::from_position_or_xyz(x, y, z)),
                        );
                        json!(true)
                    }
                    other => {
                        if let Some(f) = self.functions.get(other).cloned() {
                            let saved = env.locals.clone();
                            for (p, v) in f.params.iter().zip(vals.into_iter()) {
                                env.locals.insert(p.clone(), v);
                            }
                            let ret = self.exec_stmts(&f.body, env).unwrap_or(Value::Null);
                            env.locals = saved;
                            ret
                        } else {
                            Value::Null
                        }
                    }
                }
            }
        }
    }
}

trait TransformCompat {
    fn from_position_or_xyz(x: f32, y: f32, z: f32) -> Transform;
}
impl TransformCompat for Transform {
    fn from_position_or_xyz(x: f32, y: f32, z: f32) -> Transform {
        Transform::from_xyz(x, y, z)
    }
}

impl BlueprintGraph {
    /// Generates clean, human-readable DragonScript source code representing this Blueprint's
    /// variables, events, and compatible execution nodes (§17).
    pub fn export_to_dragonscript(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "// Auto-generated DragonScript from Blueprint '{}'\n",
            self.name
        ));
        out.push_str(&format!(
            "// Parent Class: {} · Trust: {:?}\n\n",
            self.parent_class, self.execution_budget.trust_level
        ));

        let mut vars: Vec<(&String, &Value)> = self.variables.iter().collect();
        vars.sort_by(|a, b| a.0.cmp(b.0));
        for (k, v) in vars {
            out.push_str(&format!("let {k} = {v};\n"));
        }
        out.push('\n');

        let mut events: Vec<&crate::BlueprintNode> = self
            .nodes
            .values()
            .filter(|n| {
                matches!(
                    n.kind,
                    BlueprintNodeKind::EventBeginPlay
                        | BlueprintNodeKind::EventTick
                        | BlueprintNodeKind::EventCustom { .. }
                )
            })
            .collect();
        events.sort_by(|a, b| a.title.cmp(&b.title));

        for ev in events {
            let ev_name = match &ev.kind {
                BlueprintNodeKind::EventBeginPlay => "BeginPlay".to_string(),
                BlueprintNodeKind::EventTick => "Tick".to_string(),
                BlueprintNodeKind::EventCustom { event_name } => event_name.clone(),
                _ => "Custom".to_string(),
            };
            out.push_str(&format!("on {ev_name} {{\n"));
            let mut cur = ev.id;
            let mut guard = 0;
            while guard < 16 {
                guard += 1;
                let next = self.links.iter().find(|l| {
                    l.from_node == cur
                        && (l.from_pin == "exec_out" || l.from_pin == "a" || l.from_pin == "true")
                });
                let Some(link) = next else { break };
                cur = link.to_node;
                if let Some(node) = self.nodes.get(&cur) {
                    match &node.kind {
                        BlueprintNodeKind::SetVariable { name } => {
                            out.push_str(&format!("    bp_set(\"{name}\", true);\n"));
                        }
                        BlueprintNodeKind::IncrementVar { name, delta } => {
                            out.push_str(&format!(
                                "    bp_set(\"{name}\", bp_get(\"{name}\") + {delta});\n"
                            ));
                        }
                        BlueprintNodeKind::PrintLog { message } => {
                            out.push_str(&format!("    log(\"{message}\");\n"));
                        }
                        BlueprintNodeKind::FlipFlop => {
                            out.push_str("    // FlipFlop branch\n");
                            out.push_str("    bp_set(\"IsOpen\", !bp_get(\"IsOpen\"));\n");
                        }
                        _ => {
                            out.push_str(&format!("    // Node: {}\n", node.title));
                        }
                    }
                }
            }
            out.push_str("}\n\n");
        }
        let _ = Vec3::ZERO;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::ScriptTrustLevel;

    #[test]
    fn dragonscript_executes_functions_conditionals_and_blueprint_interop() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_DoorScript");
        bp.variables.insert("Score".into(), json!(10.0));

        let src = r#"
            fn boost(x) {
                return x * 2 + 5;
            }
            on OnScore {
                let next = boost(bp_get("Score"));
                if next > 20 {
                    bp_set("Score", next);
                    log("Boosted!");
                }
            }
        "#;
        let prog = DragonScriptProgram::compile(src).unwrap();
        let logs = prog.execute_on_blueprint("OnScore", &mut bp, &ctx);
        assert_eq!(bp.variables.get("Score"), Some(&json!(25.0)));
        assert_eq!(logs, vec!["Boosted!"]);
    }

    #[test]
    fn dragonscript_enforces_sandbox_step_cap_and_untrusted_spawn_guard() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_UntrustedScript");
        bp.execution_budget = ExecutionBudget::for_trust(ScriptTrustLevel::Untrusted);

        let src = r#"
            on BeginPlay {
                spawn("IllegalBox", 0, 0, 0);
                let i = 0;
                while i < 1000 {
                    i = i + 1;
                }
            }
        "#;
        let prog = DragonScriptProgram::compile(src).unwrap();
        prog.execute_on_blueprint("BeginPlay", &mut bp, &ctx);
        assert!(ctx.world.read().find_by_name("IllegalBox").is_none());
        assert!(bp
            .profiler
            .violations
            .iter()
            .any(|v| v.kind == SandboxViolationKind::WorldMutationDenied));
        assert!(bp
            .profiler
            .violations
            .iter()
            .any(|v| v.kind == SandboxViolationKind::StepBudgetExceeded));
    }

    #[test]
    fn dragonscript_reports_line_and_column_diagnostics_and_handles_fuzz_inputs() {
        let err = DragonScriptProgram::compile("on BeginPlay {\n  let x = \"unterminated\n}")
            .unwrap_err();
        assert_eq!(err.line, 2);
        // Fuzz malformed inputs: must return Err cleanly, never panic!
        for bad in [
            "",
            "???",
            "fn ( {",
            "on X { while 1 { }",
            "let = 1;",
            "a + * / ( )",
        ] {
            let _ = DragonScriptProgram::compile(bad);
        }
    }

    #[test]
    fn blueprint_exports_valid_compilable_dragonscript() {
        let mut bp = BlueprintGraph::new("BP_ExportTest");
        bp.variables.insert("Counter".into(), json!(0.0));
        let ev = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let inc = bp.add_node(
            "Inc",
            [200.0, 0.0],
            BlueprintNodeKind::IncrementVar {
                name: "Counter".into(),
                delta: 5.0,
            },
        );
        bp.connect(ev, "exec_out", inc, "exec_in");

        let code = bp.export_to_dragonscript();
        let prog = DragonScriptProgram::compile(&code).expect("exported DragonScript must compile");
        let ctx = EngineContext::new();
        prog.execute_on_blueprint("BeginPlay", &mut bp, &ctx);
        assert_eq!(bp.variables.get("Counter"), Some(&json!(5.0)));
    }

    #[test]
    fn dragonscript_imports_into_executable_blueprint_graph() {
        let src = r#"
            let DoorOpen = false;
            on BeginPlay {
                bp_set("DoorOpen", true);
                log("Door opened from DragonScript!");
            }
        "#;
        let prog = DragonScriptProgram::compile(src).unwrap();
        let mut bp = prog.to_blueprint_graph("BP_FromScript");
        assert_eq!(bp.compile_report.status, crate::CompileStatus::UpToDate);
        assert!(!bp.comments.is_empty());

        let ctx = EngineContext::new();
        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(bp.variables.get("DoorOpen"), Some(&json!(true)));
    }

    #[test]
    fn dragonscript_supports_for_range_math_builtins_and_bp_inc() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_ForMath");
        bp.variables.insert("Total".into(), json!(0.0));
        let src = r#"
            on BeginPlay {
                for i in 1..5 {
                    bp_inc("Total", clamp(i * 2, 0, 6));
                }
                log("Total=" + bp_get("Total"));
            }
        "#;
        let prog = DragonScriptProgram::compile(src).unwrap();
        let logs = prog.execute_on_blueprint("BeginPlay", &mut bp, &ctx);
        // i=1 -> 2, i=2 -> 4, i=3 -> 6, i=4 -> 6 => 18
        assert_eq!(bp.variables.get("Total"), Some(&json!(18.0)));
        assert_eq!(logs, vec!["Total=18.0"]);
    }
}
