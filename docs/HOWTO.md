# How to Use Pythagoras (`ptg`)

This guide assumes no prior Rust experience. It explains what a `.ptg` file is, how the interactive prompt differs from `.ptg` files, and every piece of syntax before using it.

---

## 1. Getting Started & Your First `.ptg` File

### Installing `ptg` (one-time)
From the Pythagoras repository folder in your terminal:
```sh
cargo install --path crates/pythagoras-lang
```
Check that it installed:
```sh
ptg --version
```

### Interactive prompt (`ptg`) vs. `.ptg` files
There are two ways to run Pythagoras:

1. **Interactive prompt (`ptg`):** Run `ptg` with no arguments for quick one-line calculations. Just type an expression like `3a + 4a` and press Enter—**you do not need to write `show`**. Type `help` (or `help ratios`, `help proofs`, etc.) for quick reminders, `:abort` to cancel an unfinished multi-line `...>` block, and `quit` or `exit` to leave.
2. **`.ptg` files (recommended for anything multi-line, especially spaces and proofs):** A `.ptg` file is just an ordinary **plain text file** whose name ends in `.ptg`. Create and edit it in any plain-text editor (VS Code, TextEdit set to *Make Plain Text*, Notepad, nano, etc.).

### The four basic statements in a `.ptg` file
In a `.ptg` file, nothing prints unless you ask for it, and every top-level line starts with a clear keyword:

- **`let name = expr`** — gives a value a name (names cannot be reassigned later in a file).
- **`show expr`** — prints `expr`'s value when you run `ptg run` (not needed in the interactive `ptg>` prompt).
- **`check cond`** — verifies a condition (`==`, `!=`, `<`, `<=`, `>`, `>=`, or `same_proportion(...)`); fails with an error if the condition is false.
- **`prove (...) in "Space" { ... }`** — verifies a step-by-step symbolic proof.

Two global rules to know right away:
- **No decimal fractions:** Pythagoras rejects decimal literals like `4.7`. Write exact integer ratios (`47 / 10`) or use a finer unit (`47mm` instead of `4.7cm`).
- **`=` vs. `==`:** In calculations, `=` binds a name (`let x = 5`) and `==` tests whether two evaluated values are equal (`check 3a + 4a == 7a`). Inside `space` and `prove` blocks, `=` means mathematical equality (`x + 3mm = 1cm`).

### Create and run `hello.ptg`
Save these lines as a plain text file named `hello.ptg`:
```ptg
# Lines starting with # are comments.
let apples = 3a + 4a
let lights = 3/5 + 1/3

show apples
show lights
show combine lights
show simplify (6/10)

check apples == 7a

prove (1 + 1 = 2) in "GRA" {
  1. 1 + 1 = 2 by arithmetic
  Conclusion: from 1
}
```

Then run any of the four CLI commands from your terminal:
```sh
ptg check hello.ptg     # verify every `check` and `prove` without printing `show` lines
ptg run hello.ptg       # print every `show` output and every verified proof
ptg expand hello.ptg    # print inline evaluated values, notes, and a plain-English proof glossary
ptg compact hello.ptg   # compress code and proofs into terse machine-compact `.ptg`
```

---

## 2. Grains, Amounts & Differences (`help grains`)

### Grains (units)
Every measured quantity glues its whole-number count directly onto its unit name: `3a`, `47mm`, `10tick`.
- **Standalone words are variables, not units:** `a` looks up a variable named `a`; write **`1a`** for one unit of grain `a`.
- **You can use any unit name immediately** without declaring it first (`3a + 4a`, `10tick`).
- **Compound and squared units:** Multiplying two units combines them with `·` (`3px * 4tick` prints `12px·tick`), and multiplying a unit by itself gives a power (`3px * 4px` prints `12px^2`). Units never silently disappear.
- **Recorded zeros:** Even at zero, quantities keep their units (`0px` stays `0px`, `4a - 4a` gives `+0a`, `0px + 0tick` keeps both `px` and `tick`).

