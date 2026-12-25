# The Pythagoras Project

The Pythagoras Project builds mathematics on discrete, algebraic foundations—using only exact whole numbers, exact ratios of integers, explicit units, and finite algebra, with no continuum, no infinite decimals, and no floating-point approximations.

Information is carefully tracked to preserve distinctions and keep assumptions explicit—users intentionally specify what operations and laws are permitted (for example, when units can be dropped or when a distinction can be collapsed).

It does not fit into standard foundational frameworks. It is not Peano Arithmetic or Primitive Recursive Arithmetic (PRA): we reject unary successor games (`0, S(0), S(S(0))`), we do not treat measured quantities as bare dimensionless tallies, and we do not bake associativity or commutativity into the bottom of the universe. Instead, we put **general zero-law discrete algebra** at the floor and **demand explicit units (grains)** for every measured quantity.

---

## The Mathematical Scope of Grained Integers and Algebra

- **Precision and exactness:** Every whole number, directed difference, measurement, and ratio is kept exact to arbitrary size—zero rounding error, zero floating-point drift, and zero silent truncation.
- **Integer-based geometry:** The traditional view is that geometry requires irrational numbers, continuous space, and trigonometry. Pythagoras shows otherwise: working directly with squared areas (quadrance, `px^2`) and area ratios (spread, `px^2/px^2`) solves triangles and discrete grids using only exact integers and ratios.
- **Precise meaning for `√2` and `i`:** One algebraic rule (`t^2 = k`) on exact pairs of integer ratios `a + b * t` gives both without infinite decimals or a continuum:
  - **`t^2 = 2` (exact `√2`):** Captures every algebraic relation involving `√2`—such as `(3 + 2*t) * (3 - 2*t) = 1`—purely in exact integer ratios.
  - **`i^2 = -1` (exact complex arithmetic):** On a 2D grid, turning a point 90° maps `(1, 0) → (0, 1) → (-1, 0)`, so two quarter-turns flip the sign (`i^2 = -1`). Multiplying by `a + b*i` applies the exact discrete turn-and-scale matrix `[[a, -b], [b, a]]` with zero trigonometry and zero rounding error.
- **Algebraic calculus without limits:** Evaluating a polynomial with `1dx` kept as an ordinary grain preserves *all* polynomial information with zero truncation—`(4 + 1dx) * (4 + 1dx) = 16 + 8dx + 1dx^2` and `(4 + 1dx)^3 = 64 + 48dx + 12dx^2 + 1dx^3` hold the exact value, every scaled higher derivative (slope `f'(x)`, second-order term `f''(x)/2!`, third-order term `f'''(x)/3!`, and so on), and the exact finite step for any step size in one expression.
  - When you explicitly want only the linear slope—or need finite division of rational formulas—declaring `dx^2 = 0` evaluates any polynomial or rational formula `f(x)` at `x + dx` to produce `f(x) + f'(x) * dx` in a single finite calculation with zero limits, zero `h → 0`, and total precision (sum, product, quotient, and chain rules follow automatically).
- **Units and ratios that never silently collapse:** Every quantity keeps its grain (even at zero: `4a - 4a = 0a`, `0px + 0tick = 0px + 0tick`), and ratios keep both their numeric denominators and their units (`20mm / 40mm` stays `20/40 mm/mm`; `(47px / 10tick) * 20tick` stays `940/10 px·tick/tick`) until you explicitly choose to reduce or cancel them (`cancel 10tick in raw`, `simplify r`).
- **Machine-checked zero-law proofs:** Declare any algebraic space—non-commutative, non-associative, or ordinary arithmetic—and check proofs step by step in both terse machine form and expanded plain English (`ptg expand`).

---

## The Logical & Algebraic Floor (Zero Algebraic Laws Assumed)

Pythagoras operates inside a clearly declared mathematical setting: values are stable and immutable (they do not mutate during an operation), and symbolic proofs use a simple logic with zero assumed algebraic laws.

