# The Pythagoras Project (`ptg`) — Specification (v0.1, Layers 0–2)

This specification defines the exact, implementation-independent rules of **The Pythagoras Project** (`ptg` CLI, `.ptg` source files). It grows lockstep with the crates in this workspace so every rule in the spec is tested by code.

- **Current coverage:** Layer 0 — the Zero-Law Algebraic Floor (`pythagoras-core`); Layer 1 — Grained Arithmetic (`pythagoras-arith`); Layer 2 — the `.ptg` Language & CLI (`pythagoras-lang` / `ptg`).
- **Planned next layer:** Layer 3 (`pythagoras-engine`).

---

## 1. Design Principles

1. **Integers, ratios of integers, and exact algebra.** Every calculation is built strictly from exact integers, ratios of integers, explicit units, and finite algebraic rules. No floating-point numbers (like `f32` or `f64`) or decimal approximations exist anywhere in the language, verifier, or compute engine.
2. **Explicit mathematical setting, zero hidden algebraic laws.** Pythagoras operates inside a clearly declared setting of stable, immutable values and a simple logic with zero assumed algebraic laws. At Layer 0, neither associativity, commutativity, identity elements, nor cancellation is assumed—every algebraic law must be explicitly declared inside a `Space`.
3. **Preserve distinctions—never silently collapse them.** Every measured quantity keeps its grain (even at zero), and every ratio keeps both its numeric denominator and its units until you explicitly choose to cancel or simplify them.
4. **Human-friendly expressions.** Every keyword, proof step, display form, and error message uses plain English rather than academic terms or compiler abbreviations.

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

Tree structure is completely separate from value equality (`=`) and value distinctness (`!=`) inside a space. Two expressions with different tree structures—like `3a + 4a` and `4a + 3a`—can still be proved to have the same value in a space that declares an order rule, without any contradiction. Note that `tree` facts containing free variables compare the current written syntax as stated (before substitution), whereas concrete expressions compare their exact tree shapes.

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

### 2.3 Our Logical Laws (Proof Steps)
Every proof is a finite sequence of numbered steps (`step 1`, `step 2`, ...) inside a `Space`. Only basic logical laws sit at the floor—each step produces one verified **`Fact`** (`Equal`, `Distinct`, `SameStructure`, `DifferentStructure`, or `Contradiction`) using only these rules:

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
| `External(id, claim)` | External Premise | Generic hook for a higher-layer checker (such as Layer 1 arithmetic), accepted only through `verify_proof_with_external`: type-checks a ground `Equal`/`Distinct` claim with no free variables and records `(id, fact)` in `VerifiedProof::external_premises()` |

Key boundaries enforced by Layer 0:
- **Zero-Algebraic-Law Guarantee:** In any space with no declared equality rules, pure Layer 0 verification (`verify_proof`, which rejects external premises) can only prove identical equalities (`X = X`). No operation is ever assumed to allow swapping (commutativity) or regrouping (associativity)—any rearrangement must follow from rules explicitly declared in the active `Space`.
- **Distinctness does not chain with itself:** `X != Y` and `Y != Z` never proves `X != Z`, and `Replace` accepts only `Equal` steps (distinct inputs can still produce equal outputs).
- **Tree structure never contradicts value equality:** `Contradiction` accepts only `Equal` paired with `Distinct`. Proving that `A + B` and `B + A` have different tree structures while also proving `A + B = B + A` is completely normal.
- **Arithmetic spaces live above Layer 0:** `pythagoras-arith` runs standalone with zero dependency on `pythagoras-core`; the built-in `"Grained Arithmetic"` symbolic space (declaring grouping, order, zero identity, cancellation, and `0 != 1`) is provided by `pythagoras-lang`, not baked into Layer 0. Because `+` lives in that declared space rather than the algebraic floor, other symbolic spaces can freely define non-commutative, non-associative, or idempotent operations (`x ⊕ x = x`) without ever colliding with count cancellation.

### 2.4 Verified Proof Records
When a proof passes verification, the checker returns a sealed **`VerifiedProof`** record:
- It is read-only after verification and keeps a snapshot of the exact `Space` and proof variables under which it was checked.
- Every verified step stores both its proved `Fact` and a plain-English explanation of *why* that step holds.
- If any step in the proof derived an explicit `Contradiction`, proved a direct self-contradiction (`X != X`), paired conflicting `A = B` and `A != B` facts, or contained a contradiction subproof whose conflict did not use its assumption, the record automatically flags it (`has_contradiction`) and reports the exact step locations via `contradiction_warnings()`. In the CLI, `ptg check` and `ptg run` print a contradiction alert with those exact step locations and exit non-zero, and `ptg expand` prints `# WARNING:` lines above the proof so a contradiction can never go unnoticed. Contradiction checks inspect each proof on its own. A passing check means every step follows validly from the space's declared rules and any verified arithmetic steps—it does not guarantee that a custom space's own rules are free of hidden conflicts.

---

## 3. Layer 1: Grained Arithmetic (`pythagoras-arith`)

Layer 1 (`pythagoras-arith`) implements the standalone exact discrete arithmetic engine—width-free integers, recorded-domain grained quantities, exact measurement, unreduced ratios, and paired-number extensions—with zero dependency on `pythagoras-core`. In `.ptg`, Layer 2 (`pythagoras-lang`) pairs this engine with the Layer 0 proof checker and provides the built-in `"Grained Arithmetic"` symbolic space.

