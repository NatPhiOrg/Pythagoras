//! Evaluator and proof runner for `.ptg` programs (Layer 2).
//!
//! Runs grained arithmetic directly through `pythagoras-arith` and verifies
//! zero-law spaces and proofs directly through `pythagoras-core`.

use core::cmp::Ordering;
use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use pythagoras_arith::{
    measure, repeat, AlgebraicExt, Amount, Count, Difference, Direction, GrainTable, Measurement,
    Ratio, SignedCount, Unit,
};
use pythagoras_core::Space;

use crate::ast::{format_unit_factors, ArithExpr, CondExpr, GrainDecl, Program, Stmt};
use crate::builtin_spaces::{grained_arithmetic_space, recorded_zero_arithmetic_space};
use crate::error::{LangError, LangResult};
use crate::eval_ops::{
    append_difference_note, apply_add, apply_binary, apply_sub, apply_unary, as_bare_count,
    build_grained_unit, compare_values, eval_int, format_traced_operand, make_list, values_equal,
};
use crate::parser::{parse, parse_repl_input, validate_binding_name, ReplInput};
pub use crate::proof_bridge::{ArithMode, ArithmeticWitness, CheckedProof};

/// Maximum loop count allowed in a `.ptg` `repeat` expression so accidental giant
/// counts fail fast instead of hanging.
const MAX_REPEAT_STEPS: u64 = 1_000_000;

/// Maximum list length produced by `a to b` ranges.
const MAX_LIST_LEN: usize = 100_000;

/// Maximum total arithmetic evaluation steps per program or REPL input so
/// deeply nested loops/maps fail cleanly instead of hanging.
const MAX_EVAL_STEPS: usize = 2_000_000;

/// Maximum runtime list nesting depth so iterated list wrapping (`x -> [x]`)
/// fails cleanly instead of overflowing the stack during traversal or formatting.
pub(crate) const MAX_VALUE_DEPTH: usize = 64;

/// Maximum nested function call depth so long acyclic function chains fail
/// cleanly instead of overflowing the stack.
const MAX_CALL_DEPTH: usize = 64;

/// A runtime value produced by Layer 1 arithmetic expressions in `.ptg`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Non-negative multi-grain amount (or bare whole number).
    Amount(Amount),
    /// Signed directed difference.
    Difference(Difference),
    /// Three-way direction (`None` when multi-grain signs oppose).
    Direction(Option<Direction>),
    /// Exact Euclidean measurement `(steps, step_unit, remainder)`.
    Measurement(Measurement),
    /// Exact unreduced ratio with top and bottom units.
    Ratio(Ratio),
    /// Exact finite 2D algebraic extension (`a + b*t` obeying `t^2 = k`).
    Extension(AlgebraicExt),
    /// Finite 0-based ordered list of values (`[1px, 2px, 3px]`), shared in O(1).
    List(Rc<Vec<Value>>),
}

impl Value {
    pub(crate) fn kind_name(&self) -> &'static str {
        match self {
            Self::Amount(_) => "Amount",
            Self::Difference(_) => "Difference",
            Self::Direction(_) => "Direction",
            Self::Measurement(_) => "Measurement",
            Self::Ratio(_) => "Ratio",
            Self::Extension(_) => "Extension",
            Self::List(_) => "List",
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Amount(a) => write!(f, "{a}"),
            Self::Difference(d) => write!(f, "{d}"),
            Self::Direction(Some(dir)) => write!(f, "{dir}"),
            Self::Direction(None) => write!(f, "incomparable"),
            Self::Measurement(m) => write!(f, "{m}"),
            Self::Ratio(r) => write!(f, "{r}"),
            Self::Extension(e) => write!(f, "{e}"),
            Self::List(items) => {
                write!(f, "[")?;
                for (idx, item) in items.iter().enumerate() {
                    if idx > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{item}")?;
                }
                write!(f, "]")
            }
        }
    }
}

/// Complete record returned after running or checking a `.ptg` program.
#[derive(Debug, Clone)]
pub struct RunReport {
    /// Lines produced by top-level expressions and `show` statements.
    pub outputs: Vec<String>,
    /// Named values bound by top-level `let` statements.
    pub bindings: BTreeMap<String, Value>,
    /// All verified Layer 0 proofs and their cited conclusion steps in source order.
    pub proofs: Vec<CheckedProof>,
    /// Number of `check` assertions that passed.
    pub checks_passed: usize,
}

impl RunReport {
    /// Returns the number of verified proofs that contain any contradiction.
    pub fn contradiction_count(&self) -> usize {
        self.proofs.iter().filter(|p| p.has_contradiction()).count()
    }
}

/// Parse and execute a complete `.ptg` source string.
pub fn run_source(source: &str) -> LangResult<RunReport> {
    let program = parse(source)?;
    eval_program(&program)
}

/// Execute a parsed `.ptg` [`Program`].
pub fn eval_program(program: &Program) -> LangResult<RunReport> {
    let mut env = Env::new(false, false)?;
    for stmt in &program.statements {
        env.exec_stmt(stmt)?;
    }
    Ok(RunReport {
        outputs: env.outputs,
        bindings: env.globals,
        proofs: env.proofs,
        checks_passed: env.checks_passed,
    })
}

/// Inline or multi-line evaluation note recorded for `ptg expand`.
#[derive(Debug, Clone)]
pub(crate) enum StmtNote {
    None,
    Inline(String),
    Lines(Vec<String>),
}

/// Execute a parsed `.ptg` [`Program`] while also collecting inline arithmetic notes
/// for `ptg expand`.
pub(crate) fn eval_program_with_notes(program: &Program) -> LangResult<(RunReport, Vec<StmtNote>)> {
    let mut env = Env::new(false, true)?;
    let mut notes = Vec::with_capacity(program.statements.len());
    for stmt in &program.statements {
        notes.push(env.exec_stmt(stmt)?);
    }
    Ok((
        RunReport {
            outputs: env.outputs,
            bindings: env.globals,
            proofs: env.proofs,
            checks_passed: env.checks_passed,
        },
        notes,
    ))
}

/// Persistent interactive session for `ptg` (The Pythagoras Project).
pub struct Session {
    env: Env,
}

impl Session {
    /// Start a fresh interactive Pythagoras session with `"Grained Arithmetic"` loaded.
    pub fn new() -> LangResult<Self> {
        Ok(Self {
            env: Env::new(true, true)?,
        })
    }

    /// Clear all bindings, functions, grain tables, algebraic extensions, custom spaces,
    /// and proofs, restoring a brand-new interactive session.
    pub fn reset(&mut self) -> LangResult<()> {
        self.env = Env::new(true, true)?;
        Ok(())
    }

