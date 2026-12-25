# How to Use Pythagoras (`ptg`)

This guide assumes no prior Rust experience and walks through creating your first `.ptg` file, using the interactive prompt, and writing calculations, ratios, calculus, and machine-checked proofs.

---

## 1. Your First `.ptg` File (2 Minutes)

A **`.ptg` file is just a plain text file** whose name ends in `.ptg`. You do not need any special app—create and edit `.ptg` files in any plain-text editor (VS Code, TextEdit set to *Make Plain Text*, Notepad, Sublime Text, nano, etc.).

### Installing `ptg` (one-time)
From the Pythagoras repository folder in your terminal:
```sh
cargo install --path crates/pythagoras-lang
```
Verify it works:
```sh
ptg --version
```

### Creating and running `hello.ptg`
Create a plain text file named `hello.ptg` with these lines:
```ptg
# Lines starting with # are comments.
let apples = 3a + 4a
let lights = 3/5 + 1/3

show apples
show lights
show combine lights
show simplify (6/10)

prove (1 + 1 = 2) in "GRA" {
  1. 1 + 1 = 2 by arithmetic
  Conclusion: from 1
}
```

Now run any of the four file commands from your terminal:
```sh
ptg check hello.ptg     # verify all checks and proofs cleanly
ptg run hello.ptg       # print every `show` output and verified proof
ptg expand hello.ptg    # show inline values, notes, and a plain-English proof glossary
ptg compact hello.ptg   # compress into terse machine-compact `.ptg`
```

### When to use `ptg` (interactive) vs. `.ptg` files
- **Quick 1-line calculations:** Run `ptg` with no arguments to open the interactive `ptg>` prompt. Type `help` (or `help ratios`, `help proofs`, etc.) for quick reminders, `:abort` to cancel an unfinished multi-line `...>` block, and `quit` or `exit` to leave.
- **Spaces, functions, and proofs:** Write them in a `.ptg` file in your editor (where you have normal mouse/cursor editing, undo, and copy/paste) and run `ptg check` / `ptg run` / `ptg expand`.

---

## 2. Grains, Amounts & Differences (`help grains`)

Every measured quantity glues its whole-number count directly to its unit (`3a`, `47mm`, `12px^2`). Standalone words like `a` or `total` are variable names—write **`1a`** for one unit of grain `a`.

```ptg
# Amounts (non-negative counts)
show 3a + 4a                 # 7a
show 1a + 1b                 # 1a + 1b  (different grains stay distinct)
show 3px * 4px               # 12px^2   (units multiply, never drop)
show 0px + 0tick             # 0px + 0tick  (zeros keep their recorded units)

# Differences (signed directed changes — always show a leading + or -)
show 4a - 5a                 # -1a  (direction: down)
show 100 - 30 - 20           # +50  (exact Amount -> Difference widening)
show (3a + 233e + 22) - (4t - 4e)  # +22 + 3a + 237e - 4t

# Shifting a non-negative Amount safely (errors if any grain drops below zero)
show apply -1px to 5px       # 4px

# Exact Euclidean measurement (whole steps + non-negative leftover)
let m = measure 47mm by 10mm
show steps of m              # +4
show remainder of m          # 7mm
```

### Declaring unit conversions (`grains { ... }`)
Put at most one `grains { ... }` block at the top of a file (before any `define`, `let`, `show`, `check`, or arithmetic space). Convertible units resolve to their finest shared base grain, and unit typos (even `0mn`) are caught immediately:
```ptg
grains {
  base px
  base tick
  1mm = 1000px
  1cm = 10mm
}

check 1cm == 10mm
show 1cm + 5mm               # 15000px
```

---

## 3. Ratios & Scale-Invariance (`help ratios`)

Driving through 5 stoplights and hitting 3 greens (`3/5`) does not mean 15 stoplights will give 9 greens (`9/15`), nor does `6/10` mean each block of 5 had 3 greens. Pythagoras keeps denominators and units intact until you explicitly declare a scale-invariance or cancellation step:

```ptg
# Different denominators and untouched plain quantities stay separate
show 1/3 + 2/4               # 1/3 + 2/4
show 33x + 14y + 33/4q       # 33x + 14y + 33/4q  (no fake `/1`)
show 11 + 1/5                # 11 + 1/5

# Explicit scale-invariance and cancellation
show combine (1/3 + 2/4)     # 10/12  (least common denominator; never reduces single terms)
show simplify (1/3 + 2/4)    # 5/6    (combine + reduce to lowest terms)
show simplify (6/10)         # 3/5
show cancel 2 in (6/10)      # 3/5    (cancel a specific factor)

# Units in ratios never cancel silently
let raw = (47px / 10tick) * 10tick
show raw                     # 470px·tick/10tick
show cancel 1tick in raw     # 470px/10
show cancel 10tick in raw    # 47px/1

# Comparing proportions without altering either stored record
check 1/3 + 2/4 != 5/6
check same_proportion(1/3 + 2/4, 5/6)
check same_proportion(3/5, 9/15)
show direction (1/2 - 2/4)   # same  (exact zero proportion; records stay intact)
```

---

## 4. Functions, Exact `√2` / `i` & Calculus (`help algebra`)

### Pure functions & lossless polynomial calculus
Keeping `1dx` as an ordinary grain preserves every polynomial derivative with zero truncation:
```ptg
define f(x) = (1/2) * x * x + (1/3) * x + 1/7

let expanded = f(4 + 1dx)
show expanded                # 16/2 + 4/3 + 1/7 + 8dx/2 + 1dx/3 + 1dx^2/2
show simplify expanded       # 199/21 + 13dx/3 + 1dx^2/2
```