### 3.1 Width-Free Integers (`Count` & `SignedCount`)
- **`Count`** represents any finite non-negative whole number (`0, 1, 2, ...`) with no fixed hardware bit-width ceiling.
- **`SignedCount`** represents any finite signed integer (`..., -2, -1, 0, 1, 2, ...`) with canonical zero (no `-0`).
- Every operation (`+`, directed `-`, `×`, binary long division `div_rem`, Euclidean division `div_rem_euclid`, and Euclid's `gcd`) uses finite integer arithmetic and displays in base-10 integers—never decimal fractions.

### 3.2 Grains, Units & Base-Unit Resolution
- A **`Unit`** pairs base grain names with checked positive `u32` whole-number exponents (`px`, `px^2`, `px·tick`, or the bare dimensionless unit `1`), while the integer counts themselves have no fixed bit-width ceiling.
- A **`GrainTable`** optionally declares convertible unit families (for example `1mm := 1,000px`, `1cm := 10mm`). Convertible units always resolve down to their finest shared base grain—the highest-resolution count (`1cm` and `10mm` both resolve to `10,000px`, so `1cm = 10mm` holds cleanly and substitution can never force `1 = 10`; `1cm^2` resolves to `100,000,000px^2`). Zero factors, cyclic definitions, and undeclared unit names (such as typos like `"mn"` instead of `"mm"`) are rejected cleanly.

### 3.3 Amount, Difference & Direction
- **`Direction`** is the three-way outcome `Down`, `Same`, or `Up`.
- **`Amount`** is a strictly non-negative multi-grain quantity (`0`, `0px`, `7a`, `1a + 1b`, `12px^2`), and **`Difference`** is a signed per-grain directed change that always displays a leading `+` or `-` sign (`+0`, `+0px`, `+1a`, `-1a`, `+0px + 2tick`, `-1a + 1b`) so every `Difference` stays visually distinct from `Amount`:
  - **Absent vs. zero grains:** `1px` means *one pixel, with ticks absent*. `1px + 0tick` means *one pixel and zero ticks* (`tick` is explicitly recorded at count `0`). Every quantity—including zero—keeps its recorded units (`0px` stays `0px`, `4a - 4a = +0a`, `0px + 0tick` stays `0px + 0tick`, and bare `0` stays dimensionless `0`).
  - **Combination (`+`):** Matching grains add directly (`3a + 4a = 7a`, `0px + 5px = 5px`); different grains stay distinct and union their recorded units (`1a + 1b = 1a + 1b`, `0px + 5tick = 0px + 5tick`, `0 + 1px = 0 + 1px`).
  - **Why independent grains cannot collapse into one bare number:** No encoding into a single bare counter (whole, signed, or rational) can preserve both distinctness and ordinary addition across two independent grains `a` and `b`. Suppose `1a` maps to `m = p/d` and `1b` maps to `n = q/d` for integers `p, q` and common denominator `d > 0` (not both zero). Then `q*m - p*n = 0`. Separating the positive and negative terms of that integer relation (and adding `1a + 1b` to both sides if needed so every count is positive) produces two distinct grained amounts with the exact same bare counter value (for example, if `1 apple → 3` and `1 orange → 5`, then `5 apples` and `3 oranges` both collide at `15`). Keeping grains first-class preserves both identity and combination directly.
  - **Directed Difference (`-`):** Always returns a lossless `Difference` (`5a - 4a = +1a`, `4a - 5a = -1a`, `4a - 4a = +0a`, `1b - 1a = -1a + 1b`)—never clamping to zero or stripping units. Applying `A - B` back to `B` obeys `apply (A - B) to B == A + Z(B)`, which reconstructs `A` identically whenever `B`'s recorded units are a subset of `A`'s.
  - **Multiplication (`*`):** Multiplies counts and combines units (`3 * 4px = 12px`, `3px * 4px = 12px^2`, `0px * 0px = 0px^2`, `(-3px) * (-3px) = +9px^2`).
  - **Domain zeros & exact cancellation:** Multiplying any quantity `A` by bare `0` extracts `A`'s exact zero with the same recorded units (`Z(A) = 0 * A`, for example `0 * (3px + 7tick) = 0px + 0tick`). Local zeros obey `A + Z(A) == A`, `Z(A) + Z(A) == Z(A)`, `Z(A + B) == Z(A) + Z(B)`, `Z(A * B) == Z(A) * Z(B)`, and unit containment (`A`'s recorded units are a subset of `B`'s iff `Z(A) + Z(B) == Z(B)`). Under stored equality (`==`):
    - **Additive cancellation with recorded zeros:** `A + C == B + C` if and only if `A + Z(C) == B + Z(C)` (cancelling `C`'s count while preserving its recorded zero; ordinary `A == B` holds whenever `A` and `B` agree on which of `C`'s units they contain).
    - **Single-unit multiplicative cancellation:** With unrestricted unit exponents, a nonzero quantity `C` cancels out of multiplication (`A * C == B * C => A == B`) if and only if `C` has just one recorded unit. In code, unit exponents are checked 32-bit integers: a single-unit `C` still always cancels, and a few huge-exponent multi-unit multipliers can also cancel simply because any conflicting input would overflow the exponent limit.
  - **Value projection & Layer 0 `"Grained Arithmetic"`:** Dropping zero-valued grains recovers ordinary whole-number / signed polynomial arithmetic (`0 + A = A` and unrestricted `A + C = B + C => A = B`). The built-in Layer 0 `"Grained Arithmetic"` space models this single-domain / value equality, while Layer 1's stored multi-domain quantities keep every recorded zero intact.
  - `direction()` returns `Some(Same)` when every present grain is zero, `Some(Up)` when every non-zero grain moved upward (`+2a + 3b`), `Some(Down)` when every non-zero grain moved downward (`-2a - 3b`), and `None` when grains moved in opposing directions (`+2a - 3b`); per-grain directions are available via `direction_of`.
  - `Amount::apply(diff)` applies a `Difference` to an `Amount`, preserving units and succeeding when every grain stays non-negative and failing cleanly otherwise. Every `Amount` embeds cleanly into `Difference` (`5px → +5px`, `0px + 0tick → +0px + 0tick`) preserving every recorded grain and zero, while converting a `Difference` back into an `Amount` is never automatic—use `apply <diff> to <amount>` to shift an `Amount` with non-negative checking.

### 3.4 Exact Measurement, Unreduced Ratios & Bounded Repetition
- **`measure(total, step)`** performs exact Euclidean division on any single-grain `Amount` or `Difference` by a positive single-grain `step` of the same unit, returning `Measurement { steps, step_unit, remainder }` such that:
  - `total = steps × step + remainder`, and
  - `0 ≤ remainder < step`.
  - Examples: `measure(47mm, 10mm)` → `4` steps, `7mm` leftover; `measure(-47mm, 10mm)` → `-5` steps, `3mm` leftover.
  - Refining every grain through a `GrainTable` keeps `steps` identical and scales `remainder` by the complete unit's multiplier (`cm -> mm` scales by `10`; `cm^2 -> mm^2` scales by `100`).
- **`Ratio`** represents an exact **unreduced** multi-term sum over `(bottom_unit, top_unit, denominator)` records, keeping each numerator count and denominator count glued directly to its own unit and keeping untouched plain quantities separate from explicit denominators (for example `20mm/40mm`, `47/10`, `47px/10tick`, `42/3y`, `1/3 + 2/4`, `33x + 14y + 33/4q`, `16/2 + 4/3 + 1/7 + 8dx/2 + 1dx/3 + 1dx^2/2`):
  - Neither downward reduction (`6/10 → 3/5`), upward common-denominator scaling (`1/2 + 1/3 → 5/6`), negative denominator signs (`10/-5 != -10/5`), nor matching units (`20mm/40mm`) are ever silently altered. Untouched plain quantities sitting next to a ratio never gain a fake `/1` (`11 + 1/5` stays `11 + 1/5`; `33x + 14y + 33/4q` stays `33x + 14y + 33/4q`; `5px + (47px / 10tick) * 20tick` stays `5px + 940px·tick/10tick`).
  - Addition and subtraction accumulate numerators only when both units and recorded denominators match (`1/5 + 2/5 = 3/5`), while distinct denominators stay separate (`1/2 + 1/3` stays `1/2 + 1/3`). Multiplication distributes across all terms (`Plain * Plain = Plain`, `Plain * d = d`, `d * e = de`). Because no denominator is silently scaled during `+` or `*`, addition and multiplication are **commutative and associative, and multiplication distributes over addition, whenever the operations are defined** under stored equality (`==`), independent of operand order or grain names.
  - Division distributes across any multi-term numerator by any single-term non-zero denominator (`(1a + 1b) / 2` → `1a/2 + 1b/2`). Dividing by a proportionally zero sum (`1 / (1/2 - 2/4)`) is rejected as division by zero; dividing by an uncombined multi-denominator sum (`1 / (1/2 + 1/3)`) is rejected cleanly with a prompt to call `combine` or `simplify` first; dividing by a multi-unit sum (`1 / (1a + 1b)`) is rejected cleanly.
  - Under stored equality (`==`), records with different denominators, signs, plain-vs-recorded forms, or units—such as `3/5` and `9/15`, `1/3 + 2/4` and `10/12`, `1/2 - 2/4` and `0/4` and `0/1`, `10/-5` and `-10/5`, `33x` and `33x/1`, or `20mm/40mm` and `20tick/40tick`—are genuinely distinct.
  - Proportional comparison (`same_proportion`, `compare_proportion`, `direction`, and `<`/`<=`/`>`/`>=` on ratios) projects each recorded `(bottom_unit, top_unit)` group to its exact rational value without altering either stored record; therefore `same_proportion(1/3 + 2/4, 5/6)` and `same_proportion(1/2 - 2/4, 0/1)` both hold, `direction (1/2 - 2/4)` is `same`, `direction (1/2 - 1/3)` is `up`, and opposing multi-unit directions return `incomparable` / fail ordering cleanly. Under a `GrainTable`, a ratio like `1cm / 2cm` resolves to `10mm/20mm` (proportion survives; raw unreduced counts scale by the unit multiplier).
- **Exact positive whole-number exponentiation (`^`):** Raises any `Amount`, `Difference`, `Ratio`, or `AlgebraicExt` to a **positive bare `Amount`** exponent (`n >= 1`) by repeated squaring without introducing synthetic `/1` denominators (`p^1 == p`, `p^2 == p * p`, `p^5 == p^2 * p^3` under stored `==`, including mixed plain and recorded terms like `2 + 1/3`). Exponents of `0` (such as `0^0` or `(3px)^0`), grained exponents (`2^(1px)`), signed exponents (`2^-3`), and ratio exponents (`2^(1/2)`) are rejected cleanly so no zero-power convention or unit drop is ever assumed silently. Glued unit powers (`3px^2`) stay distinct from parenthesized quantity powers (`(3px)^2 = 9px^2`), and unparenthesized `5a ^ 4` is rejected with a clear prompt. Layer 0 symbolic spaces remain completely unaffected and may freely declare `^` as any custom operator.
- **`repeat(times, initial, step_fn)`** runs a finite transition `times` whole steps.

### 3.5 Why Units Never Cancel Silently (`cancel`)
Conventional math silently cancels matching units (`mm / mm → 1`, `px·tick / tick → px`) and silently drops common factors (`20/40 → 1/2`). Those shortcuts throw away real information and hide modeling assumptions:
- **Hidden rate assumptions:** Applying an average measured speed `47px / 10tick` to a *different* duration—`(47px / 10tick) * 20tick`—produces `940px·tick/10tick`. Treating that product as a plain distance you can add to `5px` relies on the modeling assumption that the average rate held across the new interval; requiring `cancel` makes the decision to discard the matching `tick/tick` unit explicit rather than silent.
- **Hidden dimensional collapse:** Turning `20mm / 40mm` into bare `20/40` makes a ratio of lengths indistinguishable from a ratio of times (`20tick / 40tick`) or a geometric spread (`16px^2 / 25px^2`), allowing unrelated domains to mix silently.

Pythagoras keeps every unit intact by default. When you decide that a specific factor, unit, or both no longer matter in your model, you declare that exact step with **`cancel <amount> in <ratio>`** (`Ratio::cancel` in Layer 1, requiring the factor to divide every recorded term in the ratio):
- **Cancel only a unit:** `cancel 1tick in ((47px / 10tick) * 20tick)` → `940px/10`
- **Cancel only a numeric factor (partial reduction):** `cancel 10 in (20 / 40)` → `2/4` (reduces by `10` without collapsing all the way to `1/2`)
- **Cancel both together:** `cancel 10tick in ((47px / 10tick) * 20tick)` → `94px/1` (now combinable with `5px` via `combine`)
- **Explicitly drop matching units to a bare ratio:** `cancel 1mm in (20mm / 40mm)` → `20/40` (or `cancel 20mm` → `1/2`), making the choice to leave the dimensional world explicit and visible in the code (and resolution-invariant under `grains { ... }`).

If you want pure bare numbers without tracking units in the first place, simply write bare numbers (`20 / 40`, `16 / 25`).

### 3.6 Why Ratios Never Scale Silently: Scale-Invariance (`combine` & `simplify`)
Suppose you drive through 5 stoplights and hit 3 greens (`3/5`). Conventional fraction arithmetic treats `3/5` as automatically interchangeable with `9/15` (going up) and `6/10` as automatically interchangeable with `3/5` (going down). Both directions rely on a **scale-invariance assumption** that does not come for free:
- **Scaling up (`3/5 → 9/15`, or `combine (3/5 + 1/3) → 14/15`):** You can always construct a common-denominator ratio mathematically (for instance via a pairing table), which does not create new observations. Treating that constructed ratio as equivalent observational evidence—or assuming the observed proportion persists uniformly at a larger scale—is a modeling assumption: driving through 15 stoplights could produce anything from `3/15` to `13/15` even while your first `3/5` remains completely true.
- **Scaling down (`6/10 → 3/5`):** Reducing a ratio preserves the overall proportion while discarding the recorded sample size (`10` vs. `5`) and any subgroup breakdown (for example, `6/10` could have come from `5/5` followed by `1/5`, not two identical halves of `3/5`).

Because a rational number is only *one* abstraction of a recorded ratio—and once you collapse a record into a reduced fraction you cannot reconstruct the original record—Pythagoras keeps denominators separate by default and makes every scale-invariance step explicit:

| Operation | What it does | Assumption declared | Example |
|---|---|---|---|
| `+`, `-`, `*` | Accumulates matching units & denominators; keeps different denominators and plain quantities separate | No scaling up or down | `1/3 + 2/4` → `1/3 + 2/4`<br>`11 + 1/5` → `11 + 1/5` |
| `combine r` | Aligns matching-unit terms onto their least common denominator (leaves single terms like `20/40` unreduced) | Matching-unit ratios can be placed on a common resolution | `combine (1/3 + 2/4)` → `10/12`<br>`combine (1/2 + 1/4)` → `3/4`<br>`combine (1/2 - 2/4)` → `0/4` |
| `simplify r` | Combines matching-unit terms **and** reduces to lowest terms with positive denominators (never cancels units) | Full scale-invariance (upward and downward) | `simplify (1/3 + 2/4)` → `5/6`<br>`simplify (6/10)` → `3/5`<br>`simplify (1/2 - 2/4)` → `0/1` |
| `cancel <amt> in r` | Removes a chosen numeric factor or matching unit from every term | That specific factor or unit no longer matters | `cancel 2 in (6/10)` → `3/5` |
| `same_proportion(a, b)` | Compares exact rational values across matching unit domains without altering either record (used inside `check` or `if`) | Proportional comparison only | `check same_proportion(3/5, 9/15)`<br>`check same_proportion(1/3 + 2/4, 5/6)` |

In repeated polynomial calculations (such as `repeat 11 times from 1/1 with v -> simplify (v * p)`), calling `simplify` inside the loop explicitly chooses reduced rational coefficients to keep both term counts and denominator sizes compact.

**What Layer 1 preserves vs. leaves to higher models:** Layer 1 tracks numerator counts and units, denominator counts and units, plain quantities vs. recorded denominators, and recorded zero domains (including distinguishing `1/2 - 2/4`, `0/2 + 0/4`, `0/4`, `0/1`, and bare `0`). It does not track full observational history—for example, `1/6 + 2/6 = 3/6` shares a denominator count of `6` (not necessarily the same 6 physical objects), and `(1/2) * (1/3) = 1/6` records the resulting denominator `6` rather than its pairing history. In Layer 0 symbolic spaces, not even same-denominator laws hold unless explicitly declared.

### 3.7 Exact Paired-Number Systems (for √2, `i`, and Algebraic Calculus): `AlgebraicExt`
Values like `√2`, `i`, and derivatives (`dx`) do not need infinite decimals, limits, or a continuum—they are completely explained by exact integer ratios and one algebraic rule.

In geometry, working directly with squared distances (quadrance, `px^2`) and squared-distance ratios (spread, `px^2/px^2`) solves triangles and grids without ever taking a square root (while signed differences keep orientation whenever direction matters). When an equation works directly with `√2`, `i`, rational square roots (such as `h^2 = 3/4` for an equilateral altitude), or derivatives, **`AlgebraicExt`** stores every value as an exact **pair of reduced ratios** `a + b * t` and applies one rule during multiplication: wherever `t^2` appears, replace it with the chosen integer or rational `k`.

One simple rule (`define t as t^2 = k`) builds three exact systems purely from integers, ratios, and algebra:
- **`t^2 = 2` (exact `√2`):** Supplies a formal square root of `2` and captures every algebraic relation involving `√2` using only integer ratios—without picking a positive or negative sign (for example `(3 + 2*t) * (3 - 2*t) = 1` and `(3*t) * (3*t) = 18`)—with zero infinite decimals.
- **`i^2 = -1` (exact rational complex arithmetic):** On a 2D grid, turning a point a quarter-turn (90°) maps `(1, 0) → (0, 1)` and `(0, 1) → (-1, 0)`, so two quarter-turns flip the sign—which is literally `i^2 = -1`. In 2×2 matrix form, multiplying by `a + b*i` applies the exact discrete turn-and-scale matrix `[[a, -b], [b, a]]` over rational coordinates `(x, y)` with zero trigonometry and zero rounding error.
- **`dx^2 = 0` (algebraic calculus without limits):** Without dropping any information, treating `1dx` as an ordinary grain gives full polynomial calculus automatically—for example `(4 + 1dx)^2 = 16 + 8dx + 1dx^2` and `(4 + 1dx)^3 = 64 + 48dx + 12dx^2 + 1dx^3` preserve the exact value, every scaled higher derivative (slope `f'(x)`, second-order term `f''(x)/2!`, third-order term `f'''(x)/3!`, and so on), and the exact discrete change for any finite step size in one finite expression (lossless across all polynomial coefficients).
  - Explicitly declaring `dx^2 = 0` chooses first-order truncation (discarding `dx^2` and higher, which also makes division of rational formulas finite wherever every division performed has a non-zero base denominator): evaluating any polynomial or invertible rational formula `f(x)` at `x + dx` yields `f(x) + f'(x) * dx` in a single finite calculation with zero limits, zero `h → 0`, and total precision (automatically obeying the sum, product, quotient, and chain rules). For `x * x` at `4`, `(4 + dx) * (4 + dx)` yields `16 + 8*dx`, giving the exact derivative `8` while keeping it distinct from the actual single-grain step `5^2 - 4^2 = +9`.

These symbolic pairs stay strictly separate from measurement grains (`px`, `mm`, `tick`). Entering `AlgebraicExt` converts ratios into canonical reduced rational coordinates (for example `(2 / 4) + i` stores base `1/2`, removing avoidable common factors during chained multiplications and divisions, though mathematically necessary denominator growth—such as repeatedly squaring `1/2`—still grows as exact arithmetic requires). Extracting components with `base of` or `<sym> of` always returns a `Ratio` (such as `16/1` or `8/1`, even when the denominator is `1`) so every projection has one predictable kind and pastes back as a `Ratio`. Dividing by a non-zero element whose determinant `c^2 - k * d^2` is zero (such as `3*dx` when `dx^2 = 0`) is rejected cleanly as non-invertible.

---

## 4. Layer 2: The `.ptg` Language & CLI (`pythagoras-lang` / `ptg`)

Layer 2 puts one clean, human-readable syntax over both Layer 0 (`pythagoras-core`) and Layer 1 (`pythagoras-arith`), with zero external dependencies and zero floating-point literals.

### 4.1 Syntax Principles
- **Glued grained quantities:** Whole-number counts glue directly to their units (`3a`, `47mm`, `12px^2`, `10tick`). Standalone names (`total`, `speed`, `diff`) are variables.
- **No decimal fractions:** Any decimal literal such as `4.7` is rejected at lex time with a plain-English error suggesting an exact ratio (`47 / 10`) or a finer grain.
- **Curly-brace blocks, parenthesized math, and square-bracket lists:** `{ ... }` opens structural blocks (`grains`, `space`, `prove`, `define`, `by contradiction`), `( ... )` groups expressions, arguments, and proof goals, and `[ ... ]` builds finite 0-based lists (`[1px, 2px, 3px]`).
- **Explicit grouping in zero-law spaces:** Unparenthesized chains of two infix operations (such as `A ★ B ★ C`) inside a `space` or `prove` block are rejected cleanly so associativity is never assumed.

### 4.2 Statements & Commands
- **`grains { ... }`:** Declares base grains (`base px`) and derived conversions (`1mm = 1000px`, `1cm = 10mm`). A file may declare at most one `grains { ... }` block, and it must appear before any calculations (`define`, `let`, bare expressions, `show`, `check`, or arithmetic spaces) so every quantity resolves under the same unit table; undeclared unit typos (including `0mn`) fail immediately. In interactive `ptg>` sessions, use `:reset` to start a fresh environment before declaring a new unit table.
- **Pure functions & algebraic extensions (`define`):**
  - `define f(x, y) = ...` (or multi-step `define f(x, y) { let ...; expr }`): strictly pure, non-recursive functions statically checked at definition time for free names, arity, acyclicity, and declared grains. File-level `let` bindings are immutable so functions never change meaning later in a file.
  - `define t as t^2 = k`: declares a paired-number rule (`i^2 = -1`, `dx^2 = 0`, `t^2 = 2`, `h^2 = 3/4`, for any integer or rational `k`) kept strictly separate from measurement grains (and cannot shadow any grain name already used earlier in the file), with exact components read by name (`base of z`, `dx of formal`, `i of z`).
- **Arithmetic, comparisons, conditionals & 0-based lists:**
  - Bare top-level expressions (`3a + 4a`, `f(4 + dx)`) evaluate and print directly in `.ptg` files just as in `ptg>`; `show <expr>` remains available as an optional explicit output label, while `let` binds quietly.
  - `let`, optional `show`, `+`, `-`, unary `+` / `-` (explicit upward/downward `Difference`s kept strictly separate from non-negative `Amount`s), `*`, `/`, `measure ... by ...`, `combine`, `simplify`, `cancel <amount> in <ratio>`, `direction`, `apply ... to ...`, bounded `repeat N times from ... with x -> ...`.
  - Pure conditionals `if <cond> then <a> else <b>` and exact `check` assertions share one condition grammar supporting `==`, `!=`, `<`, `<=`, `>`, `>=`, and `same_proportion(...)`. All comparisons require matching value kinds (preventing silent cross-type traps like `i * i != -1`).
  - Finite 0-based lists `[ ... ]` (step offsets matching `0 <= remainder < N`, shared in O(1)), subscript lookup `v[i]`, inclusive range `a to b`, element-wise `+`/`-`, `map ... with x -> ...`, `zip a, b with (x, y) -> ...`, and plain-English accessors (`count of v`, `indices of v`, `sum of v`, `steps of m`, `remainder of m`, `base of z`, `<sym> of z`).
- **Calculations & Symbolic Proofs (`by arithmetic`):** `check` evaluates Layer 1 arithmetic directly, while `prove ... in "Space"` verifies Layer 0 symbolic derivations (reporting direct and assumption-independent conflicts, not general satisfiability). Inside `"Grained Arithmetic"` (`"GRA"`), `"Recorded Zero Arithmetic"` (`"RZA"`), or any space starting with one of them, `by arithmetic` bridges verified Layer 1 concrete `Amount` calculations (`+`, `*`, `=`, `!=`) directly into proofs (see §4.3).
- **Spaces & readable/compact proofs:** `space "Name"` (with optional `starts with "Parent"` and built-in `"Grained Arithmetic"` / `"GRA"` and `"Recorded Zero Arithmetic"` / `"RZA"`), declaring `kind`, `symbols:` (`a, b, c : Kind`, one line per kind), `op` (`infix`, `prefix`, `call`), `rule` (unconditional or `if ... then ...`), and `distinct`. Opening `{` may sit inline or on its own aligned line.
  - Every proof opens with machine-checked goal(s): `prove (<goal>) [and (<goal>) ...] in "<Space>" [for (...)]`, and closes with an explicit `Conclusion:` citing which line established each goal (`Conclusion: (<goal>) from line <n>` or compact `Conclusion: from <n>`).
  - Steps support both **expanded** (`<n>. <claim>  by <reason>`, with natural prepositions like `by flip on line 1`, `by chain on (assumption, line 2)`, `by conflict on lines 4, 5`, `because of line 3`) and **compact** (`<n>. by <reason>`) forms.
  - Contradiction subproofs separate the starting condition (`assuming <left> = <right>`) cleanly before `{ ... }`, so derived steps inside `{ ... }` begin at `1.` and refer to the starting condition as `assumption`.
- **CLI (`ptg`):**
  - `ptg` / `ptg repl` — starts an interactive discrete math & proof session for The Pythagoras Project.
  - `ptg run <file.ptg>` — runs calculations, checks assertions, prints verified proofs, and alerts (exiting non-zero) if any proof detects a contradiction. Pure calculation files (zero checks and zero proofs) print only their calculation results; files with checks or proofs also print a verification summary (`No conflicts found within checked proofs.` when proofs were verified).
  - `ptg check <file.ptg>` — verifies syntax, assertions, and proofs cleanly with a summary line, exiting non-zero with exact step locations if any proof detects a contradiction.
  - `ptg expand <file.ptg>` — verifies and expands both regular arithmetic (inline evaluated values, unit conversions, simplify/cancel notes, and `repeat` step traces) and proofs (contradiction `# WARNING:` banners when present, aligned two-column claims, `Conclusion:` lines, and an automatic `# Terms & Rules Used` glossary), preserving the original expressions and check results (subject to the parser depth limit on the resulting file).
  - `ptg compact <file.ptg>` — verifies and compresses code and proofs into terse machine-compact `.ptg` (emitting a warning to stderr if any proof contains a contradiction while keeping stdout clean `.ptg`, and preserving the original expressions and check results subject to the parser depth limit).

### 4.3 Bridging Calculations into Proofs (`by arithmetic`, `"GRA"` & `"RZA"`)
Phase 1 connects Layer 1 concrete `Amount` calculations into Layer 0 proofs without coupling `pythagoras-core` to `pythagoras-arith`:
- **Two reserved built-in arithmetic spaces (and shorthands):**
  - **`"Grained Arithmetic"` (`"GRA"`):** Value equality on grained `Amount`s (ignoring whether zero-valued grains are recorded or absent: `1px = 1px + 0tick`, `0px = 0`, `A + 0 = A`, `0 * A = 0`, and unrestricted `cancel_add`: `if A + C = B + C then A = B`). `"GRA"` also declares `Difference`, `- : (Amount, Amount) -> Difference`, and the projected `Difference`-kinded zero symbol `zero_diff` (`A - A = zero_diff`), keeping `Difference` cleanly typed and separate from `Amount` `0`.
  - **`"Recorded Zero Arithmetic"` (`"RZA"`):** Recorded-zero equality on grained `Amount`s (every zero keeps its recorded unit: `1px != 1px + 0tick`, `0px != 0`, `A + (0 * A) = A`, domain-zero propagation, and recorded-zero `cancel_add`: `if A + C = B + C then A + (0 * C) = B + (0 * C)`).
  - All four space names (`"Grained Arithmetic"`, `"GRA"`, `"Recorded Zero Arithmetic"`, `"RZA"`) and bare identifiers `GRA` / `RZA` are reserved so user declarations can never shadow or redefine them. Ordinary custom spaces (not descending from `"GRA"` or `"RZA"`) retain zero arithmetic authority and keep all names opaque.
- **Concrete literal auto-resolution & frozen grain table:** In any space inheriting `"GRA"` or `"RZA"`, digit-starting `Amount` literals (`0`, `7`, `3mm`, `1cm`, `12px^2`) automatically resolve as `Amount` symbols across rules, goals, steps, assumptions, rule bindings, and `Conclusion:` (validating units against any declared `grains { ... }` table, which is frozen before the first arithmetic space or proof).
- **Explicit ground claims (`by arithmetic`):**
  - Requires an explicit `left = right` or `left != right` claim (kept in both `ptg expand` and `ptg compact`) built strictly from concrete `Amount` literals, `+`, and `*` (no proof variables, no symbolic constants like `x`, and no custom operations).
  - Evaluates both sides in Layer 1 under the frozen grain table and compares them with one unified three-outcome rule: same domain and counts → `=` in both; same nonzero counts with different recorded zero grains → `=` in `"GRA"` and `!=` in `"RZA"`; different nonzero counts → `!=` in both. Any evaluation error (unknown unit, exponent overflow) fails cleanly and supplies neither `=` nor `!=`.
  - Keeps the **exact written syntax trees** on both sides (`1cm = 7mm + 3mm`, not `10000px = 10000px`) so `chain`, `replace`, `cancel_add`, and `by tree` all work seamlessly on the original terms.
  - Passes each verified calculation to Layer 0 via `verify_proof_with_external` with a unique proof-local `Step::External` ID and stores a sealed `ArithmeticWitness` (`id`, `mode`, `left_value`, `right_value`) together with the proof's `arith_mode` and frozen `grain_table` on `CheckedProof` (shown as derived `# ...` comments in `ptg expand`, always recomputed from source on re-parse).
- **What a bridged proof guarantees:** Under a fixed `grains` table and mode (`"GRA"` or `"RZA"`), every accepted `by arithmetic` step states a true calculation in that mode, and every derived conclusion follows validly from those calculations and the space's rules. Symbolic rules describe unbounded arithmetic, while `by arithmetic` only certifies calculations that stay within implementation limits (if a calculation overflows an exponent or fails, it returns an error—never `=` or `!=`). A passing check does not prove that a custom child space's own extra rules are conflict-free; if a proof derives a conflict, `ptg check` alerts with the exact step locations.

---

## 5. Technical Reference (Technical Details)

This section records the exact runtime value kinds, operator precedence, scoping rules, proof-record guarantees, and resource limits enforced by the parser, evaluator, and formatter.

### 5.1 Runtime Value Kinds & Strict Comparison Rules
Every arithmetic expression in `.ptg` evaluates to one of seven distinct runtime kinds, each with a visually distinct printed form:

| Kind | Examples (Printed Form) | Notes |
|---|---|---|
| `Amount` | `0`, `0px`, `7a`, `1a + 1b`, `0px + 0tick` | Non-negative multi-grain quantity; every zero keeps its grain. |
| `Difference` | `+0`, `+0px`, `+1a`, `-1a`, `+0px + 2tick`, `-1a + 1b` | Signed directed change; always displays a leading `+` or `-` sign (and is tagged `(Difference, ...)` in interactive/expanded notes) so it never looks identical to an `Amount`. |
| `Direction` | `down`, `same`, `up`, `incomparable` | Three-way outcome from `direction <expr>` (`incomparable` when multi-grain signs oppose). These are displayed outcomes, not input literals. |
| `Measurement` | `4 step(s) of (10mm) with (7mm) leftover` | Euclidean division result (`steps of` → `Difference`; `remainder of` → `Amount`). |
| `Ratio` | `20/40`, `8/1`, `47px/10tick`, `42/3y`, `1/3 + 2/4`, `33x + 14y + 33/4q` | Unreduced multi-term sum over `(bottom_unit, top_unit, denominator)` records; neither units nor denominators scale or cancel silently. |
| `Extension` | `11 - 10*i`, `16 + 8*dx`, `1 + 0*t` | Canonicalized pair `a + b * t` obeying `t^2 = k`; `base of` and `<sym> of` always return `Ratio`. |
| `List` | `[1px, 2px, 3px]`, `[]` | Finite 0-based ordered list, shared via `Rc<Vec<Value>>` for O(1) indexing. |

**Comparison discipline:**
- `==` and `!=` require **matching value kinds** on both sides (comparing an `Extension` with a bare `Amount` or `Difference`, or a `Ratio` with an `Amount`, is an explicit error rather than silently returning `false`/`true`). For lists of equal length, element kind compatibility is checked across every position without short-circuiting past a kind mismatch.
- `<`, `<=`, `>`, `>=` require matching kinds (`Amount` vs. `Amount`, `Difference` vs. `Difference`, or `Ratio` vs. `Ratio` with matching units). For `Amount` and `Difference`, both sides must share the exact same recorded grain domain (so `0px < 1tick`, `0px < 0tick`, and `1px < 2px + 1tick` all fail cleanly, while `1px + 0tick < 2px + 1tick` succeeds).
- `same_proportion(a, b)` requires two `Ratio`s with matching units and works in both `check` and `if`.
- **Exact widening in arithmetic (`+`, `-`, `*`):** Whenever an operation embeds a value without losing recorded grains, counts, or zeros, arithmetic widens cleanly:
  - `Amount + Amount` and `Amount * Amount` stay `Amount`.
  - Mixing `Amount` with `Difference` in `+`, `-`, or `*` widens to `Difference` (`5px → +5px`, `0px + 0tick → +0px + 0tick`), so `100 - 30 - 20` (`+50`), `(x - h) * (x + h)`, and `(-3) * 4px` (`-12px`) work directly.
  - Mixing `Amount` or `Difference` with `Ratio` keeps untouched plain quantities distinct inside `Ratio` (`11 + 1/5`, `33x + 14y + 33/4q`).
  - Entering a declared `AlgebraicExt` (`i^2 = -1`, `h^2 = 3/4`) is an explicit dimensionless rational projection (canonicalizing components inside that declared algebra).
- **Explicit boundaries (never widened automatically):** Shifting an `Amount` back into a non-negative `Amount` requires `apply <diff> to <amount>` (enforcing `>= 0` on every grain); `repeat`, list indexing, `measure` step, and `cancel` strictly require non-negative `Amount`s; and `==`, `!=`, `<`, `<=`, `>`, `>=` strictly require matching kinds (`+4px == 4px` and `+4px < 5px` are explicit errors).

### 5.2 Arithmetic Operator Precedence & AST Preservation
From lowest to highest precedence in `.ptg` arithmetic expressions:

| Level | Forms | Associativity / Grouping |
|---|---|---|
| 0 (lowest) | `if ... then ... else ...`, `measure ... by ...`, `apply ... to ...`, `cancel ... in ...`, `repeat ...`, `map ...`, `zip ...` | Prefix keyword forms; parenthesized whenever nested inside higher-precedence operators. |
| 1 | `a to b` (inclusive range) | Non-associative. |
| 2 | `+`, `-` | Left-associative; formatter parenthesizes right children at level 2 (preserving exact written grouping like `1/2 + (1/2 + 1/3)`). |
| 3 | `*`, `/` | Left-associative; formatter always parenthesizes right children at level 3 (preserving exact grouping like `2px * (3px / 4tick)`). |
| 4 | unary `+`, unary `-`, `combine`, `simplify`, `direction`, `<prop> of <expr>` | Right-associative prefix forms. |
| 5 | `^` (exact positive whole-number exponentiation, `n >= 1`) | Right-associative (`2^3^2 = 512`, `-2^2 = -4`, `(-2)^2 = +4`); unparenthesized grained bases like `5a ^ 4` are rejected cleanly. |
| 6 (highest) | literals (`47`, `3px`, `3px^2`, `12px·tick`), variables, `f(...)`, `[ ... ]`, `v[i]`, `( ... )` | Atomic & postfix indexing (`·` joins compound unit factors in glued literals). |

### 5.3 Scoping, Immutability, Static Checks & Proof Records
- **Lexical scoping:** Function calls run in a fresh local frame (`globals` + `locals` stack); caller parameters, local `let`s, and `map`/`zip`/`repeat` loop variables never leak into callees.
- **Immutability in `.ptg` files & REPL session locks:** Top-level `let`, local `let`, `define` functions, and `define ... as ...` extensions cannot be rebound in `.ptg` files. In interactive `ptg>` sessions, ordinary `let` bindings and `define` functions may be redefined (note that redefining a function interactively after another function already referenced it can cause call-time cycle or arity checks rather than definition-time errors), while grain tables and declared extension generator laws remain frozen for the session until `:reset` so one printed symbol never carries two conflicting laws at once.
- **Disjoint namespaces:** Algebraic extension generators are tracked in a dedicated registry strictly separate from `grains { ... }` units and `let` bindings; writing a glued literal like `2i` when `i` is a declared generator is rejected with a direct hint (`(2 * i)`), while binding `let z = 1 + i` never collides with a measurement grain `2z`.
- **Static `define` validation:** Every `define f(...)` body is validated at definition time for free variables, defined callees, argument arity, acyclicity (rejecting unused self-recursion), and declared grains—even if `f` is never called.
- **Reserved words, op-name hygiene & string escapes:** Keywords (`grains`, `base`, `let`, `define`, `as`, `show`, `check`, `same_proportion`, `space`, `prove`, `if`, `then`, `else`, `measure`, `by`, `apply`, `to`, `cancel`, `in`, `repeat`, `times`, `from`, `with`, `map`, `zip`, `combine`, `simplify`, `direction`, `of`, `contradiction`, `GRA`, `RZA`) are rejected in all binding positions (including `grains` base/derived names, `kind`, `op call`/`prefix`/`infix` word names except `op infix then`, space symbols, rule names, and proof variables—enforced identically by both the parser and direct `eval_program` calls), and built-in proof step names (`same`, `flip`, `chain`, `replace`, `tree`, `arithmetic`, `conflict`, `contradiction`) are rejected as rule names. Operation declarations enforce round-trip-safe names (`op call` requires a word name, `op prefix` requires `-`, a symbol operator, or a word name, and `op infix` rejects proof/space clause delimiters). Quoted strings support `\\` and `\"` escapes and round-trip identically through `expand` and `compact`.
- **Proof records & unambiguous rendering:** Inside `by contradiction` (`ProveDistinct`), the Layer 0 verifier tracks syntactic references to the temporary assumption per sub-step and flags conflicts that did not syntactically reference the assumption (`has_independent_conflict`) as space-level conflicts. `RunReport` stores sealed `CheckedProof` records exposing read-only getters (`proof()`, `cited_steps()`, `cited_facts()`, `contradiction_warnings()`), and `eval_program` enforces operation notation (`op call` vs. `op infix`), non-empty goals, conclusions, and sequential step numbering even on programmatically constructed ASTs. Word-like prefix operators render and are called as `neg(a)` (never joining into `nega`), symbols that contain operator characters or collide with declared symbolic prefix operators are quoted (so a literal symbol `"-a"` renders distinct from prefix `-` applied to `a`), and `distinct` space declarations reject `=` conclusions.

### 5.4 Explicit Resource Limits
To prevent runaway expressions, deep nesting, or long loops from overflowing the stack or hanging, `.ptg` enforces explicit safety limits:
- **Expression tree depth (`MAX_EXPR_DEPTH`):** `256` maximum depth per expression across both arithmetic expressions (including nested sums/products, unary chains, and postfix indexing `v[i][j]...`) and symbolic space/proof expressions; unary `+`/`-` chains round-trip cleanly without adding redundant parentheses.
- **Contradiction subproof nesting (`MAX_SUBPROOF_DEPTH`):** `64` nested `by contradiction` blocks.
- **Runtime list nesting depth (`MAX_VALUE_DEPTH`):** `64` nested list levels (protecting iterated list wrapping such as `x -> [x]`).
- **Nested function call depth (`MAX_CALL_DEPTH`):** `64` nested calls (protecting long acyclic call chains).
- **Range length (`MAX_LIST_LEN`):** `100,000` elements in a single `a to b` range.
- **Distinct ratio/power terms (`MAX_RATIO_TERMS`):** `100,000` distinct `(bottom_unit, top_unit, denominator)` terms enforced across all `.ptg` ratio operations and Layer 1 `Ratio::between`, `Ratio::mul`, `Ratio::divide`, and newly computed products (`exp >= 2`) of `Amount::pow`, `Difference::pow`, and `Ratio::pow` (use `combine` or `simplify` to collapse denominators when terms share units with different denominators; Rust callers invoking `Amount::pair`, `Difference::pair`, `Ratio::add`, or `Ratio::from_quantity` directly remain uncapped).
- **Exponentiation & unit-conversion bit budget (`MAX_POW_BITS`):** `65,536` bits (~19,700 decimal digits) per integer count across every newly computed product (`exp >= 2`) of `^` and every `GrainTable` unit-scale conversion (both per factor and across combined compound products such as `1mm^3600·cm^2700`; scale-1 base units impose zero bit growth), plus a `2,000,000` per-step pairwise term-multiplication cap. Raising to the first power (`p^1`) returns `p` directly as an identity without multiplying or allocating new growth.
- **Single `repeat` count (`MAX_REPEAT_STEPS`):** `1,000,000` iterations.
- **Total arithmetic evaluation steps (`MAX_EVAL_STEPS`):** `2,000,000` steps per file (or per interactive REPL turn), counted identically across `let`, `show`, `check`, and `expand`.

These limits are ergonomic guardrails against stack overflows and accidental typos—not a multi-tenant DoS sandbox; Layer 0 (`pythagoras-core`) imposes no arbitrary proof-size caps, and ordinary arbitrary-precision integer arithmetic outside `^` remains uncapped so exact calculations never silently truncate.