    /// Evaluate one interactive input (either statements or a bare expression)
    /// and return plain-English output lines to display.
    pub fn eval_input(&mut self, input: &str) -> LangResult<Vec<String>> {
        self.env.eval_steps = 0;
        match parse_repl_input(input)? {
            ReplInput::Expr(expr) => {
                let (_, note) = self.env.eval_arith_traced(&expr)?;
                self.env.has_run_arith = true;
                collect_expr_grains(&expr, &mut self.env.used_grains);
                Ok(match note {
                    StmtNote::None => Vec::new(),
                    StmtNote::Inline(line) => vec![line],
                    StmtNote::Lines(lines) => lines,
                })
            }
            ReplInput::Program(prog) => {
                let mut out = Vec::new();
                for stmt in &prog.statements {
                    let prev_outputs = self.env.outputs.len();
                    let prev_proofs = self.env.proofs.len();
                    let note = self.env.exec_stmt(stmt)?;
                    for line in self.env.outputs.get(prev_outputs..).unwrap_or(&[]) {
                        out.push(line.clone());
                    }
                    for checked in self.env.proofs.get(prev_proofs..).unwrap_or(&[]) {
                        out.push(checked.render());
                    }
                    match stmt {
                        Stmt::Let { .. } | Stmt::Check { .. } => match note {
                            StmtNote::Inline(s) => out.push(s),
                            StmtNote::Lines(ls) => out.extend(ls),
                            StmtNote::None => {}
                        },
                        Stmt::DefineExt {
                            symbol, square_law, ..
                        } => {
                            out.push(format!("defined {symbol} with {symbol}^2 = {square_law}"));
                        }
                        Stmt::DefineFn { name, params, .. } => {
                            out.push(format!("defined {name}({})", params.join(", ")));
                        }
                        _ => {}
                    }
                }
                Ok(out)
            }
        }
    }
}

#[derive(Debug, Clone)]
struct FnDef {
    params: Vec<String>,
    locals: Vec<(usize, String, ArithExpr)>,
    body: ArithExpr,
}

pub(crate) struct Env {
    interactive: bool,
    collect_notes: bool,
    pub(crate) grain_table: Option<GrainTable>,
    pub(crate) has_run_arith: bool,
    pub(crate) used_grains: BTreeSet<String>,
    globals: BTreeMap<String, Value>,
    pub(crate) extensions: BTreeMap<String, String>,
    locals: Vec<BTreeMap<String, Value>>,
    functions: BTreeMap<String, FnDef>,
    call_stack: Vec<String>,
    pub(crate) eval_steps: usize,
    pub(crate) spaces: BTreeMap<String, Space>,
    pub(crate) space_modes: BTreeMap<String, Option<ArithMode>>,
    outputs: Vec<String>,
    pub(crate) proofs: Vec<CheckedProof>,
    checks_passed: usize,
}

impl Env {
    fn new(interactive: bool, collect_notes: bool) -> LangResult<Self> {
        let mut spaces = BTreeMap::new();
        let mut space_modes = BTreeMap::new();
        let default_arith = grained_arithmetic_space()
            .map_err(|e| LangError::new(format!("Failed to load built-in space: {e}")))?;
        space_modes.insert(default_arith.name().to_string(), Some(ArithMode::Grained));
        spaces.insert(default_arith.name().to_string(), default_arith);

        let recorded_arith = recorded_zero_arithmetic_space()
            .map_err(|e| LangError::new(format!("Failed to load built-in space: {e}")))?;
        space_modes.insert(
            recorded_arith.name().to_string(),
            Some(ArithMode::RecordedZero),
        );
        spaces.insert(recorded_arith.name().to_string(), recorded_arith);

        Ok(Self {
            interactive,
            collect_notes,
            grain_table: None,
            has_run_arith: false,
            used_grains: BTreeSet::new(),
            globals: BTreeMap::new(),
            extensions: BTreeMap::new(),
            locals: Vec::new(),
            functions: BTreeMap::new(),
            call_stack: Vec::new(),
            eval_steps: 0,
            spaces,
            space_modes,
            outputs: Vec::new(),
            proofs: Vec::new(),
            checks_passed: 0,
        })
    }

    fn tick_step(&mut self, line: usize) -> LangResult<()> {
        tick_eval_step(line, &mut self.eval_steps)
    }

    fn lookup_var(&self, name: &str) -> Option<&Value> {
        if let Some(frame) = self.locals.last() {
            if let Some(val) = frame.get(name) {
                return Some(val);
            }
        }
        self.globals.get(name)
    }

    fn push_loop_frame(&mut self) {
        let inherited = self.locals.last().cloned().unwrap_or_default();
        self.locals.push(inherited);
    }

    fn set_local(&mut self, name: &str, value: Value) {
        if let Some(frame) = self.locals.last_mut() {
            frame.insert(name.to_string(), value);
        }
    }