### Exact paired-number systems (`define t as t^2 = k`)
Declare any integer or rational square law (`t^2 = 2`, `i^2 = -1`, `dx^2 = 0`, `h^2 = 3/4`). Always write explicit multiplication (`2 * i`, `(2 * h)`), never glued `2i` or `2h`:
```ptg
define eps as eps^2 = 0
define f(x) = (1/2) * x * x + (1/3) * x + 1/7
show f(4 + eps)              # 199/21 + 13/3*eps  (exact first derivative, no limits)

define t as t^2 = 2
check (3 + 2 * t) * (3 - 2 * t) == 1 + 0 * t

define i as i^2 = -1
let z = (3 + 2 * i) * (1 - 4 * i)
show z                       # 11 - 10*i
show base of z               # 11/1
show i of z                  # -10/1

define h as h^2 = 3/4        # exact unit equilateral triangle altitude
show h * h                   # 3/4 + 0*h
show 1 / (1/2 + h)           # -1 + 2*h
```

---

## 5. Lists, Ranges, Loops & Conditionals (`help lists`)

```ptg
let xs = 0 to 4              # [0, 1, 2, 3, 4]
show xs[0]                   # 0  (0-based index)
show count of xs             # 5
show sum of xs               # 10

show [1px, 2px] + [3px, 4px]                        # [4px, 6px]
show map [1, 2, 3] with x -> x * x                  # [1, 4, 9]
show zip [1px, 2px], [3px, 4px] with (a, b) -> a + b # [4px, 6px]
show repeat 5 times from 0mm with x -> x + 10mm     # 50mm
show if 3a < 4a then 1 else 0                       # 1
```

In repeated polynomial multiplication, call `simplify` inside `repeat` to keep terms compact:
```ptg
let p = 1/2 + 1x/3 + 1x^2/5
let pow5 = repeat 5 times from 1/1 with v -> simplify (v * p)
show pow5
```

---

## 6. Writing Proofs (`help proofs`)

Pythagoras comes with two built-in arithmetic spaces:
- **`"GRA"` (`"Grained Arithmetic"`):** Value equality (ignores whether zero-valued grains are recorded: `1px = 1px + 0tick`).
- **`"RZA"` (`"Recorded Zero Arithmetic"`):** Recorded-zero equality (every zero keeps its unit: `1px != 1px + 0tick`).

Inside `"GRA"`, `"RZA"`, or any space starting with one of them, `by arithmetic` verifies concrete `Amount` steps (`+`, `*`, `=`, `!=`) directly through Layer 1 while keeping the exact written expressions intact:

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

Run `ptg expand` on that file to see every rule, arithmetic witness, and a generated `# Terms & Rules Used` glossary.

### Proof step reasons at a glance
| Reason | Meaning |
|---|---|
| `by same` | Reflexivity (`X = X`) |
| `by flip <n>` | Symmetry (`A = B` → `B = A`) |
| `by chain (<m>, <n>)` | Transitivity (`A = B` and `B = C` → `A = C`) |
| `by replace <op> (<n1>, ...)` | Replace equal inputs inside an operation |
| `by tree` | Different syntax tree shapes (never contradicts `=`) |
| `by <rule> (A = ..., B = ...)` | Apply a declared rule (add `because of <n>` for `if ... then ...` rules) |
| `by arithmetic` | Verify a concrete `Amount` `=` or `!=` step in `"GRA"` / `"RZA"` |
| `by contradiction assuming L = R { ... }` | Derive a conflict (`by conflict on (<m>, <n>)`) to prove `L != R` |

---

## 7. Declaring Custom Zero-Law Spaces (`help spaces`)

Outside `"GRA"` and `"RZA"`, a `space` assumes **zero algebraic laws**—not even swapping (`A ★ B = B ★ A`) or regrouping (`(A ★ B) ★ C = A ★ (B ★ C)`). Every law must be declared explicitly:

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

For more complete runnable files, inspect the 7 scripts in [`examples/`](../examples):
- `examples/grained_arithmetic.ptg`
- `examples/rational_geometry.ptg`
- `examples/algebraic_extensions.ptg`
- `examples/vectors_and_automata.ptg`
- `examples/two_light_switches.ptg`
- `examples/cancellation_proof.ptg`
- `examples/arithmetic_bridge.ptg`

---

## 8. Common Gotchas

- **Stray `a` vs. `1a`:** Standalone words are variables, so write `110 / 1a`, not `110 / a`.
- **Glued `2i` / `2h` vs. `2 * i` / `(2 * h)`:** Algebraic extension symbols stay separate from measurement grains—write `1 / (2 * h)`, not `1 / 2h`.
- **`1/3 + 2/4` stays uncombined:** Use `combine (...)` for a common denominator (`10/12`), `simplify (...)` for lowest terms (`5/6`), or `same_proportion(...)` to compare without changing records.
- **`Amount` vs. `Difference` in `check`:** `100 - 30 - 20` widens cleanly to `+50` (`Difference`), but `check +50 == 50` intentionally errors because `Difference` and `Amount` are distinct types (`check +50 == +50` passes).
- **Stuck at `...>` in the REPL?** Type `:abort` to cancel the unfinished block, or `quit` to exit.
