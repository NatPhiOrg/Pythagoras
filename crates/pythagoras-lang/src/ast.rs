//! Abstract syntax tree for `.ptg` files (Layer 2).

use core::fmt;
use std::collections::BTreeMap;

use pythagoras_core::Notation;

/// A complete parsed `.ptg` program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// Top-level statements in source order.
    pub statements: Vec<Stmt>,
}

/// One top-level statement in a `.ptg` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    /// A `grains { ... }` unit-conversion block.
    Grains {
        /// 1-based source line.
        line: usize,
        /// Base and derived grain declarations.
        decls: Vec<GrainDecl>,
    },
    /// A `let name = expr` binding.
    Let {
        /// 1-based source line.
        line: usize,
        /// Variable name.
        name: String,
        /// Right-hand expression.
        expr: ArithExpr,
    },
    /// A pure function definition (`define f(x) = ...` or `define f(x) { ... }`).
    DefineFn {
        /// 1-based source line.
        line: usize,
        /// Function name.
        name: String,
        /// Parameter names.
        params: Vec<String>,
        /// Optional local `let` bindings inside a block body.
        locals: Vec<(usize, String, ArithExpr)>,
        /// Final returned expression.
        body: ArithExpr,
    },
    /// An exact finite 2D algebraic extension (`define i as i^2 = -1`).
    DefineExt {
        /// 1-based source line.
        line: usize,
        /// Declared generator symbol name (e.g. `"i"`, `"dx"`, `"t"`).
        symbol: String,
        /// Integer or rational `k` in `symbol^2 = k` (stored as text, e.g. `"-1"`, `"0"`, `"2"`, `"3/4"`).
        square_law: String,
    },
    /// A `show expr` explicit output statement (optional alias for a bare expression).
    Show {
        /// 1-based source line.
        line: usize,
        /// Expression to print.
        expr: ArithExpr,
    },
    /// A bare top-level expression (`3a + 4a`, `f(4 + dx)`) evaluated and printed by `ptg run`.
    Expr {
        /// 1-based source line.
        line: usize,
        /// Expression to evaluate and print.
        expr: ArithExpr,
    },
    /// A `check ...` exact verification assertion.
    Check {
        /// 1-based source line.
        line: usize,
        /// Checked condition.
        check: CondExpr,
    },
    /// A zero-law algebraic `space "Name" { ... }` declaration.
    Space(SpaceDecl),
    /// A `prove (...) in "Space" { ... }` block.
    Proof(ProofDecl),
}

/// One declaration inside a `grains { ... }` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrainDecl {
    /// `base px`
    Base {
        /// 1-based source line.
        line: usize,
        /// Base grain name.
        name: String,
    },
    /// `1mm = 1000px` or `1cm = 10mm`
    Derived {
        /// 1-based source line.
        line: usize,
        /// Derived unit name (e.g. `"mm"`).
        name: String,
        /// Whole-number multiplier (e.g. `"1000"`).
        factor: String,
        /// Already-declared target unit name (e.g. `"px"`).
        of_unit: String,
    },
}

/// An exact comparison or proportion test used inside `if <cond> then ... else ...` and `check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CondExpr {
    /// `left == right`
    Equal(ArithExpr, ArithExpr),
    /// `left != right`
    NotEqual(ArithExpr, ArithExpr),
    /// `left < right`
    Less(ArithExpr, ArithExpr),
    /// `left <= right`
    LessEq(ArithExpr, ArithExpr),
    /// `left > right`
    Greater(ArithExpr, ArithExpr),
    /// `left >= right`
    GreaterEq(ArithExpr, ArithExpr),
    /// `same_proportion(left, right)`
    SameProportion(ArithExpr, ArithExpr),
}

