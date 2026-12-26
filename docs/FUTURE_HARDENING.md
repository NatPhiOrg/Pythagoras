# Future Hardening Reference (Not Implemented)

> **Status:** Archived reference code — **not compiled or active** in Pythagoras.
>
> **Philosophy:** Pythagoras keeps Layer 0 (`pythagoras-core`) completely free of arbitrary resource caps and keeps Layer 1/2 limits to a bare minimum (stack-overflow guards and typo guardrails). If a user deliberately crafts adversarial inputs to exhaust their own laptop's memory, that is outside the scope of a local mathematical tool.
>
> If Pythagoras is later embedded inside a general-purpose programming language, web playground, or multi-tenant server evaluating untrusted `.ptg` programs, the four tested hardening guards below can be reviewed and reintroduced selectively (alongside OS/container CPU and memory limits).

---

## 1. Layer 0 Derived Proof Expression Node Cap (`pythagoras-core`)

**Attack vector:** Starting from `1. by same 1` and chaining `by replace + (i, i)` 15+ times doubles the expression tree on every step (`440` bytes of source → `32,768` leaves per side), or a duplicating rule `rule dup (X: T): f(X) = g(X, X)` chained repeatedly.

**Approach:** Add iterative `Expression::node_count` and `Expression::substituted_node_count` in `crates/pythagoras-core/src/expr.rs`, and reject `Step::Replace` / `Step::ByRule` before cloning/substituting if either side would exceed `MAX_DERIVED_EXPR_NODES` (e.g., `16_384`).

```rust
// crates/pythagoras-core/src/expr.rs
impl Expression {
    pub fn node_count(&self) -> usize {
        let mut count = 0usize;
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            count = count.saturating_add(1);
            if let Self::Combine { args, .. } = node {
                for arg in args {
                    stack.push(arg);
                }
            }
        }
        count
    }

    pub fn substituted_node_count(&self, bindings: &BTreeMap<String, Expression>) -> usize {
        let mut count = 0usize;
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            match node {
                Self::Symbol(_) => count = count.saturating_add(1),
                Self::Variable(name) => {
                    if let Some(bound) = bindings.get(name) {
                        count = count.saturating_add(bound.node_count());
                    } else {
                        count = count.saturating_add(1);
                    }
                }
                Self::Combine { args, .. } => {
                    count = count.saturating_add(1);
                    for arg in args {
                        stack.push(arg);
                    }
                }
            }
        }
        count
    }
}
```

In `crates/pythagoras-core/src/proof.rs`:
- In `Step::Replace`, sum `1 + left.node_count()` and `1 + right.node_count()` across borrowed references before calling `.cloned().collect()`.
- In `Step::ByRule`, check `concl_left.substituted_node_count(bindings)` and `concl_right.substituted_node_count(bindings)` before calling `decl.conclusion.substitute(bindings)`.

---

## 2. Shared `Rc` List Virtual-Size Cap & List Step Charging (`pythagoras-lang`)

**Attack vector:** `repeat 60 times from [1] with x -> [x, x]` builds a shared `Rc` DAG of depth `61 <= MAX_VALUE_DEPTH (64)` in ~240 steps, whose unmemoized traversal (`Display`, `==`, `+`, `-`) visits $2^{60}$ leaves. Similarly, `map (1 to 320) with _ -> (1 to 320)` creates `102,400` leaves without any shared references, and `repeat 1000 times from xs with v -> v + xs` performs 100M element additions in 1,000 loop iterations.

**Approach:** Track memoized virtual leaf/empty-list count alongside nesting depth in `eval_ops.rs` (`scalar = 1`, `[] = 1`, non-empty list = saturating sum of children — preserving a flat `100,000`-item range), enforce incrementally during `eval_list`/`eval_map`/`eval_zip`, and charge `value_leaf_count` against `eval_steps` before list `==`/`!=`/`+`/`-`.