    fn exec_stmt(&mut self, stmt: &Stmt) -> LangResult<StmtNote> {
        match stmt {
            Stmt::Grains { line, decls } => {
                if self.grain_table.is_some() {
                    return Err(LangError::at(
                        *line,
                        "A file can only declare one `grains { ... }` block.",
                    ));
                }
                if self.has_run_arith {
                    let msg = if self.interactive {
                        "`grains { ... }` must appear before any calculations, definitions, or arithmetic spaces/proofs so every quantity resolves under the same unit table. Use `:reset` to start a fresh session."
                    } else {
                        "`grains { ... }` must appear before any calculations, `define`, `let`, `show`, `check`, or arithmetic spaces/proofs so every quantity resolves under the same unit table."
                    };
                    return Err(LangError::at(*line, msg));
                }
                let mut table = GrainTable::new();
                for decl in decls {
                    let (dline, dname, what) = match decl {
                        GrainDecl::Base { line, name } => (*line, name.as_str(), "base grain name"),
                        GrainDecl::Derived { line, name, .. } => {
                            (*line, name.as_str(), "derived grain name")
                        }
                    };
                    validate_binding_name(dline, dname, what)?;
                    if self.extensions.contains_key(dname) {
                        return Err(LangError::at(
                            dline,
                            format!(
                                "Cannot declare physical grain \"{dname}\" because \"{dname}\" is already declared as an algebraic extension."
                            ),
                        ));
                    }
                    match decl {
                        GrainDecl::Base { line, name } => {
                            table
                                .add_base(name)
                                .map_err(|e| LangError::at(*line, e.message))?;
                        }
                        GrainDecl::Derived {
                            line,
                            name,
                            factor,
                            of_unit,
                        } => {
                            let count = Count::parse(factor)
                                .map_err(|e| LangError::at(*line, e.message))?;
                            table
                                .add_derived(name, count, of_unit)
                                .map_err(|e| LangError::at(*line, e.message))?;
                        }
                    }
                }
                self.grain_table = Some(table);
                Ok(StmtNote::None)
            }
            Stmt::Let { line, name, expr } => {
                validate_binding_name(*line, name, "variable name")?;
                if self.extensions.contains_key(name) {
                    return Err(LangError::at(
                        *line,
                        format!(
                            "Cannot bind \"{name}\" with `let` because \"{name}\" is a declared algebraic extension generator."
                        ),
                    ));
                }
                if !self.interactive && self.globals.contains_key(name) {
                    return Err(LangError::at(
                        *line,
                        format!(
                            "Variable \"{name}\" is already defined; file-level `let` bindings are immutable."
                        ),
                    ));
                }
                let (val, note) = if self.collect_notes {
                    self.eval_arith_traced(expr)?
                } else {
                    (self.eval_arith(expr)?, StmtNote::None)
                };
                self.has_run_arith = true;
                collect_expr_grains(expr, &mut self.used_grains);
                self.globals.insert(name.clone(), val);
                Ok(note)
            }
            Stmt::DefineFn {
                line,
                name,
                params,
                locals,
                body,
            } => {
                validate_binding_name(*line, name, "function name")?;
                let mut seen_params = BTreeSet::new();
                for p in params {
                    validate_binding_name(*line, p, "parameter name")?;
                    if !seen_params.insert(p.as_str()) {
                        return Err(LangError::at(
                            *line,
                            format!(
                                "Function \"{name}\" declares parameter \"{p}\" more than once."
                            ),
                        ));
                    }
                }
                for (lline, lname, _) in locals {
                    validate_binding_name(*lline, lname, "local variable name")?;
                }
                if !self.interactive && self.functions.contains_key(name) {
                    return Err(LangError::at(
                        *line,
                        format!("Function \"{name}\" is already defined."),
                    ));
                }
                self.validate_fn_def(*line, name, params, locals, body)?;
                self.has_run_arith = true;
                for (_, _, lexpr) in locals {
                    collect_expr_grains(lexpr, &mut self.used_grains);
                }
                collect_expr_grains(body, &mut self.used_grains);
                self.functions.insert(
                    name.clone(),
                    FnDef {
                        params: params.clone(),
                        locals: locals.clone(),
                        body: body.clone(),
                    },
                );
                Ok(StmtNote::None)
            }
            Stmt::DefineExt {
                line,
                symbol,
                square_law,
            } => {
                validate_binding_name(*line, symbol, "extension symbol")?;
                if self.used_grains.contains(symbol) {
                    let reset_hint = if self.interactive {
                        " Use `:reset` to start a fresh session."
                    } else {
                        ""
                    };
                    return Err(LangError::at(
                        *line,
                        format!(
                            "Cannot define algebraic extension \"{symbol}\" because \"{symbol}\" was already used as a grain earlier in this file or session.{reset_hint}"
                        ),
                    ));
                }
                if let Some(table) = &self.grain_table {
                    if let Ok(u) = Unit::of(symbol) {
                        if table.resolve_unit(&u).is_ok() {
                            return Err(LangError::at(
                                *line,
                                format!(
                                    "Cannot define algebraic extension \"{symbol}\" because \"{symbol}\" is already declared as a physical grain."
                                ),
                            ));
                        }
                    }
                }
                let k = parse_square_law(*line, square_law)?;
                let ext = AlgebraicExt::generator(symbol, k)
                    .map_err(|e| LangError::at(*line, e.message))?;
                if let Some(existing_law) = self.extensions.get(symbol) {
                    if !self.interactive {
                        return Err(LangError::at(
                            *line,
                            format!("Symbol \"{symbol}\" is already defined."),
                        ));
                    }
                    if existing_law != &ext.square_law_display() {
                        return Err(LangError::at(
                            *line,
                            format!(
                                "Cannot redefine \"{symbol}\" with a different law ({symbol}^2 = {}); this session already defines {symbol}^2 = {existing_law}. Use `:reset` to start a fresh session.",
                                ext.square_law_display()
                            ),
                        ));
                    }
                } else if !self.interactive && self.globals.contains_key(symbol) {
                    return Err(LangError::at(
                        *line,
                        format!("Symbol \"{symbol}\" is already defined."),
                    ));
                }
                self.has_run_arith = true;
                self.extensions
                    .insert(symbol.clone(), ext.square_law_display());
                self.globals.insert(symbol.clone(), Value::Extension(ext));
                Ok(StmtNote::None)
            }
            Stmt::Show { expr, .. } => {
                let val = self.eval_arith(expr)?;
                self.has_run_arith = true;
                collect_expr_grains(expr, &mut self.used_grains);
                let text = val.to_string();
                self.outputs.push(text.clone());
                if self.collect_notes {
                    Ok(StmtNote::Inline(format!("prints: {text}")))
                } else {
                    Ok(StmtNote::None)
                }
            }
            Stmt::Expr { expr, .. } => {
                let (val, note) = if self.collect_notes {
                    self.eval_arith_traced(expr)?
                } else {
                    (self.eval_arith(expr)?, StmtNote::None)
                };
                self.has_run_arith = true;
                collect_expr_grains(expr, &mut self.used_grains);
                self.outputs.push(val.to_string());
                Ok(note)
            }
            Stmt::Check { line, check } => {
                let note = self.exec_check(*line, check)?;
                self.has_run_arith = true;
                collect_cond_grains(check, &mut self.used_grains);
                Ok(note)
            }
            Stmt::Space(decl) => {
                self.exec_space(decl)?;
                Ok(StmtNote::None)
            }
            Stmt::Proof(decl) => {
                self.exec_proof(decl)?;
                Ok(StmtNote::None)
            }
        }
    }

    fn validate_fn_def(
        &self,
        fn_line: usize,
        fn_name: &str,
        params: &[String],
        locals: &[(usize, String, ArithExpr)],
        body: &ArithExpr,
    ) -> LangResult<()> {
        let mut scope: BTreeSet<String> = params.iter().cloned().collect();
        for (lline, lname, lexpr) in locals {
            if scope.contains(lname) {
                return Err(LangError::at(
                    *lline,
                    format!(
                        "Local variable \"{lname}\" in function \"{fn_name}\" is already declared."
                    ),
                ));
            }
            self.validate_fn_expr(fn_name, lexpr, &scope)?;
            scope.insert(lname.clone());
        }
        self.validate_fn_expr(fn_name, body, &scope)?;
        let _ = fn_line;
        Ok(())
    }

    fn validate_fn_cond(
        &self,
        fn_name: &str,
        cond: &CondExpr,
        scope: &BTreeSet<String>,
    ) -> LangResult<()> {
        match cond {
            CondExpr::Equal(a, b)
            | CondExpr::NotEqual(a, b)
            | CondExpr::Less(a, b)
            | CondExpr::LessEq(a, b)
            | CondExpr::Greater(a, b)
            | CondExpr::GreaterEq(a, b)
            | CondExpr::SameProportion(a, b) => {
                self.validate_fn_expr(fn_name, a, scope)?;
                self.validate_fn_expr(fn_name, b, scope)
            }
        }
    }