At the algebraic floor, we assume **neither associativity nor commutativity**. General algebraic expressions (`A ★ B`) preserve their exact grouping and order unless an algebraic space explicitly declares otherwise.

Only basic logical laws sit at the floor:

### Our Logical Laws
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

Sitting directly above the algebraic floor is our **practical default space** for counting and measurement. In symbolic proof spaces (`space` / `prove`), these algebraic laws (grouping, order, zero identity, cancellation, and `0 != 1`) are **declared explicitly** in `"Grained Arithmetic"` rather than baked into the floor—so any custom symbolic space remains free to drop them (while the basic logical laws above remain built into the floor). Concrete Layer 1 calculations (`let`, `show`, `check`) always evaluate using the grained arithmetic rules below.

### 1. Grained Quantities
Finite discrete quantity is fundamental, and every measured quantity carries an explicit indivisible unit, called a **grain** (`a`, `px`, `mm`, `tick`; pure repetition counts use the bare unit `1`). Convertible units within the same family resolve down to their finest shared base grain.

**Absent vs. zero grains:** `1px` means *one pixel, with ticks not present at all* (`tick` is absent). `1px + 0tick` means *one pixel and zero ticks* (`tick` is present, with count zero). That is why `1px != 1px + 0tick`, why `0px` stays `0px`, and why subtracting `4tick - 4tick` gives `0tick` rather than erasing the `tick` unit.

### 2. Combination (`+`)
Combination (`+`) is associative and commutative:
- **Same grain combines directly:** `3a + 4a = 7a`, `0px + 5px = 5px`.
- **Different grains stay distinct:** `1a + 1b = 1a + 1b`, `0px + 5tick = 0px + 5tick`. They never silently collapse into `2` or drop a unit unless you declare an explicit conversion or combining rule.
- **Exact cancellation with recorded zeros:** Because recorded zero grains stay intact (`1px != 1px + 0tick`), adding `C` to both sides merges `C`'s units into both sides: `A + C = B + C` cancels `C`'s count while preserving its recorded zero (`A + 0*C = B + 0*C`). Ordinary unrestricted cancellation (`A = B`) holds whenever `A` and `B` share the same recorded units (or when zero-valued grains are dropped to compare counts alone).
- **Why independent grains cannot collapse into one bare number:** No encoding into a single bare counter (whole, signed, or rational) can preserve both distinctness and ordinary addition across two independent grains `a` and `b`. If `1a` maps to `m` and `1b` maps to `n`, then preserving addition forces `na` and `mb` to both map to `mn` (for example, if `1 apple → 3` and `1 orange → 5`, then `5 apples` and `3 oranges` both collide at `15`). Keeping grains first-class preserves both identity and combination directly.
- Because `+` lives in this declared space rather than the zero-law floor, other spaces can freely define non-commutative, non-associative, or idempotent operations (`x ⊕ x = x`) without ever colliding with count cancellation.

### 3. Difference (`-`)
We use standard subtraction notation (`A - B`), defined strictly as **directed difference**: *"How far away is `A` from `B`, and in what direction?"*
- *Example (one grain):* `5a - 4a = +1a` (up `1a`); `4a - 5a = -1a` (down `1a`); `4a - 4a = 0a` (same).
- *Example (different grains):* `1b - 1a = -1a + 1b` (a per-grain directed difference: down `1a`, up `1b`).
- **Why this is cleaner than ordinary subtraction:** Standard arithmetic lumps **amounts** (`5px`), **differences** (`-1px`), and **direction** (`less / equal / greater`) into one muddled number type. Defining `-` as a **directed difference** keeps non-negative **amounts** cleanly separate from signed **differences**, and gives three-way **direction** (`down / same / up`) automatically in the same operation.