### `Amount` vs. `Difference`
Pythagoras keeps non-negative counts (**`Amount`**, like `7a` or `12px^2`) distinct from signed directed changes (**`Difference`**, which always display a leading `+` or `-` sign, like `+50`, `-1a`, or `-4e + 4t`):
- Pure addition and multiplication of `Amount`s stay `Amount`.
- Subtraction (`-`) and unary `+`/`-` produce a `Difference`. Mixing an `Amount` with a `Difference` in `+`, `-`, or `*` widens cleanly to a `Difference` (`100 - 30 - 20` → `+50`), preserving every grain and recorded zero.
- To shift a non-negative `Amount` and keep the result an `Amount` (failing cleanly if any grain would drop below zero), use **`apply <diff> to <amount>`**.
- Comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`) require matching kinds, so `check +50 == 50` is an error (`Difference` vs. `Amount`).

### Reading named parts with `of`
Pythagoras reads named parts of structured values using plain English **`<part> of <value>`**—for example `steps of m`, `remainder of m`, `count of xs`, `sum of xs`, `base of z`, and `i of z`.

```ptg
# Amounts (non-negative counts)
show 3a + 4a                       # 7a
show 1a + 1b                       # 1a + 1b  (different grains stay distinct)
show 3px * 4px                     # 12px^2
show 3px * 4tick                   # 12px·tick
show 0px + 0tick                   # 0px + 0tick

# Differences (signed directed changes)
show 4a - 5a                       # -1a
show direction (4a - 5a)           # down
show 100 - 30 - 20                 # +50
show (3a + 233e + 22) - (4t - 4e)  # +22 + 3a + 237e - 4t

# Checked shift on a non-negative Amount (errors if it drops below zero)
show apply -1px to 5px             # 4px

# Exact Euclidean measurement: whole steps + non-negative leftover
let m = measure 47mm by 10mm
show steps of m                    # +4
show remainder of m                # 7mm
```

### Optional unit-conversion table (`grains { ... }`)
If you want related units to convert automatically (and want typos like `0mn` caught immediately), put one `grains { ... }` block at the **top** of the file before any `define`, `let`, `show`, `check`, or arithmetic space.
- `base <name>` declares the smallest indivisible grain in a unit family.
- `1<derived> = <count><existing>` defines a larger unit in terms of an already-declared unit. All convertible units resolve down to their shared `base` grain.

```ptg
grains {
  base px
  base tick
  1mm = 1000px
  1cm = 10mm
}

check 1cm == 10mm
show 1cm + 5mm                     # 15000px
```

---

## 3. Ratios & Scale-Invariance (`help ratios`)

Driving through 5 stoplights and hitting 3 greens (`3/5`) does not mean 15 stoplights will give 9 greens (`9/15`), nor does `6/10` mean each group of 5 had 3 greens. Pythagoras therefore never silently scales ratios **up** (`1/3 + 2/4 → 10/12`), never silently reduces them **down** (`6/10 → 3/5`), and never silently cancels units (`mm/mm` or `tick/tick`).

Three explicit operations declare the exact assumption you want:
- **`combine r`** — aligns matching-unit terms onto their least common denominator (leaves single terms like `20/40` unreduced).
- **`simplify r`** — combines matching-unit terms **and** reduces to lowest terms with positive denominators (never touches units).
- **`cancel <amount> in r`** — removes one chosen numeric factor or matching unit from both top and bottom of every term.

To compare proportions without changing either stored record, use **`same_proportion(a, b)`** (or `<`, `<=`, `>`, `>=`).

```ptg
# Different denominators and untouched plain quantities stay separate
show 1/3 + 2/4                     # 1/3 + 2/4
show 33x + 14y + 33/4q             # 33x + 14y + 33/4q  (no fake `/1`)
show 11 + 1/5                      # 11 + 1/5

# Explicit scale-invariance
show combine (1/3 + 2/4)           # 10/12
show simplify (1/3 + 2/4)          # 5/6
show simplify (6/10)               # 3/5
show cancel 2 in (6/10)            # 3/5

# Explicit unit cancellation
let raw = (47px / 10tick) * 10tick
show raw                           # 470px·tick/10tick
show cancel 1tick in raw           # 470px/10
show cancel 10tick in raw          # 47px/1

