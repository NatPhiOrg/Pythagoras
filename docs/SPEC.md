# Project Pythagoras (`ptg`) — Specification (v0.1, Layers 0–2)

This specification defines the exact, implementation-independent rules of **Project Pythagoras** (`ptg` CLI, `.ptg` source files). It grows lockstep with the crates in this workspace so every rule in the spec is tested by code.

- **Current coverage:** Layer 0 — the Zero-Law Algebraic Floor (`pythagoras-core`); Layer 1 — Grained Arithmetic (`pythagoras-arith`); Layer 2 — the `.ptg` Language & CLI (`pythagoras-lang` / `ptg`).
- **Planned next layer:** Layer 3 (`pythagoras-engine`).

---

## 1. Design Principles

1. **Zero floating-point arithmetic.** No `f32`, `f64`, or decimal approximations exist anywhere in the language, verifier, or compute engine.
2. **Human-friendly expressions.** Every keyword, proof step, display form, and error message uses plain English rather than cryptic academic or compiler abbreviations.
3. **Clear parentheses.** Compound sub-expressions inside infix operations are always parenthesized when displayed — `(A then B) then C` vs. `A then (B then C)` — so grouping is never ambiguous, especially when associativity is not declared.
4. **Zero hidden laws.** At Layer 0, neither associativity nor commutativity is assumed. Every algebraic law must be explicitly declared inside a `Space`.

---

## 2. Layer 0: The Zero-Law Algebraic Floor (`pythagoras-core`)

### 2.1 Expressions & Tree Structure
Every expression is a finite discrete tree built from three forms:

- **Symbol** (`0`, `1`, `a`, `e1`) — a concrete named constant belonging to a declared `Kind`.
- **Variable** (`A`, `B`, `X`) — a typed placeholder used inside general rules and proofs.
- **Combine** (`op(arg_1, ..., arg_n)`) — applying a declared operation to an ordered list of finite expressions.

Comparing two expressions' **tree structure** directly inspects how they were built—with zero algebraic rules:

- Two expressions have the **same tree structure** if and only if they have the exact same tree shape, operation names, and leaves.
- Otherwise they have **different tree structures**. Grouping and argument order are preserved exactly: `(A then B) then C` and `A then (B then C)` have different tree structures, and `A + B` and `B + A` have different tree structures.

Tree structure is completely separate from value equality (`=`) and value distinctness (`!=`) inside a space. Two expressions with different tree structures—like `3a + 4a` and `4a + 3a`—can still be proved to have the same value in a space that declares an order rule, without any contradiction.

### 2.2 Spaces
A **`Space`** is a named algebraic setting declaring:

- **Kinds** — named discrete types (for example `Amount`, `Difference`, `Rotation`).
- **Symbols** — concrete constants, each assigned one declared kind.
- **Operations** — named functions with a fixed list of input kinds, one output kind, and a display notation (`Call`, `Infix` for 2 inputs, or `Prefix` for 1 input).
- **Rules** — one uniform structure covering all declared laws over typed placeholder variables:
  - an optional list of `if` conditions (each a `Claim::Equal` or `Claim::Distinct`; empty for unconditional rules), and
  - one `then` conclusion (`Claim::Equal` for equality rules, `Claim::Distinct` for distinctness rules).
  - Unconditional equality (`add_rule`), unconditional distinctness (`add_distinct`), and conditional `if ... then ...` laws (`add_if_then`, such as cancellation `if A + C = B + C, then A = B`) all share one rule namespace.

A new `Space` begins completely empty. A space may inherit declarations from a parent space via `extend`, or start fresh with zero inherited laws.

### 2.3 The Minimal Logical Floor (Proof Steps)
Every proof is a finite sequence of numbered steps (`step 1`, `step 2`, ...) inside a `Space`. Each step produces one verified **`Fact`** (`Equal`, `Distinct`, `SameStructure`, `DifferentStructure`, or `Contradiction`) using only these rules:

| Plain-English Step | Logical Operation | What It Establishes |
|---|---|---|
| `Same(X)` | Reflexivity | `X = X` |
| `Flip(step)` | Symmetry | Swaps the two sides of a previous `Equal`, `Distinct`, `SameStructure`, or `DifferentStructure` step |
| `Chain(s1, s2)` | Transitivity | From `X = Y` and `Y = Z` gives `X = Z`; from `X = Y` and `Y != Z` (or `X != Y` and `Y = Z`) gives `X != Z` |
| `Replace(op, [s1..sn])` | Congruence | From `A_i = B_i` gives `op(A_1..A_n) = op(B_1..B_n)` |
| `ByRule(name, bindings, because_of)` | Rule Application | Applies any declared rule (equality, distinctness, or conditional `if ... then ...` once prior `because_of` steps have proved every condition) |
| `SameStructure(X, Y)` | Tree Inspection | Checks that `X` and `Y` share a kind and have the exact same tree structure |
| `DifferentStructure(X, Y)` | Tree Inspection | Checks that `X` and `Y` share a kind and have different tree structures |
| `Contradiction(eq, neq)` | Non-Contradiction | From `X = Y` and `X != Y` (or `Y != X`) establishes a contradiction |
| `ProveDistinct(X, Y, steps)` | Proof by Contradiction | Optional: supposes `X = Y` (referenced as step `0` inside `steps`); runs derived steps `1, 2, ...`, and if a contradiction is reached, establishes `X != Y` |

