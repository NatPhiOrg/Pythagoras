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
        "Type any expression, `let`, `define`, `grains`, `space`, `prove`, `help`, or `quit`."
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
        if buffer.is_empty() {
            if trimmed.is_empty() {
                continue;
            }
            if trimmed == "quit" || trimmed == "exit" {
                break;
            }
            if trimmed == "help" {
                println!("Examples:");
                println!("  3a + 4a                          # grained addition");
                println!("  4a - 5a                          # directed difference");
                println!("  define dx as dx^2 = 0            # algebraic calculus without limits");
                println!("  define f(x) = x * x              # pure function");
                println!("  f(4 + dx)                        # exact derivative: 16 + 8*dx");
                println!("  [1px, 2px] + [3px, 4px]          # finite 0-based lists");
                println!("  quit                             # exit session");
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
