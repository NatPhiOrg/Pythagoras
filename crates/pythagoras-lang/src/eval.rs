//! Evaluator and proof runner for `.ptg` programs (Layer 2).
//!
//! Runs grained arithmetic directly through `pythagoras-arith` and verifies
//! zero-law spaces and proofs directly through `pythagoras-core`.

use core::fmt;
use std::collections::BTreeMap;

use pythagoras_arith::{
    grained_arithmetic_space, measure, repeat, Amount, Count, Difference, Direction, GrainTable,
    Measurement, Ratio, SignedCount, Unit,
};
use pythagoras_core::{
    verify_proof, Claim, Expression, Fact, ProofScript, Space, Step, VerifiedProof, VerifiedStep,
};

use crate::ast::{
    format_unit_factors, ArithExpr, CheckExpr, GrainDecl, NumberedStep, Program, ProofClaim,
    ProofDecl, ProofReason, SpaceClaim, SpaceDecl, SpaceExpr, SpaceItem, StepRef, Stmt,
};
use crate::error::{LangError, LangResult};
use crate::parser::parse;

/// Maximum loop count allowed in a `.ptg` `repeat` expression so accidental giant
/// counts fail fast instead of hanging.
const MAX_REPEAT_STEPS: u64 = 1_000_000;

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
        }
    }
}

/// Complete record returned after running or checking a `.ptg` program.
#[derive(Debug, Clone)]
pub struct RunReport {
    /// Lines produced by `show` statements.
    pub outputs: Vec<String>,
    /// Named values bound by top-level `let` statements.
    pub bindings: BTreeMap<String, Value>,
    /// All verified Layer 0 proofs in source order.
    pub proofs: Vec<VerifiedProof>,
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
    let (report, _) = eval_program_with_notes(program)?;
    Ok(report)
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
    let mut env = Env::new()?;
    let mut notes = Vec::with_capacity(program.statements.len());
    for stmt in &program.statements {
        notes.push(env.exec_stmt(stmt)?);
    }
    Ok((
        RunReport {
            outputs: env.outputs,
            bindings: env.bindings,
            proofs: env.proofs,
            checks_passed: env.checks_passed,
        },
        notes,
    ))
}

struct Env {
    grain_table: Option<GrainTable>,
    has_run_arith: bool,
    bindings: BTreeMap<String, Value>,
    spaces: BTreeMap<String, Space>,
    outputs: Vec<String>,
    proofs: Vec<VerifiedProof>,
    checks_passed: usize,
}