# Stored equality vs. proportional comparison
check 1/3 + 2/4 != 5/6
check same_proportion(1/3 + 2/4, 5/6)
check same_proportion(3/5, 9/15)
show direction (1/2 - 2/4)         # same  (exact zero proportion; records stay intact)
```

---

## 4. Functions, Exact `√2` / `i` & Calculus (`help algebra`)

### Pure functions (`define f(x) = ...`)
Define reusable, non-recursive formulas with `define name(arg1, arg2) = expr` (or a multi-line `{ let ... }` block ending with the return expression).

### Lossless polynomial calculus (using `1dx` as a grain)
Evaluating a polynomial at `4 + 1dx` (where `1dx` is an ordinary grain) preserves the value, slope, curvature, and every higher-order coefficient with zero truncation:
```ptg
define f(x) = (1/2) * x * x + (1/3) * x + 1/7

let expanded = f(4 + 1dx)
show expanded                      # 16/2 + 4/3 + 1/7 + 8dx/2 + 1dx/3 + 1dx^2/2
show simplify expanded             # 199/21 + 13dx/3 + 1dx^2/2
```

### First-order calculus without limits (`define dx as dx^2 = 0`)
To explicitly discard `dx^2` and higher powers so any polynomial or invertible rational formula returns `f(x) + f'(x) * dx` directly, declare `dx` as a paired-number rule (`define dx as dx^2 = 0`):
```ptg
define dx as dx^2 = 0
define f(x) = (1/2) * x * x + (1/3) * x + 1/7

let d = f(4 + dx)
show d                             # 199/21 + 13/3*dx
show base of d                     # 199/21  (function value)
show dx of d                       # 13/3    (exact derivative)
```

### Exact `√2`, `i`, and rational squares (`define t as t^2 = k`)
The same `define <sym> as <sym>^2 = <k>` syntax works for any integer or rational `k`. Because extension symbols are separate from measurement grains, always write explicit `*` (for example `2 * i` or `1 / (2 * h)`), never glued `2i` or `2h`:
```ptg
define t as t^2 = 2                # exact √2
check (3 + 2 * t) * (3 - 2 * t) == 1 + 0 * t

define i as i^2 = -1               # exact complex arithmetic
let z = (3 + 2 * i) * (1 - 4 * i)
show z                             # 11 - 10*i
show base of z                     # 11/1
show i of z                        # -10/1

define h as h^2 = 3/4              # exact unit equilateral triangle altitude
show h * h                         # 3/4 + 0*h
show 1 / (1/2 + h)                 # -1 + 2*h
```

---

## 5. Lists, Ranges, Loops & Conditionals (`help lists`)

- **Lists `[a, b, c]`** use **0-based indexing**: `xs[0]` is the first item, `xs[1]` is the second.
- **Inclusive ranges `a to b`** include both endpoints (`0 to 4` is `[0, 1, 2, 3, 4]`).
- **The arrow `with x -> expr`** means *"for each item (or current state), call it `x` and compute `expr`."*
- **Conditionals** use `if <cond> then <expr1> else <expr2>`.

```ptg
let xs = 0 to 4                    # [0, 1, 2, 3, 4]
show xs[0]                         # 0
show count of xs                   # 5
show sum of xs                     # 10

show [1px, 2px] + [3px, 4px]                          # [4px, 6px]
show map [1, 2, 3] with x -> x * x                    # [1, 4, 9]
show zip [1px, 2px], [3px, 4px] with (a, b) -> a + b  # [4px, 6px]
show repeat 5 times from 0mm with x -> x + 10mm       # 50mm
show if 3a < 4a then 1 else 0                         # 1
```

In repeated polynomial multiplication, call `simplify` inside `repeat` to keep both term counts and denominators compact:
```ptg
let p = 1/2 + 1x/3 + 1x^2/5
let pow5 = repeat 5 times from 1/1 with v -> simplify (v * p)
show pow5
```

---

## 6. Writing Proofs (`help proofs`)

Every proof checks finite logical steps inside a named **space** (a collection of kinds, symbols, operations, and rules):

1. **Built-in arithmetic spaces:**
   - **`"GRA"` (`"Grained Arithmetic"`):** Value equality—ignores whether zero-valued grains are recorded (`1px = 1px + 0tick`), and includes built-in laws like `order`, `grouping`, `add_zero_left`, and `cancel_add` (`if A + C = B + C then A = B`).
   - **`"RZA"` (`"Recorded Zero Arithmetic"`):** Recorded-zero equality—every zero keeps its unit (`1px != 1px + 0tick`), with recorded-zero `cancel_add` (`if A + C = B + C then A + (0 * C) = B + (0 * C)`).
