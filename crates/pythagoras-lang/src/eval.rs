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
    Ratio, SignedCount, Unit, MAX_RATIO_TERMS,
};
use pythagoras_core::{
    verify_proof, verify_proof_with_external, Claim, Expression, Fact, Notation, ProofScript,
    Space, Step, VerifiedProof, VerifiedStep,
};

use crate::ast::{
    format_unit_factors, ArithExpr, CondExpr, GrainDecl, NumberedStep, Program, ProofClaim,
    ProofDecl, ProofReason, SpaceClaim, SpaceDecl, SpaceExpr, SpaceItem, StepRef, Stmt,
};
use crate::builtin_spaces::{
    grained_arithmetic_space, is_reserved_builtin_space_name, recorded_zero_arithmetic_space,
    resolve_builtin_space_alias,
};
use crate::error::{LangError, LangResult};
use crate::lexer::{lex, TokenKind};
use crate::parser::{
    parse, parse_repl_input, validate_binding_name, validate_infix_word_name, ReplInput,
};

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
const MAX_VALUE_DEPTH: usize = 64;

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
    fn kind_name(&self) -> &'static str {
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

/// Arithmetic equality mode for spaces bridged to Layer 1 (`pythagoras-arith`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArithMode {
    /// `"Grained Arithmetic"` (`"GRA"`): value equality (ignoring recorded zero-valued grains).
    Grained,
    /// `"Recorded Zero Arithmetic"` (`"RZA"`): recorded-zero equality (preserving every recorded zero grain).
    RecordedZero,
}

impl ArithMode {
    /// Short plain-English label for this arithmetic mode (`"GRA"` or `"RZA"`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Grained => "GRA",
            Self::RecordedZero => "RZA",
        }
    }
}

/// One sealed Layer 1 calculation witness attached to a [`CheckedProof`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArithmeticWitness {
    id: usize,
    mode: ArithMode,
    left_value: Amount,
    right_value: Amount,
}

impl ArithmeticWitness {
    /// Unique proof-local external premise ID matching [`pythagoras_core::VerifiedStep::external_premise_id`].
    pub fn id(&self) -> usize {
        self.id
    }

    /// Arithmetic mode (`GRA` or `RZA`) under which this witness was checked.
    pub fn mode(&self) -> ArithMode {
        self.mode
    }

    /// Exact Layer 1 evaluated left-hand side (with full recorded domain).
    pub fn left_value(&self) -> &Amount {
        &self.left_value
    }

    /// Exact Layer 1 evaluated right-hand side (with full recorded domain).
    pub fn right_value(&self) -> &Amount {
        &self.right_value
    }

    /// Plain-English summary of this calculation for `ptg expand` comments and diagnostics.
    pub fn summary(&self) -> String {
        let mode = self.mode.label();
        if self.left_value == self.right_value {
            format!("both = {} ({mode})", self.left_value)
        } else if self.left_value.same_value(&self.right_value) {
            match self.mode {
                ArithMode::Grained => format!(
                    "same value: {} and {} ({mode})",
                    self.left_value, self.right_value
                ),
                ArithMode::RecordedZero => format!(
                    "different recorded zeros: {} vs {} ({mode})",
                    self.left_value, self.right_value
                ),
            }
        } else {
            format!("{} != {} ({mode})", self.left_value, self.right_value)
        }
    }
}

/// One verified Layer 0 proof paired with the exact 1-based step number(s)
/// cited in the `.ptg` `Conclusion:` clause, its arithmetic interpretation
/// (if checked inside `"GRA"`, `"RZA"`, or a descendant), and any sealed Layer 1
/// arithmetic witnesses.
#[derive(Debug, Clone)]
pub struct CheckedProof {
    proof: VerifiedProof,
    cited_steps: Vec<usize>,
    arithmetic_witnesses: Vec<ArithmeticWitness>,
    arith_mode: Option<ArithMode>,
    grain_table: Option<GrainTable>,
}

impl CheckedProof {
    /// Returns the underlying sealed Layer 0 proof record.
    pub fn proof(&self) -> &VerifiedProof {
        &self.proof
    }

    /// Returns the exact 1-based step numbers cited in `Conclusion:`.
    pub fn cited_steps(&self) -> &[usize] {
        &self.cited_steps
    }

    /// Returns the exact verified fact(s) cited in the `.ptg` `Conclusion:` clause.
    pub fn cited_facts(&self) -> Vec<&Fact> {
        self.cited_steps
            .iter()
            .filter_map(|&n| self.proof.fact(n))
            .collect()
    }

    /// Returns all sealed Layer 1 arithmetic witnesses used in this proof.
    pub fn arithmetic_witnesses(&self) -> &[ArithmeticWitness] {
        &self.arithmetic_witnesses
    }

    /// Look up one sealed Layer 1 arithmetic witness by its external premise ID.
    pub fn arithmetic_witness(&self, id: usize) -> Option<&ArithmeticWitness> {
        self.arithmetic_witnesses.iter().find(|w| w.id == id)
    }

    /// Returns the arithmetic mode (`GRA` or `RZA`) of the space in which this proof
    /// was checked, or `None` for pure symbolic spaces.
    pub fn arith_mode(&self) -> Option<ArithMode> {
        self.arith_mode
    }

    /// Returns a snapshot of the frozen [`GrainTable`] active when this proof was checked
    /// (always `None` for pure symbolic spaces or arithmetic spaces with no explicit `grains` block).
    pub fn grain_table(&self) -> Option<&GrainTable> {
        self.grain_table.as_ref()
    }

    /// Returns `true` if this proof contains any top-level or assumption-independent contradiction.
    pub fn has_contradiction(&self) -> bool {
        self.proof.has_contradiction()
    }

    /// Returns plain-English alerts describing every contradiction detected in this
    /// proof together with the exact step number(s) where each conflict occurs.
    pub fn contradiction_warnings(&self) -> Vec<String> {
        self.proof.contradiction_warnings()
    }

    /// Render the verified proof in plain English, enriching steps backed by a
    /// matching sealed [`ArithmeticWitness`] with their verified arithmetic summary.
    pub fn render(&self) -> String {
        if self.arithmetic_witnesses.is_empty() {
            return self.proof.render();
        }
        let space = self.proof.space();
        let mut lines = Vec::with_capacity(self.proof.steps().len().saturating_add(4));
        lines.push(format!(
            "proof \"{}\" in space \"{}\":",
            self.proof.title(),
            space.name(),
        ));
        for warning in self.contradiction_warnings() {
            lines.push(format!("  WARNING: {warning}"));
        }
        render_checked_steps(self, space, self.proof.steps(), 2, &mut lines);
        lines.join("\n")
    }
}