/// An arithmetic expression evaluated by Layer 1 (`pythagoras-arith`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArithExpr {
    /// Bare whole number (e.g. `47`, `0`).
    Int {
        /// 1-based source line.
        line: usize,
        /// Base-10 whole digits.
        digits: String,
    },
    /// Glued grained quantity (e.g. `3a`, `47mm`, `12px^2`).
    Grained {
        /// 1-based source line.
        line: usize,
        /// Base-10 whole digits.
        digits: String,
        /// Unit factors `(grain_name, positive_exponent)`.
        factors: Vec<(String, u32)>,
    },
    /// Variable reference (e.g. `total`, `speed`).
    Var {
        /// 1-based source line.
        line: usize,
        /// Variable name.
        name: String,
    },
    /// Explicit upward signed difference (`+4a`, `+4px`).
    Pos {
        /// 1-based source line.
        line: usize,
        /// Inner expression.
        inner: Box<ArithExpr>,
    },
    /// Unary negation (`-47mm`, `-x`).
    Neg {
        /// 1-based source line.
        line: usize,
        /// Inner expression.
        inner: Box<ArithExpr>,
    },
    /// Addition (`a + b`).
    Add {
        /// 1-based source line.
        line: usize,
        /// Left operand.
        left: Box<ArithExpr>,
        /// Right operand.
        right: Box<ArithExpr>,
    },
    /// Directed difference / subtraction (`a - b`).
    Sub {
        /// 1-based source line.
        line: usize,
        /// Left operand.
        left: Box<ArithExpr>,
        /// Right operand.
        right: Box<ArithExpr>,
    },
    /// Multiplication (`3 * 4px`, `3px * 4px`, `r1 * r2`).
    Mul {
        /// 1-based source line.
        line: usize,
        /// Left operand.
        left: Box<ArithExpr>,
        /// Right operand.
        right: Box<ArithExpr>,
    },
    /// Exact unreduced ratio or ratio division (`47px / 10tick`, `20 / 40`).
    Div {
        /// 1-based source line.
        line: usize,
        /// Numerator operand.
        left: Box<ArithExpr>,
        /// Denominator operand.
        right: Box<ArithExpr>,
    },
    /// Exact positive whole-number exponentiation (`2^10`, `(3px)^2`, `(1/2 + 1x/3)^5`).
    Pow {
        /// 1-based source line.
        line: usize,
        /// Base expression.
        base: Box<ArithExpr>,
        /// Positive bare whole-number exponent (`>= 1`).
        exp: Box<ArithExpr>,
    },
    /// Exact Euclidean measurement (`measure 47mm by 10mm`).
    Measure {
        /// 1-based source line.
        line: usize,
        /// Total to measure.
        total: Box<ArithExpr>,
        /// Measuring step.
        step: Box<ArithExpr>,
    },
    /// Opt-in alignment of matching-unit terms onto their least common denominator (`combine r`).
    Combine {
        /// 1-based source line.
        line: usize,
        /// Ratio expression.
        inner: Box<ArithExpr>,
    },
    /// Opt-in combination and full numeric simplification of a ratio (`simplify r`).
    Simplify {
        /// 1-based source line.
        line: usize,
        /// Ratio expression.
        inner: Box<ArithExpr>,
    },
    /// Explicit cancellation of a specific numeric and/or unit factor from a ratio
    /// (`cancel 10 in r`, `cancel 1tick in r`, `cancel 10tick in r`).
    Cancel {
        /// 1-based source line.
        line: usize,
        /// Positive single-grain (or bare) amount to cancel from top and bottom.
        factor: Box<ArithExpr>,
        /// Target ratio expression.
        ratio: Box<ArithExpr>,
    },
    /// Three-way direction of a difference or ratio (`direction diff`).
    Direction {
        /// 1-based source line.
        line: usize,
        /// Difference or ratio expression.
        inner: Box<ArithExpr>,
    },
    /// Apply a signed difference to an amount (`apply diff to amount`).
    Apply {
        /// 1-based source line.
        line: usize,
        /// Difference expression.
        change: Box<ArithExpr>,
        /// Target amount expression.
        target: Box<ArithExpr>,
    },
    /// Bounded repetition (`repeat 5 times from 0mm with x -> x + 10mm`).
    Repeat {
        /// 1-based source line.
        line: usize,
        /// Whole repetition count.
        times: Box<ArithExpr>,
        /// Starting value.
        start: Box<ArithExpr>,
        /// Loop state variable name.
        var: String,
        /// Next-step expression.
        body: Box<ArithExpr>,
    },
    /// Pure conditional (`if cond then a else b`).
    If {
        /// 1-based source line.
        line: usize,
        /// Comparison condition.
        cond: Box<CondExpr>,
        /// Expression evaluated when true.
        then_branch: Box<ArithExpr>,
        /// Expression evaluated when false.
        else_branch: Box<ArithExpr>,
    },
    /// Pure function call (`f(x, y)`).
    Call {
        /// 1-based source line.
        line: usize,
        /// Function name.
        name: String,
        /// Evaluated arguments.
        args: Vec<ArithExpr>,
    },
    /// Finite 0-based list literal (`[1px, 2px, 3px]`).
    List {
        /// 1-based source line.
        line: usize,
        /// Ordered elements.
        items: Vec<ArithExpr>,
    },
    /// 0-based list indexing (`v[0]`, `cells[i]`).
    Index {
        /// 1-based source line.
        line: usize,
        /// Target list expression.
        target: Box<ArithExpr>,
        /// Non-negative 0-based offset.
        index: Box<ArithExpr>,
    },
    /// Inclusive integer range (`0 to 4` -> `[0, 1, 2, 3, 4]`).
    Range {
        /// 1-based source line.
        line: usize,
        /// Inclusive start whole number.
        start: Box<ArithExpr>,
        /// Inclusive end whole number.
        end: Box<ArithExpr>,
    },
    /// Property accessor `<prop> of <expr>` (`count of v`, `indices of v`, `sum of v`,
    /// `steps of m`, `remainder of m`, `base of z`, `<ext_sym> of z`).
    PropOf {
        /// 1-based source line.
        line: usize,
        /// Property or extension symbol name.
        prop: String,
        /// Target expression.
        inner: Box<ArithExpr>,
    },
    /// Element-wise list transform (`map v with x -> x + 10px`).
    Map {
        /// 1-based source line.
        line: usize,
        /// Input list.
        list: Box<ArithExpr>,
        /// Element variable name.
        var: String,
        /// Transform expression.
        body: Box<ArithExpr>,
    },
    /// Pairwise list combiner (`zip u, v with (x, y) -> x * y`).
    Zip {
        /// 1-based source line.
        line: usize,
        /// Left list.
        left: Box<ArithExpr>,
        /// Right list.
        right: Box<ArithExpr>,
        /// Left element variable name.
        left_var: String,
        /// Right element variable name.
        right_var: String,
        /// Combiner expression.
        body: Box<ArithExpr>,
    },
}