### 4. Multiplication (`*`), Exact Measurement, Ratios & Bounded Repetition
Each core arithmetic operation is an exact, finite algorithm:
- **Multiplication (`*`):** Multiplies counts and combines units. Multiplying by a bare count scales within the same unit (`3 * 4px = 12px`); multiplying two grained quantities forms a compound unit (`3px * 4px = 12px^2`, `(-3px) * (-3px) = +9px^2`).
- **Bounded Repetition (`repeat`):** Runs a finite step rule an exact whole number of times (`repeat 5 times from 0mm with x -> x + 10mm`).
- **Exact Measurement (`measure` — Euclidean Division):** Measuring a single-grain total `X` by a positive same-grain step `D` asks how many whole copies of `D` stay underneath `X`, plus the non-negative leftover `R` (`0 ≤ R < D`).
  - *Example:* `47mm` measured by `10mm` gives `4` steps with `7mm` leftover; `-47mm` by `10mm` gives `-5` steps underneath with `3mm` leftover.
  - *Resolution invariance:* Refining every grain into `k` finer grains scales the remainder cleanly while keeping the step count identical (`47cm` by `10cm` → `4` steps, `7cm`; `470mm` by `100mm` → `4` steps, `70mm`).
- **Exact Ratios & Explicit Cancellation (`/`, `cancel`, `simplify`):** Ratios `(a / b)` with `b ≠ 0` preserve their unreduced numeric denominators, denominator signs, and top/bottom units (`20/40 mm/mm`, `47/10 px/tick`, `10/-5 px/tick`). Neither numeric factors nor matching units are ever silently cancelled:
  - Use **`cancel <amount> in <ratio>`** to explicitly cancel a chosen unit (`cancel 1tick in raw`), a partial numeric factor (`cancel 10 in (20 / 40)` → `2/4`), both (`cancel 10tick in raw`), or matching units into a bare ratio (`cancel 1mm in (20mm / 40mm)` → `20/40`).
  - Use **`simplify r`** for full numeric reduction to lowest terms (with positive denominator, leaving units untouched).

---

## Repository Structure

- [`crates/pythagoras-core`](crates/pythagoras-core) — **Layer 0:** Zero-law expression trees, spaces, logical proof checker, and verified proof records.
- [`crates/pythagoras-arith`](crates/pythagoras-arith) — **Layer 1:** Width-free exact integers, typed grained `Amount` & `Difference`, `GrainTable`, Euclidean `measure`, unreduced `Ratio` with explicit `cancel`/`simplify`, `AlgebraicExt`, and bounded `repeat`.
- [`crates/pythagoras-lang`](crates/pythagoras-lang) — **Layer 2:** The `.ptg` language, `ptg` CLI (`repl`, `run`, `check`, `expand`, `compact`), pure functions, 0-based lists, and proof formatter.
- [`examples/`](examples) — Six runnable `.ptg` examples covering arithmetic, rational geometry, `√2`/`i`/calculus, cellular automata, and zero-law proofs.
- [`docs/SPEC.md`](docs/SPEC.md) — Full language, arithmetic, and proof-checker specification (with detailed technical rules at the bottom).

---

**Computation & Verification:** Checking any finite proof against declared laws is finite and decidable, while each computational domain (grained counts, exact rationals, algebraic extensions, and polynomials today; finite fields and packed matrices planned for Layer 3) pairs its algebraic definition with a fast, exact execution algorithm on real hardware.

**Calculations vs. Symbolic Proofs (Today's Boundary):** Running a calculation (`check 3a + 4a == 7a`) evaluates exact grained arithmetic directly through Layer 1, while checking a proof (`prove ... in "Space"`) verifies purely symbolic steps from that space's declared laws in Layer 0. An abstract space is free to treat names like `3a` or `7a` as opaque symbols with its own rules, so a verified proof in a custom space says only what follows from *that space's* declarations—not what the arithmetic evaluator computes. Connecting evaluated arithmetic directly into Layer 0 via explicit, checkable calculation witnesses is a planned next step.
