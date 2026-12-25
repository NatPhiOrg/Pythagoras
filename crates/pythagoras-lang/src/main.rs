//! `ptg` CLI — run, check, expand, compact, or interactively explore `.ptg` programs and proofs.

use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use pythagoras_lang::{compact_source, expand_source, run_source, Session};

fn print_usage() {
    println!("ptg — The Pythagoras Project (Layers 0–2)");
    println!();
    println!("Usage:");
    println!("  ptg                     Start an interactive Pythagoras session (REPL)");
    println!("  ptg repl                Start an interactive Pythagoras session (REPL)");
    println!("  ptg run <file.ptg>      Run calculations, check assertions, and print proofs");
    println!("  ptg check <file.ptg>    Verify syntax, assertions, and proofs");
    println!(
        "  ptg expand <file.ptg>   Verify and print human-readable expanded code/proofs + glossary"
    );
    println!("  ptg compact <file.ptg>  Verify and print terse machine-compact code/proofs");
    println!("  ptg --help              Show this help message");
}

fn brace_balance(text: &str) -> (i64, bool) {
    let mut depth: i64 = 0;
    let mut saw_brace = false;
    let mut in_str = false;
    let mut escaped = false;
    let mut in_comment = false;
    for ch in text.chars() {
        if in_comment {
            if ch == '\n' {
                in_comment = false;
            }
            continue;
        }
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '#' => in_comment = true,
            '"' => in_str = true,
            '{' => {
                saw_brace = true;
                depth = depth.saturating_add(1);
            }
            '[' | '(' => depth = depth.saturating_add(1),
            '}' | ']' | ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    (depth, saw_brace)
}

fn first_line_without_comment(buffer: &str) -> &str {
    let first_line = buffer.lines().next().unwrap_or("");
    let mut in_str = false;
    let mut escaped = false;
    for (idx, ch) in first_line.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
        } else if ch == '#' {
            return first_line.get(..idx).unwrap_or("").trim();
        }
    }
    first_line.trim()
}

fn needs_more_input(buffer: &str) -> bool {
    let (depth, saw_brace) = brace_balance(buffer);
    if depth > 0 {
        return true;
    }
    if saw_brace {
        return false;
    }
    let first = first_line_without_comment(buffer);
    first == "grains"
        || first.starts_with("space ")
        || first.starts_with("prove ")
        || (first.starts_with("define ") && first.contains('(') && !first.contains('='))
}