/// A declared Layer 0 algebraic space in `.ptg`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceDecl {
    /// 1-based source line.
    pub line: usize,
    /// Space name.
    pub name: String,
    /// Optional parent space name (`starts with "..."`).
    pub extends: Option<String>,
    /// Declarations inside `{ ... }`.
    pub items: Vec<SpaceItem>,
}

/// One declaration inside `space "Name" { ... }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpaceItem {
    /// `kind Path, Effect`
    Kinds {
        /// 1-based source line.
        line: usize,
        /// Kind names.
        names: Vec<String>,
    },
    /// `symbols: flip_A, flip_B : Path`
    Symbols {
        /// 1-based source line.
        line: usize,
        /// Symbol names.
        names: Vec<String>,
        /// Assigned kind.
        kind: String,
    },
    /// `op infix then : (Path, Path) -> Path`
    Op {
        /// 1-based source line.
        line: usize,
        /// Display notation (`Call`, `Infix`, or `Prefix`).
        notation: Notation,
        /// Operation name.
        name: String,
        /// Input kind names.
        inputs: Vec<String>,
        /// Output kind name.
        output: String,
    },
    /// `rule ...` or `distinct ...`
    Rule {
        /// 1-based source line.
        line: usize,
        /// Rule name.
        name: String,
        /// Declared placeholder variables and kinds.
        vars: BTreeMap<String, String>,
        /// Optional `if` conditions (empty for unconditional rules).
        conditions: Vec<SpaceClaim>,
        /// `then` conclusion.
        conclusion: SpaceClaim,
    },
}

/// An equality or distinctness claim in a `.ptg` space rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpaceClaim {
    /// `left = right`
    Equal(SpaceExpr, SpaceExpr),
    /// `left != right`
    Distinct(SpaceExpr, SpaceExpr),
}

/// A parsed symbolic expression inside a `space` or `proof` block.
///
/// Identifiers are resolved to either `Expression::Variable` or `Expression::Symbol`
/// once the enclosing space and variable scope are known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpaceExpr {
    /// A symbol or variable name (for example `0`, `1`, `A`, `flip_A`, `3a`).
    Atom(String),
    /// A prefix unary operation (for example `-(e2 · e1)`).
    Prefix {
        /// Operation name.
        op: String,
        /// Operand.
        arg: Box<SpaceExpr>,
    },
    /// A binary infix operation (for example `flip_A then flip_B`).
    Infix {
        /// Operation name.
        op: String,
        /// Left operand.
        left: Box<SpaceExpr>,
        /// Right operand.
        right: Box<SpaceExpr>,
    },
    /// A call-style operation (for example `effect(flip_A then flip_B)`).
    Call {
        /// Operation name.
        op: String,
        /// Argument list.
        args: Vec<SpaceExpr>,
    },
}

impl fmt::Display for SpaceExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Atom(name) => write!(f, "{name}"),
            Self::Prefix { op, arg } => write!(f, "{op}{arg}"),
            Self::Infix { op, left, right } => write!(f, "({left} {op} {right})"),
            Self::Call { op, args } => {
                let rendered: Vec<String> = args.iter().map(ToString::to_string).collect();
                write!(f, "{op}({})", rendered.join(", "))
            }
        }
    }
}

