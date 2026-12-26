# How to Use Pythagoras (`ptg`)

This guide assumes no prior experience with Pythagoras or Rust. Every concept is explained in plain English before you use it, and every `.ptg` code block runs identically whether you type it in `ptg>` or save it in a `.ptg` file.

---

## 1. Start in 2 Minutes

### Installing `ptg` (one-time)
Pythagoras is built with Rust's standard `cargo` tool (install Rust from [rustup.rs](https://rustup.rs) if you do not have `cargo` yet). From the Pythagoras repository folder in your terminal, run:
```sh
cargo install --path crates/pythagoras-lang
ptg --version
```

### Try 3 lines at the interactive prompt (`ptg>`)
Run `ptg` with no arguments to open an interactive session:
```text
ptg> 3a + 4a
= 7a

ptg> 3a + 4b
= 3a + 4b

ptg> 4a - 5a
= -1a   (Difference, direction: down)
```

Those three lines already show the three core ideas of Pythagoras:
1. **Units glue directly onto numbers:** `3a` means three units of `a`; `1a` means one unit of `a`. A bare word by itself (like `a`) is a **variable name**, not a unit.
2. **Different units never silently merge:** `3a + 4b` stays `3a + 4b`.
3. **Counts and changes are separate kinds:** Pure counts are non-negative **`Amount`s** (`7a`). Subtracting produces a signed **`Difference`** (`-1a`), which always prints a leading `+` or `-` sign and knows its **direction** (`down`, `same`, `up`, or `incomparable` when different grains move in opposite directions, as in `1a - 1b`).

Inside `ptg>`:
- Type any expression on one line and press Enter.
- Type `help` (or `help grains`, `help ratios`, `help calculus`, `help algebra`, `help lists`, `help proofs`, `help spaces`) for quick examples. *(Note: `ptg --help` in your terminal shows CLI flags; `help <topic>` is typed inside `ptg>`.)*
- Type `:reset` at any time to clear all variables, unit tables, and declared symbols and start a fresh session. *(If you work straight through this guide inside one `ptg>` session, type `:reset` before any section marked for a fresh session.)*
- If you start a multi-line `{ ... }` block and see `...>`, type `:abort` to cancel it or `quit` / `exit` to leave `ptg>` from anywhere.

---

## 2. Your First `.ptg` File (`hello.ptg`)

Use `ptg>` for quick one-line experiments. For anything longer — especially unit tables, functions, spaces, and proofs — put your code in a **`.ptg` file**.

A `.ptg` file is just an ordinary **plain text file** whose name ends in `.ptg`. You can create and edit it in any plain-text editor (VS Code, TextEdit set to *Make Plain Text*, Notepad, nano, etc.).

### How lines work in a `.ptg` file
A `.ptg` file uses the exact same expressions as `ptg>`:
- **Bare expression** (`3a + 4a`, `steps of m`, `f(4 + dx)`) — evaluates and prints its value when you run `ptg run`. *(You can also write `show expr` optionally as an explicit print statement.)*
- **`let name = expr`** — gives a value a permanent name quietly (unlike `ptg>`, names in a file cannot be reassigned later).
- **`check cond`** — checks a condition (`==`, `!=`, `<`, `<=`, `>`, `>=`, or `same_proportion(...)`) and fails with an error if it is false.
- **`prove (...) in "Space" { ... }`** — verifies a step-by-step symbolic proof.

Two global rules to know up front:
- **No decimal fractions:** Typing `4.7` is always an error. Write an exact integer ratio (`47 / 10`) or a finer unit (`47mm` instead of `4.7cm`).
- **`=` vs. `==`:** In calculations, `=` binds a name (`let x = 5`) and `==` checks equality (`check 3a + 4a == 7a`). Inside `space` and `prove` blocks, `=` means mathematical equality (`1 + 1 = 2`).

### Create and run `hello.ptg`
Save this as a plain text file named `hello.ptg`:
```ptg
# Lines starting with # are comments.
let m = measure 47mm by 10mm

m
steps of m
remainder of m

check remainder of m == 7mm
```

