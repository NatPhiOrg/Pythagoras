# The Pythagoras Project

The Pythagoras Project is an attempt to build mathematics on discrete, algebraic foundations without the use of the continuum, infinite decimals, or floating-point approximations.

It does not quite fit into existing foundational frameworks. It is not Peano Arithmetic or Primitive Recursive Arithmetic (PRA): we reject unary successor games (`0, S(0), S(S(0))`), we do not treat quantities as bare dimensionless tallies, and we do not bake associativity or commutativity into the bottom of the universe. Instead, we put **general zero-law discrete algebra** at the floor and **demand explicit units (grains)** for every measured quantity.

The architecture builds upward in clean steps:

- From **simple logical laws** and **zero-law expressions**, we establish the most general form of algebra—into which specific algebraic relationships can be explicitly declared (or omitted).
- From **simple, unambiguous operational primitives**, we build up exact arithmetic, measurement, ratios, algebraic extensions, and fast bare-metal computation.

---

## The Logical & Algebraic Floor (Zero Laws Assumed)

At the very bottom, we assume **neither associativity nor commutativity**. General algebraic expressions (`A ★ B`) preserve their exact grouping and order unless an algebraic space explicitly declares otherwise.

Only the bare necessities of logic sit at the floor:

**The Laws of Logic:**
- **Reflexivity:** `X = X`
- **Symmetry:** if `X = Y`, then `Y = X`
- **Transitivity:** if `X = Y` and `Y = Z`, then `X = Z`
- **Non-Contradiction:** a statement and its negation cannot both hold — (`X = Y` and `X ≠ Y`) is impossible
- Paired with **congruence** (replacing equals with equals inside any operation: since `3a + 4a = 7a`, `2 × (3a + 4a) = 2 × 7a`) and **instantiation** (plugging concrete values into variables in a declared law).

### Three Things Kept Clearly Separate

Keeping the floor free of hidden assumptions makes three everyday ideas easy to tell apart:

- **Tree structure (how an expression is built):** `3a + 4a` and `4a + 3a` are built differently—one puts `3a` first and the other puts `4a` first. You can see that directly just by inspecting the expression trees, with zero algebraic rules.
- **Value equality (what two expressions equal in a space):** Once an arithmetic space declares an order rule, `3a + 4a = 4a + 3a` says those two different constructions represent the same amount—without erasing the fact that they were written differently.
- **Shared effects (different paths, same outcome):** Flipping light switch A then light switch B is a *different sequence of actions* from flipping B then A, even when both paths leave the room with the exact same lights on.

---

## Grained Arithmetic (The Practical Default Space)

Sitting directly above the zero-law floor is our **practical default algebraic space** for counting and measurement. Its laws are **declared explicitly**—which means any other space remains free to opt out of them.

### 1. Grained Quantities & Base Resolution
Finite discrete quantity is fundamental, and every measured quantity is paired with an explicit indivisible unit, called a **grain** (`a`, `px`, `mm`, `tick`; pure repetition counts use the bare unit `1`).
- **Base-unit rule:** Any convertible units within the same family resolve down to their finest shared base grain—the highest-resolution count.
- *Example:* If `1mm := 1,000px` and `1cm := 10,000px`, then `1cm` and `10mm` are literally the exact same base quantity (`10,000px`). Thus `1cm = 10mm` holds cleanly, and substitution can never force `1 = 10`.

### 2. Combination (`+`)
Declared explicitly for amounts (associative, commutative, with cancellation):
- **Same grain combines directly:** `3a + 4a = 7a`.
- **Different grains stay distinct:** `1a + 1b = 1a + 1b`. They never silently collapse into `2` unless you declare an explicit conversion or combining rule.
- **Why independent grains cannot collapse into one bare number:** No encoding into a single bare counter (whole, signed, or rational) can preserve both distinctness and ordinary addition across two independent grains `a` and `b`. If `1a` maps to `m` and `1b` maps to `n`, then preserving addition forces `na` and `mb` to both map to `mn` (for example, if `1 apple → 3` and `1 orange → 5`, then `5 apples` and `3 oranges` both collide at `15`). Encoding both into a single number without collisions requires abandoning ordinary addition; keeping grains first-class preserves both identity and combination directly.
- Because `+` lives in this declared space rather than the zero-law floor, other spaces can freely define non-commutative, non-associative, or idempotent operations (`x ⊕ x = x`) without ever colliding with count cancellation.

