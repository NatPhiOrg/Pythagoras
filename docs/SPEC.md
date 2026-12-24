# The Pythagoras Project (`ptg`) — Specification (v0.1, Layers 0–2)

This specification defines the exact, implementation-independent rules of **The Pythagoras Project** (`ptg` CLI, `.ptg` source files). It grows lockstep with the crates in this workspace so every rule in the spec is tested by code.

- **Current coverage:** Layer 0 — the Zero-Law Algebraic Floor (`pythagoras-core`); Layer 1 — Grained Arithmetic (`pythagoras-arith`); Layer 2 — the `.ptg` Language & CLI (`pythagoras-lang` / `ptg`).
- **Planned next layer:** Layer 3 (`pythagoras-engine`).

---

## 1. Design Principles

1. **Integers, ratios of integers, and exact algebra.** Every calculation is built strictly from exact whole numbers, exact ratios of integers, explicit units, and finite algebraic rules. No floating-point numbers (like `f32` or `f64`) or decimal approximations exist anywhere in the language, verifier, or compute engine.
2. **Zero hidden laws.** At Layer 0, neither associativity nor commutativity is assumed. Every algebraic law must be explicitly declared inside a `Space`.
3. **Preserve distinctions—never silently collapse them.** Every measured quantity keeps its grain (even at zero), and every ratio keeps both its numeric denominator and its units until you explicitly choose to cancel or simplify them.
4. **Human-friendly expressions.** Every keyword, proof step, display form, and error message uses plain English rather than cryptic academic or compiler abbreviations.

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
  - **Multiplication (`*`):** Multiplies counts and combines units (`3 * 4px = 12px` scales within the same unit; `3px * 4px = 12px^2` and `0px * 0px = 0px^2` form compound units).
- **`Difference`** is a signed per-grain directed change (`0`, `0px`, `+1a`, `-1a`, `-1a + 1b`), supporting addition, subtraction, and multiplication (`3 * (-4px) = -12px`, `(-3px) * (-3px) = +9px^2`):
  - `direction()` returns `Some(Same)` when every present grain is zero, `Some(Up)` when every non-zero grain moved upward (`+2a + 3b`), `Some(Down)` when every non-zero grain moved downward (`-2a - 3b`), and `None` when grains moved in opposing directions (`+2a - 3b`); per-grain directions are available via `direction_of`.
  - `Amount::apply(diff)` applies a `Difference` to an `Amount`, preserving units and succeeding when every grain stays non-negative and failing cleanly otherwise.
- *(Algebraic note: over independent base grains `G`, `Amount` forms the polynomial semiring `N[G]` and `Difference` forms the signed polynomial ring `Z[G]`, where `GrainTable` resolution is an exact substitution preserving `+`, `-`, and `*`.)*

### 3.4 Exact Measurement, Unreduced Ratios & Bounded Repetition
- **`measure(total, step)`** performs exact Euclidean division on any single-grain `Amount` or `Difference` by a positive single-grain `step` of the same unit, returning `Measurement { steps, step_unit, remainder }` such that:
  - `total = steps × step + remainder`, and
  - `0 ≤ remainder < step`.
  - Examples: `measure(47mm, 10mm)` → `4` steps, `7mm` leftover; `measure(-47mm, 10mm)` → `-5` steps, `3mm` leftover.
  - Refining every grain through a `GrainTable` keeps `steps` identical and scales `remainder` by the complete unit's multiplier (`cm -> mm` scales by `10`; `cm^2 -> mm^2` scales by `100`).
- **`Ratio`** represents an exact **unreduced** pair `numerator / denominator` (`denominator != 0`) carrying top and bottom `Unit`s (for example `20/40 mm/mm`, `47/10`, `47/10 px/tick`, `10/-5 px/tick`):
  - Neither common numeric factors, negative denominator signs, nor matching units are ever silently altered (`20/40` stays `20/40`; `10/-5` stays `10/-5`; `20mm / 40mm` stays `20/40 mm/mm`).
  - Under stored equality (`==`), ratios with different unreduced denominators, signs, or units—such as `8/6` and `16/12`, `20/40` and `1/2`, `10/-5` and `-10/5`, or `20/40 mm/mm` and `20/40 tick/tick`—are genuinely distinct.
  - Proportional comparison (`same_proportion` and `compare_proportion`) checks `A × D` against `C × B` directly (accounting for denominator sign) on matching-unit ratios without altering either ratio. Under a `GrainTable`, a ratio like `1cm / 2cm` resolves to `10/20 mm/mm` (proportion survives; raw unreduced pair scales by the unit multiplier).
- **`repeat(times, initial, step_fn)`** runs a finite transition `times` steps, guaranteeing termination whenever `step_fn` terminates.