Run it from your terminal with any of the four `ptg` commands:
```sh
ptg run hello.ptg       # runs the file and prints every expression result (and any proofs)
ptg check hello.ptg     # verifies syntax, expressions, `check`s, and proofs quietly
ptg expand hello.ptg    # prints inline evaluated values, step notes, and proof glossaries
ptg compact hello.ptg   # compresses code and proofs into terse machine-compact `.ptg`
```

Running `ptg run hello.ptg` prints:
```text
4 step(s) of (10mm) with (7mm) leftover
+4
7mm
OK (hello.ptg): 1 check(s) passed.
```
*(If a file has only calculations and no `check` or `prove` lines, `ptg run` prints just the calculation results with no `OK` summary line.)*

---

## 3. Grains, `Amount` vs. `Difference`, and `grains { ... }`

### Working with grains (units)
You can invent and use any unit name immediately (`3a`, `47mm`, `10tick`):
- Multiplying two units combines them with `·` (`3px * 4tick` → `12px·tick`), and multiplying a unit by itself gives a power (`3px * 4px` → `12px^2`). Units never silently disappear.
- Even at zero, quantities keep their recorded units (`0px` stays `0px`, `4a - 4a` gives `+0a`, `0px + 0tick` keeps both `px` and `tick`).

### `Amount` vs. `Difference`
- Adding or multiplying **`Amount`s** stays an **`Amount`**.
- Subtracting (`-`) or writing a leading sign (`+5px`, `-1px`) produces a signed **`Difference`**.
- Mixing an `Amount` and a `Difference` in `+`, `-`, or `*` widens cleanly to a `Difference` (`100 - 30 - 20` → `+50`, `(-3) * 4px` → `-12px`), preserving every grain and recorded zero.
- Turning a `Difference` back into a non-negative `Amount` is never automatic. To shift a non-negative `Amount` (failing cleanly if any grain would drop below zero), use **`apply <diff> to <amount>`**.
- Comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`) require matching kinds, so `check +50 == 50` is an intentional error (`Difference` vs. `Amount`).

### Reading named parts & grouping prefix words
- Pythagoras reads parts of structured values using plain English **`<part> of <value>`** — such as `steps of m`, `remainder of m`, `count of xs`, `sum of xs`, `base of z`, and `dx of d`.
- **One simple grouping rule:** Prefix words (`simplify`, `combine`, `direction`, `<part> of`) apply to the single value right after them. When giving them a compound expression, wrap it in parentheses: `simplify (6/10)`, `combine (1/3 + 2/4)`, `direction (4a - 5a)`, `sum of (0 to 4)`. When the argument already has a name (`let d = 4a - 5a`), no parentheses are needed (`direction d`).
- Note that `down`, `same`, `up`, and `incomparable` are displayed outcomes of `direction (...)`, not input literals (so they aren't used directly inside `check ... == down`).

```ptg
# Non-negative Amounts
3a + 4a                       # 7a
110a + 110/1a                 # standalone `a` is a variable; one unit is `1a`
3px * 4px                     # 12px^2
3px * 4tick                   # 12px·tick
0px + 0tick                   # 0px + 0tick

# Signed Differences (Amount widens cleanly when mixed with Difference)
4a - 5a                       # -1a
direction (4a - 5a)           # down
100 - 30 - 20                 # +50
(3a + 233e + 22) - (4t - 4e)  # +22 + 3a + 237e - 4t

# Checked shift on a non-negative Amount (errors if below zero)
apply -1px to 5px             # 4px

# Exact Euclidean measurement: whole steps + non-negative leftover
let m = measure 47mm by 10mm
steps of m                    # +4
remainder of m                # 7mm
```

### Powers (`^`)
Use `^` to multiply an `Amount`, `Difference`, `Ratio`, or paired number by itself a **positive bare whole number** of times (`>= 1` — zero powers like `0^0` or `(3px)^0` and grained exponents like `2^(1px)` are intentionally rejected):
- `^` binds tighter than `*`, `/`, and unary `-`: `-2^2` is `-4`, while `(-2)^2` is `+4`; `2 * 3^2` is `18`; `2^3^2` is `2^(3^2) = 512`.
- `5a^4` raises only the unit (`a`) to the power `4`; wrap the whole quantity in parentheses — `(5a)^4` — to raise `5a` to the power `4` (`625a^4`).
- Powers preserve stored ratio records (`p^1 == p`, `p^2 == p * p` without adding fake `/1` denominators).

```ptg
2^10                          # 1024
-2^2                          # -4
(-2)^2                        # +4
(5a)^4                        # 625a^4
(4 + 1h)^3                    # 64 + 48h + 12h^2 + 1h^3