fn print_help(topic: Option<&str>) {
    match topic.map(str::trim) {
        None | Some("") => {
            println!("The Pythagoras Project (ptg) — Quick Help");
            println!();
            println!("Workflow:");
            println!("  Use `ptg>` for quick calculations. For longer spaces and proofs, write a");
            println!("  plain-text `.ptg` file and run `ptg check`, `ptg run`, or `ptg expand`.");
            println!();
            println!("REPL commands:");
            println!("  help <topic>   Show examples for a topic below");
            println!("  :abort         Cancel an unfinished multi-line (`...>`) block");
            println!("  quit / exit    Leave the session (works anywhere, even inside `...>`)");
            println!();
            println!("Topics:");
            println!(
                "  help grains    Grained counts (`3a`, `1a`), `Amount` vs. `Difference`, `apply`, `measure`"
            );
            println!(
                "  help ratios    Unreduced ratios, scale-invariance (`combine`, `simplify`, `cancel`)"
            );
            println!(
                "  help algebra   Functions, exact √2 / i / rational squares (`h^2 = 3/4`), calculus"
            );
            println!(
                "  help lists     0-based lists, ranges (`0 to 4`), `map`, `zip`, `repeat`, `if`"
            );
            println!(
                "  help proofs    Writing proofs in \"GRA\" / \"RZA\" (`by arithmetic`) & proof rules"
            );
            println!(
                "  help spaces    Declaring custom zero-law spaces (`kind`, `symbols:`, `op`, `rule`)"
            );
        }
        Some("grain" | "grains") => {
            println!("Grains, Amounts & Differences:");
            println!("  3a + 4a                          # 7a  (Amount: non-negative count)");
            println!(
                "  110a + 110/1a                    # standalone `a` is a variable; grain is `1a`"
            );
            println!("  3px * 4px                        # 12px^2  (units multiply, never drop)");
            println!("  0px + 0tick                      # recorded zeros keep their units");
            println!("  100 - 30 - 20                    # +50 (Difference, direction: up)");
            println!("  4a - 5a                          # -1a (Difference, direction: down)");
            println!("  apply -1px to 5px                # 4px (Amount; errors if below zero)");
            println!(
                "  measure 47mm by 10mm             # 4 step(s) of (10mm) with (7mm) leftover"
            );
            println!("  grains {{                         # unit table (put before arithmetic)");
            println!("    base px");
            println!("    1mm = 1000px");
            println!("  }}");
        }
        Some("ratio" | "ratios") => {
            println!("Unreduced Ratios & Scale-Invariance:");
            println!(
                "  1/3 + 2/4                        # 1/3 + 2/4 (no silent scaling up or down)"
            );
            println!(
                "  33x + 14y + 33/4q                # plain quantities stay plain; no fake `/1`"
            );
            println!(
                "  combine (1/3 + 2/4)              # 10/12  (align onto least common denominator)"
            );
            println!(
                "  simplify (1/3 + 2/4)             # 5/6    (combine + reduce to lowest terms)"
            );
            println!("  simplify (6/10)                  # 3/5    (explicit downward reduction)");
            println!(
                "  cancel 10tick in ((47px / 10tick) * 10tick)  # 47px/1 (explicit unit cancel)"
            );
            println!(
                "  check same_proportion(3/5, 9/15) # compare proportions without altering records"
            );
            println!(
                "  direction (1/2 - 2/4)            # same   (exact rational zero, keeps records)"
            );
        }
        Some("algebra" | "calculus" | "ext" | "extensions") => {
            println!("Functions, Paired Numbers (√2, i, h^2 = p/q) & Calculus:");
            println!("  define f(x) = (1/2) * x * x + (1/3) * x + 1/7");
            println!(
                "  f(4 + 1dx)                       # lossless polynomial calculus (grain `1dx`)"
            );
            println!("  simplify f(4 + 1dx)              # 199/21 + 13dx/3 + 1dx^2/2");
            println!("  # Or in a fresh session/file, choose first-order truncation (`dx^2 = 0`):");
            println!("  define dx as dx^2 = 0            # algebraic calculus without limits");
            println!("  f(4 + dx)                        # 199/21 + 13/3*dx (exact derivative)");
            println!("  define t as t^2 = 2              # exact √2: (3 + 2 * t) * (3 - 2 * t)");
            println!(
                "  define i as i^2 = -1             # exact complex: (3 + 2 * i) * (1 - 4 * i)"
            );
            println!("  define h as h^2 = 3/4            # exact rational square: 1 / (1/2 + h)");
            println!("  base of (3 + 2 * i)              # 3/1  (and `i of z` reads the `i` part)");
            println!("  Note: write `2 * i` or `(2 * h)`, not glued `2i` / `2h`.");
        }
        Some("list" | "lists") => {
            println!("0-Based Lists, Ranges, Loops & Conditionals:");
            println!("  [1px, 2px] + [3px, 4px]          # [4px, 6px] (element-wise + / -)");
            println!("  let v = 0 to 4                   # [0, 1, 2, 3, 4]");
            println!("  v[0]                             # 0  (0-based indexing)");
            println!("  count of v                       # 5  (also `indices of v`, `sum of v`)");
            println!("  map [1, 2, 3] with x -> x * x    # [1, 4, 9]");
            println!("  zip [1px, 2px], [3px, 4px] with (a, b) -> a + b");
            println!("  repeat 5 times from 0mm with x -> x + 10mm");
            println!("  if 3a < 4a then 1 else 0         # pure conditional");
        }
        Some("proof" | "proofs") => {
            println!(
                "Writing Proofs (best edited in a `.ptg` file with `ptg check` / `ptg expand`):"
            );
            println!("  prove (1 + 1 = 2) in \"GRA\" {{");
            println!("    1. 1 + 1 = 2 by arithmetic");
            println!("    Conclusion: from 1");
            println!("  }}");
            println!();
            println!("Built-in arithmetic spaces:");
            println!(
                "  \"GRA\" (\"Grained Arithmetic\")          value equality (1px = 1px + 0tick)"
            );
            println!(
                "  \"RZA\" (\"Recorded Zero Arithmetic\")    recorded zeros (1px != 1px + 0tick)"
            );
            println!();
            println!("Proof step reasons:");
            println!("  by same                               reflexivity (X = X)");
            println!("  by flip <n>                           symmetry (A = B -> B = A)");
            println!(
                "  by chain (<m>, <n>)                   transitivity (A = B, B = C -> A = C)"
            );
            println!("  by replace <op> (<n1>, ...)           congruence inside an operation");
            println!("  by tree                               distinct syntax trees");
            println!(
                "  by <rule> (A = ..., B = ...)          apply a space rule (add `because of <n>`)"
            );
            println!(
                "  by arithmetic                         verify concrete Amount step in GRA/RZA"
            );
            println!("  by contradiction assuming L = R {{..}}  prove L != R using `by conflict on (..)`");
        }
        Some("space" | "spaces") => {
            println!("Declaring Custom Spaces (zero algebraic laws assumed unless declared):");
            println!("  space \"Solver\" starts with \"GRA\" {{");
            println!("    symbols:");
            println!("      x : Amount");
            println!("    rule given: x + 3 = 10");
            println!("  }}");
            println!();
            println!("Items inside `space \"Name\" {{ ... }}`:");
            println!("  kind Path                             declare a new kind");
            println!(
                "  symbols:                              declare named constants (grouped by kind)"
            );
            println!("    a, b : Path");
            println!(
                "  op infix then : (Path, Path) -> Path  declare `infix`, `prefix`, or `call` op"
            );
            println!("  rule r (A: Path): A then A = A        declare an equality law (or `if ... then ...`)");
            println!("  distinct d: a != b                    declare a distinctness axiom");
            println!();
            println!("See `docs/HOWTO.md` and `examples/*.ptg` for full runnable files.");
        }
        Some(other) => {
            println!("Unknown help topic \"{other}\".");
            println!("Available topics: grains, ratios, algebra, lists, proofs, spaces (or just `help`).");
        }
    }
}