### 3.5 Why Units and Factors Never Cancel Silently (`cancel` & `simplify`)
Conventional math silently cancels matching units (`mm / mm → 1`, `px·tick / tick → px`) and silently reduces fractions (`20/40 → 1/2`). Both shortcuts throw away real information and hide modeling assumptions:
- **Hidden rate assumptions:** Multiplying a measured speed by a duration—`(47px / 10tick) * 10tick`—produces `470/10 px·tick/tick`. Collapsing `tick/tick` into `px` so you can add a static `5px` is not a free identity; it explicitly assumes that the rate held constant across those ticks.
- **Hidden dimensional collapse:** Turning `20mm / 40mm` into bare `20/40` makes a ratio of lengths indistinguishable from a ratio of times (`20tick / 40tick`) or a geometric spread (`16px^2 / 25px^2`), allowing unrelated domains to mix silently.
- **Hidden resolution loss:** Reducing `20/40` to `1/2` discards the fact that the measurement was taken out of `40` grains rather than `2`.

Pythagoras keeps every numeric factor and every unit intact by default. When you decide that a specific factor, unit, or both no longer matter in your model, you declare that exact step with **`cancel <amount> in <ratio>`** (`Ratio::cancel` in Layer 1):
- **Cancel only a unit:** `cancel 1tick in ((47px / 10tick) * 10tick)` → `470/10 px`
- **Cancel only a numeric factor (partial simplification):** `cancel 10 in (20 / 40)` → `2/4` (reduces by `10` without collapsing all the way to `1/2`)
- **Cancel both together:** `cancel 10tick in ((47px / 10tick) * 10tick)` → `47/1 px` (now directly combinable with `+ 5px`)
- **Explicitly drop matching units to a bare ratio:** `cancel 1mm in (20mm / 40mm)` → `20/40` (or `cancel 20mm` → `1/2`), making the choice to leave the dimensional world explicit and visible in the code (and resolution-invariant under `grains { ... }`).

If you want pure bare numbers without tracking units in the first place, simply write bare numbers (`20 / 40`, `16 / 25`). For full numeric reduction to lowest terms (with positive denominator, never touching units), use **`simplify r`** (`Ratio::simplify`, which returns both the reduced ratio and the dropped factor).

### 3.6 Exact Paired-Number Systems (for √2, `i`, and Algebraic Calculus): `AlgebraicExt`
Values like `√2`, `i`, and derivatives (`eps`) do not need infinite decimals, limits, or a continuum—they are completely explained by exact integer ratios and one algebraic rule.

In geometry, working directly with squared areas (quadrance, `px^2`) and area ratios (spread, `px^2/px^2`) solves triangles and grids without ever taking a square root. When an equation works directly with `√2`, `i`, or derivatives, **`AlgebraicExt`** stores every value as an exact **pair of ratios** `a + b * t` and applies one rule during multiplication: wherever `t^2` appears, replace it with the chosen integer `k`.

One simple rule (`define t as t^2 = k`) builds three exact systems purely from integers, ratios, and algebra:
- **`t^2 = 2` (exact `√2`):** Captures every algebraic relation involving `√2` using only integer ratios—for example `(3 + 2*t) * (3 - 2*t) = 1` and `(3*t) * (3*t) = 18`—with zero infinite decimals.
- **`i^2 = -1` (exact complex arithmetic):** On a 2D grid, turning a point a quarter-turn (90°) maps `(1, 0) → (0, 1)` and `(0, 1) → (-1, 0)`, so two quarter-turns flip the sign—which is literally `i^2 = -1`. In 2×2 matrix form, multiplying by `a + b*i` applies the exact discrete turn-and-scale matrix `[[a, -b], [b, a]]` to `(x, y)` with zero trigonometry and zero rounding error.
- **`eps^2 = 0` (algebraic calculus without limits):** For any polynomial or rational formula `f(x)`, evaluating `f(x + eps)` produces `f(x) + f'(x) * eps` in a single finite calculation with zero limits, zero `h → 0`, and total precision (automatically obeying the sum, product, quotient, and chain rules). For example, plugging `4 + eps` into `x * x` yields `16 + 8*eps`, giving the exact derivative `8` while keeping it distinct from the actual single-grain step `5^2 - 4^2 = +9`.

These symbolic pairs stay strictly separate from measurement grains (`px`, `mm`, `tick`), and keep their ratio components reduced to lowest terms so repeated multiplications never blow up denominators. Dividing by a non-zero element whose determinant `c^2 - k * d^2` is zero (such as `3*eps` when `eps^2 = 0`) is rejected cleanly as non-invertible.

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
  - `define t as t^2 = k`: declares a paired-number rule (`i^2 = -1`, `eps^2 = 0`, `t^2 = 2`) kept strictly separate from measurement grains, with exact components read by name (`base of z`, `eps of formal`, `i of z`).
- **Arithmetic, comparisons, conditionals & 0-based lists:**
  - `let`, `show`, `+`, `-`, unary `+` / `-` (explicit upward/downward `Difference`s kept strictly separate from non-negative `Amount`s), `*`, `/`, `measure ... by ...`, `simplify`, `cancel <amount> in <ratio>`, `direction`, `apply ... to ...`, bounded `repeat N times from ... with x -> ...`.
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