let p = 2 + 1/3
check p^1 == p
check p^3 == p * p * p
```

### Optional unit-conversion table (`grains { ... }`)
*(In `ptg>`, type `:reset` before running this section in a fresh session.)*

If you want related units to convert automatically — and want unit typos like `0mn` caught right away — put one `grains { ... }` block at the **very top** of a file (before any calculations, `define`, `let`, `check`, or arithmetic space).
- `base <name>` declares the smallest indivisible unit in a family.
- `1<derived> = <count><existing>` defines a larger unit in terms of one already declared; all units in that family resolve down to their shared `base` grain.

```ptg
grains {
  base px
  base tick
  1mm = 1000px
  1cm = 10mm
}

check 1cm == 10mm
1cm + 5mm                     # 15000px
```

---

## 4. Ratios & Scale-Invariance

*(In `ptg>`, type `:reset` before running this section if you ran the `grains { ... }` example above, so `x`, `y`, and `q` work as standalone grains.)*

Suppose you drive through 5 stoplights and hit 3 greens (`3/5`). That record does not tell you that 15 stoplights will give 9 greens (`9/15`), and seeing `6/10` does not mean each group of 5 had 3 greens. Treating `3/5`, `6/10`, and `9/15` as automatically interchangeable relies on a **scale-invariance assumption**.

Because Pythagoras keeps assumptions explicit, it never silently scales ratios **up** (`1/3 + 2/4` stays `1/3 + 2/4`), never silently reduces them **down** (`6/10` stays `6/10`), never silently cancels units (`20mm/40mm` stays `20mm/40mm`), and never adds a fake `/1` to plain quantities sitting next to a ratio (`33x + 14y + 33/4q` stays `33x + 14y + 33/4q`).

When you *want* one of those transformations, you choose it explicitly:
- **`combine r`** — puts matching-unit terms on their least common denominator (`1/3 + 2/4` → `10/12`), leaving single terms like `20/40` unreduced.
- **`simplify r`** — combines matching-unit terms **and** reduces to lowest terms with positive denominators (`1/3 + 2/4` → `5/6`, `6/10` → `3/5`), leaving units untouched.
- **`cancel <amount> in r`** — removes one chosen numeric factor or matching unit from top and bottom of every term.
- **`same_proportion(a, b)`** — used inside `check` or `if` to compare exact proportions without changing either stored record.

Also notice denominator grouping: `42/3y` divides `42` by `3y` (keeping `y` in the denominator), while `(42/3) * 1y` puts `y` in the numerator (`42y/3`).

```ptg
let r = 1/3 + 2/4

# Stored records stay untouched by default
r                             # 1/3 + 2/4
33x + 14y + 33/4q             # 33x + 14y + 33/4q  (plain quantities stay plain)
42/3y                         # 42/3y  (unit stays in the denominator)
(42/3) * 1y                   # 42y/3  (unit in the numerator)

# Explicit scale-invariance
combine r                     # 10/12
simplify r                    # 5/6
simplify (6/10)               # 3/5
cancel 2 in (6/10)            # 3/5

# Explicit unit cancellation
cancel 1mm in (20mm / 40mm)                  # 20/40
let raw = (47px / 10tick) * 10tick
raw                                          # 470px·tick/10tick
cancel 10tick in raw                         # 47px/1