/// Format a list of grained unit factors such as `[("px", 2)]` -> `"px^2"`.
pub(crate) fn format_unit_factors(factors: &[(String, u32)]) -> String {
    factors
        .iter()
        .map(|(name, exp)| {
            if *exp == 1 {
                name.clone()
            } else {
                format!("{name}^{exp}")
            }
        })
        .collect::<Vec<_>>()
        .join("·")
}

/// A `prove <goal> [and <goal> ...] in "<Space>" [for (...)] { ... Conclusion: ... }` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofDecl {
    /// 1-based source line.
    pub line: usize,
    /// Machine-checked goal claims that the proof steps must establish.
    pub goals: Vec<ProofClaim>,
    /// Active space name.
    pub space_name: String,
    /// Optional free schematic variables (`for (A: Amount, B: Amount)`).
    pub vars: BTreeMap<String, String>,
    /// Ordered numbered proof steps.
    pub steps: Vec<NumberedStep>,
    /// Explicit `Conclusion:` citations at the end of the proof.
    pub conclusions: Vec<ConclusionItem>,
}

/// One concluding citation inside `Conclusion:` at the end of a `prove` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConclusionItem {
    /// 1-based source line.
    pub line: usize,
    /// Optional restated goal claim (present in expanded proofs, omitted in compact form).
    pub claim: Option<ProofClaim>,
    /// 1-based step number inside the proof that established this goal.
    pub from_step: usize,
}

/// Reference to a prior fact inside a proof: either a 1-based derived step number
/// or the `assumption` starting condition of an enclosing `by contradiction` block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepRef {
    /// A 1-based derived step number (`1`, `2`, ...).
    Number(usize),
    /// The `assuming ...` starting condition of the current `by contradiction` block.
    Assumption,
}

/// One numbered proof step in a `.ptg` proof block.
///
/// Supports both:
/// - **Expanded (human-readable):** `1. <claim>  by <reason>`
/// - **Compact (machine/terse):** `1. by <reason>`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberedStep {
    /// 1-based source line.
    pub line: usize,
    /// Explicit step number written by the user (`1.`, `2.`, ...).
    pub number: usize,
    /// Optional written claim on this step (when present, verified against Layer 0).
    pub claim: Option<ProofClaim>,
    /// The logical justification after `by`.
    pub reason: ProofReason,
}

/// What a proof goal or numbered proof step claims to establish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProofClaim {
    /// `left = right`
    Equal(SpaceExpr, SpaceExpr),
    /// `left != right`
    Distinct(SpaceExpr, SpaceExpr),
    /// `left has same structure as right`
    SameStructure(SpaceExpr, SpaceExpr),
    /// `left has different structure from right`
    DifferentStructure(SpaceExpr, SpaceExpr),
    /// `contradiction`
    Contradiction,
}

/// Why a numbered proof step holds (the clause following `by`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProofReason {
    /// `by same` (with explicit claim `X = X`) or compact `by same (X)`.
    Same(Option<SpaceExpr>),
    /// `by flip <ref>` (symmetry)
    Flip(StepRef),
    /// `by chain <ref>, <ref>` (transitivity)
    Chain(StepRef, StepRef),
    /// `by replace <op> (<ref>, ...)` (congruence)
    Replace {
        /// Operation name.
        op: String,
        /// Referenced steps.
        steps: Vec<StepRef>,
    },
    /// `by <rule> [(A = <expr>, ...)] [because <ref>, ...]`
    ByRule {
        /// Rule name.
        rule: String,
        /// Variable bindings.
        bindings: BTreeMap<String, SpaceExpr>,
        /// Prior steps proving conditions.
        because_of: Vec<StepRef>,
    },
    /// `by tree` (direct expression-tree inspection)
    Tree,
    /// `by arithmetic` (verified concrete Layer 1 arithmetic calculation in `"GRA"` / `"RZA"`)
    Arithmetic,
    /// `by conflict <equal_ref>, <distinct_ref>` (non-contradiction)
    Conflict(StepRef, StepRef),
    /// `by contradiction assuming <left> = <right> { 1. ... }`
    Contradiction {
        /// The starting assumption (`left = right`) negated from the goal `left != right`.
        assumption_left: SpaceExpr,
        /// Right side of the starting assumption.
        assumption_right: SpaceExpr,
        /// Derived steps starting at `1.` (referencing the assumption as `assumption`).
        steps: Vec<NumberedStep>,
    },
}