### 3. Difference (`-`)
We use standard subtraction notation (`A - B`), defined strictly as **directed difference**: *"How far away is `A` from `B`, and in what direction?"*
- *Example (one grain):* `5a - 4a = +1a` (up `1a`); `4a - 5a = -1a` (down `1a`); `4a - 4a = 0a` (same).
- *Example (different grains):* `1b - 1a = -1a + 1b` (a per-grain directed difference: down `1a`, up `1b`).
- **Why this is cleaner than ordinary subtraction:** Standard arithmetic lumps **amounts** (`5px`), **differences** (`-1px`), and **direction** (`less / equal / greater`) into one muddled number type. Defining `-` as a **directed difference** keeps non-negative **amounts** cleanly separate from signed **differences**, and gives three-way **direction** (`down / same / up`) automatically in the same operation.

### 4. Bounded Repetition, Pairing & Exact Measurement
Every calculation is finite and guaranteed to terminate when each step terminates:
- **Bounded Repetition (Scaling):** Runs a rule a finite **repeat count** of times (a pure dimensionless count, or an explicit step count from `measure`).
  - *Example:* Repeating `4px` three times gives `3 × 4px = 12px` (same unit).
- **Pairing (Product Grains):** Pairs every unit of one dimension with every unit of another.
  - *Example:* Pairing `3px` along one side with `4px` along the other gives `12px²` (area).
- **Exact Measurement (Euclidean Division):** Measuring a total `X` by a nonempty step `D` asks how many whole copies of `D` stay underneath `X`, plus the leftover **difference** `R` (`0 ≤ R < D`).
  - *Example:* `47mm` measured by `10mm` gives `4` steps with `+7mm` leftover; `-47mm` by `10mm` gives `-5` steps underneath with `+3mm` leftover.
  - *Resolution invariance:* Refining every grain into `k` finer grains scales the remainder cleanly while keeping the step count identical (`47cm` by `10cm` → `4` steps, `7cm`; `470mm` by `100mm` → `4` steps, `70mm`).
- **Exact Ratios:** Un-evaluated measurement pairs `(a, b)` with `b > 0` give exact rational ratios (`47/10`, `1/2`) without infinite decimals.

---

## General Algebra & Exact Extensions (Above the Floor)

Because the floor assumes zero extra laws, you can declare whatever algebraic structures fit the problem—without forcing everything into ordinary arithmetic:

- **Non-commutative structures:** 3D rotations, matrices, state paths, and geometric algebra (`e₁ · e₂ = -e₂ · e₁`).
- **Non-associative structures:** 3D cross products, Lie algebras, and discrete trees.
- **Algebraic extensions** *(distinct from physical measurement grains)*: Using pairs `(a, b)` with a formal symbol `t` obeying `t² = k` constructs three exact systems under one rule:
  - `t² = -1` → exact complex arithmetic (Gaussian rationals),
  - `t² = 2` → exact arithmetic with `√2` (no infinite decimals),
  - `t² = 0` → dual numbers and **exact formal derivatives** of algebraic formulas *(cleanly distinguished from discrete grain steps: for `f(x) = x²` at `4`, the formal derivative is `8`, while the actual single-grain step `5² - 4²` is `9`)*.

**Computation & Verification:** Checking any finite proof against declared laws is always finite and decidable, while each computational domain (grained counts, exact rationals, polynomials, finite fields, packed matrices) pairs its algebraic definition with a fast, terminating, bit-exact execution algorithm on real hardware.

**Calculations vs. Symbolic Proofs (Today's Boundary):** Running a calculation (`check 3a + 4a == 7a`) evaluates exact grained arithmetic directly through Layer 1, while checking a proof (`prove ... in "Space"`) verifies purely symbolic steps from that space's declared laws in Layer 0. An abstract space is free to treat names like `3a` or `7a` as opaque symbols with its own rules, so a verified proof in a custom space says only what follows from *that space's* declarations—not what the arithmetic evaluator computes. Connecting evaluated arithmetic directly into Layer 0 via explicit, checkable calculation witnesses is a planned next step.
