//! `ptg` CLI — run and check `.ptg` programs and proofs.

use std::env;
use std::fs;
use std::process::ExitCode;

use pythagoras_lang::{compact_source, expand_source, run_source};

fn print_usage() {
    println!("ptg — Project Pythagoras (Layers 0–2)");
    println!();
    println!("Usage:");
    println!("  ptg run <file.ptg>      Run calculations, check assertions, and print proofs");
    println!("  ptg check <file.ptg>    Verify syntax, assertions, and proofs");
    println!(
        "  ptg expand <file.ptg>   Verify and print human-readable expanded proofs + glossary"
    );
    println!("  ptg compact <file.ptg>  Verify and print terse machine-compact proofs");
    println!("  ptg --help              Show this help message");
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [] => {
            print_usage();
            ExitCode::SUCCESS
        }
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
                        for proof in &report.proofs {
                            println!("{}", proof.render());
                        }
                    }
                    let conflicts = report.contradiction_count();
                    println!(
                        "OK ({path}): {} check(s) passed, {} proof(s) verified ({conflicts} contradiction(s)).",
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