Key boundaries enforced by Layer 0:
- **Zero-Law Guarantee:** In any space with no declared equality rules, the only equalities that can be proved are identical ones (`X = X`). No operation is ever assumed to allow swapping (commutativity) or regrouping (associativity)—any rearrangement must follow from rules explicitly declared in the active `Space`.
- **Distinctness does not chain with itself:** `X != Y` and `Y != Z` never proves `X != Z`, and `Replace` accepts only `Equal` steps (distinct inputs can still produce equal outputs).
- **Tree structure never contradicts value equality:** `Contradiction` accepts only `Equal` paired with `Distinct`. Proving that `A + B` and `B + A` have different tree structures while also proving `A + B = B + A` is completely normal.
- **Arithmetic lives in Layer 1:** Absence vs. presence (`0 != 1`) and cancellation are declared explicitly in Layer 1 (`pythagoras-arith`), not baked into Layer 0.

### 2.4 Verified Proof Records
When a proof passes verification, the checker returns a sealed **`VerifiedProof`** record:
- It is read-only after verification and keeps a snapshot of the exact `Space` and proof variables under which it was checked.
- Every verified step stores both its proved `Fact` and a plain-English explanation of *why* that step holds.
- If any step in the proof derived an explicit `Contradiction`, proved a direct self-contradiction (`X != X`), or paired conflicting `A = B` and `A != B` facts, the record automatically flags it (`has_contradiction`) and highlights it prominently at the top when rendered so a contradiction can never go unnoticed.

---

## 3. Layer 1: Grained Arithmetic (`pythagoras-arith`)

Layer 1 builds the practical default space for discrete counting, measurement, and exact ratios directly on top of Layer 0. Its algebraic laws (grouping, order, zero identity, cancellation, and `0 != 1`) are declared explicitly in a Layer 0 `Space` rather than hidden at the floor.