2. **Extending a space (`starts with`):** `space "Solver" starts with "GRA"` inherits all built-in laws of `"GRA"` and lets you add extra symbols (`symbols: x : Amount`) and assumptions (`rule given: x + 3mm = 1cm`).
3. **Importing concrete calculations (`by arithmetic`):** Inside `"GRA"`, `"RZA"`, or any space starting with them, `by arithmetic` verifies a concrete `Amount` equation or inequality (`+`, `*`, `=`, `!=`) through Layer 1 while keeping your exact written terms intact.
4. **Using a rule with variables (`cancel_add`):** `by cancel_add (A = x, B = 7mm, C = 3mm) because of 3` plugs `x`, `7mm`, `3mm` into the rule's variables `A`, `B`, `C` and cites line `3` as proof of the rule's `if` condition.
5. **Closing the proof (`Conclusion:`):** `Conclusion: from 4` tells the checker that line `4` establishes the goal written after `prove (...)`.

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

Try running `ptg expand` on that file to see every rule expanded with inline arithmetic witnesses and a generated `# Terms & Rules Used` glossary.

### Proof step reasons at a glance
| Reason | Meaning |
|---|---|
| `by same` | Reflexivity (`X = X`) |
| `by flip <n>` | Symmetry (`A = B` → `B = A`) |
| `by chain (<m>, <n>)` | Transitivity (`A = B` and `B = C` → `A = C`) |
| `by replace <op> (<n1>, ...)` | Replace equal inputs inside an operation |
| `by tree` | Different syntax tree shapes (`has different structure from`) |
| `by <rule> (A = ..., B = ...)` | Apply a declared rule (add `because of <n>` for `if ... then ...` rules) |
| `by arithmetic` | Verify a concrete `Amount` `=` or `!=` step in `"GRA"` / `"RZA"` |
| `by contradiction assuming L = R { ... }` | Derive a conflict (`by conflict on (<m>, <n>)`) to prove `L != R` |

---

## 7. Declaring Custom Zero-Law Spaces (`help spaces`)

A standalone `space "Name" { ... }` assumes **zero algebraic laws**—not even swapping (`A ★ B = B ★ A`) or regrouping (`(A ★ B) ★ C = A ★ (B ★ C)`). You declare every piece explicitly:
- **`kind K1, K2`** — names the categories of objects in your space (preventing invalid mixing).
- **`symbols:`** — lists named constants grouped by kind (`flip_A, flip_B : Path`).
- **`op infix` / `op prefix` / `op call`** — declares operations and their input/output kinds (`infix` sits between two operands like `flip_A then flip_B`; `call` uses function syntax like `effect(...)`).
- **`rule`** — declares an equality law (`=`), optionally conditional (`if ... then ...`).
- **`distinct`** — declares that two expressions are unequal (`!=`).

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

For more complete runnable files, see [`examples/`](../examples):
- `examples/grained_arithmetic.ptg`
- `examples/rational_geometry.ptg`
- `examples/algebraic_extensions.ptg`
- `examples/vectors_and_automata.ptg`
- `examples/two_light_switches.ptg`
- `examples/cancellation_proof.ptg`
- `examples/arithmetic_bridge.ptg`

---

## 8. Common Gotchas

- **`show` in files vs. REPL:** In `.ptg` files, use `show` to print a value with `ptg run`. In `ptg>`, just type the expression directly (`3a + 4a`).
- **Stray `a` vs. `1a`:** Standalone words are variables, so write `110 / 1a`, not `110 / a`.
- **Glued `2i` / `2h` vs. `2 * i` / `(2 * h)`:** Algebraic extension symbols stay separate from measurement grains—write `1 / (2 * h)`, not `1 / 2h`.
- **`1/3 + 2/4` stays uncombined:** Use `combine (...)` for a common denominator (`10/12`), `simplify (...)` for lowest terms (`5/6`), or `same_proportion(...)` to compare without changing records.
- **`Amount` vs. `Difference` in `check`:** `100 - 30 - 20` widens cleanly to `+50` (`Difference`), but `check +50 == 50` intentionally errors because `Difference` and `Amount` are distinct kinds (`check +50 == +50` passes).
- **Stuck at `...>` in `ptg>`?** Type `:abort` to cancel the unfinished multi-line block, or `quit` to exit.