# Stored equality vs. proportional comparison
check r != 5/6
check same_proportion(r, 5/6)
check same_proportion(3/5, 9/15)
direction (1/2 - 2/4)         # same  (exact zero proportion; records stay intact)
```

---

## 5. Calculus Without Limits

*(In `ptg>`, type `:reset` before running this section if you already used `dx` or `grains { ... }` earlier.)*

You can define pure, non-recursive functions with **`define name(arg) = expr`**. Start with the simplest curve: `f(x) = x * x`, examined at `x = 4`.

When you step away from `4`, Pythagoras lets you see **three exact answers** — with zero limits, zero `h → 0`, and zero floating-point rounding:

1. **Actual 1-step jump:** `f(5) - f(4)` gives `+9`.
2. **Full polynomial expansion (zero information dropped):** Plug in `4 + 1h`, where `1h` is just an ordinary grain.
   - `f(4 + 1h)` evaluates to `16 + 8h + 1h^2`.
   - Read the three pieces straight off the result: **`16`** is the value at `4`, **`8`** is the exact slope (first derivative), and **`1`** is the extra quadratic (`h^2`) term. Notice `8 + 1 = 9` — that is why the actual 1-step jump from `4` to `5` was `+9`, not `+8`.
3. **First-order slope directly (`define dx as dx^2 = 0`):**
   - Writing `define dx as dx^2 = 0` creates a **2-slot paired number** `a + b*dx`, where the first slot (`base`) tracks the value and the second slot (`dx`) tracks the slope.
   - Whenever two pairs multiply, `(a + b*dx) * (c + d*dx) = a*c + (a*d + b*c)*dx + b*d*dx^2`, and the rule `dx^2 = 0` drops the `dx^2` piece — which is the exact product rule automatically. Division applies the exact quotient rule automatically too (whenever the base denominator is non-zero).
   - So `f(4 + dx)` gives `16 + 8*dx` in one finite calculation: `base of` reads the value (`16/1`), and `dx of` reads the exact derivative (`8/1`).

Because `dx` becomes a declared paired-number symbol (separate from measurement grains), write `4 + dx` or `2 * dx` — not glued `1dx` — in a file that defines `dx`. Using `1h` for the full-grain polynomial lets both views live side by side in the same file:

```ptg
define f(x) = x * x

# 1. Actual 1-step jump from 4 to 5
f(5) - f(4)                   # +9

# 2. Full polynomial expansion with ordinary grain `1h` (zero truncation)
f(4 + 1h)                     # 16 + 8h + 1h^2

# 3. Exact derivative via 2-slot paired number (`dx^2 = 0`)
define dx as dx^2 = 0
let d = f(4 + dx)
d                             # 16 + 8*dx
base of d                     # 16/1  (value at 4)
dx of d                       # 8/1   (exact slope at 4)

# Works identically on rational formulas and quotients
define q(x) = (1/2) * x * x + (1/3) * x + 1/7
simplify q(4 + 1h)            # 199/21 + 13h/3 + 1h^2/2
q(4 + dx)                     # 199/21 + 13/3*dx

define inv(x) = 1 / x
inv(2 + dx)                   # 1/2 - 1/4*dx  (exact slope -1/x^2 at x = 2)
```

---

## 6. Exact `√2`, `i`, and Roots of Rationals

*(In `ptg>`, type `:reset` before running this section if you already used `t`, `i`, or `k` as grains earlier.)*

The exact same 2-slot paired-number rule (`define <sym> as <sym>^2 = <k>`) works for any integer or rational `k`:
- **`t^2 = 2`** gives exact arithmetic with `√2` (as a formal root, without picking a `+` or `-` sign and without infinite decimals).
- **`i^2 = -1`** gives exact rational complex arithmetic.
- **`k^2 = 3/4`** defines `k` as an exact root of the rational `3/4` (`k^2` is rational while `k` itself is irrational — such as the altitude of a unit equilateral triangle).

Remember: paired-number symbols are **not** measurement grains, so always write explicit `*` (`2 * i`, `1 / (2 * k)`), never glued `2i` or `2k`.

```ptg
define t as t^2 = 2                # exact √2
check (3 + 2 * t) * (3 - 2 * t) == 1 + 0 * t

define i as i^2 = -1               # exact complex arithmetic
let z = (3 + 2 * i) * (1 - 4 * i)
z                                  # 11 - 10*i
base of z                          # 11/1
i of z                             # -10/1

define k as k^2 = 3/4              # exact root of 3/4
k * k                              # 3/4 + 0*k
1 / (1/2 + k)                      # -1 + 2*k
```

---

## 7. Lists, Ranges, Loops & Conditionals

- **Lists `[a, b, c]`** use **0-based indexing**: `xs[0]` is the first item, `xs[1]` is the second.
- **Inclusive ranges `a to b`** include both endpoints (`0 to 4` is `[0, 1, 2, 3, 4]`).
- **The arrow `with x -> expr`** means *"for each item (or current value), call it `x` and compute `expr`."*
- **Conditionals** use `if <cond> then <expr1> else <expr2>`.

```ptg
let xs = 0 to 4                    # [0, 1, 2, 3, 4]
xs[0]                              # 0
count of xs                        # 5
sum of xs                          # 10