fn render_checked_steps(
    checked: &CheckedProof,
    space: &Space,
    steps: &[VerifiedStep],
    indent: usize,
    out: &mut Vec<String>,
) {
    let pad = " ".repeat(indent);
    for step in steps {
        let label = if step.step_number() == 0 {
            "assumption".to_string()
        } else {
            format!("step {}", step.step_number())
        };
        let reason = match step
            .external_premise_id()
            .and_then(|id| checked.arithmetic_witness(id))
        {
            Some(witness) => format!(
                "by arithmetic ({}): {}",
                witness.mode().label(),
                witness.summary()
            ),
            None => step.reason().to_string(),
        };
        out.push(format!(
            "{pad}{label}: {}  [{reason}]",
            step.fact().format_in(space),
        ));
        if !step.sub_steps().is_empty() {
            render_checked_steps(
                checked,
                space,
                step.sub_steps(),
                indent.saturating_add(4),
                out,
            );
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

struct Env {
    interactive: bool,
    collect_notes: bool,
    grain_table: Option<GrainTable>,
    has_run_arith: bool,
    used_grains: BTreeSet<String>,
    globals: BTreeMap<String, Value>,
    extensions: BTreeMap<String, String>,
    locals: Vec<BTreeMap<String, Value>>,
    functions: BTreeMap<String, FnDef>,
    call_stack: Vec<String>,
    eval_steps: usize,
    spaces: BTreeMap<String, Space>,
    space_modes: BTreeMap<String, Option<ArithMode>>,
    outputs: Vec<String>,
    proofs: Vec<CheckedProof>,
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

    // -------------------------------------------------------------------------
    // Layer 0 Space & Proof execution
    // -------------------------------------------------------------------------

    fn exec_space(&mut self, decl: &SpaceDecl) -> LangResult<()> {
        if is_reserved_builtin_space_name(&decl.name) {
            return Err(LangError::at(
                decl.line,
                format!(
                    "Cannot declare space \"{}\": that name is reserved for a built-in arithmetic space.",
                    decl.name
                ),
            ));
        }
        if self.spaces.contains_key(&decl.name) {
            return Err(LangError::at(
                decl.line,
                format!("Space \"{}\" is already declared.", decl.name),
            ));
        }
        let (mut space, arith_mode) = match &decl.extends {
            Some(parent_raw) => {
                let parent_name = resolve_builtin_space_alias(parent_raw);
                let Some(parent) = self.spaces.get(parent_name) else {
                    return Err(LangError::at(
                        decl.line,
                        format!("Cannot extend space \"{parent_raw}\" because it is not declared."),
                    ));
                };
                let mode = self.space_modes.get(parent_name).copied().flatten();
                (parent.extend(&decl.name), mode)
            }
            None => (Space::new(&decl.name), None),
        };

        let mut new_grains = BTreeSet::new();
        for item in &decl.items {
            match item {
                SpaceItem::Kinds { line, names } => {
                    for k in names {
                        validate_binding_name(*line, k, "kind name")?;
                        space
                            .add_kind(k)
                            .map_err(|e| LangError::at(*line, e.message))?;
                    }
                }
                SpaceItem::Symbols { line, names, kind } => {
                    for sym in names {
                        if !is_amount_literal_token(sym) {
                            validate_binding_name(*line, sym, "symbol name")?;
                        }
                        if arith_mode.is_some() && is_amount_literal_token(sym) {
                            if kind != "Amount" {
                                return Err(LangError::at(
                                    *line,
                                    format!(
                                        "Concrete literal \"{sym}\" in an arithmetic space must have kind \"Amount\", not \"{kind}\"."
                                    ),
                                ));
                            }
                            parse_amount_literal(
                                *line,
                                sym,
                                self.grain_table.as_ref(),
                                &self.extensions,
                                &mut new_grains,
                            )?;
                            if space.has_symbol(sym) {
                                continue;
                            }
                        }
                        space
                            .add_symbol(sym, kind)
                            .map_err(|e| LangError::at(*line, e.message))?;
                    }
                }
                SpaceItem::Op {
                    line,
                    notation,
                    name,
                    inputs,
                    output,
                } => {
                    match notation {
                        Notation::Call => {
                            validate_binding_name(*line, name, "call operation name")?;
                        }
                        Notation::Prefix => {
                            if name != "-"
                                && !name.chars().all(|c| !c.is_ascii_alphanumeric() && c != '_')
                            {
                                validate_binding_name(*line, name, "prefix operation name")?;
                            }
                        }
                        Notation::Infix => {
                            if name
                                .chars()
                                .next()
                                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                            {
                                validate_infix_word_name(*line, name)?;
                            }
                        }
                    }
                    space
                        .add_op(name, inputs.clone(), output, *notation)
                        .map_err(|e| LangError::at(*line, e.message))?;
                }
                SpaceItem::Rule {
                    line,
                    name,
                    vars,
                    conditions,
                    conclusion,
                } => {
                    validate_binding_name(*line, name, "rule name")?;
                    if is_reserved_proof_reason_name(name) {
                        return Err(LangError::at(
                            *line,
                            format!(
                                "Cannot name a rule \"{name}\" because \"{name}\" is a built-in proof step."
                            ),
                        ));
                    }
                    for vname in vars.keys() {
                        validate_binding_name(*line, vname, "variable name")?;
                    }
                    if arith_mode.is_some() {
                        for cond in conditions {
                            register_space_claim_literals(
                                *line,
                                cond,
                                vars,
                                &mut space,
                                self.grain_table.as_ref(),
                                &self.extensions,
                                &mut new_grains,
                            )?;
                        }
                        register_space_claim_literals(
                            *line,
                            conclusion,
                            vars,
                            &mut space,
                            self.grain_table.as_ref(),
                            &self.extensions,
                            &mut new_grains,
                        )?;
                    }
                    let core_conds: Vec<Claim> =
                        conditions.iter().map(|c| lower_claim(c, vars)).collect();
                    let core_concl = lower_claim(conclusion, vars);
                    if core_conds.is_empty() {
                        match core_concl {
                            Claim::Equal { left, right } => space
                                .add_rule(name, vars.clone(), left, right)
                                .map_err(|e| LangError::at(*line, e.message))?,
                            Claim::Distinct { left, right } => space
                                .add_distinct(name, vars.clone(), left, right)
                                .map_err(|e| LangError::at(*line, e.message))?,
                        }
                    } else {
                        space
                            .add_if_then(name, vars.clone(), core_conds, core_concl)
                            .map_err(|e| LangError::at(*line, e.message))?;
                    }
                }
            }
        }

        if arith_mode.is_some() {
            self.has_run_arith = true;
            self.used_grains.extend(new_grains);
        }
        self.space_modes.insert(decl.name.clone(), arith_mode);
        self.spaces.insert(decl.name.clone(), space);
        Ok(())
    }

    fn exec_proof(&mut self, decl: &ProofDecl) -> LangResult<()> {
        if decl.goals.is_empty() {
            return Err(LangError::at(
                decl.line,
                "A proof must state at least one goal after `prove`.",
            ));
        }
        if decl.conclusions.is_empty() {
            return Err(LangError::at(
                decl.line,
                "A proof must end with a `Conclusion:` clause citing which line proved each goal.",
            ));
        }
        validate_step_numbers(&decl.steps)?;
        let space_key = resolve_builtin_space_alias(&decl.space_name);
        let Some(base_space) = self.spaces.get(space_key) else {
            return Err(LangError::at(
                decl.line,
                format!("Proof references undeclared space \"{}\".", decl.space_name),
            ));
        };
        let arith_mode = self.space_modes.get(space_key).copied().flatten();
        let mut working_space = base_space.clone();
        let mut new_grains = BTreeSet::new();

        if arith_mode.is_some() {
            for goal in &decl.goals {
                register_proof_claim_literals(
                    decl.line,
                    goal,
                    &decl.vars,
                    &mut working_space,
                    self.grain_table.as_ref(),
                    &self.extensions,
                    &mut new_grains,
                )?;
            }
            register_steps_literals(
                &decl.steps,
                &decl.vars,
                &mut working_space,
                self.grain_table.as_ref(),
                &self.extensions,
                &mut new_grains,
            )?;
            for item in &decl.conclusions {
                if let Some(claim) = &item.claim {
                    register_proof_claim_literals(
                        item.line,
                        claim,
                        &decl.vars,
                        &mut working_space,
                        self.grain_table.as_ref(),
                        &self.extensions,
                        &mut new_grains,
                    )?;
                }
            }
        }

        let title = decl
            .goals
            .iter()
            .map(|g| format!("({})", format_proof_claim(g, &working_space, &decl.vars)))
            .collect::<Vec<_>>()
            .join(" and ");
        let mut script = ProofScript::new(title);
        for (vname, vkind) in &decl.vars {
            validate_binding_name(decl.line, vname, "variable name")?;
            script
                .add_var(vname, vkind)
                .map_err(|e| LangError::at(decl.line, e.message))?;
        }

        let mut witness_ctx = ProofWitnessCtx {
            arith_mode,
            grain_table: self.grain_table.as_ref(),
            extensions: &self.extensions,
            eval_steps: &mut self.eval_steps,
            next_id: 1,
            witnesses: Vec::new(),
        };
        for numbered in &decl.steps {
            script.push(lower_step(numbered, &decl.vars, false, &mut witness_ctx)?);
        }
        let verify_res = if witness_ctx.witnesses.is_empty() {
            verify_proof(&working_space, &script)
        } else {
            verify_proof_with_external(&working_space, &script)
        };
        let verified = verify_res.map_err(|e| {
            let line = e
                .step
                .and_then(|s| decl.steps.get(s.saturating_sub(1)))
                .map_or(decl.line, |ns| ns.line);
            LangError::at(line, e.to_string())
        })?;
        verify_written_claims(&working_space, &decl.vars, &decl.steps, verified.steps())?;
        let mut cited_facts: Vec<&Fact> = Vec::with_capacity(decl.conclusions.len());
        for item in &decl.conclusions {
            let Some(step) = verified.step(item.from_step) else {
                return Err(LangError::at(
                    item.line,
                    format!(
                        "`Conclusion:` cites line {}, but this proof only has {} line(s).",
                        item.from_step,
                        verified.steps().len(),
                    ),
                ));
            };
            if let Some(claim) = &item.claim {
                if !claim_matches_fact(claim, step.fact(), &decl.vars) {
                    return Err(LangError::at(
                        item.line,
                        format!(
                            "`Conclusion:` claims ({}) from line {}, but line {} proved ({}).",
                            format_proof_claim(claim, &working_space, &decl.vars),
                            item.from_step,
                            item.from_step,
                            step.fact().format_in(&working_space),
                        ),
                    ));
                }
            }
            cited_facts.push(step.fact());
        }
        for goal in &decl.goals {
            let satisfied = cited_facts
                .iter()
                .any(|fact| claim_matches_fact(goal, fact, &decl.vars));
            if !satisfied {
                return Err(LangError::at(
                    decl.line,
                    format!(
                        "Proof did not establish and cite its stated goal ({}) in `Conclusion:`.",
                        format_proof_claim(goal, &working_space, &decl.vars),
                    ),
                ));
            }
        }
        let proof_grain_table = if arith_mode.is_some() {
            self.has_run_arith = true;
            self.used_grains.extend(new_grains);
            self.grain_table.clone()
        } else {
            None
        };
        let cited_steps: Vec<usize> = decl.conclusions.iter().map(|c| c.from_step).collect();
        self.proofs.push(CheckedProof {
            proof: verified,
            cited_steps,
            arithmetic_witnesses: witness_ctx.witnesses,
            arith_mode,
            grain_table: proof_grain_table,
        });
        Ok(())
    }
}

fn eval_int(line: usize, digits: &str) -> LangResult<Value> {
    let c = Count::parse(digits).map_err(|e| LangError::at(line, e.message))?;
    Ok(Value::Amount(Amount::bare(c)))
}

fn apply_unary(expr: &ArithExpr, val: Value) -> LangResult<Value> {
    match expr {
        ArithExpr::Pos { line, .. } => apply_pos(*line, val),
        ArithExpr::Neg { line, .. } => apply_neg(*line, val),
        ArithExpr::Combine { line, .. } => apply_combine(*line, val),
        ArithExpr::Simplify { line, .. } => apply_simplify(*line, val),
        ArithExpr::Direction { line, .. } => apply_direction(*line, val),
        ArithExpr::PropOf { line, prop, .. } => eval_prop_of(*line, prop, val),
        _ => Ok(val),
    }
}

fn apply_binary(expr: &ArithExpr, left: Value, right: Value) -> LangResult<Value> {
    match expr {
        ArithExpr::Add { line, .. } => apply_add(*line, left, right),
        ArithExpr::Sub { line, .. } => apply_sub(*line, left, right),
        ArithExpr::Mul { line, .. } => apply_mul(*line, left, right),
        ArithExpr::Div { line, .. } => apply_div(*line, left, right),
        ArithExpr::Pow { line, .. } => apply_pow(*line, left, right),
        ArithExpr::Apply { line, .. } => apply_change(*line, left, right),
        ArithExpr::Cancel { line, .. } => apply_cancel(*line, left, right),
        _ => Ok(left),
    }
}

fn apply_pow(line: usize, base: Value, exp: Value) -> LangResult<Value> {
    let Value::Amount(exp_amt) = exp else {
        return Err(LangError::at(
            line,
            format!(
                "Exponent must be a positive bare whole number (Amount >= 1), but got {} ({exp}).",
                exp.kind_name()
            ),
        ));
    };
    let Some(exp_count) = as_bare_count(&exp_amt) else {
        return Err(LangError::at(
            line,
            format!(
                "Exponent must be a bare whole number (dimensionless repetition count), not ({exp_amt})."
            ),
        ));
    };
    if exp_count.is_zero() {
        return Err(LangError::at(
            line,
            "Exponent must be at least 1 (raising to the 0th power is not permitted).",
        ));
    }
    let Some(exp_u32) = exp_count.to_u32() else {
        return Err(LangError::at(
            line,
            format!("Exponent ({exp_count}) exceeds the supported exponent limit."),
        ));
    };
    match base {
        Value::Amount(a) => a
            .pow(exp_u32)
            .map(Value::Amount)
            .map_err(|e| LangError::at(line, e.message)),
        Value::Difference(d) => d
            .pow(exp_u32)
            .map(Value::Difference)
            .map_err(|e| LangError::at(line, e.message)),
        Value::Ratio(r) => r
            .pow(exp_u32)
            .map(Value::Ratio)
            .map_err(|e| LangError::at(line, e.message)),
        Value::Extension(e) => e
            .pow(exp_u32)
            .map(Value::Extension)
            .map_err(|e| LangError::at(line, e.message)),
        other => Err(LangError::at(
            line,
            format!(
                "Cannot raise {} ({other}) to a power; expected an Amount, Difference, Ratio, or Extension.",
                other.kind_name()
            ),
        )),
    }
}

fn apply_pos(line: usize, val: Value) -> LangResult<Value> {
    match val {
        Value::Amount(a) => Ok(Value::Difference(Difference::from(&a))),
        Value::Difference(d) => Ok(Value::Difference(d)),
        Value::Ratio(r) => Ok(Value::Ratio(r)),
        Value::Extension(e) => Ok(Value::Extension(e)),
        other => Err(LangError::at(
            line,
            format!("Cannot apply unary '+' to ({other})."),
        )),
    }
}

fn apply_neg(line: usize, val: Value) -> LangResult<Value> {
    match val {
        Value::Amount(a) => Ok(Value::Difference(Difference::from(&a).negate())),
        Value::Difference(d) => Ok(Value::Difference(d.negate())),
        Value::Ratio(r) => Ok(Value::Ratio(r.negate())),
        Value::Extension(e) => Ok(Value::Extension(e.negate())),
        other => Err(LangError::at(line, format!("Cannot negate ({other})."))),
    }
}

fn apply_combine(line: usize, val: Value) -> LangResult<Value> {
    match val {
        Value::Ratio(r) => Ok(Value::Ratio(r.combine())),
        other => Err(LangError::at(
            line,
            format!(
                "`combine` expects a Ratio, but got {} ({other}). To combine a sum or compound expression, wrap it in parentheses: `combine (1/3 + 2/4)`.",
                other.kind_name()
            ),
        )),
    }
}

fn apply_simplify(line: usize, val: Value) -> LangResult<Value> {
    match val {
        Value::Ratio(r) => Ok(Value::Ratio(r.simplify().0)),
        other => Err(LangError::at(
            line,
            format!(
                "`simplify` expects a Ratio, but got {} ({other}). To simplify a fraction or compound expression, wrap it in parentheses: `simplify (6/10)`.",
                other.kind_name()
            ),
        )),
    }
}

fn check_ratio_terms(line: usize, r: Ratio) -> LangResult<Value> {
    if r.terms().len() > MAX_RATIO_TERMS {
        return Err(LangError::at(
            line,
            format!(
                "Ratio exceeded the limit of {MAX_RATIO_TERMS} distinct terms (use `combine` or `simplify` when terms share units with different denominators)."
            ),
        ));
    }
    Ok(Value::Ratio(r))
}

fn apply_direction(line: usize, val: Value) -> LangResult<Value> {
    match val {
        Value::Difference(d) => Ok(Value::Direction(d.direction())),
        Value::Ratio(r) => Ok(Value::Direction(r.direction())),
        other => Err(LangError::at(
            line,
            format!(
                "`direction` expects a Difference or Ratio, but got {} ({other}). To inspect a difference or compound expression, wrap it in parentheses: `direction (4a - 5a)`.",
                other.kind_name()
            ),
        )),
    }
}

fn apply_add(line: usize, left: Value, right: Value) -> LangResult<Value> {
    match (left, right) {
        (Value::Amount(a), Value::Amount(b)) => Ok(Value::Amount(a.add(&b))),
        (Value::Difference(a), Value::Difference(b)) => Ok(Value::Difference(a.add(&b))),
        (Value::Ratio(a), Value::Ratio(b)) => check_ratio_terms(line, a.add(&b)),
        (Value::Ratio(r), Value::Amount(a)) | (Value::Amount(a), Value::Ratio(r)) => {
            check_ratio_terms(line, r.add(&Ratio::from_quantity(a)))
        }
        (Value::Ratio(r), Value::Difference(d)) | (Value::Difference(d), Value::Ratio(r)) => {
            check_ratio_terms(line, r.add(&Ratio::from_quantity(d)))
        }
        (Value::Extension(a), Value::Extension(b)) => Ok(Value::Extension(
            a.add(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Extension(e), other) | (other, Value::Extension(e)) => {
            let lifted = lift_scalar_to_ext(&e, &other, line)?;
            Ok(Value::Extension(
                e.add(&lifted).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::List(a), Value::List(b)) => {
            if a.len() != b.len() {
                return Err(LangError::at(
                    line,
                    format!(
                        "Cannot add lists of different lengths ({} and {}).",
                        a.len(),
                        b.len()
                    ),
                ));
            }
            let mut out = Vec::with_capacity(a.len());
            for (x, y) in a.iter().zip(b.iter()) {
                out.push(apply_add(line, x.clone(), y.clone())?);
            }
            make_list(line, out)
        }
        (Value::Difference(d), Value::Amount(a)) | (Value::Amount(a), Value::Difference(d)) => {
            Ok(Value::Difference(d.add(&Difference::from(a))))
        }
        (a, b) => Err(LangError::at(line, format!("Cannot add ({a}) and ({b})."))),
    }
}

fn apply_sub(line: usize, left: Value, right: Value) -> LangResult<Value> {
    match (left, right) {
        (Value::Amount(a), Value::Amount(b)) => Ok(Value::Difference(a.difference(&b))),
        (Value::Difference(a), Value::Difference(b)) => Ok(Value::Difference(a.sub(&b))),
        (Value::Ratio(a), Value::Ratio(b)) => check_ratio_terms(line, a.sub(&b)),
        (Value::Ratio(a), Value::Amount(b)) => {
            check_ratio_terms(line, a.sub(&Ratio::from_quantity(b)))
        }
        (Value::Amount(a), Value::Ratio(b)) => {
            check_ratio_terms(line, Ratio::from_quantity(a).sub(&b))
        }
        (Value::Ratio(a), Value::Difference(d)) => {
            check_ratio_terms(line, a.sub(&Ratio::from_quantity(d)))
        }
        (Value::Difference(d), Value::Ratio(b)) => {
            check_ratio_terms(line, Ratio::from_quantity(d).sub(&b))
        }
        (Value::Extension(a), Value::Extension(b)) => Ok(Value::Extension(
            a.sub(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Extension(a), other) => {
            let b = lift_scalar_to_ext(&a, &other, line)?;
            Ok(Value::Extension(
                a.sub(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (other, Value::Extension(b)) => {
            let a = lift_scalar_to_ext(&b, &other, line)?;
            Ok(Value::Extension(
                a.sub(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::List(a), Value::List(b)) => {
            if a.len() != b.len() {
                return Err(LangError::at(
                    line,
                    format!(
                        "Cannot subtract lists of different lengths ({} and {}).",
                        a.len(),
                        b.len()
                    ),
                ));
            }
            let mut out = Vec::with_capacity(a.len());
            for (x, y) in a.iter().zip(b.iter()) {
                out.push(apply_sub(line, x.clone(), y.clone())?);
            }
            make_list(line, out)
        }
        (Value::Difference(d), Value::Amount(a)) => {
            Ok(Value::Difference(d.sub(&Difference::from(a))))
        }
        (Value::Amount(a), Value::Difference(d)) => {
            Ok(Value::Difference(Difference::from(a).sub(&d)))
        }
        (a, b) => Err(LangError::at(
            line,
            format!("Cannot subtract ({b}) from ({a})."),
        )),
    }
}

fn append_difference_note(note: &mut String, d: &Difference) {
    match d.direction() {
        Some(dir) => note.push_str(&format!(" (Difference, direction: {dir})")),
        None => note.push_str(" (Difference)"),
    }
}

fn fmt_amount_as_diff_hint(a: &Amount) -> String {
    if a.terms().len() <= 1 {
        format!("+{a}")
    } else {
        format!("+({a})")
    }
}

fn apply_mul(line: usize, left: Value, right: Value) -> LangResult<Value> {
    match (left, right) {
        (Value::Amount(a), Value::Amount(b)) => Ok(Value::Amount(
            a.pair(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Difference(d1), Value::Difference(d2)) => Ok(Value::Difference(
            d1.pair(&d2).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Amount(a), Value::Difference(d)) | (Value::Difference(d), Value::Amount(a)) => {
            Ok(Value::Difference(
                Difference::from(a)
                    .pair(&d)
                    .map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Ratio(a), Value::Ratio(b)) => Ok(Value::Ratio(
            a.mul(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Ratio(r), Value::Amount(a)) | (Value::Amount(a), Value::Ratio(r)) => {
            let rhs = Ratio::from_quantity(a);
            Ok(Value::Ratio(
                r.mul(&rhs).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Ratio(r), Value::Difference(d)) | (Value::Difference(d), Value::Ratio(r)) => {
            let rhs = Ratio::from_quantity(d);
            Ok(Value::Ratio(
                r.mul(&rhs).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Extension(a), Value::Extension(b)) => Ok(Value::Extension(
            a.mul(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Extension(e), other) | (other, Value::Extension(e)) => {
            let lifted = lift_scalar_to_ext(&e, &other, line)?;
            Ok(Value::Extension(
                e.mul(&lifted).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (a, b) => Err(LangError::at(
            line,
            format!("Cannot multiply ({a}) and ({b})."),
        )),
    }
}

fn apply_div(line: usize, left: Value, right: Value) -> LangResult<Value> {
    match (left, right) {
        (Value::Ratio(a), Value::Ratio(b)) => Ok(Value::Ratio(
            a.divide(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Ratio(a), Value::Amount(b)) => {
            let rhs = Ratio::from_quantity(b);
            Ok(Value::Ratio(
                a.divide(&rhs).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Ratio(a), Value::Difference(d)) => {
            let rhs = Ratio::from_quantity(d);
            Ok(Value::Ratio(
                a.divide(&rhs).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Amount(a), Value::Ratio(b)) => {
            let lhs = Ratio::from_quantity(a);
            Ok(Value::Ratio(
                lhs.divide(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Difference(d), Value::Ratio(b)) => {
            let lhs = Ratio::from_quantity(d);
            Ok(Value::Ratio(
                lhs.divide(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (Value::Amount(a), Value::Amount(b)) => Ok(Value::Ratio(
            Ratio::between(a, b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Difference(d), Value::Amount(b)) => Ok(Value::Ratio(
            Ratio::between(d, b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Amount(a), Value::Difference(d)) => Ok(Value::Ratio(
            Ratio::between(a, d).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Difference(d1), Value::Difference(d2)) => Ok(Value::Ratio(
            Ratio::between(d1, d2).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Extension(a), Value::Extension(b)) => Ok(Value::Extension(
            a.divide(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Extension(a), other) => {
            let b = lift_scalar_to_ext(&a, &other, line)?;
            Ok(Value::Extension(
                a.divide(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (other, Value::Extension(b)) => {
            let a = lift_scalar_to_ext(&b, &other, line)?;
            Ok(Value::Extension(
                a.divide(&b).map_err(|e| LangError::at(line, e.message))?,
            ))
        }
        (a, b) => Err(LangError::at(
            line,
            format!("Cannot form ratio ({a}) / ({b})."),
        )),
    }
}

fn apply_change(line: usize, change: Value, target: Value) -> LangResult<Value> {
    match (change, target) {
        (Value::Difference(diff), Value::Amount(amt)) => Ok(Value::Amount(
            amt.apply(&diff)
                .map_err(|e| LangError::at(line, e.message))?,
        )),
        (c, t) => Err(LangError::at(
            line,
            format!("`apply` expects a difference and an amount, but got ({c}) and ({t})."),
        )),
    }
}

fn apply_cancel(line: usize, factor: Value, ratio: Value) -> LangResult<Value> {
    match (factor, ratio) {
        (Value::Amount(amt), Value::Ratio(r)) => Ok(Value::Ratio(
            r.cancel(&amt).map_err(|e| LangError::at(line, e.message))?,
        )),
        (f, r) => Err(LangError::at(
            line,
            format!(
                "`cancel` expects a positive amount and a ratio, but got {} ({f}) and {} ({r}).",
                f.kind_name(),
                r.kind_name(),
            ),
        )),
    }
}

fn scalar_value_to_bare_ratio(val: &Value) -> Option<Ratio> {
    match val {
        Value::Amount(a) => {
            let c = as_bare_count(a)?;
            Ratio::new(SignedCount::from_count(c), 1i64).ok()
        }
        Value::Difference(d) => {
            let s = as_bare_signed(d)?;
            Ratio::new(s, 1i64).ok()
        }
        Value::Ratio(r) if r.is_dimensionless() => Some(r.clone()),
        _ => None,
    }
}

fn lift_scalar_to_ext(ext: &AlgebraicExt, val: &Value, line: usize) -> LangResult<AlgebraicExt> {
    let Some(r) = scalar_value_to_bare_ratio(val) else {
        return Err(LangError::at(
            line,
            format!(
                "Cannot combine algebraic extension \"{}^2 = {}\" with ({val}); only bare numbers or dimensionless ratios combine with algebraic extensions.",
                ext.symbol(),
                ext.square_law_display(),
            ),
        ));
    };
    ext.lift_ratio(r)
        .map_err(|e| LangError::at(line, e.message))
}

fn eval_prop_of(line: usize, prop: &str, val: Value) -> LangResult<Value> {
    match (prop, val) {
        ("count", Value::List(items)) => Ok(Value::Amount(Amount::bare(Count::from(items.len())))),
        ("indices", Value::List(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for i in 0..items.len() {
                out.push(Value::Amount(Amount::bare(Count::from(i))));
            }
            Ok(Value::List(Rc::new(out)))
        }
        ("sum", Value::List(items)) => {
            let mut iter = items.iter();
            let Some(first) = iter.next() else {
                return Err(LangError::at(
                    line,
                    "Cannot take `sum of []` (empty list has no grain or type).",
                ));
            };
            let mut acc = first.clone();
            for item in iter {
                acc = apply_add(line, acc, item.clone())?;
            }
            Ok(acc)
        }
        ("steps", Value::Measurement(m)) => Ok(Value::Difference(Difference::of(
            m.steps().clone(),
            Unit::bare(),
        ))),
        ("remainder", Value::Measurement(m)) => Ok(Value::Amount(m.remainder().clone())),
        ("base", Value::Extension(e)) => Ok(Value::Ratio(e.base().clone())),
        (sym, Value::Extension(e)) if e.symbol() == sym => Ok(Value::Ratio(e.coeff().clone())),
        (p, v) => Err(LangError::at(
            line,
            format!(
                "Cannot read `{p} of` on {} ({v}). If applying `{p} of` to a compound expression, wrap it in parentheses (for example `sum of (0 to 4)` or `steps of (measure 47mm by 10mm)`).",
                v.kind_name()
            ),
        )),
    }
}

fn kind_mismatch_hint(left: &Value, right: &Value) -> String {
    match (left, right) {
        (Value::Extension(e), _) | (_, Value::Extension(e)) => format!(
            " Compare against an extension value in `{}` (for example `... + 0 * {}`), or inspect `base of` / `{} of`.",
            e.symbol(),
            e.symbol(),
            e.symbol(),
        ),
        (Value::Difference(_), Value::Amount(a)) | (Value::Amount(a), Value::Difference(_)) => {
            let a_hint = fmt_amount_as_diff_hint(a);
            format!(" Write `{a_hint}` for a signed Difference comparison.")
        }
        (Value::Ratio(_), Value::Amount(a)) | (Value::Amount(a), Value::Ratio(_)) => {
            if a.single_term().is_some() {
                format!(" Write `{a}/1` for an exact Ratio comparison.")
            } else {
                format!(" Write `({a})/1` for an exact Ratio comparison.")
            }
        }
        (Value::Ratio(_), Value::Difference(d)) | (Value::Difference(d), Value::Ratio(_)) => {
            if d.single_term().is_some() {
                format!(" Write `{d}/1` for an exact Ratio comparison.")
            } else {
                format!(" Write `({d})/1` for an exact Ratio comparison.")
            }
        }
        _ => String::new(),
    }
}

fn values_equal(line: usize, op: &str, left: &Value, right: &Value) -> LangResult<bool> {
    if core::mem::discriminant(left) != core::mem::discriminant(right) {
        let hint = kind_mismatch_hint(left, right);
        return Err(LangError::at(
            line,
            format!(
                "Cannot compare {} ({left}) with {} ({right}) using '{op}'.{hint}",
                left.kind_name(),
                right.kind_name(),
            ),
        ));
    }
    match (left, right) {
        (Value::Extension(a), Value::Extension(b)) => {
            if a.symbol() != b.symbol() || a.square_law() != b.square_law() {
                return Err(LangError::at(
                    line,
                    format!(
                        "Cannot compare values from different algebraic extensions: \"{}^2 = {}\" and \"{}^2 = {}\".",
                        a.symbol(),
                        a.square_law_display(),
                        b.symbol(),
                        b.square_law_display(),
                    ),
                ));
            }
            Ok(a == b)
        }
        (Value::List(a), Value::List(b)) => {
            if a.len() != b.len() {
                return Ok(false);
            }
            let mut all_equal = true;
            for (x, y) in a.iter().zip(b.iter()) {
                if !values_equal(line, op, x, y)? {
                    all_equal = false;
                }
            }
            Ok(all_equal)
        }
        _ => Ok(left == right),
    }
}

fn compare_values(line: usize, left: &Value, right: &Value) -> LangResult<Ordering> {
    match (left, right) {
        (Value::Amount(a), Value::Amount(b)) => {
            if !a.terms().keys().eq(b.terms().keys()) {
                return Err(LangError::at(
                    line,
                    format!(
                        "Cannot order amounts ({a}) and ({b}) because they have incompatible grains."
                    ),
                ));
            }
            let diff = a.difference(b);
            match diff.direction() {
                Some(Direction::Down) => Ok(Ordering::Less),
                Some(Direction::Same) => Ok(Ordering::Equal),
                Some(Direction::Up) => Ok(Ordering::Greater),
                None => Err(LangError::at(
                    line,
                    format!(
                        "Cannot order amounts ({a}) and ({b}) because their grains move in opposing directions."
                    ),
                )),
            }
        }
        (Value::Difference(a), Value::Difference(b)) => {
            if !a.terms().keys().eq(b.terms().keys()) {
                return Err(LangError::at(
                    line,
                    format!(
                        "Cannot order differences ({a}) and ({b}) because they have incompatible grains."
                    ),
                ));
            }
            let diff = a.sub(b);
            match diff.direction() {
                Some(Direction::Down) => Ok(Ordering::Less),
                Some(Direction::Same) => Ok(Ordering::Equal),
                Some(Direction::Up) => Ok(Ordering::Greater),
                None => Err(LangError::at(
                    line,
                    format!(
                        "Cannot order differences ({a}) and ({b}) because their grains move in opposing directions."
                    ),
                )),
            }
        }
        (Value::Ratio(a), Value::Ratio(b)) => match a
            .compare_proportion(b)
            .map_err(|e| LangError::at(line, e.message))?
        {
            Some(Direction::Down) => Ok(Ordering::Less),
            Some(Direction::Same) => Ok(Ordering::Equal),
            Some(Direction::Up) => Ok(Ordering::Greater),
            None => Err(LangError::at(
                line,
                format!(
                    "Cannot order ratios ({a}) and ({b}) because their unit terms move in opposing directions."
                ),
            )),
        },
        (Value::Amount(a), Value::Difference(d)) | (Value::Difference(d), Value::Amount(a)) => {
            let a_hint = fmt_amount_as_diff_hint(a);
            Err(LangError::at(
                line,
                format!(
                    "Cannot order non-negative Amount ({a}) against signed Difference ({d}). Write `{a_hint}` for a signed Difference comparison."
                ),
            ))
        }
        (a, b) => {
            let hint = kind_mismatch_hint(a, b);
            Err(LangError::at(
                line,
                format!(
                    "Cannot order {} ({a}) and {} ({b}).{hint}",
                    a.kind_name(),
                    b.kind_name(),
                ),
            ))
        }
    }
}

fn build_grained_unit(line: usize, factors: &[(String, u32)]) -> LangResult<Unit> {
    if factors.is_empty() {
        return Err(LangError::at(
            line,
            "Grained literal must contain at least one unit factor.",
        ));
    }
    let mut unit = Unit::bare();
    for (name, exp) in factors {
        if *exp == 0 {
            return Err(LangError::at(
                line,
                format!("Exponent on grain \"{name}\" must be at least 1."),
            ));
        }
        let single = Unit::of(name)
            .and_then(|u| u.pow(*exp))
            .map_err(|e| LangError::at(line, e.message))?;
        unit = unit
            .pair(&single)
            .map_err(|e| LangError::at(line, e.message))?;
    }
    Ok(unit)
}

fn format_traced_operand(val: &Value) -> String {
    let needs_parens = match val {
        Value::Amount(a) => a.terms().len() > 1,
        Value::Difference(_) | Value::Ratio(_) | Value::Extension(_) => true,
        _ => false,
    };
    if needs_parens {
        format!("({val})")
    } else {
        val.to_string()
    }
}

fn value_nesting_depth(val: &Value, memo: &mut BTreeMap<usize, usize>) -> usize {
    let Value::List(items) = val else {
        return 0;
    };
    let key = Rc::as_ptr(items) as usize;
    if let Some(&cached) = memo.get(&key) {
        return cached;
    }
    let mut max_child = 0usize;
    for item in items.iter() {
        let d = value_nesting_depth(item, memo);
        if d > max_child {
            max_child = d;
        }
    }
    let depth = max_child.saturating_add(1);
    memo.insert(key, depth);
    depth
}

fn make_list(line: usize, items: Vec<Value>) -> LangResult<Value> {
    let mut memo = BTreeMap::new();
    let mut max_child = 0usize;
    for item in &items {
        let d = value_nesting_depth(item, &mut memo);
        if d > max_child {
            max_child = d;
        }
    }
    if max_child.saturating_add(1) > MAX_VALUE_DEPTH {
        return Err(LangError::at(
            line,
            format!("List nesting depth exceeds the safety limit of {MAX_VALUE_DEPTH}."),
        ));
    }
    Ok(Value::List(Rc::new(items)))
}

fn validate_step_numbers(steps: &[NumberedStep]) -> LangResult<()> {
    for (idx, step) in steps.iter().enumerate() {
        let expected = idx.saturating_add(1);
        if step.number != expected {
            return Err(LangError::at(
                step.line,
                format!("Expected step {expected}., but found step {}.", step.number),
            ));
        }
        if let ProofReason::Contradiction { steps: sub, .. } = &step.reason {
            validate_step_numbers(sub)?;
        }
    }
    Ok(())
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

fn as_bare_count(amount: &Amount) -> Option<Count> {
    let (unit, count) = amount.single_term()?;
    if unit.is_bare() {
        Some(count.clone())
    } else {
        None
    }
}

fn as_bare_signed(diff: &Difference) -> Option<SignedCount> {
    let (unit, count) = diff.single_term()?;
    if unit.is_bare() {
        Some(count.clone())
    } else {
        None
    }
}

fn lower_expr(expr: &SpaceExpr, vars: &BTreeMap<String, String>) -> Expression {
    match expr {
        SpaceExpr::Atom(name) => {
            if vars.contains_key(name) {
                Expression::var(name)
            } else {
                Expression::symbol(name)
            }
        }
        SpaceExpr::Prefix { op, arg } => Expression::unary(op, lower_expr(arg, vars)),
        SpaceExpr::Infix { op, left, right } => {
            Expression::binary(op, lower_expr(left, vars), lower_expr(right, vars))
        }
        SpaceExpr::Call { op, args } => {
            Expression::combine(op, args.iter().map(|a| lower_expr(a, vars)).collect())
        }
    }
}

fn lower_claim(claim: &SpaceClaim, vars: &BTreeMap<String, String>) -> Claim {
    match claim {
        SpaceClaim::Equal(l, r) => Claim::equal(lower_expr(l, vars), lower_expr(r, vars)),
        SpaceClaim::Distinct(l, r) => Claim::distinct(lower_expr(l, vars), lower_expr(r, vars)),
    }
}

fn resolve_step_ref(
    step_ref: StepRef,
    in_contradiction: bool,
    line: usize,
    step_num: usize,
) -> LangResult<usize> {
    match step_ref {
        StepRef::Assumption => {
            if in_contradiction {
                Ok(0)
            } else {
                Err(LangError::at(
                    line,
                    format!(
                        "Step {step_num}: `assumption` can only be used inside a `by contradiction assuming ...` block."
                    ),
                ))
            }
        }
        StepRef::Number(k) => {
            if k == 0 {
                return Err(LangError::at(
                    line,
                    format!("Step {step_num}: step numbers start at 1, not 0."),
                ));
            }
            Ok(k)
        }
    }
}

fn tick_eval_step(line: usize, eval_steps: &mut usize) -> LangResult<()> {
    *eval_steps = eval_steps.saturating_add(1);
    if *eval_steps > MAX_EVAL_STEPS {
        return Err(LangError::at(
            line,
            format!("Calculation stopped after {MAX_EVAL_STEPS} steps to avoid running forever."),
        ));
    }
    Ok(())
}

struct ProofWitnessCtx<'a> {
    arith_mode: Option<ArithMode>,
    grain_table: Option<&'a GrainTable>,
    extensions: &'a BTreeMap<String, String>,
    eval_steps: &'a mut usize,
    next_id: usize,
    witnesses: Vec<ArithmeticWitness>,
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

fn is_reserved_proof_reason_name(name: &str) -> bool {
    matches!(
        name,
        "same"
            | "flip"
            | "chain"
            | "replace"
            | "tree"
            | "arithmetic"
            | "conflict"
            | "contradiction"
    )
}

fn is_amount_literal_token(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_digit())
}

fn parse_amount_literal(
    line: usize,
    raw: &str,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    used_grains: &mut BTreeSet<String>,
) -> LangResult<Amount> {
    let tokens = lex(raw).map_err(|e| LangError::at(line, e.message))?;
    match tokens.as_slice() {
        [tok, eof] if matches!(eof.kind, TokenKind::Eof) => match &tok.kind {
            TokenKind::Int(digits) if digits == raw => {
                let count = Count::parse(digits).map_err(|e| LangError::at(line, e.message))?;
                Ok(Amount::bare(count))
            }
            TokenKind::Grained {
                digits,
                factors,
                raw: spelling,
            } if spelling == raw => {
                for (name, _) in factors {
                    if let Some(law) = extensions.get(name) {
                        return Err(LangError::at(
                            line,
                            format!(
                                "\"{name}\" is an algebraic extension ({name}^2 = {law}), not a physical grain."
                            ),
                        ));
                    }
                }
                let count = Count::parse(digits).map_err(|e| LangError::at(line, e.message))?;
                let mut unit = Unit::bare();
                for (name, exp) in factors {
                    let single = Unit::of(name)
                        .and_then(|u| u.pow(*exp))
                        .map_err(|e| LangError::at(line, e.message))?;
                    unit = unit
                        .pair(&single)
                        .map_err(|e| LangError::at(line, e.message))?;
                    used_grains.insert(name.clone());
                }
                if let Some(table) = grain_table {
                    let (base_unit, scale) = table
                        .resolve_unit(&unit)
                        .map_err(|e| LangError::at(line, e.message))?;
                    Ok(Amount::of(count.mul(&scale), base_unit))
                } else {
                    Ok(Amount::of(count, unit))
                }
            }
            _ => Err(LangError::at(
                line,
                format!("\"{raw}\" is not a valid concrete Amount literal."),
            )),
        },
        _ => Err(LangError::at(
            line,
            format!("\"{raw}\" is not a valid concrete Amount literal."),
        )),
    }
}

fn register_space_expr_literals(
    line: usize,
    expr: &SpaceExpr,
    vars: &BTreeMap<String, String>,
    space: &mut Space,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    used_grains: &mut BTreeSet<String>,
) -> LangResult<()> {
    match expr {
        SpaceExpr::Atom(name) => {
            if !vars.contains_key(name) && is_amount_literal_token(name) {
                parse_amount_literal(line, name, grain_table, extensions, used_grains)?;
                if space.has_symbol(name) {
                    let kind = space
                        .check_expr(&Expression::symbol(name), &BTreeMap::new())
                        .map_err(|e| LangError::at(line, e.message))?;
                    if kind != "Amount" {
                        return Err(LangError::at(
                            line,
                            format!(
                                "Concrete literal \"{name}\" in an arithmetic space must have kind \"Amount\", not \"{kind}\"."
                            ),
                        ));
                    }
                } else {
                    space
                        .add_symbol(name, "Amount")
                        .map_err(|e| LangError::at(line, e.message))?;
                }
            }
            Ok(())
        }
        SpaceExpr::Prefix { arg, .. } => register_space_expr_literals(
            line,
            arg,
            vars,
            space,
            grain_table,
            extensions,
            used_grains,
        ),
        SpaceExpr::Infix { left, right, .. } => {
            register_space_expr_literals(
                line,
                left,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )?;
            register_space_expr_literals(
                line,
                right,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )
        }
        SpaceExpr::Call { args, .. } => {
            for arg in args {
                register_space_expr_literals(
                    line,
                    arg,
                    vars,
                    space,
                    grain_table,
                    extensions,
                    used_grains,
                )?;
            }
            Ok(())
        }
    }
}

fn register_space_claim_literals(
    line: usize,
    claim: &SpaceClaim,
    vars: &BTreeMap<String, String>,
    space: &mut Space,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    used_grains: &mut BTreeSet<String>,
) -> LangResult<()> {
    match claim {
        SpaceClaim::Equal(l, r) | SpaceClaim::Distinct(l, r) => {
            register_space_expr_literals(
                line,
                l,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )?;
            register_space_expr_literals(line, r, vars, space, grain_table, extensions, used_grains)
        }
    }
}

fn register_proof_claim_literals(
    line: usize,
    claim: &ProofClaim,
    vars: &BTreeMap<String, String>,
    space: &mut Space,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    used_grains: &mut BTreeSet<String>,
) -> LangResult<()> {
    match claim {
        ProofClaim::Equal(l, r)
        | ProofClaim::Distinct(l, r)
        | ProofClaim::SameStructure(l, r)
        | ProofClaim::DifferentStructure(l, r) => {
            register_space_expr_literals(
                line,
                l,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )?;
            register_space_expr_literals(line, r, vars, space, grain_table, extensions, used_grains)
        }
        ProofClaim::Contradiction => Ok(()),
    }
}

fn register_steps_literals(
    steps: &[NumberedStep],
    vars: &BTreeMap<String, String>,
    space: &mut Space,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    used_grains: &mut BTreeSet<String>,
) -> LangResult<()> {
    for step in steps {
        if let Some(claim) = &step.claim {
            register_proof_claim_literals(
                step.line,
                claim,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )?;
        }
        match &step.reason {
            ProofReason::Same(Some(expr)) => register_space_expr_literals(
                step.line,
                expr,
                vars,
                space,
                grain_table,
                extensions,
                used_grains,
            )?,
            ProofReason::ByRule { bindings, .. } => {
                for expr in bindings.values() {
                    register_space_expr_literals(
                        step.line,
                        expr,
                        vars,
                        space,
                        grain_table,
                        extensions,
                        used_grains,
                    )?;
                }
            }
            ProofReason::Contradiction {
                assumption_left,
                assumption_right,
                steps: sub_steps,
            } => {
                register_space_expr_literals(
                    step.line,
                    assumption_left,
                    vars,
                    space,
                    grain_table,
                    extensions,
                    used_grains,
                )?;
                register_space_expr_literals(
                    step.line,
                    assumption_right,
                    vars,
                    space,
                    grain_table,
                    extensions,
                    used_grains,
                )?;
                register_steps_literals(
                    sub_steps,
                    vars,
                    space,
                    grain_table,
                    extensions,
                    used_grains,
                )?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn eval_space_amount(
    line: usize,
    expr: &SpaceExpr,
    vars: &BTreeMap<String, String>,
    grain_table: Option<&GrainTable>,
    extensions: &BTreeMap<String, String>,
    eval_steps: &mut usize,
) -> LangResult<Amount> {
    tick_eval_step(line, eval_steps)?;
    match expr {
        SpaceExpr::Atom(name) => {
            if vars.contains_key(name) {
                return Err(LangError::at(
                    line,
                    format!(
                        "`by arithmetic` only verifies concrete calculations, not proof variable \"{name}\"."
                    ),
                ));
            }
            if !is_amount_literal_token(name) {
                return Err(LangError::at(
                    line,
                    format!(
                        "`by arithmetic` cannot evaluate symbolic constant \"{name}\" because it has no fixed numeric value."
                    ),
                ));
            }
            let mut ignored = BTreeSet::new();
            parse_amount_literal(line, name, grain_table, extensions, &mut ignored)
        }
        SpaceExpr::Infix { op, left, right } => {
            let l = eval_space_amount(line, left, vars, grain_table, extensions, eval_steps)?;
            let r = eval_space_amount(line, right, vars, grain_table, extensions, eval_steps)?;
            match op.as_str() {
                "+" => Ok(l.add(&r)),
                "*" => l.pair(&r).map_err(|e| LangError::at(line, e.message)),
                other => Err(LangError::at(
                    line,
                    format!(
                        "`by arithmetic` currently supports concrete `Amount` literals, `+`, and `*`, not operation \"{other}\"."
                    ),
                )),
            }
        }
        SpaceExpr::Prefix { op, .. } | SpaceExpr::Call { op, .. } => Err(LangError::at(
            line,
            format!(
                "`by arithmetic` cannot evaluate operation \"{op}\"; only concrete `Amount` literals, `+`, and `*` are evaluated."
            ),
        )),
    }
}

fn lower_step(
    numbered: &NumberedStep,
    vars: &BTreeMap<String, String>,
    in_contradiction: bool,
    witness_ctx: &mut ProofWitnessCtx<'_>,
) -> LangResult<Step> {
    let line = numbered.line;
    let n = numbered.number;
    match &numbered.reason {
        ProofReason::Same(compact_expr) => match (&numbered.claim, compact_expr) {
            (Some(ProofClaim::Equal(l, r)), None) if l == r => Ok(Step::Same(lower_expr(l, vars))),
            (None, Some(expr)) => Ok(Step::Same(lower_expr(expr, vars))),
            _ => Err(LangError::at(
                line,
                format!(
                    "Step {n}: `by same` requires an identical claim (`X = X  by same`) or compact form (`by same X`)."
                ),
            )),
        },
        ProofReason::Flip(s) => Ok(Step::Flip(resolve_step_ref(*s, in_contradiction, line, n)?)),
        ProofReason::Chain(a, b) => Ok(Step::Chain(
            resolve_step_ref(*a, in_contradiction, line, n)?,
            resolve_step_ref(*b, in_contradiction, line, n)?,
        )),
        ProofReason::Replace { op, steps } => {
            let mut resolved = Vec::with_capacity(steps.len());
            for s in steps {
                resolved.push(resolve_step_ref(*s, in_contradiction, line, n)?);
            }
            Ok(Step::Replace {
                op: op.clone(),
                steps: resolved,
            })
        }
        ProofReason::ByRule {
            rule,
            bindings,
            because_of,
        } => {
            let mut resolved = Vec::with_capacity(because_of.len());
            for s in because_of {
                resolved.push(resolve_step_ref(*s, in_contradiction, line, n)?);
            }
            Ok(Step::ByRule {
                rule: rule.clone(),
                bindings: bindings
                    .iter()
                    .map(|(k, v)| (k.clone(), lower_expr(v, vars)))
                    .collect(),
                because_of: resolved,
            })
        }
        ProofReason::Tree => match &numbered.claim {
            Some(ProofClaim::SameStructure(l, r)) => Ok(Step::SameStructure {
                left: lower_expr(l, vars),
                right: lower_expr(r, vars),
            }),
            Some(ProofClaim::DifferentStructure(l, r)) => Ok(Step::DifferentStructure {
                left: lower_expr(l, vars),
                right: lower_expr(r, vars),
            }),
            _ => Err(LangError::at(
                line,
                format!(
                    "Step {n}: `by tree` requires a `has same structure as` or `has different structure from` claim."
                ),
            )),
        },
        ProofReason::Arithmetic => {
            let Some(mode) = witness_ctx.arith_mode else {
                return Err(LangError::at(
                    line,
                    format!(
                        "Step {n}: `by arithmetic` can only be used in \"Grained Arithmetic\" (\"GRA\"), \"Recorded Zero Arithmetic\" (\"RZA\"), or a space starting with one of them."
                    ),
                ));
            };
            let (left_expr, right_expr, expect_equal) = match &numbered.claim {
                Some(ProofClaim::Equal(l, r)) => (l, r, true),
                Some(ProofClaim::Distinct(l, r)) => (l, r, false),
                _ => {
                    return Err(LangError::at(
                        line,
                        format!(
                            "Step {n}: `by arithmetic` requires an explicit `left = right` or `left != right` claim."
                        ),
                    ));
                }
            };
            let left_val = eval_space_amount(
                line,
                left_expr,
                vars,
                witness_ctx.grain_table,
                witness_ctx.extensions,
                witness_ctx.eval_steps,
            )?;
            let right_val = eval_space_amount(
                line,
                right_expr,
                vars,
                witness_ctx.grain_table,
                witness_ctx.extensions,
                witness_ctx.eval_steps,
            )?;
            let is_equal = match mode {
                ArithMode::Grained => left_val.same_value(&right_val),
                ArithMode::RecordedZero => left_val == right_val,
            };
            if expect_equal != is_equal {
                let mode_label = mode.label();
                let detail = if is_equal {
                    if left_val == right_val {
                        format!(
                            "both ({left_expr}) and ({right_expr}) evaluate to {left_val}"
                        )
                    } else {
                        format!(
                            "({left_expr}) evaluates to {left_val} and ({right_expr}) evaluates to {right_val}, which have the same value in {mode_label} (use \"RZA\" if recorded zeros must stay distinct)"
                        )
                    }
                } else if left_val.same_value(&right_val) {
                    format!(
                        "({left_expr}) evaluates to {left_val} and ({right_expr}) evaluates to {right_val} (same counts, but different recorded zero grains in {mode_label})"
                    )
                } else {
                    format!(
                        "({left_expr}) evaluates to {left_val}, which does not equal ({right_expr}) = {right_val}"
                    )
                };
                return Err(LangError::at(
                    line,
                    format!("Step {n}: arithmetic check failed in {mode_label}: {detail}."),
                ));
            }
            let id = witness_ctx.next_id;
            witness_ctx.next_id = witness_ctx.next_id.saturating_add(1);
            witness_ctx.witnesses.push(ArithmeticWitness {
                id,
                mode,
                left_value: left_val,
                right_value: right_val,
            });
            let claim = if expect_equal {
                Claim::equal(lower_expr(left_expr, vars), lower_expr(right_expr, vars))
            } else {
                Claim::distinct(lower_expr(left_expr, vars), lower_expr(right_expr, vars))
            };
            Ok(Step::External { id, claim })
        }
        ProofReason::Conflict(eq, neq) => {
            if let Some(claim) = &numbered.claim {
                if !matches!(claim, ProofClaim::Contradiction) {
                    return Err(LangError::at(
                        line,
                        format!("Step {n}: `by conflict` must pair with the claim `contradiction`."),
                    ));
                }
            }
            Ok(Step::Contradiction {
                equal_step: resolve_step_ref(*eq, in_contradiction, line, n)?,
                distinct_step: resolve_step_ref(*neq, in_contradiction, line, n)?,
            })
        }
        ProofReason::Contradiction {
            assumption_left,
            assumption_right,
            steps,
        } => {
            if let Some(claim) = &numbered.claim {
                match claim {
                    ProofClaim::Distinct(cl, cr)
                        if cl == assumption_left && cr == assumption_right => {}
                    _ => {
                        return Err(LangError::at(
                            line,
                            format!(
                                "Step {n}: `by contradiction assuming ({assumption_left} = {assumption_right})` proves `{assumption_left} != {assumption_right}`."
                            ),
                        ));
                    }
                }
            }
            let mut lowered_steps = Vec::with_capacity(steps.len());
            for sub in steps {
                lowered_steps.push(lower_step(sub, vars, true, witness_ctx)?);
            }
            Ok(Step::ProveDistinct {
                left: lower_expr(assumption_left, vars),
                right: lower_expr(assumption_right, vars),
                steps: lowered_steps,
            })
        }
    }
}

fn claim_matches_fact(claim: &ProofClaim, actual: &Fact, vars: &BTreeMap<String, String>) -> bool {
    match (claim, actual) {
        (ProofClaim::Equal(l, r), Fact::Equal { left, right, .. })
        | (ProofClaim::Distinct(l, r), Fact::Distinct { left, right, .. })
        | (ProofClaim::SameStructure(l, r), Fact::SameStructure { left, right, .. })
        | (ProofClaim::DifferentStructure(l, r), Fact::DifferentStructure { left, right, .. }) => {
            &lower_expr(l, vars) == left && &lower_expr(r, vars) == right
        }
        (ProofClaim::Contradiction, Fact::Contradiction { .. }) => true,
        _ => false,
    }
}

fn verify_written_claims(
    space: &Space,
    vars: &BTreeMap<String, String>,
    written: &[NumberedStep],
    verified: &[VerifiedStep],
) -> LangResult<()> {
    for (step_ast, verified_step) in written.iter().zip(verified.iter()) {
        let actual = verified_step.fact();
        if let Some(claim) = &step_ast.claim {
            if !claim_matches_fact(claim, actual, vars) {
                return Err(LangError::at(
                    step_ast.line,
                    format!(
                        "Step {} claims ({}), but this step actually proved ({}).",
                        step_ast.number,
                        format_proof_claim(claim, space, vars),
                        actual.format_in(space),
                    ),
                ));
            }
        }
        if let ProofReason::Contradiction { steps, .. } = &step_ast.reason {
            // sub_steps[0] is the temporary assumption; sub_steps[1..] are the derived steps 1..N.
            if let Some((_, derived_verified)) = verified_step.sub_steps().split_first() {
                verify_written_claims(space, vars, steps, derived_verified)?;
            }
        }
    }
    Ok(())
}

fn format_proof_claim(
    claim: &ProofClaim,
    space: &Space,
    vars: &BTreeMap<String, String>,
) -> String {
    match claim {
        ProofClaim::Equal(l, r) => format!(
            "{} = {}",
            space.format_expr(&lower_expr(l, vars)),
            space.format_expr(&lower_expr(r, vars)),
        ),
        ProofClaim::Distinct(l, r) => format!(
            "{} != {}",
            space.format_expr(&lower_expr(l, vars)),
            space.format_expr(&lower_expr(r, vars)),
        ),
        ProofClaim::SameStructure(l, r) => format!(
            "{} has the same tree structure as {}",
            space.format_grouped(&lower_expr(l, vars)),
            space.format_grouped(&lower_expr(r, vars)),
        ),
        ProofClaim::DifferentStructure(l, r) => format!(
            "{} has a different tree structure from {}",
            space.format_grouped(&lower_expr(l, vars)),
            space.format_grouped(&lower_expr(r, vars)),
        ),
        ProofClaim::Contradiction => "contradiction".to_string(),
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