```rust
// crates/pythagoras-lang/src/eval_ops.rs
fn value_depth_and_leaves(
    val: &Value,
    memo: &mut BTreeMap<usize, (usize, usize)>,
) -> (usize, usize) {
    let Value::List(items) = val else {
        return (0, 1);
    };
    let key = Rc::as_ptr(items) as usize;
    if let Some(&cached) = memo.get(&key) {
        return cached;
    }
    if items.is_empty() {
        memo.insert(key, (1, 1));
        return (1, 1);
    }
    let mut max_child_depth = 0usize;
    let mut total_leaves = 0usize;
    for item in items.iter() {
        let (d, leaves) = value_depth_and_leaves(item, memo);
        if d > max_child_depth {
            max_child_depth = d;
        }
        total_leaves = total_leaves.saturating_add(leaves);
    }
    let res = (max_child_depth.saturating_add(1), total_leaves);
    memo.insert(key, res);
    res
}

pub(crate) fn value_leaf_count(val: &Value) -> usize {
    let mut memo = BTreeMap::new();
    value_depth_and_leaves(val, &mut memo).1
}
```

In `make_list`, `eval_list`, `eval_map`, and `eval_zip`, reject as soon as `running_leaves > MAX_LIST_LEN (100_000)`. In `eval.rs`, charge `tick_eval_steps(line, &mut self.eval_steps, value_leaf_count(&l))?` before list `==`, `!=`, `+`, and `-`.

---

## 3. Ordinary `.ptg` Multi-Grain Product & Sum Term Caps (`pythagoras-lang`)

**Attack vector:** Chaining 17–24 `let` statements multiplying `(1 + 1x^(2^k))` doubles the number of distinct unit terms on every line (`Amount::pair` / `Difference::pair` are uncapped in Layer 1, unlike `Ratio::mul` and `pow`).

**Approach:** Keep Layer 1 `Amount::pair` and `Difference::pair` uncapped for Rust callers, and enforce pairwise ops (`lhs.terms().len() * rhs.terms().len() <= 2_000_000`) and resulting distinct terms (`<= MAX_RATIO_TERMS = 100_000`) inside `eval_ops.rs` (`apply_add`, `apply_sub`, `apply_mul`) and `proof_bridge.rs` (`eval_space_amount`).

```rust
// crates/pythagoras-lang/src/eval_ops.rs
pub(crate) const MAX_TERM_OPS: usize = 2_000_000;

pub(crate) fn check_pair_ops(line: usize, lhs_terms: usize, rhs_terms: usize) -> LangResult<()> {
    if lhs_terms.saturating_mul(rhs_terms) > MAX_TERM_OPS {
        return Err(LangError::at(
            line,
            format!(
                "Multiplication exceeded the safety limit of {MAX_TERM_OPS} term multiplications in one step."
            ),
        ));
    }
    Ok(())
}

pub(crate) fn check_amount_terms(line: usize, amount: Amount) -> LangResult<Amount> {
    if amount.terms().len() > MAX_RATIO_TERMS {
        return Err(LangError::at(
            line,
            format!("Quantity exceeded the limit of {MAX_RATIO_TERMS} distinct unit terms."),
        ));
    }
    Ok(amount)
}
```

---

## 4. Pre-Evaluation Structural AST Walk for Programmatic Rust Callers (`eval_program`)

**Attack vector:** A Rust caller bypassing `parse()` and hand-constructing a `Program` AST can place malformed subtrees (reserved loop variable names, duplicate `zip` variables, invalid `Grained` factors with `exp == 0`, arithmetic `Call("same_proportion")`, or depth > `MAX_EXPR_DEPTH`) inside untaken `if` branches or `repeat 0` bodies. Normal `.ptg` source files always go through `parse()`, which already rejects all of these.

**Approach:** Call a recursive `validate_program_ast(&Program)` at the entry of `eval_program` and `eval_program_with_notes` that mirrors `parser.rs` rules (0-based depth `<= MAX_EXPR_DEPTH` on compound `ArithExpr` and `SpaceExpr` nodes, `<= MAX_SUBPROOF_DEPTH` on `ProofReason::Contradiction`, `validate_binding_name` on all bindings/loop vars, duplicate parameter/zip checks, `build_grained_unit` on `ArithExpr::Grained`, and rejecting `ArithExpr::Call { name: "same_proportion", .. }`) across both `if` branches without evaluating either branch.