    fn validate_fn_expr(
        &self,
        fn_name: &str,
        expr: &ArithExpr,
        scope: &BTreeSet<String>,
    ) -> LangResult<()> {
        match expr {
            ArithExpr::Int { .. } => Ok(()),
            ArithExpr::Grained {
                line,
                digits,
                factors,
            } => {
                self.check_extension_grain_collision(*line, digits, factors)?;
                let unit = build_grained_unit(*line, factors)?;
                if let Some(table) = &self.grain_table {
                    table
                        .resolve_unit(&unit)
                        .map_err(|e| LangError::at(*line, e.message))?;
                }
                Ok(())
            }
            ArithExpr::Var { line, name } => {
                if scope.contains(name) || self.globals.contains_key(name) {
                    Ok(())
                } else {
                    let hint = self.undefined_var_hint(name);
                    Err(LangError::at(
                        *line,
                        format!(
                            "Variable \"{name}\" used in function \"{fn_name}\" is not defined.{hint}"
                        ),
                    ))
                }
            }
            ArithExpr::Pos { inner, .. }
            | ArithExpr::Neg { inner, .. }
            | ArithExpr::Combine { inner, .. }
            | ArithExpr::Simplify { inner, .. }
            | ArithExpr::Direction { inner, .. }
            | ArithExpr::PropOf { inner, .. } => self.validate_fn_expr(fn_name, inner, scope),
            ArithExpr::Add { left, right, .. }
            | ArithExpr::Sub { left, right, .. }
            | ArithExpr::Mul { left, right, .. }
            | ArithExpr::Div { left, right, .. }
            | ArithExpr::Pow {
                base: left,
                exp: right,
                ..
            }
            | ArithExpr::Measure {
                total: left,
                step: right,
                ..
            }
            | ArithExpr::Apply {
                change: left,
                target: right,
                ..
            }
            | ArithExpr::Cancel {
                factor: left,
                ratio: right,
                ..
            }
            | ArithExpr::Index {
                target: left,
                index: right,
                ..
            }
            | ArithExpr::Range {
                start: left,
                end: right,
                ..
            } => {
                self.validate_fn_expr(fn_name, left, scope)?;
                self.validate_fn_expr(fn_name, right, scope)
            }
            ArithExpr::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.validate_fn_cond(fn_name, cond, scope)?;
                self.validate_fn_expr(fn_name, then_branch, scope)?;
                self.validate_fn_expr(fn_name, else_branch, scope)
            }
            ArithExpr::Call { line, name, args } => {
                if name == "same_proportion" {
                    return Err(LangError::at(
                        *line,
                        "`same_proportion(...)` is a condition, not an arithmetic value. Write `check same_proportion(a, b)` to verify it, or `if same_proportion(a, b) then ... else ...` to branch on it.",
                    ));
                }
                if name == fn_name {
                    return Err(LangError::at(
                        *line,
                        format!(
                            "Functions in Pythagoras cannot call themselves (\"{name}\"); use `repeat N times` for finite iteration."
                        ),
                    ));
                }
                let Some(def) = self.functions.get(name) else {
                    return Err(LangError::at(
                        *line,
                        format!("Function \"{name}\" called by \"{fn_name}\" is not defined."),
                    ));
                };
                if args.len() != def.params.len() {
                    return Err(LangError::at(
                        *line,
                        format!(
                            "Function \"{name}\" expects {} argument(s), but got {}.",
                            def.params.len(),
                            args.len(),
                        ),
                    ));
                }
                for a in args {
                    self.validate_fn_expr(fn_name, a, scope)?;
                }
                Ok(())
            }
            ArithExpr::List { items, .. } => {
                for item in items {
                    self.validate_fn_expr(fn_name, item, scope)?;
                }
                Ok(())
            }
            ArithExpr::Repeat {
                line,
                times,
                start,
                var,
                body,
            } => {
                validate_binding_name(*line, var, "loop variable name")?;
                self.validate_fn_expr(fn_name, times, scope)?;
                self.validate_fn_expr(fn_name, start, scope)?;
                let mut inner_scope = scope.clone();
                inner_scope.insert(var.clone());
                self.validate_fn_expr(fn_name, body, &inner_scope)
            }
            ArithExpr::Map {
                line,
                list,
                var,
                body,
            } => {
                validate_binding_name(*line, var, "element variable name")?;
                self.validate_fn_expr(fn_name, list, scope)?;
                let mut inner_scope = scope.clone();
                inner_scope.insert(var.clone());
                self.validate_fn_expr(fn_name, body, &inner_scope)
            }
            ArithExpr::Zip {
                line,
                left,
                right,
                left_var,
                right_var,
                body,
            } => {
                validate_binding_name(*line, left_var, "first zip variable")?;
                validate_binding_name(*line, right_var, "second zip variable")?;
                if left_var == right_var {
                    return Err(LangError::at(
                        *line,
                        format!(
                            "`zip` cannot use the same variable name \"{left_var}\" for both lists."
                        ),
                    ));
                }
                self.validate_fn_expr(fn_name, left, scope)?;
                self.validate_fn_expr(fn_name, right, scope)?;
                let mut inner_scope = scope.clone();
                inner_scope.insert(left_var.clone());
                inner_scope.insert(right_var.clone());
                self.validate_fn_expr(fn_name, body, &inner_scope)
            }
        }
    }

    fn exec_check(&mut self, line: usize, cond: &CondExpr) -> LangResult<StmtNote> {
        let (holds, detail) = self.eval_cond_detailed(line, cond)?;
        if !holds {
            return Err(LangError::at(line, format!("Check failed: {detail}.")));
        }
        self.checks_passed = self.checks_passed.saturating_add(1);
        Ok(StmtNote::Inline(format!("OK: {detail}")))
    }

    fn eval_cond_detailed(&mut self, line: usize, cond: &CondExpr) -> LangResult<(bool, String)> {
        match cond {
            CondExpr::Equal(l_expr, r_expr) => {
                let l = self.eval_arith(l_expr)?;
                let r = self.eval_arith(r_expr)?;
                let eq = values_equal(line, "==", &l, &r)?;
                if eq {
                    Ok((true, format!("{l} == {r}")))
                } else if let (Value::Ratio(r1), Value::Ratio(r2)) = (&l, &r) {
                    if r1.same_proportion(r2).unwrap_or(false) {
                        Ok((
                            false,
                            format!(
                                "({l}) does not equal ({r}) as stored records (they share the same proportion — use `same_proportion(...)` inside `check` or `if` for proportional comparison)"
                            ),
                        ))
                    } else {
                        Ok((false, format!("({l}) does not equal ({r})")))
                    }
                } else {
                    Ok((false, format!("({l}) does not equal ({r})")))
                }
            }
            CondExpr::NotEqual(l_expr, r_expr) => {
                let l = self.eval_arith(l_expr)?;
                let r = self.eval_arith(r_expr)?;
                let eq = values_equal(line, "!=", &l, &r)?;
                if !eq {
                    Ok((true, format!("{l} != {r}")))
                } else {
                    Ok((
                        false,
                        format!("expected distinct values, but both equal ({l})"),
                    ))
                }
            }
            CondExpr::SameProportion(left_expr, right_expr) => {
                let left = self.eval_arith(left_expr)?;
                let right = self.eval_arith(right_expr)?;
                let (Value::Ratio(r1), Value::Ratio(r2)) = (&left, &right) else {
                    return Err(LangError::at(
                        line,
                        format!(
                            "same_proportion requires two ratios, but got {} ({left}) and {} ({right}).",
                            left.kind_name(),
                            right.kind_name(),
                        ),
                    ));
                };
                let holds = r1
                    .same_proportion(r2)
                    .map_err(|e| LangError::at(line, e.message))?;
                if holds {
                    if let (Some((_, _, d1, n1)), Some((_, _, d2, n2))) =
                        (r1.single_term(), r2.single_term())
                    {
                        let dc1 = d1.effective_count();
                        let dc2 = d2.effective_count();
                        let prod = n1.mul(&dc2);
                        Ok((true, format!("{n1} * {dc2} == {n2} * {dc1} (both {prod})")))
                    } else {
                        Ok((true, format!("({r1}) and ({r2}) match on every unit term")))
                    }
                } else {
                    Ok((
                        false,
                        format!("({r1}) and ({r2}) do not have the same proportion"),
                    ))
                }
            }
            CondExpr::Less(l_expr, r_expr) => {
                let l = self.eval_arith(l_expr)?;
                let r = self.eval_arith(r_expr)?;
                let ord = compare_values(line, &l, &r)?;
                Ok((ord == Ordering::Less, format!("{l} < {r}")))
            }
            CondExpr::LessEq(l_expr, r_expr) => {
                let l = self.eval_arith(l_expr)?;
                let r = self.eval_arith(r_expr)?;
                let ord = compare_values(line, &l, &r)?;
                Ok((ord != Ordering::Greater, format!("{l} <= {r}")))
            }
            CondExpr::Greater(l_expr, r_expr) => {
                let l = self.eval_arith(l_expr)?;
                let r = self.eval_arith(r_expr)?;
                let ord = compare_values(line, &l, &r)?;
                Ok((ord == Ordering::Greater, format!("{l} > {r}")))
            }
            CondExpr::GreaterEq(l_expr, r_expr) => {
                let l = self.eval_arith(l_expr)?;
                let r = self.eval_arith(r_expr)?;
                let ord = compare_values(line, &l, &r)?;
                Ok((ord != Ordering::Less, format!("{l} >= {r}")))
            }
        }
    }

    fn eval_arith_traced(&mut self, expr: &ArithExpr) -> LangResult<(Value, StmtNote)> {
        match expr {
            ArithExpr::Repeat {
                line,
                times,
                start,
                var,
                body,
            } => {
                self.tick_step(*line)?;
                let mut trace = Vec::new();
                let final_val =
                    self.eval_repeat(*line, times, start, var, body, Some(&mut trace))?;
                Ok((final_val, StmtNote::Lines(trace)))
            }
            ArithExpr::Combine { line, inner } => {
                self.tick_step(*line)?;
                match self.eval_arith(inner)? {
                    Value::Ratio(r) => {
                        let combined = r.combine();
                        let note = if combined == r {
                            format!("= {combined} (already combined)")
                        } else {
                            format!("= {combined} (combined to common denominator)")
                        };
                        Ok((Value::Ratio(combined), StmtNote::Inline(note)))
                    }
                    other => Err(LangError::at(
                        *line,
                        format!(
                            "`combine` expects a Ratio, but got {} ({other}). To combine a sum or compound expression, wrap it in parentheses: `combine (1/3 + 2/4)`.",
                            other.kind_name()
                        ),
                    )),
                }
            }
            ArithExpr::Simplify { line, inner } => {
                self.tick_step(*line)?;
                match self.eval_arith(inner)? {
                    Value::Ratio(r) => {
                        let sign_flipped = r.terms().keys().any(|(_, _, d)| d.is_negative());
                        let is_single = r.single_term().is_some();
                        let (reduced, dropped) = r.simplify();
                        let note = if is_single {
                            if dropped == Count::one() {
                                if sign_flipped {
                                    format!("= {reduced} (normalized sign)")
                                } else {
                                    format!("= {reduced} (already reduced)")
                                }
                            } else if sign_flipped {
                                format!("= {reduced} (dropped factor: {dropped}, normalized sign)")
                            } else {
                                format!("= {reduced} (dropped factor: {dropped})")
                            }
                        } else if reduced == r {
                            format!("= {reduced} (already reduced)")
                        } else {
                            format!("= {reduced} (combined and simplified)")
                        };
                        Ok((Value::Ratio(reduced), StmtNote::Inline(note)))
                    }
                    other => Err(LangError::at(
                        *line,
                        format!(
                            "`simplify` expects a Ratio, but got {} ({other}). To simplify a fraction or compound expression, wrap it in parentheses: `simplify (6/10)`.",
                            other.kind_name()
                        ),
                    )),
                }
            }
            ArithExpr::Cancel {
                line,
                factor,
                ratio,
            } => {
                self.tick_step(*line)?;
                let f_val = self.eval_arith(factor)?;
                let r_val = self.eval_arith(ratio)?;
                let (Value::Amount(amt), Value::Ratio(r)) = (&f_val, &r_val) else {
                    return Err(LangError::at(
                        *line,
                        format!(
                            "`cancel` expects a positive amount and a ratio, but got {} ({f_val}) and {} ({r_val}).",
                            f_val.kind_name(),
                            r_val.kind_name(),
                        ),
                    ));
                };
                let cancelled = r.cancel(amt).map_err(|e| LangError::at(*line, e.message))?;
                let note = format!("= {cancelled} (cancelled: {amt})");
                Ok((Value::Ratio(cancelled), StmtNote::Inline(note)))
            }
            ArithExpr::Add { line, left, right } | ArithExpr::Sub { line, left, right } => {
                self.tick_step(*line)?;
                let is_add = matches!(expr, ArithExpr::Add { .. });
                let op_sym = if is_add { "+" } else { "-" };
                let l_val = self.eval_arith(left)?;
                let r_val = self.eval_arith(right)?;
                let resolved_changed =
                    grained_was_converted(left, &l_val) || grained_was_converted(right, &r_val);
                let l_str = if resolved_changed {
                    format_traced_operand(&l_val)
                } else {
                    String::new()
                };
                let r_str = if resolved_changed {
                    format_traced_operand(&r_val)
                } else {
                    String::new()
                };
                let val = if is_add {
                    apply_add(*line, l_val, r_val)?
                } else {
                    apply_sub(*line, l_val, r_val)?
                };
                let mut note = if resolved_changed {
                    format!("= {l_str} {op_sym} {r_str} = {val}")
                } else {
                    format!("= {val}")
                };
                if let Value::Difference(d) = &val {
                    append_difference_note(&mut note, d);
                }
                Ok((val, StmtNote::Inline(note)))
            }
            ArithExpr::Div { .. } => {
                let val = self.eval_arith(expr)?;
                let note = if let Value::Ratio(r) = &val {
                    if r.single_term().is_some() {
                        let (_, factor) = r.simplify();
                        if factor > Count::one() {
                            format!("= {r} (unreduced, common factor: {factor})")
                        } else {
                            format!("= {r}")
                        }
                    } else {
                        format!("= {r}")
                    }
                } else {
                    format!("= {val}")
                };
                Ok((val, StmtNote::Inline(note)))
            }
            _ => {
                let val = self.eval_arith(expr)?;
                let mut note = format!("= {val}");
                if let Value::Difference(d) = &val {
                    append_difference_note(&mut note, d);
                }
                Ok((val, StmtNote::Inline(note)))
            }
        }
    }

    fn eval_repeat(
        &mut self,
        line: usize,
        times: &ArithExpr,
        start: &ArithExpr,
        var: &str,
        body: &ArithExpr,
        mut trace: Option<&mut Vec<String>>,
    ) -> LangResult<Value> {
        validate_binding_name(line, var, "loop variable name")?;
        let t_val = self.eval_arith(times)?;
        let Value::Amount(t_amt) = t_val else {
            return Err(LangError::at(
                line,
                format!("`repeat` count must be a whole number, but got ({t_val})."),
            ));
        };
        let Some(count) = as_bare_count(&t_amt) else {
            return Err(LangError::at(
                line,
                format!("`repeat` count must be a bare whole number, not ({t_amt})."),
            ));
        };
        if count > Count::from(MAX_REPEAT_STEPS) {
            return Err(LangError::at(
                line,
                format!(
                    "`repeat` count ({count}) exceeds the safety limit of {MAX_REPEAT_STEPS} steps."
                ),
            ));
        }
        let initial = self.eval_arith(start)?;
        if let Some(buf) = trace.as_deref_mut() {
            buf.push(format!("step 0: {initial}"));
        }
        self.push_loop_frame();
        let mut step_err: Option<LangError> = None;
        let mut step_idx = 0u64;
        let max_shown = 12u64;

        let final_val = repeat(&count, initial, |cur| {
            if step_err.is_some() {
                return cur;
            }
            self.set_local(var, cur.clone());
            match self.eval_arith(body) {
                Ok(next) => {
                    step_idx = step_idx.saturating_add(1);
                    if let Some(buf) = trace.as_deref_mut() {
                        if step_idx <= max_shown {
                            buf.push(format!("step {step_idx}: {next}"));
                        }
                    }
                    next
                }
                Err(e) => {
                    step_err = Some(e);
                    cur
                }
            }
        });

        self.locals.pop();
        if let Some(e) = step_err {
            return Err(e);
        }
        if let Some(buf) = trace {
            if step_idx > max_shown {
                let omitted = step_idx.saturating_sub(max_shown).saturating_sub(1);
                if omitted > 0 {
                    buf.push(format!("... ({omitted} step(s) omitted)"));
                }
                buf.push(format!("step {step_idx}: {final_val}"));
            }
        }
        Ok(final_val)
    }

    fn eval_arith(&mut self, expr: &ArithExpr) -> LangResult<Value> {
        let step_line = match expr {
            ArithExpr::Int { line, .. }
            | ArithExpr::Grained { line, .. }
            | ArithExpr::Var { line, .. }
            | ArithExpr::Pos { line, .. }
            | ArithExpr::Neg { line, .. }
            | ArithExpr::Add { line, .. }
            | ArithExpr::Sub { line, .. }
            | ArithExpr::Mul { line, .. }
            | ArithExpr::Div { line, .. }
            | ArithExpr::Pow { line, .. }
            | ArithExpr::Measure { line, .. }
            | ArithExpr::Combine { line, .. }
            | ArithExpr::Simplify { line, .. }
            | ArithExpr::Direction { line, .. }
            | ArithExpr::Apply { line, .. }
            | ArithExpr::Cancel { line, .. }
            | ArithExpr::Repeat { line, .. }
            | ArithExpr::If { line, .. }
            | ArithExpr::Call { line, .. }
            | ArithExpr::List { line, .. }
            | ArithExpr::Index { line, .. }
            | ArithExpr::Range { line, .. }
            | ArithExpr::PropOf { line, .. }
            | ArithExpr::Map { line, .. }
            | ArithExpr::Zip { line, .. } => *line,
        };
        self.tick_step(step_line)?;
        match expr {
            ArithExpr::Int { line, digits } => eval_int(*line, digits),
            ArithExpr::Grained {
                line,
                digits,
                factors,
            } => self.eval_grained(*line, digits, factors),
            ArithExpr::Var { line, name } => self.eval_var(*line, name),
            ArithExpr::Pos { inner, .. }
            | ArithExpr::Neg { inner, .. }
            | ArithExpr::Combine { inner, .. }
            | ArithExpr::Simplify { inner, .. }
            | ArithExpr::Direction { inner, .. }
            | ArithExpr::PropOf { inner, .. } => {
                let v = self.eval_arith(inner)?;
                apply_unary(expr, v)
            }
            ArithExpr::Add { left, right, .. }
            | ArithExpr::Sub { left, right, .. }
            | ArithExpr::Mul { left, right, .. }
            | ArithExpr::Div { left, right, .. }
            | ArithExpr::Pow {
                base: left,
                exp: right,
                ..
            }
            | ArithExpr::Apply {
                change: left,
                target: right,
                ..
            }
            | ArithExpr::Cancel {
                factor: left,
                ratio: right,
                ..
            } => {
                let l = self.eval_arith(left)?;
                let r = self.eval_arith(right)?;
                apply_binary(expr, l, r)
            }
            ArithExpr::Measure { line, total, step } => self.eval_measure(*line, total, step),
            ArithExpr::Repeat {
                line,
                times,
                start,
                var,
                body,
            } => self.eval_repeat(*line, times, start, var, body, None),
            ArithExpr::If {
                line,
                cond,
                then_branch,
                else_branch,
            } => self.eval_if(*line, cond, then_branch, else_branch),
            ArithExpr::Call { line, name, args } => self.eval_call(*line, name, args),
            ArithExpr::List { line, items } => self.eval_list(*line, items),
            ArithExpr::Index {
                line,
                target,
                index,
            } => self.eval_index(*line, target, index),
            ArithExpr::Range { line, start, end } => self.eval_range(*line, start, end),
            ArithExpr::Map {
                line,
                list,
                var,
                body,
            } => self.eval_map(*line, list, var, body),
            ArithExpr::Zip {
                line,
                left,
                right,
                left_var,
                right_var,
                body,
            } => self.eval_zip(*line, left, right, left_var, right_var, body),
        }
    }

    fn check_extension_grain_collision(
        &self,
        line: usize,
        digits: &str,
        factors: &[(String, u32)],
    ) -> LangResult<()> {
        for (name, _) in factors {
            if let Some(law) = self.extensions.get(name) {
                let raw = format!("{digits}{}", format_unit_factors(factors));
                let is_plain_single = factors.len() == 1 && matches!(factors.first(), Some((_, 1)));
                let guidance = if is_plain_single {
                    format!("Write `({digits} * {name})` instead of `{raw}`.")
                } else if factors.len() == 1 {
                    let exp = factors.first().map_or(2, |(_, e)| *e);
                    format!(
                        "Write explicit multiplication such as `{digits} * {name}^{exp}` or `({digits} * {name})^{exp}` instead of `{raw}`."
                    )
                } else {
                    format!(
                        "Keep physical grains separate from \"{name}\" and write explicit multiplication instead of `{raw}`."
                    )
                };
                return Err(LangError::at(
                    line,
                    format!(
                        "\"{name}\" is an algebraic extension ({name}^2 = {law}), not a physical grain. {guidance}"
                    ),
                ));
            }
        }
        Ok(())
    }

    fn eval_grained(
        &self,
        line: usize,
        digits: &str,
        factors: &[(String, u32)],
    ) -> LangResult<Value> {
        self.check_extension_grain_collision(line, digits, factors)?;
        let count = Count::parse(digits).map_err(|e| LangError::at(line, e.message))?;
        let unit = build_grained_unit(line, factors)?;
        if let Some(table) = &self.grain_table {
            let (base_unit, scale) = table
                .resolve_unit(&unit)
                .map_err(|e| LangError::at(line, e.message))?;
            Ok(Value::Amount(Amount::of(count.mul(&scale), base_unit)))
        } else {
            Ok(Value::Amount(Amount::of(count, unit)))
        }
    }

    fn undefined_var_hint(&self, name: &str) -> String {
        if let Some(table) = &self.grain_table {
            if let Ok(u) = Unit::of(name) {
                if table.resolve_unit(&u).is_ok() {
                    return format!(
                        " \"{name}\" is a declared grain — write `1{name}` instead of `{name}`."
                    );
                }
            }
            String::new()
        } else if Unit::of(name).is_ok() {
            format!(
                " Standalone names are variables — if you meant the grain \"{name}\", write `1{name}`."
            )
        } else {
            String::new()
        }
    }

    fn eval_var(&self, line: usize, name: &str) -> LangResult<Value> {
        self.lookup_var(name).cloned().ok_or_else(|| {
            let hint = self.undefined_var_hint(name);
            LangError::at(line, format!("Variable \"{name}\" is not defined.{hint}"))
        })
    }

    fn eval_if(
        &mut self,
        line: usize,
        cond: &CondExpr,
        then_branch: &ArithExpr,
        else_branch: &ArithExpr,
    ) -> LangResult<Value> {
        let (holds, _) = self.eval_cond_detailed(line, cond)?;
        if holds {
            self.eval_arith(then_branch)
        } else {
            self.eval_arith(else_branch)
        }
    }

    fn eval_list(&mut self, line: usize, items: &[ArithExpr]) -> LangResult<Value> {
        let mut evaluated = Vec::with_capacity(items.len());
        for item in items {
            evaluated.push(self.eval_arith(item)?);
        }
        make_list(line, evaluated)
    }

    fn eval_measure(
        &mut self,
        line: usize,
        total: &ArithExpr,
        step: &ArithExpr,
    ) -> LangResult<Value> {
        let t = self.eval_arith(total)?;
        let s = self.eval_arith(step)?;
        let Value::Amount(step_amt) = s else {
            return Err(LangError::at(
                line,
                format!("Measuring step must be a positive amount, but got ({s})."),
            ));
        };
        let m = match t {
            Value::Amount(a) => measure(a, &step_amt),
            Value::Difference(d) => measure(d, &step_amt),
            other => {
                return Err(LangError::at(
                    line,
                    format!("Cannot measure ({other}); expected an amount or difference."),
                ));
            }
        }
        .map_err(|e| LangError::at(line, e.message))?;
        Ok(Value::Measurement(m))
    }

    fn eval_index(
        &mut self,
        line: usize,
        target: &ArithExpr,
        index: &ArithExpr,
    ) -> LangResult<Value> {
        let list_val = self.eval_arith(target)?;
        let idx_val = self.eval_arith(index)?;
        let Value::List(items) = list_val else {
            return Err(LangError::at(
                line,
                format!("Cannot index into ({list_val}); expected a list `[ ... ]`."),
            ));
        };
        let Value::Amount(idx_amt) = idx_val else {
            return Err(LangError::at(
                line,
                format!(
                    "List offset must be a non-negative bare whole number, but got ({idx_val})."
                ),
            ));
        };
        let Some(idx_count) = as_bare_count(&idx_amt) else {
            return Err(LangError::at(
                line,
                format!("List offset must be a bare whole number, not ({idx_amt})."),
            ));
        };
        let Some(idx_usize) = idx_count.to_usize() else {
            return Err(LangError::at(
                line,
                format!(
                    "List offset ({idx_count}) is out of range for list of length {}.",
                    items.len()
                ),
            ));
        };
        items.get(idx_usize).cloned().ok_or_else(|| {
            if items.is_empty() {
                LangError::at(
                    line,
                    format!("Offset {idx_usize} is out of bounds for an empty list []."),
                )
            } else {
                LangError::at(
                    line,
                    format!(
                        "Offset {idx_usize} is out of bounds for list of length {} (valid offsets: 0..{}).",
                        items.len(),
                        items.len().saturating_sub(1),
                    ),
                )
            }
        })
    }

    fn eval_range(&mut self, line: usize, start: &ArithExpr, end: &ArithExpr) -> LangResult<Value> {
        let s_val = self.eval_arith(start)?;
        let e_val = self.eval_arith(end)?;
        let (Value::Amount(s_amt), Value::Amount(e_amt)) = (&s_val, &e_val) else {
            return Err(LangError::at(
                line,
                format!(
                    "Range `a to b` expects bare whole numbers, but got ({s_val}) and ({e_val})."
                ),
            ));
        };
        let (Some(s_c), Some(e_c)) = (as_bare_count(s_amt), as_bare_count(e_amt)) else {
            return Err(LangError::at(
                line,
                format!(
                    "Range `a to b` expects bare whole numbers without units, not ({s_amt}) and ({e_amt})."
                ),
            ));
        };
        if s_c > e_c {
            return Ok(Value::List(Rc::new(Vec::new())));
        }
        let span = e_c
            .checked_sub(&s_c)
            .unwrap_or_else(Count::zero)
            .add(&Count::one());
        if span > Count::from(MAX_LIST_LEN) {
            return Err(LangError::at(
                line,
                format!("Range length ({span}) exceeds the safety limit of {MAX_LIST_LEN} items."),
            ));
        }
        let mut out = Vec::new();
        let mut cur = s_c;
        let one = Count::one();
        while cur <= e_c {
            out.push(Value::Amount(Amount::bare(cur.clone())));
            cur = cur.add(&one);
        }
        Ok(Value::List(Rc::new(out)))
    }

    fn eval_map(
        &mut self,
        line: usize,
        list: &ArithExpr,
        var: &str,
        body: &ArithExpr,
    ) -> LangResult<Value> {
        validate_binding_name(line, var, "element variable name")?;
        let list_val = self.eval_arith(list)?;
        let Value::List(items) = list_val else {
            return Err(LangError::at(
                line,
                format!("`map` expects a list `[ ... ]`, but got ({list_val})."),
            ));
        };
        self.push_loop_frame();
        let mut out = Vec::with_capacity(items.len());
        let mut err_opt: Option<LangError> = None;
        for item in items.iter() {
            self.set_local(var, item.clone());
            match self.eval_arith(body) {
                Ok(v) => out.push(v),
                Err(e) => {
                    err_opt = Some(e);
                    break;
                }
            }
        }
        self.locals.pop();
        if let Some(e) = err_opt {
            return Err(e);
        }
        make_list(line, out)
    }

    fn eval_zip(
        &mut self,
        line: usize,
        left: &ArithExpr,
        right: &ArithExpr,
        left_var: &str,
        right_var: &str,
        body: &ArithExpr,
    ) -> LangResult<Value> {
        validate_binding_name(line, left_var, "first zip variable")?;
        validate_binding_name(line, right_var, "second zip variable")?;
        if left_var == right_var {
            return Err(LangError::at(
                line,
                format!("`zip` cannot use the same variable name \"{left_var}\" for both lists."),
            ));
        }
        let l_val = self.eval_arith(left)?;
        let r_val = self.eval_arith(right)?;
        let (Value::List(l_items), Value::List(r_items)) = (l_val, r_val) else {
            return Err(LangError::at(line, "`zip` expects two lists `[ ... ]`."));
        };
        if l_items.len() != r_items.len() {
            return Err(LangError::at(
                line,
                format!(
                    "Cannot `zip` lists of different lengths ({} and {}).",
                    l_items.len(),
                    r_items.len(),
                ),
            ));
        }
        self.push_loop_frame();
        let mut out = Vec::with_capacity(l_items.len());
        let mut err_opt: Option<LangError> = None;
        for (li, ri) in l_items.iter().zip(r_items.iter()) {
            self.set_local(left_var, li.clone());
            self.set_local(right_var, ri.clone());
            match self.eval_arith(body) {
                Ok(v) => out.push(v),
                Err(e) => {
                    err_opt = Some(e);
                    break;
                }
            }
        }
        self.locals.pop();
        if let Some(e) = err_opt {
            return Err(e);
        }
        make_list(line, out)
    }

    fn eval_call(&mut self, line: usize, name: &str, args: &[ArithExpr]) -> LangResult<Value> {
        if name == "same_proportion" {
            return Err(LangError::at(
                line,
                "`same_proportion(...)` is a condition, not an arithmetic value. Write `check same_proportion(a, b)` to verify it, or `if same_proportion(a, b) then ... else ...` to branch on it.",
            ));
        }
        if self.call_stack.len() >= MAX_CALL_DEPTH {
            return Err(LangError::at(
                line,
                format!(
                    "Function call depth exceeds the safety limit of {MAX_CALL_DEPTH} nested calls."
                ),
            ));
        }
        let Some(def) = self.functions.get(name).cloned() else {
            return Err(LangError::at(
                line,
                format!("Function \"{name}\" is not defined."),
            ));
        };
        if self.call_stack.iter().any(|active| active == name) {
            return Err(LangError::at(
                line,
                format!(
                    "Functions in Pythagoras cannot call themselves (\"{name}\"); use `repeat N times` for finite iteration."
                ),
            ));
        }
        if args.len() != def.params.len() {
            return Err(LangError::at(
                line,
                format!(
                    "Function \"{name}\" expects {} argument(s), but got {}.",
                    def.params.len(),
                    args.len(),
                ),
            ));
        }
        let mut arg_vals = Vec::with_capacity(args.len());
        for a in args {
            arg_vals.push(self.eval_arith(a)?);
        }

        let mut frame = BTreeMap::new();
        for (param, val) in def.params.iter().zip(arg_vals) {
            frame.insert(param.clone(), val);
        }
        self.locals.push(frame);
        self.call_stack.push(name.to_string());

        let mut result: LangResult<Value> = Ok(Value::Amount(Amount::zero()));
        let mut failed = false;
        for (_, lname, lexpr) in &def.locals {
            match self.eval_arith(lexpr) {
                Ok(v) => {
                    self.set_local(lname, v);
                }
                Err(e) => {
                    result = Err(e);
                    failed = true;
                    break;
                }
            }
        }
        if !failed {
            result = self.eval_arith(&def.body);
        }
        self.call_stack.pop();
        self.locals.pop();
        result
    }
}

