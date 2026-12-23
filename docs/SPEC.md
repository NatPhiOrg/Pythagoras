# Project Pythagoras (`ptg`) — Specification (v0.1, Layer 0)

This specification defines the exact, implementation-independent rules of **Project Pythagoras** (`ptg` CLI, `.ptg` source files). It grows lockstep with the crates in this workspace so every rule in the spec is tested by code.

- **Current coverage:** Layer 0 — the Zero-Law Algebraic Floor (`pythagoras-core`).
- **Planned next layers:** Layer 1 (`pythagoras-arith`), Layer 2 (`pythagoras-lang` / `ptg` CLI), Layer 3 (`pythagoras-engine`).

---

## 1. Design Principles

1. **Zero floating-point arithmetic.** No `f32`, `f64`, or decimal approximations exist anywhere in the language, verifier, or compute engine.
2. **Human-friendly expressions.** Every keyword, proof step, display form, and error message uses plain English rather than cryptic academic or compiler abbreviations.
3. **Clear parentheses.** Compound sub-expressions inside infix operations are always parenthesized when displayed — `(A then B) then C` vs. `A then (B then C)` — so grouping is never ambiguous, especially when associativity is not declared.
4. **Zero hidden laws.** At Layer 0, neither associativity nor commutativity is assumed. Every algebraic law must be explicitly declared inside a `Space`.

---

## 2. Layer 0: The Zero-Law Algebraic Floor (`pythagoras-core`)

### 2.1 Expressions
Every expression is a finite discrete tree built from three forms:

- **Symbol** (`0`, `1`, `a`, `e1`) — a concrete named constant belonging to a declared `Kind`.
- **Variable** (`A`, `B`, `X`) — a typed placeholder used inside general rules and proofs.
- **Combine** (`op(arg_1, ..., arg_n)`) — applying a declared operation to an ordered list of finite expressions.

Two expressions are **structurally equal** if and only if they have the exact same tree shape, operation names, and leaves. Grouping and argument order are preserved exactly.

### 2.2 Spaces
A **`Space`** is a named algebraic setting declaring:

- **Kinds** — named discrete types (for example `Amount`, `Difference`, `Rotation`).
- **Symbols** — concrete constants, each assigned one declared kind.
- **Operations** — named functions with a fixed list of input kinds, one output kind, and a display notation (`Call`, `Infix` for 2 inputs, or `Prefix` for 1 input).
- **Equality Rules (`left = right`)** — explicitly declared equations over typed placeholder variables, where both sides have the same kind.
- **Distinctness Rules (`left != right`)** — explicitly declared non-equalities over typed placeholder variables, where both sides have the same kind and are not structurally identical.

A new `Space` begins completely empty. A space may inherit declarations from a parent space via `extend`, or start fresh with zero inherited laws.

### 2.3 The Minimal Logical Floor (Proof Steps)
Every proof is a finite sequence of numbered steps (`step 1`, `step 2`, ...) inside a `Space`. Each step produces one verified **`Fact`** (`Equal`, `Distinct`, or `Contradiction`) using only these seven rules:

| Plain-English Step | Logical Law | What It Establishes |
|---|---|---|
| `Same(X)` | Reflexivity | `X = X` |
| `Flip(step)` | Symmetry | From `X = Y` gives `Y = X`; from `X != Y` gives `Y != X` |
| `Chain(s1, s2)` | Transitivity | From `X = Y` and `Y = Z` gives `X = Z` |
| `Replace(op, [s1..sn])` | Congruence | From `A_i = B_i` gives `op(A_1..A_n) = op(B_1..B_n)` |
| `ByRule(name, bindings)` | Instantiation | Plugs well-typed expressions into a declared equality rule |
| `ByDistinct(name, bindings)` | Distinctness | Plugs well-typed expressions into a declared distinctness rule |
| `Contradiction(eq, neq)` | Non-Contradiction | From `X = Y` and `X != Y` (or `Y != X`) establishes a contradiction |

Nothing else is built into Layer 0. In particular:
- Proving `(A + B) + C = A + (B + C)` is impossible unless the active `Space` explicitly declares a grouping (associativity) rule.
- Proving `A + B = B + A` is impossible unless the active `Space` explicitly declares an order (commutativity) rule.
- Absence vs. presence (`0 != 1` and cancellation) is encoded explicitly as distinctness and rules in Layer 1 (`pythagoras-arith`).