[1px, 2px] + [3px, 4px]                          # [4px, 6px]
map [1, 2, 3] with x -> x * x                    # [1, 4, 9]
zip [1px, 2px], [3px, 4px] with (a, b) -> a + b  # [4px, 6px]
repeat 5 times from 0mm with x -> x + 10mm       # 50mm
if 3a < 4a then 1 else 0                         # 1
```

When multiplying rational polynomials repeatedly inside `repeat`, call `simplify` inside the loop to keep both term counts and denominators compact:
```ptg
let p = 1/2 + 1x/3 + 1x^2/5
repeat 5 times from 1/1 with v -> simplify (v * p)
```

---

## 8. Writing Proofs & Custom Spaces

So far you have been running concrete calculations. Pythagoras also includes a step-by-step **proof checker** that verifies finite logical derivations inside named **spaces**.

### Your first proof (4 lines)
Every proof names its goal after `prove (...)`, names the space it works in (`in "..."`), lists numbered steps with a `by ...` reason, and ends with `Conclusion: from <line>` pointing to the line that proved the goal:
```ptg
prove (1 + 1 = 2) in "GRA" {
  1. 1 + 1 = 2 by arithmetic
  Conclusion: from 1
}
```

### Built-in arithmetic spaces: `"GRA"` vs. `"RZA"`
Pythagoras provides two built-in arithmetic spaces:
- **`"GRA"` (`"Grained Arithmetic"`):** Value equality — ignores whether zero-valued grains are recorded (`1px = 1px + 0tick`), and includes laws like `order`, `grouping`, `add_zero_left`, and `cancel_add` (`if A + C = B + C then A = B`).
- **`"RZA"` (`"Recorded Zero Arithmetic"`):** Recorded-zero equality — every zero keeps its unit (`1px != 1px + 0tick`), with recorded-zero `cancel_add` (`if A + C = B + C then A + (0 * C) = B + (0 * C)`).

Inside `"GRA"`, `"RZA"`, or any space that `starts with` them, **`by arithmetic`** verifies a concrete `Amount` `+` / `*` claim (`=` or `!=`) directly through the arithmetic engine while keeping your exact written terms intact.

### Solving an equation symbolically (`starts with "GRA"`)
*(In `ptg>`, type `:reset` before running this section since it declares a `grains { ... }` block.)*

Here we extend `"GRA"` into a space `"Solver"` that introduces one unknown symbol `x` and one given equation (`x + 3mm = 1cm`), then prove `x = 7mm`:
- `by chain (1, 2)` chains `A = B` (line 1) and `B = C` (line 2) into `A = C`.
- `by cancel_add (A = x, B = 7mm, C = 3mm) because of 3` plugs `x`, `7mm`, `3mm` into `cancel_add` and cites line 3 as proof of its `if` premise.

```ptg
grains {
  base px
  1mm = 1000px
  1cm = 10mm
}

space "Solver" starts with "GRA" {
  symbols:
    x : Amount
  rule given: x + 3mm = 1cm
}

prove (x = 7mm) in "Solver" {
  1. x + 3mm = 1cm         by given
  2. 1cm = 7mm + 3mm       by arithmetic
  3. x + 3mm = 7mm + 3mm   by chain (1, 2)
  4. x = 7mm               by cancel_add (A = x, B = 7mm, C = 3mm) because of 3
  Conclusion: from 4
}
```

Run `ptg expand` on that file to see every rule expanded in plain English along with inline arithmetic witnesses and an automatic `# Terms & Rules Used` glossary.

