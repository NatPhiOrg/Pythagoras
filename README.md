# The Pythagoras Project

The Pythagoras Project builds mathematics on discrete, algebraic foundations—using only exact integers, ratios of integers, explicit units, and finite algebra, with no continuum, no infinite decimals, and no floating-point approximations.

Users intentionally specify what operations and laws are permitted (for example, when units can be dropped or when a distinction can be collapsed) to keep assumptions explicit and not discard relevant information.

It is a non-standard framework that approaches mathematical foundations differently from Peano Arithmetic or Primitive Recursive Arithmetic: rather than building numbers from unary successor chains (`0, S(0), S(S(0))`) or treating measured quantities as bare dimensionless tallies, Pythagoras puts **general zero-law discrete algebra** at the floor and **demands explicit units (grains)** for every measured quantity.

> **New to Pythagoras?** Start with the step-by-step guide in [`docs/HOWTO.md`](docs/HOWTO.md), or read the full specification in [`docs/SPEC.md`](docs/SPEC.md).

---

## The Mathematical Scope of Grained Integers and Algebra

- **Precision and exactness:** Every integer, directed difference, measurement, and ratio is kept exact to arbitrary size—zero rounding error, zero floating-point drift, and zero silent truncation.
- **Integer-based geometry:** The traditional view is that geometry requires irrational numbers, continuous space, and trigonometry. Pythagoras shows otherwise: working directly with squared distances (quadrance, `px^2`) and squared-distance ratios (spread, `px^2/px^2`) solves triangles and discrete grids using only exact integers and ratios (while signed differences keep orientation whenever direction matters).
- **Precise meaning for `√2` and `i`:** One algebraic rule (`t^2 = k`) on exact pairs of integer ratios `a + b * t` gives both without infinite decimals or a continuum:
  - **`t^2 = 2`:** exact `√2` ([see spec](docs/SPEC.md#37-exact-paired-number-systems-for-2-i-and-algebraic-calculus-algebraicext))
  - **`i^2 = -1`:** exact complex arithmetic ([see spec](docs/SPEC.md#37-exact-paired-number-systems-for-2-i-and-algebraic-calculus-algebraicext))
- **Algebraic calculus without limits:** Evaluating a polynomial with `1dx` kept as an ordinary grain preserves all polynomial information with zero truncation ([see spec](docs/SPEC.md#37-exact-paired-number-systems-for-2-i-and-algebraic-calculus-algebraicext)).
- **Units and ratios that never silently collapse or scale:** Every quantity keeps its grain even at zero, and ratios keep their units and denominators distinct—never silently cancelling units or assuming scale-invariance up (`3/5 → 9/15`) or down (`6/10 → 3/5`)—until you explicitly choose `cancel`, `combine`, or `simplify` ([see spec](docs/SPEC.md#36-why-ratios-never-scale-silently-scale-invariance-combine--simplify)).
- **Machine-checked zero-law proofs:** Declare any algebraic space—non-commutative, non-associative, or ordinary arithmetic—and check proofs step by step in both terse machine form and expanded plain English (`ptg expand`).

---

## The Logical & Algebraic Floor (Zero Algebraic Laws Assumed)

Pythagoras operates in a setting where values are stable and immutable (every operation produces a new value rather than mutating existing ones), and symbolic proofs use a simple logic with zero assumed algebraic laws.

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

Sitting directly above the algebraic floor is our **practical default space** for counting and measurement. In symbolic proof spaces (`space` / `prove`), these algebraic laws (grouping, order, zero identity, cancellation, and `0 != 1`) are **declared explicitly** in `"Grained Arithmetic"` rather than baked into the floor—so any custom symbolic space remains free to drop them (while the basic logical laws above remain built into the floor). Concrete Layer 1 calculations (`let`, bare expressions, `check`) always evaluate using the grained arithmetic rules below.

### 1. Grained Quantities
Finite discrete quantity is fundamental, and every measured quantity carries an explicit indivisible unit, called a **grain** (`a`, `px`, `mm`, `tick`; pure repetition counts use the bare unit `1`). Convertible units within the same family resolve down to their finest shared base grain.

**Absent vs. zero grains:** `1px` means *one pixel, with ticks not present at all* (`tick` is absent). `1px + 0tick` means *one pixel and zero ticks* (`tick` is present, with count zero). That is why `1px != 1px + 0tick`, why `0px` stays `0px`, and why subtracting `4tick - 4tick` gives `+0tick` rather than erasing the `tick` unit.

### 2. Combination (`+`)
Combination (`+`) on grained amounts and differences is associative and commutative:
- **Same grain combines directly:** `3a + 4a = 7a`, `0px + 5px = 5px`.
- **Different grains stay distinct:** `1a + 1b = 1a + 1b`, `0px + 5tick = 0px + 5tick`. They never silently collapse into `2` or drop a unit unless you declare an explicit conversion or combining rule.
- **Why independent grains cannot collapse into one bare number:** No encoding into a single bare counter (whole, signed, or rational) can preserve both distinctness and ordinary addition across two independent grains ([see spec](docs/SPEC.md#33-amount-difference--direction)).

### 3. Difference (`-`)
We use standard subtraction notation (`A - B`), defined strictly as **directed difference**: *"How far away is `A` from `B`, and in what direction?"*
- *Example (one grain):* `5a - 4a = +1a` (up `1a`); `4a - 5a = -1a` (down `1a`); `4a - 4a = +0a` (same).
- *Example (different grains):* `1b - 1a = -1a + 1b` (a per-grain directed difference: down `1a`, up `1b`).
- **Why this is cleaner than ordinary subtraction:** Standard arithmetic lumps **amounts** (`5px`), **differences** (`-1px`), and **direction** (`less / equal / greater`) into one muddled number type. Defining `-` as a **directed difference** keeps non-negative **amounts** cleanly separate from signed **differences** (which always display a leading `+` or `-` sign, even at zero), and gives three-way **direction** (`down / same / up`) automatically in the same operation.

### 4. Multiplication (`*`), Exact Measurement, Ratios & Bounded Repetition
Each core arithmetic operation is an exact, finite algorithm:
- **Multiplication (`*`):** Multiplies counts and combines units. Multiplying by a bare count scales within the same unit (`3 * 4px = 12px`); multiplying two grained quantities forms a compound unit (`3px * 4px = 12px^2`, `(-3px) * (-3px) = +9px^2`).
- **Bounded Repetition (`repeat`):** Runs a finite step rule an exact whole number of times (`repeat 5 times from 0mm with x -> x + 10mm`).
- **Exact Measurement (`measure` — Euclidean Division):** Measuring a single-grain total `X` by a positive same-grain step `D` asks how many whole copies of `D` stay underneath `X`, plus the non-negative leftover `R` (`0 ≤ R < D`).
  - *Example:* `47mm` measured by `10mm` gives `4` steps with `7mm` leftover; `-47mm` by `10mm` gives `-5` steps underneath with `3mm` leftover.
- **Exact Ratios, Scale-Invariance & Explicit Cancellation (`/`, `combine`, `simplify`, `cancel`):** Ratios `(a / b)` with `b ≠ 0` preserve their unreduced denominators, denominator signs, and top/bottom units (`20mm/40mm`, `47px/10tick`, `42/3y`, `1/3 + 2/4`, `33x + 14y + 33/4q`). Neither units nor denominators are ever silently cancelled or scaled ([see spec](docs/SPEC.md#36-why-ratios-never-scale-silently-scale-invariance-combine--simplify)):
  - Use **`combine r`** to explicitly align matching-unit terms onto their least common denominator (`combine (1/3 + 2/4)` → `10/12`, `combine (11 + 1/5)` → `56/5`) without reducing single terms.
  - Use **`simplify r`** for full scale-invariance: combining matching-unit terms and reducing to lowest terms with positive denominators (leaving units untouched).
  - Use **`cancel <amount> in <ratio>`** to explicitly cancel a chosen unit (`cancel 1tick in raw`), a partial numeric factor (`cancel 10 in (20 / 40)` → `2/4`), both (`cancel 10tick in raw`), or matching units into a bare ratio (`cancel 1mm in (20mm / 40mm)` → `20/40`).

---

## Repository Structure

- [`crates/pythagoras-core`](crates/pythagoras-core) — **Layer 0:** Zero-law expression trees, spaces, logical proof checker, and verified proof records.
- [`crates/pythagoras-arith`](crates/pythagoras-arith) — **Layer 1:** Width-free exact integers, typed grained `Amount` & `Difference`, `GrainTable`, Euclidean `measure`, unreduced `Ratio` with explicit `cancel`/`simplify`, `AlgebraicExt`, and bounded `repeat`.
- [`crates/pythagoras-lang`](crates/pythagoras-lang) — **Layer 2:** The `.ptg` language, `ptg` CLI (`repl`, `run`, `check`, `expand`, `compact`), pure functions, 0-based lists, and proof formatter.
- [`examples/`](examples) — Seven runnable `.ptg` examples covering arithmetic, rational geometry, `√2`/`i`/calculus, cellular automata, zero-law proofs, and the Layer 0 ↔ Layer 1 arithmetic bridge (`by arithmetic`).
- [`docs/HOWTO.md`](docs/HOWTO.md) — Practical step-by-step guide to creating `.ptg` files, using `ptg`, ratios, calculus, and writing proofs.
- [`docs/SPEC.md`](docs/SPEC.md) — Full language, arithmetic, and proof-checker specification (with detailed technical rules at the bottom).

---

**Computation & Verification:** Checking any finite proof against declared laws is finite and decidable, while each computational domain (grained counts, exact rationals, algebraic extensions, and polynomials today; finite fields and packed matrices planned for Layer 3) pairs its algebraic definition with a fast, exact execution algorithm on real hardware.

**Calculations & Symbolic Proofs (The Bridge):** Running a calculation (`check 3a + 4a == 7a`) evaluates exact grained arithmetic directly through Layer 1, while symbolic proofs (`prove ... in "Space"`) check derivations in Layer 0. Ordinary custom spaces keep all names opaque and have zero assumed algebraic laws. Inside the two built-in arithmetic spaces—**`"Grained Arithmetic"` (`"GRA"`)** for value equality (ignoring recorded zero grains) and **`"Recorded Zero Arithmetic"` (`"RZA"`)** for stored equality (keeping every recorded zero grain)—or any space starting with them, proofs can import verified Layer 1 concrete `Amount` calculations (`+`, `*`, `=`, `!=`) explicitly via `by arithmetic`, keeping the exact written expression trees intact and recording each calculation as a sealed witness ([see spec](docs/SPEC.md#43-bridging-calculations-into-proofs-by-arithmetic-gra--rza)).
