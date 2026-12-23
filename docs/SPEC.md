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
- **Equality Rules (`left = right`)** — explicitly declared equations over typed placeholder variables, where both sides have the same kind.
- **Distinctness Rules (`left != right`)** — explicitly declared non-equalities over typed placeholder variables, where both sides have the same kind and are not structurally identical.

A new `Space` begins completely empty. A space may inherit declarations from a parent space via `extend`, or start fresh with zero inherited laws.

### 2.3 The Minimal Logical Floor (Proof Steps)
Every proof is a finite sequence of numbered steps (`step 1`, `step 2`, ...) inside a `Space`. Each step produces one verified **`Fact`** (`Equal`, `Distinct`, `SameStructure`, `DifferentStructure`, or `Contradiction`) using only these rules:

| Plain-English Step | Logical Operation | What It Establishes |
|---|---|---|
| `Same(X)` | Reflexivity | `X = X` |
| `Flip(step)` | Symmetry | Swaps the two sides of a previous `Equal`, `Distinct`, `SameStructure`, or `DifferentStructure` step |
| `Chain(s1, s2)` | Transitivity | From `X = Y` and `Y = Z` gives `X = Z`; from `X = Y` and `Y != Z` (or `X != Y` and `Y = Z`) gives `X != Z` |
| `Replace(op, [s1..sn])` | Congruence | From `A_i = B_i` gives `op(A_1..A_n) = op(B_1..B_n)` |
| `ByRule(name, bindings)` | Instantiation | Plugs well-typed expressions into a declared equality rule |
| `ByDistinct(name, bindings)` | Distinctness | Plugs well-typed expressions into a declared distinctness rule |
| `SameStructure(X, Y)` | Tree Inspection | Checks that `X` and `Y` share a kind and have the exact same tree structure |
| `DifferentStructure(X, Y)` | Tree Inspection | Checks that `X` and `Y` share a kind and have different tree structures |
| `Contradiction(eq, neq)` | Non-Contradiction | From `X = Y` and `X != Y` (or `Y != X`) establishes a contradiction |

Key boundaries enforced by Layer 0:
- **Zero-Law Guarantee:** In any space with no declared equality rules, the only equalities that can be proved are identical ones (`X = X`). No operation is ever assumed to allow swapping (commutativity) or regrouping (associativity)—any rearrangement must follow from rules explicitly declared in the active `Space`.
- **Distinctness does not chain with itself:** `X != Y` and `Y != Z` never proves `X != Z`, and `Replace` accepts only `Equal` steps (distinct inputs can still produce equal outputs).
- **Tree structure never contradicts value equality:** `Contradiction` accepts only `Equal` paired with `Distinct`. Proving that `A + B` and `B + A` have different tree structures while also proving `A + B = B + A` is completely normal.
- **Arithmetic lives in Layer 1:** Absence vs. presence (`0 != 1`) and cancellation are declared explicitly in Layer 1 (`pythagoras-arith`), not baked into Layer 0.

### 2.4 Verified Proof Records
When a proof passes verification, the checker returns a sealed **`VerifiedProof`** record:
- It is read-only after verification and keeps a snapshot of the exact `Space` and proof variables under which it was checked.
- Every verified step stores both its proved `Fact` and a plain-English explanation of *why* that step holds.
- If any step in the proof derived a `Contradiction`, the record flags it (`has_contradiction`) and highlights it prominently at the top when rendered so a contradiction can never go unnoticed.