fn run_repl() -> ExitCode {
    let mut session = match Session::new() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to start session: {e}");
            return ExitCode::FAILURE;
        }
    };

    println!("The Pythagoras Project (ptg) — interactive discrete math & proof session");
    println!(
        "Type an expression, `help` (or `help proofs`), `:abort` to cancel a block, or `quit`."
    );
    println!();

    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut lines = stdin.lock().lines();
    let mut buffer = String::new();

    loop {
        let prompt = if buffer.is_empty() { "ptg> " } else { "...> " };
        let _ = write!(stdout, "{prompt}");
        let _ = stdout.flush();

        let Some(Ok(line)) = lines.next() else {
            println!();
            if !buffer.trim().is_empty() {
                eprintln!("Error: unexpected end of input.");
                return ExitCode::FAILURE;
            }
            break;
        };
        let trimmed = line.trim();
        if trimmed == "quit" || trimmed == "exit" || trimmed == ":quit" {
            break;
        }
        if !buffer.is_empty() && trimmed == ":abort" {
            buffer.clear();
            println!("Cancelled multi-line block.");
            continue;
        }
        if buffer.is_empty() {
            if trimmed.is_empty() {
                continue;
            }
            if trimmed == "help" {
                print_help(None);
                continue;
            }
            if let Some(topic) = trimmed.strip_prefix("help ") {
                print_help(Some(topic));
                continue;
            }
        }

        if !buffer.is_empty() {
            buffer.push('\n');
        }
        buffer.push_str(&line);

        if needs_more_input(&buffer) {
            continue;
        }

        match session.eval_input(&buffer) {
            Ok(outputs) => {
                for out in outputs {
                    println!("{out}");
                }
            }
            Err(e) => {
                eprintln!("Error: {e}");
            }
        }
        buffer.clear();
    }

    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [] => run_repl(),
        [cmd] if cmd == "repl" => run_repl(),
        [flag] if flag == "--help" || flag == "-h" => {
            print_usage();
            ExitCode::SUCCESS
        }
        [flag] if flag == "--version" || flag == "-V" => {
            println!("ptg {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [cmd, path] if cmd == "run" || cmd == "check" => {
            let source = match fs::read_to_string(path) {
                Ok(text) => text,
                Err(e) => {
                    eprintln!("Error reading \"{path}\": {e}");
                    return ExitCode::FAILURE;
                }
            };
            match run_source(&source) {
                Ok(report) => {
                    if cmd == "run" {
                        for line in &report.outputs {
                            println!("{line}");
                        }
                        for checked in &report.proofs {
                            println!("{}", checked.render());
                        }
                    }
                    let conflicts = report.contradiction_count();
                    if conflicts > 0 {
                        eprintln!(
                            "CONTRADICTION ALERT ({path}): {conflicts} proof(s) found a contradiction in their premises or space rules:"
                        );
                        for checked in &report.proofs {
                            if checked.has_contradiction() {
                                let title = checked.proof().title();
                                let space = checked.proof().space().name();
                                for warning in checked.contradiction_warnings() {
                                    eprintln!(
                                        "  - proof \"{title}\" in space \"{space}\": {warning}"
                                    );
                                }
                            }
                        }
                        return ExitCode::FAILURE;
                    }
                    println!(
                        "OK ({path}): {} check(s) passed, {} proof(s) verified. No contradictions detected.",
                        report.checks_passed,
                        report.proofs.len()
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("Error in \"{path}\": {e}");
                    ExitCode::FAILURE
                }
            }
        }
        [cmd, path] if cmd == "expand" || cmd == "compact" => {
            let source = match fs::read_to_string(path) {
                Ok(text) => text,
                Err(e) => {
                    eprintln!("Error reading \"{path}\": {e}");
                    return ExitCode::FAILURE;
                }
            };
            let result = if cmd == "expand" {
                expand_source(&source)
            } else {
                compact_source(&source)
            };
            match result {
                Ok(formatted) => {
                    print!("{formatted}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("Error in \"{path}\": {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("Unknown arguments. Run `ptg --help` for usage.");
            ExitCode::FAILURE
        }
    }
}