fn grained_was_converted(expr: &ArithExpr, evaluated: &Value) -> bool {
    if let ArithExpr::Grained {
        digits, factors, ..
    } = expr
    {
        let raw = format!("{digits}{}", format_unit_factors(factors));
        evaluated.to_string() != raw
    } else {
        false
    }
}

pub(crate) fn tick_eval_step(line: usize, eval_steps: &mut usize) -> LangResult<()> {
    *eval_steps = eval_steps.saturating_add(1);
    if *eval_steps > MAX_EVAL_STEPS {
        return Err(LangError::at(
            line,
            format!("Calculation stopped after {MAX_EVAL_STEPS} steps to avoid running forever."),
        ));
    }
    Ok(())
}

fn parse_square_law(line: usize, raw: &str) -> LangResult<Ratio> {
    if let Some((num_s, den_s)) = raw.split_once('/') {
        let num = SignedCount::parse(num_s.trim()).map_err(|e| LangError::at(line, e.message))?;
        let den = SignedCount::parse(den_s.trim()).map_err(|e| LangError::at(line, e.message))?;
        Ratio::new(num, den).map_err(|e| LangError::at(line, e.message))
    } else {
        let num = SignedCount::parse(raw.trim()).map_err(|e| LangError::at(line, e.message))?;
        Ok(Ratio::from(num))
    }
}