### Proof step reasons at a glance
| Reason | Meaning |
|---|---|
| `by same` | Reflexivity (`X = X`) |
| `by flip <n>` | Symmetry (`A = B` → `B = A`) |
| `by chain (<m>, <n>)` | Transitivity (`A = B` and `B = C` → `A = C`) |
| `by replace <op> (<n1>, ...)` | Replace equal inputs inside an operation |
| `by tree` | Different syntax tree shapes (`has different structure from`) |
| `by <rule> (A = ..., B = ...)` | Apply a declared rule (add `because of <n>` for `if ... then ...` rules) |
| `by arithmetic` | Verify a concrete `Amount` `+` / `*` claim (`=` or `!=`) in `"GRA"` / `"RZA"` |
| `by contradiction assuming L = R { ... }` | Derive a conflict (`by conflict on (<m>, <n>)`) to prove `L != R` |

### Declaring a standalone zero-law space
A standalone `space "Name" { ... }` (without `starts with`) assumes **zero algebraic laws** — not even swapping (`A ★ B = B ★ A`) or regrouping (`(A ★ B) ★ C = A ★ (B ★ C)`). You declare every ingredient explicitly:
- **`kind Path, State`** — declares categories of objects so unrelated things cannot mix.
- **`symbols:`** — declares named constants grouped by kind.
- **`op infix` / `op prefix` / `op call`** — declares operations (`infix` sits between two operands like `flip_A then flip_B`; `call` uses function syntax like `effect(...)`).
- **`distinct`** — declares that two expressions are unequal (`!=`).
- **`rule`** — declares an equality law (`=`), optionally conditional (`if ... then ...`).

This proof demonstrates three separate relations in one space: different expression trees (`by tree`), distinct paths (`!=`), and the same resulting room state (`=`):
```ptg
space "Light Switches" {
  kind Path, State
  symbols:
    flip_A, flip_B : Path
  op infix then : (Path, Path) -> Path
  op call effect : (Path) -> State
  distinct different_order: (flip_A then flip_B) != (flip_B then flip_A)
  rule same_room: effect(flip_A then flip_B) = effect(flip_B then flip_A)
}

prove ((flip_A then flip_B) != (flip_B then flip_A))
  and (effect(flip_A then flip_B) = effect(flip_B then flip_A))
  in "Light Switches" {
  1. (flip_A then flip_B) has different structure from (flip_B then flip_A) by tree
  2. (flip_A then flip_B) != (flip_B then flip_A) by different_order
  3. effect(flip_A then flip_B) = effect(flip_B then flip_A) by same_room
  Conclusion: from 2, 3
}
```

### Complete runnable examples in `examples/`
- `examples/grained_arithmetic.ptg`
- `examples/rational_geometry.ptg`
- `examples/algebraic_extensions.ptg`
- `examples/vectors_and_automata.ptg`
- `examples/two_light_switches.ptg`
- `examples/cancellation_proof.ptg`
- `examples/arithmetic_bridge.ptg`

---

## 9. Common Gotchas

- **Compound expressions after `simplify`, `combine`, `direction`, or `of`:** Wrap them in parentheses — `simplify (6/10)`, `combine (1/3 + 2/4)`, `direction (4a - 5a)`, `sum of (0 to 4)`.
- **Stray `a` vs. `1a`:** Standalone words are variables, so write `110 / 1a`, not `110 / a`.
- **Glued `2i` / `2k` vs. `2 * i` / `(2 * k)`:** Declared paired-number symbols stay separate from grains — write `1 / (2 * k)`, not `1 / 2k`, and don't reuse a declared symbol like `dx` as a grain (`1dx`) in the same file.
- **`1/3 + 2/4` stays uncombined:** Use `combine (...)` for a least common denominator (`10/12`), `simplify (...)` for lowest terms (`5/6`), or `check same_proportion(...)` to compare without altering records.
- **`Amount` vs. `Difference` vs. `Ratio` in `check`:** `check +50 == 50` and `check dx of d == 8` intentionally error because they have different kinds (`check +50 == +50` and `check dx of d == 8/1` pass).
- **`5a^4` vs. `(5a)^4` and `-2^2` vs. `(-2)^2`:** `5a^4` raises only the unit `a`; wrap the whole quantity as `(5a)^4` for `625a^4`. Likewise `-2^2` is `-4` while `(-2)^2` is `+4`. Exponents must be bare whole numbers `>= 1`.
- **Need a fresh session or stuck at `...>` in `ptg>`?** Type `:reset` to wipe the session clean, `:abort` to cancel an unfinished multi-line block, or `quit` to exit.