impl Env {
    fn new() -> LangResult<Self> {
        let mut spaces = BTreeMap::new();
        let default_arith = grained_arithmetic_space()
            .map_err(|e| LangError::new(format!("Failed to load built-in space: {e}")))?;
        spaces.insert(default_arith.name().to_string(), default_arith);
        Ok(Self {
            grain_table: None,
            has_run_arith: false,
            bindings: BTreeMap::new(),
            spaces,
            outputs: Vec::new(),
            proofs: Vec::new(),
            checks_passed: 0,
        })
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
                    return Err(LangError::at(
                        *line,
                        "`grains { ... }` must appear before any `let`, `show`, or `check` statements so every quantity resolves under the same unit table.",
                    ));
                }
                let mut table = GrainTable::new();
                for decl in decls {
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
            Stmt::Let { name, expr, .. } => {
                self.has_run_arith = true;
                let (val, note) = self.eval_arith_traced(expr)?;
                self.bindings.insert(name.clone(), val);
                Ok(note)
            }
            Stmt::Show { expr, .. } => {
                self.has_run_arith = true;
                let val = self.eval_arith(expr)?;
                let text = val.to_string();
                self.outputs.push(text.clone());
                Ok(StmtNote::Inline(format!("prints: {text}")))
            }
            Stmt::Check { line, check } => {
                self.has_run_arith = true;
                self.exec_check(*line, check)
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

    fn exec_check(&mut self, line: usize, check: &CheckExpr) -> LangResult<StmtNote> {
        let note = match check {
            CheckExpr::Equal(left_expr, right_expr) => {
                let left = self.eval_arith(left_expr)?;
                let right = self.eval_arith(right_expr)?;
                if left != right {
                    return Err(LangError::at(
                        line,
                        format!("Check failed: ({left}) does not equal ({right})."),
                    ));
                }
                StmtNote::Inline(format!("OK: {left} == {right}"))
            }
            CheckExpr::NotEqual(left_expr, right_expr) => {
                let left = self.eval_arith(left_expr)?;
                let right = self.eval_arith(right_expr)?;
                if left == right {
                    return Err(LangError::at(
                        line,
                        format!("Check failed: expected distinct values, but both equal ({left})."),
                    ));
                }
                StmtNote::Inline(format!("OK: {left} != {right}"))
            }
            CheckExpr::SameProportion(left_expr, right_expr) => {
                let left = self.eval_arith(left_expr)?;
                let right = self.eval_arith(right_expr)?;
                let (Value::Ratio(r1), Value::Ratio(r2)) = (&left, &right) else {
                    return Err(LangError::at(
                        line,
                        format!(
                            "same_proportion requires two ratios, but got ({left}) and ({right})."
                        ),
                    ));
                };
                let holds = r1
                    .same_proportion(r2)
                    .map_err(|e| LangError::at(line, e.message))?;
                if !holds {
                    return Err(LangError::at(
                        line,
                        format!("Check failed: ({r1}) and ({r2}) do not have the same proportion."),
                    ));
                }
                let prod = r1.numerator().mul(r2.denominator());
                StmtNote::Inline(format!(
                    "OK: {} * {} == {} * {} (both {prod})",
                    r1.numerator(),
                    r2.denominator(),
                    r2.numerator(),
                    r1.denominator(),
                ))
            }
        };
        self.checks_passed = self.checks_passed.saturating_add(1);
        Ok(note)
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
                let mut trace = Vec::new();
                let final_val =
                    self.eval_repeat(*line, times, start, var, body, Some(&mut trace))?;
                Ok((final_val, StmtNote::Lines(trace)))
            }
            ArithExpr::Simplify { line, inner } => match self.eval_arith(inner)? {
                Value::Ratio(r) => {
                    let sign_flipped = r.denominator().is_negative();
                    let (reduced, dropped) = r.simplify();
                    let note = if dropped == Count::one() {
                        if sign_flipped {
                            format!("= {reduced} (normalized sign)")
                        } else {
                            format!("= {reduced} (already reduced)")
                        }
                    } else if sign_flipped {
                        format!("= {reduced} (dropped factor: {dropped}, normalized sign)")
                    } else {
                        format!("= {reduced} (dropped factor: {dropped})")
                    };
                    Ok((Value::Ratio(reduced), StmtNote::Inline(note)))
                }
                other => Err(LangError::at(
                    *line,
                    format!("`simplify` expects a ratio, but got ({other})."),
                )),
            },
            ArithExpr::Add { line, left, right } | ArithExpr::Sub { line, left, right } => {
                let is_add = matches!(expr, ArithExpr::Add { .. });
                let op_sym = if is_add { "+" } else { "-" };
                let l_val = self.eval_arith(left)?;
                let r_val = self.eval_arith(right)?;
                let resolved_changed =
                    grained_was_converted(left, &l_val) || grained_was_converted(right, &r_val);
                let l_str = if resolved_changed {
                    l_val.to_string()
                } else {
                    String::new()
                };
                let r_str = if resolved_changed {
                    r_val.to_string()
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
                    if let Some(dir) = d.direction() {
                        note.push_str(&format!(" (direction: {dir})"));
                    }
                }
                Ok((val, StmtNote::Inline(note)))
            }
            ArithExpr::Div { .. } => {
                let val = self.eval_arith(expr)?;
                let note = if let Value::Ratio(r) = &val {
                    let (_, factor) = r.simplify();
                    if factor > Count::one() {
                        format!("= {r} (unreduced, common factor: {factor})")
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
                    if let Some(dir) = d.direction() {
                        note.push_str(&format!(" (direction: {dir})"));
                    }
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
        let saved = self.bindings.get(var).cloned();
        let mut step_err: Option<LangError> = None;
        let mut step_idx = 0u64;
        let max_shown = 12u64;

        let final_val = repeat(&count, initial, |cur| {
            if step_err.is_some() {
                return cur;
            }
            self.bindings.insert(var.to_string(), cur.clone());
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

        match saved {
            Some(prev) => {
                self.bindings.insert(var.to_string(), prev);
            }
            None => {
                self.bindings.remove(var);
            }
        }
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
        match expr {
            ArithExpr::Int { line, digits } => {
                let c = Count::parse(digits).map_err(|e| LangError::at(*line, e.message))?;
                Ok(Value::Amount(Amount::bare(c)))
            }
            ArithExpr::Grained {
                line,
                digits,
                factors,
            } => {
                let count = Count::parse(digits).map_err(|e| LangError::at(*line, e.message))?;
                let mut unit = Unit::bare();
                for (name, exp) in factors {
                    let single = Unit::of(name)
                        .and_then(|u| u.pow(*exp))
                        .map_err(|e| LangError::at(*line, e.message))?;
                    unit = unit
                        .pair(&single)
                        .map_err(|e| LangError::at(*line, e.message))?;
                }
                if let Some(table) = &self.grain_table {
                    let (base_unit, scale) = table
                        .resolve_unit(&unit)
                        .map_err(|e| LangError::at(*line, e.message))?;
                    Ok(Value::Amount(Amount::of(count.mul(&scale), base_unit)))
                } else {
                    Ok(Value::Amount(Amount::of(count, unit)))
                }
            }
            ArithExpr::Var { line, name } => self.bindings.get(name).cloned().ok_or_else(|| {
                LangError::at(*line, format!("Variable \"{name}\" is not defined."))
            }),
            ArithExpr::Pos { line, inner } => match self.eval_arith(inner)? {
                Value::Amount(a) => Ok(Value::Difference(Difference::from(&a))),
                Value::Difference(d) => Ok(Value::Difference(d)),
                Value::Ratio(r) => Ok(Value::Ratio(r)),
                other => Err(LangError::at(
                    *line,
                    format!("Cannot apply unary '+' to ({other})."),
                )),
            },
            ArithExpr::Neg { line, inner } => match self.eval_arith(inner)? {
                Value::Amount(a) => Ok(Value::Difference(Difference::from(&a).negate())),
                Value::Difference(d) => Ok(Value::Difference(d.negate())),
                Value::Ratio(r) => Ok(Value::Ratio(r.negate())),
                other => Err(LangError::at(*line, format!("Cannot negate ({other})."))),
            },
            ArithExpr::Add { line, left, right } => {
                let l = self.eval_arith(left)?;
                let r = self.eval_arith(right)?;
                apply_add(*line, l, r)
            }
            ArithExpr::Sub { line, left, right } => {
                let l = self.eval_arith(left)?;
                let r = self.eval_arith(right)?;
                apply_sub(*line, l, r)
            }
            ArithExpr::Mul { line, left, right } => {
                let l = self.eval_arith(left)?;
                let r = self.eval_arith(right)?;
                match (l, r) {
                    (Value::Amount(a), Value::Amount(b)) => {
                        if let Some(c) = as_bare_count(&a) {
                            Ok(Value::Amount(b.scale(&c)))
                        } else if let Some(c) = as_bare_count(&b) {
                            Ok(Value::Amount(a.scale(&c)))
                        } else {
                            Err(LangError::at(
                                *line,
                                format!(
                                    "Scaling with '*' requires one bare count; to combine units use `({a}) pair ({b})`."
                                ),
                            ))
                        }
                    }
                    (Value::Amount(a), Value::Difference(d)) => {
                        if let Some(c) = as_bare_count(&a) {
                            Ok(Value::Difference(d.scale(&SignedCount::from_count(c))))
                        } else if as_bare_signed(&d).is_some() {
                            Err(LangError::at(
                                *line,
                                format!(
                                    "Cannot multiply amount ({a}) by signed difference ({d}); amounts are non-negative. Use `(+{a}) * ({d})` for a signed difference."
                                ),
                            ))
                        } else {
                            Err(LangError::at(
                                *line,
                                format!("Cannot scale difference ({d}) by grained amount ({a})."),
                            ))
                        }
                    }
                    (Value::Difference(d), Value::Amount(a)) => {
                        if let Some(c) = as_bare_count(&a) {
                            Ok(Value::Difference(d.scale(&SignedCount::from_count(c))))
                        } else if as_bare_signed(&d).is_some() {
                            Err(LangError::at(
                                *line,
                                format!(
                                    "Cannot multiply signed difference ({d}) by amount ({a}); amounts are non-negative. Use `({d}) * (+{a})` for a signed difference."
                                ),
                            ))
                        } else {
                            Err(LangError::at(
                                *line,
                                format!("Cannot scale difference ({d}) by grained amount ({a})."),
                            ))
                        }
                    }
                    (Value::Difference(d1), Value::Difference(d2)) => {
                        if let Some(s) = as_bare_signed(&d1) {
                            Ok(Value::Difference(d2.scale(&s)))
                        } else if let Some(s) = as_bare_signed(&d2) {
                            Ok(Value::Difference(d1.scale(&s)))
                        } else {
                            Err(LangError::at(
                                *line,
                                format!(
                                    "Scaling a difference with '*' requires one bare signed count, but got ({d1}) and ({d2})."
                                ),
                            ))
                        }
                    }
                    (Value::Ratio(a), Value::Ratio(b)) => Ok(Value::Ratio(
                        a.mul(&b).map_err(|e| LangError::at(*line, e.message))?,
                    )),
                    (Value::Ratio(r), Value::Amount(a)) | (Value::Amount(a), Value::Ratio(r)) => {
                        let rhs = diff_to_unit_ratio(&Difference::from(&a), *line)?;
                        Ok(Value::Ratio(
                            r.mul(&rhs).map_err(|e| LangError::at(*line, e.message))?,
                        ))
                    }
                    (Value::Ratio(r), Value::Difference(d))
                    | (Value::Difference(d), Value::Ratio(r)) => {
                        let rhs = diff_to_unit_ratio(&d, *line)?;
                        Ok(Value::Ratio(
                            r.mul(&rhs).map_err(|e| LangError::at(*line, e.message))?,
                        ))
                    }
                    (a, b) => Err(LangError::at(
                        *line,
                        format!("Cannot multiply ({a}) and ({b})."),
                    )),
                }
            }
            ArithExpr::Pair { line, left, right } => {
                let l = self.eval_arith(left)?;
                let r = self.eval_arith(right)?;
                match (l, r) {
                    (Value::Amount(a), Value::Amount(b)) => Ok(Value::Amount(
                        a.pair(&b).map_err(|e| LangError::at(*line, e.message))?,
                    )),
                    (a, b) => Err(LangError::at(
                        *line,
                        format!("`pair` expects two amounts, but got ({a}) and ({b})."),
                    )),
                }
            }
            ArithExpr::Div { line, left, right } => {
                let l = self.eval_arith(left)?;
                let r = self.eval_arith(right)?;
                match (l, r) {
                    (Value::Ratio(a), Value::Ratio(b)) => Ok(Value::Ratio(
                        a.divide(&b).map_err(|e| LangError::at(*line, e.message))?,
                    )),
                    (Value::Ratio(a), Value::Amount(b)) => {
                        let rhs = diff_to_unit_ratio(&Difference::from(&b), *line)?;
                        Ok(Value::Ratio(
                            a.divide(&rhs)
                                .map_err(|e| LangError::at(*line, e.message))?,
                        ))
                    }
                    (Value::Ratio(a), Value::Difference(d)) => {
                        let rhs = diff_to_unit_ratio(&d, *line)?;
                        Ok(Value::Ratio(
                            a.divide(&rhs)
                                .map_err(|e| LangError::at(*line, e.message))?,
                        ))
                    }
                    (Value::Amount(a), Value::Amount(b)) => {
                        self.eval_ratio_div(*line, left, Difference::from(&a), Difference::from(&b))
                    }
                    (Value::Difference(d), Value::Amount(b)) => {
                        self.eval_ratio_div(*line, left, d, Difference::from(&b))
                    }
                    (Value::Amount(a), Value::Difference(d)) => {
                        self.eval_ratio_div(*line, left, Difference::from(&a), d)
                    }
                    (Value::Difference(d1), Value::Difference(d2)) => {
                        self.eval_ratio_div(*line, left, d1, d2)
                    }
                    (a, b) => Err(LangError::at(
                        *line,
                        format!("Cannot form ratio ({a}) / ({b})."),
                    )),
                }
            }
            ArithExpr::Measure { line, total, step } => {
                let t = self.eval_arith(total)?;
                let s = self.eval_arith(step)?;
                let Value::Amount(step_amt) = s else {
                    return Err(LangError::at(
                        *line,
                        format!("Measuring step must be a positive amount, but got ({s})."),
                    ));
                };
                let m = match t {
                    Value::Amount(a) => measure(a, &step_amt),
                    Value::Difference(d) => measure(d, &step_amt),
                    other => {
                        return Err(LangError::at(
                            *line,
                            format!("Cannot measure ({other}); expected an amount or difference."),
                        ));
                    }
                }
                .map_err(|e| LangError::at(*line, e.message))?;
                Ok(Value::Measurement(m))
            }
            ArithExpr::Simplify { line, inner } => match self.eval_arith(inner)? {
                Value::Ratio(r) => Ok(Value::Ratio(r.simplify().0)),
                other => Err(LangError::at(
                    *line,
                    format!("`simplify` expects a ratio, but got ({other})."),
                )),
            },
            ArithExpr::Direction { line, inner } => match self.eval_arith(inner)? {
                Value::Difference(d) => Ok(Value::Direction(d.direction())),
                Value::Ratio(r) => Ok(Value::Direction(Some(r.direction()))),
                other => Err(LangError::at(
                    *line,
                    format!("`direction` expects a difference or ratio, but got ({other})."),
                )),
            },
            ArithExpr::Apply {
                line,
                change,
                target,
            } => {
                let c = self.eval_arith(change)?;
                let t = self.eval_arith(target)?;
                match (c, t) {
                    (Value::Difference(diff), Value::Amount(amt)) => Ok(Value::Amount(
                        amt.apply(&diff)
                            .map_err(|e| LangError::at(*line, e.message))?,
                    )),
                    (c, t) => Err(LangError::at(
                        *line,
                        format!(
                            "`apply` expects a difference and an amount, but got ({c}) and ({t})."
                        ),
                    )),
                }
            }
            ArithExpr::Repeat {
                line,
                times,
                start,
                var,
                body,
            } => self.eval_repeat(*line, times, start, var, body, None),
        }
    }

    fn eval_ratio_div(
        &self,
        line: usize,
        left_ast: &ArithExpr,
        num: Difference,
        den: Difference,
    ) -> LangResult<Value> {
        if den.is_zero() {
            return Err(LangError::at(line, "Ratio denominator cannot be zero."));
        }
        let Some((den_unit, den_count)) = den.single_term() else {
            return Err(LangError::at(
                line,
                format!("Ratio denominator ({den}) must be a single-grain quantity."),
            ));
        };
        if num.is_zero() {
            let top_unit = self.zero_literal_unit(left_ast, line)?;
            return Ok(Value::Ratio(
                Ratio::rate(0i64, den_count.clone(), top_unit, den_unit.clone())
                    .map_err(|e| LangError::at(line, e.message))?,
            ));
        }
        Ok(Value::Ratio(
            Ratio::between(num, den).map_err(|e| LangError::at(line, e.message))?,
        ))
    }

    fn zero_literal_unit(&self, expr: &ArithExpr, line: usize) -> LangResult<Unit> {
        match expr {
            ArithExpr::Grained { factors, .. } => {
                let mut unit = Unit::bare();
                for (name, exp) in factors {
                    let single = Unit::of(name)
                        .and_then(|u| u.pow(*exp))
                        .map_err(|e| LangError::at(line, e.message))?;
                    unit = unit
                        .pair(&single)
                        .map_err(|e| LangError::at(line, e.message))?;
                }
                if let Some(table) = &self.grain_table {
                    let (base_unit, _) = table
                        .resolve_unit(&unit)
                        .map_err(|e| LangError::at(line, e.message))?;
                    Ok(base_unit)
                } else {
                    Ok(unit)
                }
            }
            ArithExpr::Pos { inner, .. } | ArithExpr::Neg { inner, .. } => {
                self.zero_literal_unit(inner, line)
            }
            _ => Ok(Unit::bare()),
        }
    }

    // -------------------------------------------------------------------------
    // Layer 0 Space & Proof execution
    // -------------------------------------------------------------------------

    fn exec_space(&mut self, decl: &SpaceDecl) -> LangResult<()> {
        if self.spaces.contains_key(&decl.name) {
            return Err(LangError::at(
                decl.line,
                format!("Space \"{}\" is already declared.", decl.name),
            ));
        }
        let mut space = match &decl.extends {
            Some(parent_name) => {
                let Some(parent) = self.spaces.get(parent_name) else {
                    return Err(LangError::at(
                        decl.line,
                        format!(
                            "Cannot extend space \"{parent_name}\" because it is not declared."
                        ),
                    ));
                };
                parent.extend(&decl.name)
            }
            None => Space::new(&decl.name),
        };

        for item in &decl.items {
            match item {
                SpaceItem::Kinds { line, names } => {
                    for k in names {
                        space
                            .add_kind(k)
                            .map_err(|e| LangError::at(*line, e.message))?;
                    }
                }
                SpaceItem::Symbols { line, names, kind } => {
                    for sym in names {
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

        self.spaces.insert(decl.name.clone(), space);
        Ok(())
    }

    fn exec_proof(&mut self, decl: &ProofDecl) -> LangResult<()> {
        let Some(space) = self.spaces.get(&decl.space_name) else {
            return Err(LangError::at(
                decl.line,
                format!("Proof references undeclared space \"{}\".", decl.space_name),
            ));
        };
        let title = decl
            .goals
            .iter()
            .map(|g| format!("({})", format_proof_claim(g, space, &decl.vars)))
            .collect::<Vec<_>>()
            .join(" and ");
        let mut script = ProofScript::new(title);
        for (vname, vkind) in &decl.vars {
            script
                .add_var(vname, vkind)
                .map_err(|e| LangError::at(decl.line, e.message))?;
        }
        for numbered in &decl.steps {
            script.push(lower_step(numbered, &decl.vars, false)?);
        }
        let verified = verify_proof(space, &script).map_err(|e| {
            let line = e
                .step
                .and_then(|s| decl.steps.get(s.saturating_sub(1)))
                .map_or(decl.line, |ns| ns.line);
            LangError::at(line, e.to_string())
        })?;
        verify_written_claims(space, &decl.vars, &decl.steps, verified.steps())?;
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
                            format_proof_claim(claim, space, &decl.vars),
                            item.from_step,
                            item.from_step,
                            step.fact().format_in(space),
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
                        format_proof_claim(goal, space, &decl.vars),
                    ),
                ));
            }
        }
        self.proofs.push(verified);
        Ok(())
    }
}

fn apply_add(line: usize, left: Value, right: Value) -> LangResult<Value> {
    match (left, right) {
        (Value::Amount(a), Value::Amount(b)) => Ok(Value::Amount(a.add(&b))),
        (Value::Difference(a), Value::Difference(b)) => Ok(Value::Difference(a.add(&b))),
        (Value::Ratio(a), Value::Ratio(b)) => Ok(Value::Ratio(
            a.add(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Difference(d), Value::Amount(a)) => Err(LangError::at(
            line,
            format!(
                "Cannot mix signed difference ({d}) with non-negative amount ({a}): use `apply ({d}) to ({a})` for an amount, or `({d}) + (+{a})` for a signed difference."
            ),
        )),
        (Value::Amount(a), Value::Difference(d)) => Err(LangError::at(
            line,
            format!(
                "Cannot mix non-negative amount ({a}) with signed difference ({d}): use `apply ({d}) to ({a})` for an amount, or `(+{a}) + ({d})` for a signed difference."
            ),
        )),
        (a, b) => Err(LangError::at(line, format!("Cannot add ({a}) and ({b})."))),
    }
}

fn apply_sub(line: usize, left: Value, right: Value) -> LangResult<Value> {
    match (left, right) {
        (Value::Amount(a), Value::Amount(b)) => Ok(Value::Difference(a.difference(&b))),
        (Value::Difference(a), Value::Difference(b)) => Ok(Value::Difference(a.sub(&b))),
        (Value::Ratio(a), Value::Ratio(b)) => Ok(Value::Ratio(
            a.sub(&b).map_err(|e| LangError::at(line, e.message))?,
        )),
        (Value::Difference(d), Value::Amount(a)) => Err(LangError::at(
            line,
            format!(
                "Cannot subtract non-negative amount ({a}) from signed difference ({d}): write `({d}) - (+{a})` for a signed difference."
            ),
        )),
        (Value::Amount(a), Value::Difference(d)) => Err(LangError::at(
            line,
            format!(
                "Cannot subtract signed difference ({d}) from non-negative amount ({a}): write `(+{a}) - ({d})` for a signed difference."
            ),
        )),
        (a, b) => Err(LangError::at(
            line,
            format!("Cannot subtract ({b}) from ({a})."),
        )),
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

fn as_bare_count(amount: &Amount) -> Option<Count> {
    if amount.is_zero() {
        return Some(Count::zero());
    }
    let (unit, count) = amount.single_term()?;
    if unit.is_bare() {
        Some(count.clone())
    } else {
        None
    }
}

fn as_bare_signed(diff: &Difference) -> Option<SignedCount> {
    if diff.is_zero() {
        return Some(SignedCount::zero());
    }
    let (unit, count) = diff.single_term()?;
    if unit.is_bare() {
        Some(count.clone())
    } else {
        None
    }
}

fn diff_to_unit_ratio(diff: &Difference, line: usize) -> LangResult<Ratio> {
    if diff.is_zero() {
        return Ratio::new(0i64, 1i64).map_err(|e| LangError::at(line, e.message));
    }
    let Some((unit, count)) = diff.single_term() else {
        return Err(LangError::at(
            line,
            format!("Expected a single-grain quantity for ratio operation, got ({diff})."),
        ));
    };
    Ratio::rate(count.clone(), 1i64, unit.clone(), Unit::bare())
        .map_err(|e| LangError::at(line, e.message))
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

fn lower_step(
    numbered: &NumberedStep,
    vars: &BTreeMap<String, String>,
    in_contradiction: bool,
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
                lowered_steps.push(lower_step(sub, vars, true)?);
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