fn collect_cond_grains(cond: &CondExpr, out: &mut BTreeSet<String>) {
    match cond {
        CondExpr::Equal(a, b)
        | CondExpr::NotEqual(a, b)
        | CondExpr::Less(a, b)
        | CondExpr::LessEq(a, b)
        | CondExpr::Greater(a, b)
        | CondExpr::GreaterEq(a, b)
        | CondExpr::SameProportion(a, b) => {
            collect_expr_grains(a, out);
            collect_expr_grains(b, out);
        }
    }
}

fn collect_expr_grains(root: &ArithExpr, out: &mut BTreeSet<String>) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node {
            ArithExpr::Int { .. } | ArithExpr::Var { .. } => {}
            ArithExpr::Grained { factors, .. } => {
                for (name, _) in factors {
                    out.insert(name.clone());
                }
            }
            ArithExpr::Pos { inner, .. }
            | ArithExpr::Neg { inner, .. }
            | ArithExpr::Combine { inner, .. }
            | ArithExpr::Simplify { inner, .. }
            | ArithExpr::Direction { inner, .. }
            | ArithExpr::PropOf { inner, .. } => stack.push(inner),
            ArithExpr::Add { left, right, .. }
            | ArithExpr::Sub { left, right, .. }
            | ArithExpr::Mul { left, right, .. }
            | ArithExpr::Div { left, right, .. }
            | ArithExpr::Pow {
                base: left,
                exp: right,
                ..
            }
            | ArithExpr::Measure {
                total: left,
                step: right,
                ..
            }
            | ArithExpr::Apply {
                change: left,
                target: right,
                ..
            }
            | ArithExpr::Cancel {
                factor: left,
                ratio: right,
                ..
            }
            | ArithExpr::Index {
                target: left,
                index: right,
                ..
            }
            | ArithExpr::Range {
                start: left,
                end: right,
                ..
            } => {
                stack.push(left);
                stack.push(right);
            }
            ArithExpr::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                collect_cond_grains(cond, out);
                stack.push(then_branch);
                stack.push(else_branch);
            }
            ArithExpr::Repeat {
                times, start, body, ..
            } => {
                stack.push(times);
                stack.push(start);
                stack.push(body);
            }
            ArithExpr::Map { list, body, .. } => {
                stack.push(list);
                stack.push(body);
            }
            ArithExpr::Zip {
                left, right, body, ..
            } => {
                stack.push(left);
                stack.push(right);
                stack.push(body);
            }
            ArithExpr::Call { args, .. } => {
                for a in args {
                    stack.push(a);
                }
            }
            ArithExpr::List { items, .. } => {
                for item in items {
                    stack.push(item);
                }
            }
        }
    }
}