### 3.1 Width-Free Whole Numbers (`Count` & `SignedCount`)
- **`Count`** represents any finite non-negative whole number (`0, 1, 2, ...`) with no fixed hardware bit-width ceiling.
- **`SignedCount`** represents any finite signed whole number (`..., -2, -1, 0, 1, 2, ...`) with canonical zero (no `-0`).
- Every operation (`+`, directed `-`, `×`, binary long division `div_rem`, Euclidean division `div_rem_euclid`, and Euclid's `gcd`) uses finite whole-number arithmetic and displays in base-10 whole numbers—never decimal fractions.

### 3.2 Grains, Units & Base-Unit Resolution
- A **`Unit`** pairs base grain names with positive whole-number exponents (`px`, `px^2`, `px·tick`, or the bare dimensionless unit `1`).
- A **`GrainTable`** optionally declares convertible unit families (for example `1mm := 1,000px`, `1cm := 10mm`). Convertible units always resolve down to their finest shared base grain (`1cm` and `10mm` both resolve to `10,000px`; `1cm^2` resolves to `100,000,000px^2`). Zero factors, cyclic definitions, and undeclared unit names (such as typos like `"mn"` instead of `"mm"`) are rejected cleanly.

### 3.3 Amount, Difference & Direction
- **`Direction`** is the three-way outcome `Down`, `Same`, or `Up`.
- **`Amount`** is a strictly non-negative multi-grain quantity (`0`, `0px`, `7a`, `1a + 1b`, `12px^2`):
  - **Every quantity—including zero—keeps its explicit grain:** `0px` stays `0px`, `0px + 0tick` stays `0px + 0tick`, and bare `0` stays dimensionless `0`.
  - **Combination (`+`):** Matching grains add directly (`3a + 4a = 7a`, `0px + 5px = 5px`); different grains stay distinct (`1a + 1b = 1a + 1b`, `0px + 5tick = 0px + 5tick`).
  - **Directed Difference (`-`):** Always returns a lossless `Difference` (`5a - 4a = +1a`, `4a - 5a = -1a`, `4a - 4a = 0a`, `1b - 1a = -1a + 1b`)—never clamping to zero or stripping units.
  - **Scaling (`scale`):** Repeats an amount by a pure `Count` (`3 × 4px = 12px`, `0 × 4px = 0px`).
  - **Pairing (`pair`):** Multiplies counts and pairs units (`3px` paired with `4px` gives `12px^2`; `0px` paired with `0px` gives `0px^2`).
- **`Difference`** is a signed per-grain directed change (`0`, `0px`, `+1a`, `-1a`, `-1a + 1b`), supporting addition, subtraction, scaling, and bilinear pairing (`(-3px) pair (-3px) = +9px^2`):
  - `direction()` returns `Some(Same)` when every present grain is zero, `Some(Up)` when every non-zero grain moved upward (`+2a + 3b`), `Some(Down)` when every non-zero grain moved downward (`-2a - 3b`), and `None` when grains moved in opposing directions (`+2a - 3b`); per-grain directions are available via `direction_of`.
  - `Amount::apply(diff)` applies a `Difference` to an `Amount`, preserving units and succeeding when every grain stays non-negative and failing cleanly otherwise.
- *(Algebraic note: over independent base grains `G`, `Amount` forms the polynomial semiring `N[G]` and `Difference` forms the signed polynomial ring `Z[G]`, where `GrainTable` resolution is an exact substitution preserving `+`, `-`, and `pair`.)*

### 3.4 Exact Measurement, Unreduced Ratios & Bounded Repetition
- **`measure(total, step)`** performs exact Euclidean division on any single-grain `Amount` or `Difference` by a positive single-grain `step` of the same unit, returning `Measurement { steps, step_unit, remainder }` such that:
  - `total = steps × step + remainder`, and
  - `0 ≤ remainder < step`.
  - Examples: `measure(47mm, 10mm)` → `4` steps, `7mm` leftover; `measure(-47mm, 10mm)` → `-5` steps, `3mm` leftover.
  - Refining every grain through a `GrainTable` keeps `steps` identical and scales `remainder` by the complete unit's multiplier (`cm -> mm` scales by `10`; `cm^2 -> mm^2` scales by `100`).
- **`Ratio`** represents an exact **unreduced** pair `numerator / denominator` (`denominator != 0`) carrying top and bottom `Unit`s (for example `20/40 mm/mm`, `47/10`, `47/10 px/tick`, `10/-5 px/tick`):
  - **Units are never cancelled:** Matching top and bottom units stay intact (`20mm / 40mm` stays `20/40 mm/mm`, never collapsing into a bare count or colliding with `20/40 tick/tick`; `(47px / 10tick) * 10tick` stays `470/10 px·tick/tick`). If you want pure dimensionless math without tracking units, simply work with bare numbers (`20 / 40`, `16 / 25`).
  - Neither common numeric factors nor negative denominator signs are silently altered (`20/40` stays `20/40`; `10/-5` stays `10/-5`). Under stored equality (`==`), ratios with different unreduced denominators or signs—such as `8/6` and `16/12`, `20/40` and `1/2`, or `10/-5` and `-10/5`—are genuinely distinct; they only become identical after an explicit `simplify()` step (which reduces common numeric factors and normalizes negative denominators without touching units, returning `(reduced_ratio, dropped_factor)`). Proportional comparison (`same_proportion` and `compare_proportion`) checks `A × D` against `C × B` directly (accounting for denominator sign) without altering either ratio. Under a `GrainTable`, a ratio like `1cm / 2cm` resolves to `10/20 mm/mm` (proportion survives; raw unreduced pair scales by the unit multiplier).
- **`repeat(times, initial, step_fn)`** runs a finite transition `times` steps, guaranteeing termination whenever `step_fn` terminates.
- **`AlgebraicExt`** constructs exact finite 2D algebraic extensions `base + coeff * symbol` obeying `symbol^2 = square_law` (isomorphic to the 2×2 rational operator matrix `[[a, k*b], [b, a]]`), covering quarter-turns (`i^2 = -1`), tangent/formal derivatives (`eps^2 = 0`), and scaling-swap operators (`t^2 = 2`) with canonically reduced dimensionless `Ratio` components and zero floats.

---

## 4. Layer 2: The `.ptg` Language & CLI (`pythagoras-lang` / `ptg`)

Layer 2 puts one clean, human-readable syntax over both Layer 0 (`pythagoras-core`) and Layer 1 (`pythagoras-arith`), with zero external dependencies and zero floating-point literals.

### 4.1 Syntax Principles
- **Glued grained quantities:** Whole-number counts glue directly to their units (`3a`, `47mm`, `12px^2`, `10tick`). Standalone names (`total`, `speed`, `diff`) are variables.
- **No decimal fractions:** Any decimal literal such as `4.7` is rejected at lex time with a plain-English error suggesting an exact ratio (`47 / 10`) or a finer grain.
- **Curly-brace blocks, parenthesized math, and square-bracket lists:** `{ ... }` opens structural blocks (`grains`, `space`, `prove`, `define`, `by contradiction`), `( ... )` groups expressions, arguments, and proof goals, and `[ ... ]` builds finite 0-based lists (`[1px, 2px, 3px]`).
- **Explicit grouping in zero-law spaces:** Unparenthesized chains of two infix operations (such as `A ★ B ★ C`) inside a `space` or `prove` block are rejected cleanly so associativity is never assumed.

### 4.2 Statements & Commands
- **`grains { ... }`:** Declares base grains (`base px`) and derived conversions (`1mm = 1000px`, `1cm = 10mm`). A file may declare at most one `grains { ... }` block, and it must appear before any `define`, `let`, `show`, or `check` statements so every quantity resolves under the same unit table; undeclared unit typos (including `0mn`) fail immediately.
- **Pure functions & algebraic extensions (`define`):**
  - `define f(x, y) = ...` (or multi-step `define f(x, y) { let ...; expr }`): strictly pure, non-recursive functions statically checked at definition time for free names, arity, acyclicity, and declared grains. File-level `let` bindings are immutable so functions never change meaning later in a file.
  - `define t as t^2 = k`: declares a finite 2D algebraic operator (`i^2 = -1`, `eps^2 = 0`, `t^2 = 2`) tracked in a dedicated generator registry strictly disjoint from physical grains, with exact `Ratio` components read by name (`base of z`, `eps of formal`, `i of z`).
- **Arithmetic, comparisons, conditionals & 0-based lists:**
  - `let`, `show`, `+`, `-`, unary `+` / `-` (explicit upward/downward `Difference`s kept strictly separate from non-negative `Amount`s), `*`, `pair` (on both `Amount`s and `Difference`s), `/`, `measure ... by ...`, `simplify`, `direction`, `apply ... to ...`, bounded `repeat N times from ... with x -> ...`.
  - Pure conditionals `if <cond> then <a> else <b>` and exact `check` assertions share one condition grammar supporting `==`, `!=`, `<`, `<=`, `>`, `>=`, and `same_proportion(...)`. All comparisons require matching value kinds (preventing silent cross-type traps like `i * i != -1`).
  - Finite 0-based lists `[ ... ]` (step offsets matching `0 <= remainder < N`, shared in O(1)), subscript lookup `v[i]`, inclusive range `a to b`, element-wise `+`/`-`, `map ... with x -> ...`, `zip a, b with (x, y) -> ...`, and plain-English accessors (`count of v`, `indices of v`, `sum of v`, `steps of m`, `remainder of m`, `base of z`, `<sym> of z`).
- **Calculations vs. Symbolic Proofs:** `check` evaluates Layer 1 arithmetic directly, while `prove ... in "Space"` checks purely symbolic derivations from that space's declared laws in Layer 0 (reporting direct and assumption-independent conflicts, not general satisfiability). Connecting evaluated arithmetic into Layer 0 via checkable calculation witnesses is a planned future layer.
- **Spaces & readable/compact proofs:** `space "Name"` (with optional `starts with "Parent"` and built-in `"Grained Arithmetic"`), declaring `kind`, `symbols:` (`a, b, c : Kind`, one line per kind), `op` (`infix`, `prefix`, `call`), `rule` (unconditional or `if ... then ...`), and `distinct`. Opening `{` may sit inline or on its own aligned line.
  - Every proof opens with machine-checked goal(s): `prove (<goal>) [and (<goal>) ...] in "<Space>" [for (...)]`, and closes with an explicit `Conclusion:` citing which line established each goal (`Conclusion: (<goal>) from line <n>` or compact `Conclusion: from <n>`).
  - Steps support both **expanded** (`<n>. <claim>  by <reason>`, with natural prepositions like `by flip on line 1`, `by chain on (assumption, line 2)`, `by conflict on lines 4, 5`, `because of line 3`) and **compact** (`<n>. by <reason>`) forms.
  - Contradiction subproofs separate the starting condition (`assuming <left> = <right>`) cleanly before `{ ... }`, so derived steps inside `{ ... }` begin at `1.` and refer to the starting condition as `assumption`.
- **CLI (`ptg`):**
  - `ptg` / `ptg repl` — starts an interactive discrete math & proof session for The Pythagoras Project.
  - `ptg run <file.ptg>` — runs calculations, checks assertions, and prints verified proofs.
  - `ptg check <file.ptg>` — verifies syntax, assertions, and proofs cleanly.
  - `ptg expand <file.ptg>` — verifies and expands both regular arithmetic (inline evaluated values, unit conversions, simplify factors, and `repeat` step traces) and proofs (aligned two-column claims, `Conclusion:` lines, and an automatic `# Terms & Rules Used` glossary).
  - `ptg compact <file.ptg>` — verifies and compresses code and proofs into terse machine-compact `.ptg`.
