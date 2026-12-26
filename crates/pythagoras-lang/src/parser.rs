//! Recursive-descent parser for `.ptg` source files.

use std::collections::BTreeMap;

use pythagoras_core::Notation;

use crate::ast::{
    format_unit_factors, ArithExpr, ConclusionItem, CondExpr, GrainDecl, NumberedStep, Program,
    ProofClaim, ProofDecl, ProofReason, SpaceClaim, SpaceDecl, SpaceExpr, SpaceItem, StepRef, Stmt,
};
use crate::error::{LangError, LangResult};
use crate::lexer::{lex, Token, TokenKind};

/// Maximum expression tree depth (both nesting and long flat operator chains)
/// allowed during parsing so runaway inputs return a clean error instead of
/// overflowing the call stack.
const MAX_EXPR_DEPTH: usize = 256;

/// Maximum nesting depth of `by contradiction` subproof blocks.
const MAX_SUBPROOF_DEPTH: usize = 64;

/// Parse a complete `.ptg` source string into a [`Program`].
pub fn parse(source: &str) -> LangResult<Program> {
    let tokens = lex(source)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        expr_depth: 0,
        subproof_depth: 0,
    };
    parser.parse_program()
}

/// One parsed interactive REPL input: either one or more statements, or a bare expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReplInput {
    Program(Program),
    Expr(ArithExpr),
}

/// Parse one interactive REPL snippet as statements or as a bare arithmetic expression.
pub(crate) fn parse_repl_input(source: &str) -> LangResult<ReplInput> {
    let tokens = lex(source)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        expr_depth: 0,
        subproof_depth: 0,
    };
    parser.skip_newlines();
    if matches!(parser.peek().kind, TokenKind::Eof) {
        return Ok(ReplInput::Program(Program {
            statements: Vec::new(),
        }));
    }
    let starts_stmt = matches!(
        &parser.peek().kind,
        TokenKind::Word(w)
            if matches!(
                w.as_str(),
                "grains" | "let" | "define" | "show" | "check" | "space" | "prove"
            )
    );
    if starts_stmt {
        Ok(ReplInput::Program(parser.parse_program()?))
    } else {
        let expr = parser.parse_arith_expr()?;
        parser.skip_newlines();
        if !matches!(parser.peek().kind, TokenKind::Eof) {
            let tok = &parser.peek().kind;
            if matches!(
                tok,
                TokenKind::EqEq
                    | TokenKind::NotEq
                    | TokenKind::Lt
                    | TokenKind::LtEq
                    | TokenKind::Gt
                    | TokenKind::GtEq
            ) {
                return Err(LangError::at(
                    parser.line(),
                    format!(
                        "Unexpected {tok} after expression. Did you mean `check {}`?",
                        source.trim()
                    ),
                ));
            }
            return Err(LangError::at(
                parser.line(),
                format!("Unexpected {tok} after expression."),
            ));
        }
        Ok(ReplInput::Expr(expr))
    }
}

fn is_reserved_word(word: &str) -> bool {
    matches!(
        word,
        "grains"
            | "base"
            | "let"
            | "define"
            | "as"
            | "show"
            | "check"
            | "same_proportion"
            | "space"
            | "prove"
            | "if"
            | "then"
            | "else"
            | "measure"
            | "by"
            | "apply"
            | "to"
            | "repeat"
            | "times"
            | "from"
            | "with"
            | "map"
            | "zip"
            | "combine"
            | "simplify"
            | "cancel"
            | "in"
            | "direction"
            | "of"
            | "contradiction"
            | "GRA"
            | "RZA"
    )
}

/// Returns `true` if `name` has the lexical form of a `.ptg` word identifier.
pub(crate) fn is_word_ident(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {
            chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        _ => false,
    }
}

/// Validate that `name` is a legal non-reserved identifier for binding position `what`.
pub(crate) fn validate_binding_name(line: usize, name: &str, what: &str) -> LangResult<()> {
    if !is_word_ident(name) {
        return Err(LangError::at(
            line,
            format!(
                "Invalid {what} \"{name}\": names must start with a letter or '_' and contain only letters, digits, and '_'."
            ),
        ));
    }
    if is_reserved_word(name) {
        return Err(LangError::at(
            line,
            format!("Cannot use reserved keyword \"{name}\" as {what}."),
        ));
    }
    Ok(())
}

/// Validate a word name used as an infix operation (allows `"then"`, rejects other keywords/delimiters).
pub(crate) fn validate_infix_word_name(line: usize, name: &str) -> LangResult<()> {
    if name == "then" {
        return Ok(());
    }
    if is_reserved_infix_word(name) {
        return Err(LangError::at(
            line,
            format!(
                "Cannot use \"{name}\" as an infix operation name because \"{name}\" separates proof or space clauses."
            ),
        ));
    }
    validate_binding_name(line, name, "infix operation name")
}

fn is_reserved_proof_reason(word: &str) -> bool {
    matches!(
        word,
        "same"
            | "flip"
            | "chain"
            | "replace"
            | "tree"
            | "arithmetic"
            | "conflict"
            | "contradiction"
    )
}

fn is_reserved_infix_word(word: &str) -> bool {
    matches!(
        word,
        "and" | "assuming" | "because" | "by" | "for" | "from" | "has" | "in"
    )
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    expr_depth: usize,
    subproof_depth: usize,
}

impl Parser {
    fn check_expr_depth(&self, line: usize, extra: usize) -> LangResult<()> {
        if self.expr_depth.saturating_add(extra) > MAX_EXPR_DEPTH {
            return Err(LangError::at(
                line,
                format!(
                    "Expression has too many chained or nested operations (limit: {MAX_EXPR_DEPTH}). Break long expressions into smaller `let` steps."
                ),
            ));
        }
        Ok(())
    }

    fn check_ast_height(&self, line: usize, height: usize) -> LangResult<()> {
        if height > MAX_EXPR_DEPTH {
            return Err(LangError::at(
                line,
                format!(
                    "Expression has too many chained or nested operations (limit: {MAX_EXPR_DEPTH}). Break long expressions into smaller `let` steps."
                ),
            ));
        }
        Ok(())
    }

    fn expect_binding_name(&mut self, what: &str) -> LangResult<String> {
        let line = self.line();
        let name = self.expect_ident(what)?;
        validate_binding_name(line, &name, what)?;
        Ok(name)
    }
    fn peek(&self) -> &Token {
        self.peek_at(0)
    }

    fn peek_at(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.pos.saturating_add(offset))
            .or_else(|| self.tokens.last())
            .unwrap_or(&EOF_TOKEN)
    }

    fn line(&self) -> usize {
        self.peek().line
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos < self.tokens.len() {
            self.pos = self.pos.saturating_add(1);
        }
        tok
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn at_word(&self, expected: &str) -> bool {
        matches!(&self.peek().kind, TokenKind::Word(w) if w == expected)
    }

    fn consume_word(&mut self, expected: &str) -> bool {
        if self.at_word(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect_word(&mut self, expected: &str) -> LangResult<()> {
        if self.consume_word(expected) {
            Ok(())
        } else {
            Err(LangError::at(
                self.line(),
                format!("Expected \"{expected}\", but found {}.", self.peek().kind),
            ))
        }
    }

    fn expect_ident(&mut self, what: &str) -> LangResult<String> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Word(w) => Ok(w),
            other => Err(LangError::at(
                tok.line,
                format!("Expected {what}, but found {other}."),
            )),
        }
    }

    fn expect_string(&mut self, what: &str) -> LangResult<String> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Str(s) => Ok(s),
            other => Err(LangError::at(
                tok.line,
                format!("Expected quoted {what}, but found {other}."),
            )),
        }
    }

    fn expect_usize(&mut self, what: &str) -> LangResult<usize> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Int(digits) => digits.parse::<usize>().map_err(|_| {
                LangError::at(tok.line, format!("Invalid {what} number \"{digits}\"."))
            }),
            other => Err(LangError::at(
                tok.line,
                format!("Expected {what} number, but found {other}."),
            )),
        }
    }

    fn expect_token(&mut self, expected: TokenKind, label: &str) -> LangResult<()> {
        let tok = self.advance();
        if tok.kind == expected {
            Ok(())
        } else {
            Err(LangError::at(
                tok.line,
                format!("Expected {label}, but found {}.", tok.kind),
            ))
        }
    }

    fn expect_stmt_end(&mut self) -> LangResult<()> {
        match self.peek().kind {
            TokenKind::Newline => {
                self.skip_newlines();
                Ok(())
            }
            TokenKind::Eof | TokenKind::RBrace => Ok(()),
            ref other => Err(LangError::at(
                self.line(),
                format!("Expected end of line, but found {other}."),
            )),
        }
    }

    fn parse_program(&mut self) -> LangResult<Program> {
        let mut statements = Vec::new();
        self.skip_newlines();
        while !matches!(self.peek().kind, TokenKind::Eof) {
            statements.push(self.parse_stmt()?);
            self.skip_newlines();
        }
        Ok(Program { statements })
    }

    fn parse_stmt(&mut self) -> LangResult<Stmt> {
        let line = self.line();
        if self.consume_word("grains") {
            return self.parse_grains_block(line);
        }
        if self.consume_word("let") {
            let name = self.expect_binding_name("variable name after \"let\"")?;
            self.expect_token(TokenKind::Eq, "'='")?;
            let expr = self.parse_arith_expr()?;
            self.expect_stmt_end()?;
            return Ok(Stmt::Let { line, name, expr });
        }
        if self.consume_word("define") {
            return self.parse_define(line);
        }
        if self.consume_word("show") {
            let expr = self.parse_arith_expr()?;
            self.expect_stmt_end()?;
            return Ok(Stmt::Show { line, expr });
        }
        if self.consume_word("check") {
            let check = self.parse_cond_expr()?;
            self.expect_stmt_end()?;
            return Ok(Stmt::Check { line, check });
        }
        if self.consume_word("space") {
            return Ok(Stmt::Space(self.parse_space(line)?));
        }
        if self.consume_word("prove") {
            return Ok(Stmt::Proof(self.parse_proof(line)?));
        }
        let expr = self.parse_arith_expr()?;
        if matches!(
            self.peek().kind,
            TokenKind::EqEq
                | TokenKind::NotEq
                | TokenKind::Lt
                | TokenKind::LtEq
                | TokenKind::Gt
                | TokenKind::GtEq
        ) {
            return Err(LangError::at(
                self.line(),
                format!(
                    "Unexpected {} after expression. Did you mean `check ...`?",
                    self.peek().kind
                ),
            ));
        }
        self.expect_stmt_end()?;
        Ok(Stmt::Expr { line, expr })
    }

    fn parse_define(&mut self, line: usize) -> LangResult<Stmt> {
        let name = self.expect_binding_name("defined name")?;
        if matches!(self.peek().kind, TokenKind::LParen) {
            self.advance();
            let mut params = Vec::new();
            if !matches!(self.peek().kind, TokenKind::RParen) {
                loop {
                    let param = self.expect_binding_name("parameter name")?;
                    if params.contains(&param) {
                        return Err(LangError::at(
                            line,
                            format!(
                                "Function \"{name}\" declares parameter \"{param}\" more than once."
                            ),
                        ));
                    }
                    params.push(param);
                    if !matches!(self.peek().kind, TokenKind::Comma) {
                        break;
                    }
                    self.advance();
                }
            }
            self.expect_token(TokenKind::RParen, "')'")?;
            if matches!(self.peek().kind, TokenKind::Eq) {
                self.advance();
                let body = self.parse_arith_expr()?;
                self.expect_stmt_end()?;
                return Ok(Stmt::DefineFn {
                    line,
                    name,
                    params,
                    locals: Vec::new(),
                    body,
                });
            }
            self.skip_newlines();
            self.expect_token(TokenKind::LBrace, "'=' or '{' after function parameters")?;
            self.skip_newlines();
            let mut locals = Vec::new();
            while self.consume_word("let") {
                let lline = self.line();
                let lname = self.expect_binding_name("local variable name")?;
                self.expect_token(TokenKind::Eq, "'='")?;
                let lexpr = self.parse_arith_expr()?;
                self.expect_stmt_end()?;
                locals.push((lline, lname, lexpr));
                self.skip_newlines();
            }
            if matches!(self.peek().kind, TokenKind::RBrace) {
                return Err(LangError::at(
                    self.line(),
                    format!("Function \"{name}\" must end with a return expression before '}}'."),
                ));
            }
            let body = self.parse_arith_expr()?;
            self.expect_stmt_end()?;
            self.skip_newlines();
            self.expect_token(TokenKind::RBrace, "'}' to close function body")?;
            self.expect_stmt_end()?;
            return Ok(Stmt::DefineFn {
                line,
                name,
                params,
                locals,
                body,
            });
        }

        if self.consume_word("as") {
            let lhs_sym = self.expect_ident("extension symbol")?;
            if lhs_sym != name {
                return Err(LangError::at(
                    line,
                    format!("Expected `{name}^2 = <integer or ratio>` after `define {name} as`."),
                ));
            }
            let caret = self.advance();
            if caret.kind != TokenKind::SymOp("^".to_string()) {
                return Err(LangError::at(
                    caret.line,
                    format!("Expected `^2` after `{name}`, but found {}.", caret.kind),
                ));
            }
            let exp_tok = self.advance();
            if exp_tok.kind != TokenKind::Int("2".to_string()) {
                return Err(LangError::at(
                    exp_tok.line,
                    format!(
                        "Algebraic extension currently supports quadratic laws `{name}^2 = <integer or ratio>`, not exponent {}.",
                        exp_tok.kind
                    ),
                ));
            }
            self.expect_token(TokenKind::Eq, "'='")?;
            let mut sign = String::new();
            if matches!(self.peek().kind, TokenKind::Minus) {
                self.advance();
                sign.push('-');
            } else if matches!(self.peek().kind, TokenKind::Plus) {
                self.advance();
            }
            let k_tok = self.advance();
            let digits = match k_tok.kind {
                TokenKind::Int(d) => d,
                other => {
                    return Err(LangError::at(
                        k_tok.line,
                        format!(
                            "Expected a whole number or integer ratio for `{name}^2 = ...`, but found {other}."
                        ),
                    ));
                }
            };
            let square_law = if matches!(self.peek().kind, TokenKind::Slash) {
                self.advance();
                let mut den_sign = String::new();
                if matches!(self.peek().kind, TokenKind::Minus) {
                    self.advance();
                    den_sign.push('-');
                } else if matches!(self.peek().kind, TokenKind::Plus) {
                    self.advance();
                }
                let den_tok = self.advance();
                let den_digits = match den_tok.kind {
                    TokenKind::Int(d) => d,
                    other => {
                        return Err(LangError::at(
                            den_tok.line,
                            format!(
                                "Expected a non-zero integer denominator for `{name}^2 = ...`, but found {other}."
                            ),
                        ));
                    }
                };
                format!("{sign}{digits}/{den_sign}{den_digits}")
            } else {
                format!("{sign}{digits}")
            };
            self.expect_stmt_end()?;
            return Ok(Stmt::DefineExt {
                line,
                symbol: name,
                square_law,
            });
        }

        Err(LangError::at(
            line,
            format!(
                "Expected `(...)` for a function or `as {name}^2 = <integer or ratio>` for an algebraic extension after `define {name}`."
            ),
        ))
    }

    // -------------------------------------------------------------------------
    // Grains block
    // -------------------------------------------------------------------------

    fn parse_grains_block(&mut self, line: usize) -> LangResult<Stmt> {
        self.skip_newlines();
        self.expect_token(TokenKind::LBrace, "'{' after \"grains\"")?;
        self.skip_newlines();
        let mut decls = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let dline = self.line();
            if self.consume_word("base") {
                let name = self.expect_binding_name("base grain name")?;
                self.expect_stmt_end()?;
                decls.push(GrainDecl::Base { line: dline, name });
            } else {
                // `1mm = 1000px`
                let lhs = self.advance();
                let (lhs_digits, lhs_unit) = match lhs.kind {
                    TokenKind::Grained {
                        digits, factors, ..
                    } if factors.len() == 1 => {
                        let Some((u, exp)) = factors.into_iter().next() else {
                            return Err(LangError::at(dline, "Invalid grain declaration."));
                        };
                        if exp != 1 {
                            return Err(LangError::at(
                                dline,
                                format!("Grain declaration left side cannot have exponent ^{exp}."),
                            ));
                        }
                        validate_binding_name(dline, &u, "derived grain name")?;
                        (digits, u)
                    }
                    _ => {
                        return Err(LangError::at(
                            dline,
                            "Expected `base <name>` or `1<unit> = <count><parent>` inside grains {...}.",
                        ));
                    }
                };
                if lhs_digits != "1" {
                    return Err(LangError::at(
                        dline,
                        format!(
                            "Derived unit declaration must start with `1{lhs_unit} = ...`, not `{lhs_digits}{lhs_unit}`."
                        ),
                    ));
                }
                self.expect_token(TokenKind::Eq, "'='")?;
                let rhs = self.advance();
                let (factor, of_unit) = match rhs.kind {
                    TokenKind::Grained {
                        digits, factors, ..
                    } if factors.len() == 1 => {
                        let Some((u, exp)) = factors.into_iter().next() else {
                            return Err(LangError::at(dline, "Invalid conversion target."));
                        };
                        if exp != 1 {
                            return Err(LangError::at(
                                dline,
                                format!("Conversion target cannot have exponent ^{exp}."),
                            ));
                        }
                        (digits, u)
                    }
                    _ => {
                        return Err(LangError::at(
                            dline,
                            format!("Expected a grained quantity like `1000px` on the right side of `1{lhs_unit} = ...`."),
                        ));
                    }
                };
                self.expect_stmt_end()?;
                decls.push(GrainDecl::Derived {
                    line: dline,
                    name: lhs_unit,
                    factor,
                    of_unit,
                });
            }
            self.skip_newlines();
        }
        self.expect_token(TokenKind::RBrace, "'}' to close grains block")?;
        self.expect_stmt_end()?;
        Ok(Stmt::Grains { line, decls })
    }

    // -------------------------------------------------------------------------
    // Check & Arithmetic expressions
    // -------------------------------------------------------------------------

    fn parse_cond_expr(&mut self) -> LangResult<CondExpr> {
        if self.consume_word("same_proportion") {
            self.expect_token(TokenKind::LParen, "'(' after \"same_proportion\"")?;
            let left = self.parse_arith_expr()?;
            self.expect_token(TokenKind::Comma, "','")?;
            let right = self.parse_arith_expr()?;
            self.expect_token(TokenKind::RParen, "')'")?;
            return Ok(CondExpr::SameProportion(left, right));
        }
        let left = self.parse_arith_expr()?;
        let tok = self.advance();
        match tok.kind {
            TokenKind::EqEq => Ok(CondExpr::Equal(left, self.parse_arith_expr()?)),
            TokenKind::NotEq => Ok(CondExpr::NotEqual(left, self.parse_arith_expr()?)),
            TokenKind::Lt => Ok(CondExpr::Less(left, self.parse_arith_expr()?)),
            TokenKind::LtEq => Ok(CondExpr::LessEq(left, self.parse_arith_expr()?)),
            TokenKind::Gt => Ok(CondExpr::Greater(left, self.parse_arith_expr()?)),
            TokenKind::GtEq => Ok(CondExpr::GreaterEq(left, self.parse_arith_expr()?)),
            other => Err(LangError::at(
                tok.line,
                format!("Expected '==', '!=', '<', '<=', '>', or '>=' in comparison, but found {other}."),
            )),
        }
    }

    fn parse_arith_expr(&mut self) -> LangResult<ArithExpr> {
        let line = self.line();
        self.check_expr_depth(line, 1)?;
        self.expr_depth = self.expr_depth.saturating_add(1);
        let res = self.parse_arith_expr_inner(line);
        self.expr_depth = self.expr_depth.saturating_sub(1);
        if self.expr_depth == 0 {
            if let Ok(ref expr) = res {
                self.check_ast_height(line, arith_expr_height(expr))?;
            }
        }
        res
    }

    fn parse_arith_expr_inner(&mut self, line: usize) -> LangResult<ArithExpr> {
        if self.at_word("if")
            || self.at_word("measure")
            || self.at_word("apply")
            || self.at_word("cancel")
            || self.at_word("repeat")
            || self.at_word("map")
            || self.at_word("zip")
        {
            return self.parse_arith_keyword_expr(line);
        }
        self.parse_arith_range()
    }

    fn parse_arith_keyword_expr(&mut self, line: usize) -> LangResult<ArithExpr> {
        if self.consume_word("if") {
            let cond = self.parse_cond_expr()?;
            self.skip_newlines();
            self.expect_word("then")?;
            self.skip_newlines();
            let then_branch = self.parse_arith_expr()?;
            self.skip_newlines();
            self.expect_word("else")?;
            self.skip_newlines();
            let else_branch = self.parse_arith_expr()?;
            return Ok(ArithExpr::If {
                line,
                cond: Box::new(cond),
                then_branch: Box::new(then_branch),
                else_branch: Box::new(else_branch),
            });
        }
        if self.consume_word("measure") {
            let total = self.parse_arith_expr()?;
            self.expect_word("by")?;
            let step = self.parse_arith_expr()?;
            return Ok(ArithExpr::Measure {
                line,
                total: Box::new(total),
                step: Box::new(step),
            });
        }
        if self.consume_word("apply") {
            let change = self.parse_arith_add()?;
            self.expect_word("to")?;
            let target = self.parse_arith_expr()?;
            return Ok(ArithExpr::Apply {
                line,
                change: Box::new(change),
                target: Box::new(target),
            });
        }
        if self.consume_word("cancel") {
            let factor = self.parse_arith_add()?;
            self.expect_word("in")?;
            let ratio = self.parse_arith_expr()?;
            return Ok(ArithExpr::Cancel {
                line,
                factor: Box::new(factor),
                ratio: Box::new(ratio),
            });
        }
        if self.consume_word("repeat") {
            let times = self.parse_arith_expr()?;
            self.expect_word("times")?;
            self.expect_word("from")?;
            let start = self.parse_arith_expr()?;
            self.expect_word("with")?;
            let var = self.expect_binding_name("loop variable name")?;
            self.expect_token(TokenKind::Arrow, "'->'")?;
            self.skip_newlines();
            let body = self.parse_arith_expr()?;
            return Ok(ArithExpr::Repeat {
                line,
                times: Box::new(times),
                start: Box::new(start),
                var,
                body: Box::new(body),
            });
        }
        if self.consume_word("map") {
            let list = self.parse_arith_range()?;
            self.expect_word("with")?;
            let var = self.expect_binding_name("element variable name")?;
            self.expect_token(TokenKind::Arrow, "'->'")?;
            self.skip_newlines();
            let body = self.parse_arith_expr()?;
            return Ok(ArithExpr::Map {
                line,
                list: Box::new(list),
                var,
                body: Box::new(body),
            });
        }
        if self.consume_word("zip") {
            let left = self.parse_arith_range()?;
            self.expect_token(TokenKind::Comma, "',' between zipped lists")?;
            let right = self.parse_arith_range()?;
            self.expect_word("with")?;
            let grouped = matches!(self.peek().kind, TokenKind::LParen);
            if grouped {
                self.advance();
            }
            let left_var = self.expect_binding_name("first zip variable")?;
            self.expect_token(TokenKind::Comma, "','")?;
            let right_var = self.expect_binding_name("second zip variable")?;
            if left_var == right_var {
                return Err(LangError::at(
                    line,
                    format!(
                        "`zip` cannot use the same variable name \"{left_var}\" for both lists."
                    ),
                ));
            }
            if grouped {
                self.expect_token(TokenKind::RParen, "')'")?;
            }
            self.expect_token(TokenKind::Arrow, "'->'")?;
            self.skip_newlines();
            let body = self.parse_arith_expr()?;
            return Ok(ArithExpr::Zip {
                line,
                left: Box::new(left),
                right: Box::new(right),
                left_var,
                right_var,
                body: Box::new(body),
            });
        }
        self.parse_arith_range()
    }

    fn parse_arith_range(&mut self) -> LangResult<ArithExpr> {
        let start = self.parse_arith_add()?;
        if self.at_word("to") {
            return self.parse_arith_range_tail(start);
        }
        Ok(start)
    }

    fn parse_arith_range_tail(&mut self, start: ArithExpr) -> LangResult<ArithExpr> {
        let line = self.line();
        self.advance();
        let end = self.parse_arith_add()?;
        Ok(ArithExpr::Range {
            line,
            start: Box::new(start),
            end: Box::new(end),
        })
    }

    fn parse_arith_add(&mut self) -> LangResult<ArithExpr> {
        let expr = self.parse_arith_mul()?;
        if matches!(self.peek().kind, TokenKind::Plus | TokenKind::Minus) {
            return self.parse_arith_add_tail(expr);
        }
        Ok(expr)
    }

    fn parse_arith_add_tail(&mut self, mut expr: ArithExpr) -> LangResult<ArithExpr> {
        let mut height = arith_expr_height(&expr);
        while matches!(self.peek().kind, TokenKind::Plus | TokenKind::Minus) {
            let line = self.line();
            let is_plus = matches!(self.peek().kind, TokenKind::Plus);
            self.advance();
            let right = self.parse_arith_mul()?;
            height = height.max(arith_expr_height(&right)).saturating_add(1);
            self.check_ast_height(line, height)?;
            expr = if is_plus {
                ArithExpr::Add {
                    line,
                    left: Box::new(expr),
                    right: Box::new(right),
                }
            } else {
                ArithExpr::Sub {
                    line,
                    left: Box::new(expr),
                    right: Box::new(right),
                }
            };
        }
        Ok(expr)
    }

    fn parse_arith_mul(&mut self) -> LangResult<ArithExpr> {
        let expr = self.parse_arith_unary()?;
        if matches!(self.peek().kind, TokenKind::Star | TokenKind::Slash) {
            return self.parse_arith_mul_tail(expr);
        }
        Ok(expr)
    }

    fn parse_arith_mul_tail(&mut self, mut expr: ArithExpr) -> LangResult<ArithExpr> {
        let mut height = arith_expr_height(&expr);
        while matches!(self.peek().kind, TokenKind::Star | TokenKind::Slash) {
            let line = self.line();
            let is_star = matches!(self.peek().kind, TokenKind::Star);
            self.advance();
            let right = self.parse_arith_unary()?;
            height = height.max(arith_expr_height(&right)).saturating_add(1);
            self.check_ast_height(line, height)?;
            expr = if is_star {
                ArithExpr::Mul {
                    line,
                    left: Box::new(expr),
                    right: Box::new(right),
                }
            } else {
                ArithExpr::Div {
                    line,
                    left: Box::new(expr),
                    right: Box::new(right),
                }
            };
        }
        Ok(expr)
    }

    fn at_arith_unary_prefix(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Plus | TokenKind::Minus)
            || self.at_word("combine")
            || self.at_word("simplify")
            || self.at_word("direction")
            || matches!(
                (&self.peek().kind, &self.peek_at(1).kind),
                (TokenKind::Word(_), TokenKind::Word(of_kw)) if of_kw == "of"
            )
    }

    fn parse_arith_unary(&mut self) -> LangResult<ArithExpr> {
        if self.at_arith_unary_prefix() {
            return self.parse_arith_unary_prefixed();
        }
        self.parse_arith_pow()
    }

    fn parse_arith_unary_prefixed(&mut self) -> LangResult<ArithExpr> {
        enum UnaryPrefix {
            Pos(usize),
            Neg(usize),
            Combine(usize),
            Simplify(usize),
            Direction(usize),
            PropOf(usize, String),
        }

        let mut prefixes = Vec::new();
        loop {
            let line = self.line();
            if matches!(self.peek().kind, TokenKind::Plus) {
                self.advance();
                prefixes.push(UnaryPrefix::Pos(line));
            } else if matches!(self.peek().kind, TokenKind::Minus) {
                self.advance();
                prefixes.push(UnaryPrefix::Neg(line));
            } else if self.consume_word("combine") {
                prefixes.push(UnaryPrefix::Combine(line));
            } else if self.consume_word("simplify") {
                prefixes.push(UnaryPrefix::Simplify(line));
            } else if self.consume_word("direction") {
                prefixes.push(UnaryPrefix::Direction(line));
            } else if let (TokenKind::Word(prop), TokenKind::Word(of_kw)) =
                (&self.peek().kind, &self.peek_at(1).kind)
            {
                if of_kw == "of" {
                    let prop = prop.clone();
                    self.advance();
                    self.advance();
                    prefixes.push(UnaryPrefix::PropOf(line, prop));
                } else {
                    break;
                }
            } else {
                break;
            }
            self.check_expr_depth(line, prefixes.len())?;
        }

        let saved_depth = self.expr_depth;
        self.expr_depth = saved_depth.saturating_add(prefixes.len());
        let pow_res = if self.expr_depth > MAX_EXPR_DEPTH {
            Err(LangError::at(
                self.line(),
                format!(
                    "Expression has too many chained or nested operations (limit: {MAX_EXPR_DEPTH}). Break long expressions into smaller `let` steps."
                ),
            ))
        } else {
            self.parse_arith_pow()
        };
        self.expr_depth = saved_depth;
        let mut expr = pow_res?;
        let mut height = arith_expr_height(&expr);
        for prefix in prefixes.into_iter().rev() {
            height = height.saturating_add(1);
            let line = match &prefix {
                UnaryPrefix::Pos(l)
                | UnaryPrefix::Neg(l)
                | UnaryPrefix::Combine(l)
                | UnaryPrefix::Simplify(l)
                | UnaryPrefix::Direction(l)
                | UnaryPrefix::PropOf(l, _) => *l,
            };
            self.check_ast_height(line, height)?;
            expr = match prefix {
                UnaryPrefix::Pos(line) => ArithExpr::Pos {
                    line,
                    inner: Box::new(expr),
                },
                UnaryPrefix::Neg(line) => ArithExpr::Neg {
                    line,
                    inner: Box::new(expr),
                },
                UnaryPrefix::Combine(line) => ArithExpr::Combine {
                    line,
                    inner: Box::new(expr),
                },
                UnaryPrefix::Simplify(line) => ArithExpr::Simplify {
                    line,
                    inner: Box::new(expr),
                },
                UnaryPrefix::Direction(line) => ArithExpr::Direction {
                    line,
                    inner: Box::new(expr),
                },
                UnaryPrefix::PropOf(line, prop) => ArithExpr::PropOf {
                    line,
                    prop,
                    inner: Box::new(expr),
                },
            };
        }
        Ok(expr)
    }

    fn parse_arith_pow(&mut self) -> LangResult<ArithExpr> {
        let base_was_parenthesized = matches!(self.peek().kind, TokenKind::LParen);
        let base = self.parse_arith_postfix()?;
        if matches!(&self.peek().kind, TokenKind::SymOp(op) if op == "^") {
            return self.parse_arith_pow_tail(base, base_was_parenthesized);
        }
        Ok(base)
    }

    fn parse_arith_pow_tail(
        &mut self,
        first_base: ArithExpr,
        first_was_parenthesized: bool,
    ) -> LangResult<ArithExpr> {
        let mut chain: Vec<(usize, ArithExpr)> = Vec::new();
        let mut current_base = first_base;
        let mut current_was_parenthesized = first_was_parenthesized;

        loop {
            let line = self.line();
            self.advance(); // consume '^'

            if !current_was_parenthesized {
                if let ArithExpr::Grained {
                    digits, factors, ..
                } = &current_base
                {
                    let base_str = format!("{digits}{}", format_unit_factors(factors));
                    let is_plain_single =
                        factors.len() == 1 && matches!(factors.first(), Some((_, 1)));
                    let msg = match &self.peek().kind {
                        TokenKind::Int(d) if d.chars().all(|c| c == '0') => {
                            format!(
                                "Exponent must be at least 1 (raising to the 0th power is not permitted), and grained quantities must be wrapped in parentheses like `({base_str})^2`."
                            )
                        }
                        TokenKind::Minus => {
                            format!(
                                "Exponent must be a positive bare whole number (`>= 1`), and grained quantities must be wrapped in parentheses like `({base_str})^2`."
                            )
                        }
                        TokenKind::Int(d) if is_plain_single => {
                            let unit_name = factors.first().map_or("", |(n, _)| n.as_str());
                            format!(
                                "Ambiguous power on grained quantity `{base_str} ^ {d}`: write `{base_str}^{d}` to raise only the unit (`{unit_name}`) to the power `{d}`, or `({base_str})^{d}` to raise the entire quantity (`{base_str}`) to the power `{d}`."
                            )
                        }
                        TokenKind::Int(d) => {
                            format!(
                                "Ambiguous power on grained quantity `{base_str} ^ {d}`: wrap the quantity in parentheses like `({base_str})^{d}` to raise the entire quantity to the power `{d}`."
                            )
                        }
                        TokenKind::Word(w) => {
                            format!(
                                "Ambiguous power on grained quantity `{base_str} ^ {w}`: wrap the quantity in parentheses like `({base_str})^{w}` to raise the entire quantity to the power `{w}`."
                            )
                        }
                        _ => {
                            format!(
                                "Ambiguous power on grained quantity `{base_str} ^ ...`: wrap the quantity in parentheses like `({base_str})^2` to raise the entire quantity to a power."
                            )
                        }
                    };
                    return Err(LangError::at(line, msg));
                }
            }

            chain.push((line, current_base));
            self.check_expr_depth(line, chain.len())?;

            if self.at_arith_unary_prefix() {
                let saved_depth = self.expr_depth;
                self.expr_depth = saved_depth.saturating_add(chain.len());
                let res = if self.expr_depth > MAX_EXPR_DEPTH {
                    Err(LangError::at(
                        line,
                        format!(
                            "Expression has too many chained or nested operations (limit: {MAX_EXPR_DEPTH}). Break long expressions into smaller `let` steps."
                        ),
                    ))
                } else {
                    self.parse_arith_unary()
                };
                self.expr_depth = saved_depth;
                let final_exp = res?;
                return self.fold_pow_chain(chain, final_exp);
            }

            let next_was_parenthesized = matches!(self.peek().kind, TokenKind::LParen);
            let next_base = self.parse_arith_postfix()?;
            if matches!(&self.peek().kind, TokenKind::SymOp(op) if op == "^") {
                current_base = next_base;
                current_was_parenthesized = next_was_parenthesized;
            } else {
                return self.fold_pow_chain(chain, next_base);
            }
        }
    }

    fn fold_pow_chain(
        &self,
        chain: Vec<(usize, ArithExpr)>,
        mut expr: ArithExpr,
    ) -> LangResult<ArithExpr> {
        let mut height = arith_expr_height(&expr);
        for (line, base) in chain.into_iter().rev() {
            height = height.max(arith_expr_height(&base)).saturating_add(1);
            self.check_ast_height(line, height)?;
            expr = ArithExpr::Pow {
                line,
                base: Box::new(base),
                exp: Box::new(expr),
            };
        }
        Ok(expr)
    }

    fn parse_arith_postfix(&mut self) -> LangResult<ArithExpr> {
        let expr = self.parse_arith_primary()?;
        if matches!(self.peek().kind, TokenKind::LBracket) {
            return self.parse_arith_postfix_tail(expr);
        }
        Ok(expr)
    }

    fn parse_arith_postfix_tail(&mut self, mut expr: ArithExpr) -> LangResult<ArithExpr> {
        let mut height = arith_expr_height(&expr);
        while matches!(self.peek().kind, TokenKind::LBracket) {
            let line = self.line();
            self.advance();
            let index = self.parse_arith_expr()?;
            self.expect_token(TokenKind::RBracket, "']'")?;
            height = height.max(arith_expr_height(&index)).saturating_add(1);
            self.check_ast_height(line, height)?;
            expr = ArithExpr::Index {
                line,
                target: Box::new(expr),
                index: Box::new(index),
            };
        }
        Ok(expr)
    }

    fn parse_arith_primary(&mut self) -> LangResult<ArithExpr> {
        if matches!(self.peek().kind, TokenKind::LParen) {
            self.advance();
            let inner = self.parse_arith_expr()?;
            self.expect_token(TokenKind::RParen, "')'")?;
            return Ok(inner);
        }
        self.parse_arith_atom()
    }

    fn parse_arith_atom(&mut self) -> LangResult<ArithExpr> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Int(digits) => Ok(ArithExpr::Int {
                line: tok.line,
                digits,
            }),
            TokenKind::Grained {
                digits, factors, ..
            } => Ok(ArithExpr::Grained {
                line: tok.line,
                digits,
                factors,
            }),
            TokenKind::Word(name) => {
                if name == "same_proportion" {
                    return Err(LangError::at(
                        tok.line,
                        "`same_proportion(...)` is a condition, not an arithmetic value. Write `check same_proportion(a, b)` to verify it, or `if same_proportion(a, b) then ... else ...` to branch on it.",
                    ));
                }
                if matches!(self.peek().kind, TokenKind::LParen) {
                    self.advance();
                    let mut args = Vec::new();
                    if !matches!(self.peek().kind, TokenKind::RParen) {
                        loop {
                            args.push(self.parse_arith_expr()?);
                            if !matches!(self.peek().kind, TokenKind::Comma) {
                                break;
                            }
                            self.advance();
                        }
                    }
                    self.expect_token(TokenKind::RParen, "')'")?;
                    Ok(ArithExpr::Call {
                        line: tok.line,
                        name,
                        args,
                    })
                } else {
                    Ok(ArithExpr::Var {
                        line: tok.line,
                        name,
                    })
                }
            }
            TokenKind::LBracket => {
                self.skip_newlines();
                let mut items = Vec::new();
                if !matches!(self.peek().kind, TokenKind::RBracket) {
                    loop {
                        self.skip_newlines();
                        items.push(self.parse_arith_expr()?);
                        self.skip_newlines();
                        if !matches!(self.peek().kind, TokenKind::Comma) {
                            break;
                        }
                        self.advance();
                        self.skip_newlines();
                        if matches!(self.peek().kind, TokenKind::RBracket) {
                            break;
                        }
                    }
                }
                self.expect_token(TokenKind::RBracket, "']'")?;
                Ok(ArithExpr::List {
                    line: tok.line,
                    items,
                })
            }
            other => Err(LangError::at(
                tok.line,
                format!(
                    "Expected a number, grained quantity, variable, '[', or '(', but found {other}."
                ),
            )),
        }
    }

    // -------------------------------------------------------------------------
    // Zero-law Spaces (Layer 0)
    // -------------------------------------------------------------------------

    fn parse_space(&mut self, line: usize) -> LangResult<SpaceDecl> {
        let name = self.expect_string("space name")?;
        let extends = if self.consume_word("starts") {
            self.expect_word("with")?;
            Some(self.expect_string("parent space name")?)
        } else {
            None
        };
        self.skip_newlines();
        self.expect_token(TokenKind::LBrace, "'{' to open space block")?;
        self.skip_newlines();

        let mut items = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let iline = self.line();
            if self.consume_word("kind") {
                let names = self.parse_comma_binding_names("kind name")?;
                self.expect_stmt_end()?;
                items.push(SpaceItem::Kinds { line: iline, names });
            } else if self.consume_word("symbols") {
                self.expect_token(TokenKind::Colon, "':' after `symbols`")?;
                self.skip_newlines();
                let mut found_any = false;
                while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof)
                    && !self.is_space_section_start()
                {
                    let sline = self.line();
                    let names = self.parse_symbol_name_list()?;
                    self.expect_token(TokenKind::Colon, "':' before kind name")?;
                    let kind = self.expect_ident("kind name")?;
                    self.expect_stmt_end()?;
                    items.push(SpaceItem::Symbols {
                        line: sline,
                        names,
                        kind,
                    });
                    found_any = true;
                    self.skip_newlines();
                }
                if !found_any {
                    return Err(LangError::at(
                        iline,
                        "Expected at least one `<names> : <Kind>` line after `symbols:`.",
                    ));
                }
            } else if self.consume_word("op") {
                let notation = if self.consume_word("infix") {
                    Notation::Infix
                } else if self.consume_word("prefix") {
                    Notation::Prefix
                } else if self.consume_word("call") {
                    Notation::Call
                } else {
                    return Err(LangError::at(
                        iline,
                        "Expected operation style: `infix`, `prefix`, or `call` after `op`.",
                    ));
                };
                let op_name = self.expect_op_name_for(notation)?;
                self.expect_token(TokenKind::Colon, "':'")?;
                self.expect_token(TokenKind::LParen, "'('")?;
                let inputs = if matches!(self.peek().kind, TokenKind::RParen) {
                    Vec::new()
                } else {
                    self.parse_comma_idents("input kind name")?
                };
                self.expect_token(TokenKind::RParen, "')'")?;
                self.expect_token(TokenKind::Arrow, "'->'")?;
                let output = self.expect_ident("output kind name")?;
                self.expect_stmt_end()?;
                items.push(SpaceItem::Op {
                    line: iline,
                    notation,
                    name: op_name,
                    inputs,
                    output,
                });
            } else if self.consume_word("rule") {
                items.push(self.parse_space_rule(iline, false)?);
            } else if self.consume_word("distinct") {
                items.push(self.parse_space_rule(iline, true)?);
            } else {
                return Err(LangError::at(
                    iline,
                    format!(
                        "Expected `kind`, `symbols:`, `op`, `rule`, or `distinct` inside space, but found {}.",
                        self.peek().kind
                    ),
                ));
            }
            self.skip_newlines();
        }
        self.expect_token(TokenKind::RBrace, "'}' to close space block")?;
        self.expect_stmt_end()?;
        Ok(SpaceDecl {
            line,
            name,
            extends,
            items,
        })
    }

    fn is_space_section_start(&self) -> bool {
        matches!(
            &self.peek().kind,
            TokenKind::Word(w)
                if w == "kind" || w == "symbols" || w == "op" || w == "rule" || w == "distinct"
        )
    }

    fn parse_space_rule(&mut self, line: usize, must_be_distinct: bool) -> LangResult<SpaceItem> {
        let name_line = self.line();
        let name = self.expect_binding_name("rule name")?;
        if is_reserved_proof_reason(&name) {
            return Err(LangError::at(
                name_line,
                format!(
                    "Cannot name a rule \"{name}\" because \"{name}\" is a built-in proof step."
                ),
            ));
        }
        let vars = if matches!(self.peek().kind, TokenKind::LParen) {
            self.parse_typed_var_list()?
        } else {
            BTreeMap::new()
        };
        self.expect_token(TokenKind::Colon, "':' after rule header")?;
        self.skip_newlines();

        let (conditions, conclusion) = if self.consume_word("if") {
            let mut conds = Vec::new();
            loop {
                self.skip_newlines();
                conds.push(self.parse_space_claim(true)?);
                self.skip_newlines();
                if !self.consume_word("and") {
                    break;
                }
            }
            self.skip_newlines();
            self.expect_word("then")?;
            self.skip_newlines();
            let concl = self.parse_space_claim(false)?;
            (conds, concl)
        } else {
            (Vec::new(), self.parse_space_claim(false)?)
        };
        if must_be_distinct && !matches!(conclusion, SpaceClaim::Distinct(_, _)) {
            return Err(LangError::at(
                line,
                format!(
                    "`distinct {name}` must declare a distinctness (`!=`), not an equality (`=`). Use `rule {name}` for equalities."
                ),
            ));
        }
        self.expect_stmt_end()?;
        Ok(SpaceItem::Rule {
            line,
            name,
            vars,
            conditions,
            conclusion,
        })
    }

    fn parse_typed_var_list(&mut self) -> LangResult<BTreeMap<String, String>> {
        self.expect_token(TokenKind::LParen, "'('")?;
        let mut vars = BTreeMap::new();
        if !matches!(self.peek().kind, TokenKind::RParen) {
            loop {
                let vline = self.line();
                let vname = self.expect_binding_name("variable name")?;
                self.expect_token(TokenKind::Colon, "':'")?;
                let vkind = self.expect_ident("variable kind")?;
                if vars.insert(vname.clone(), vkind).is_some() {
                    return Err(LangError::at(
                        vline,
                        format!("Variable \"{vname}\" is declared more than once."),
                    ));
                }
                if !matches!(self.peek().kind, TokenKind::Comma) {
                    break;
                }
                self.advance();
            }
        }
        self.expect_token(TokenKind::RParen, "')'")?;
        Ok(vars)
    }

    fn parse_comma_binding_names(&mut self, what: &str) -> LangResult<Vec<String>> {
        let mut out = Vec::new();
        loop {
            out.push(self.expect_binding_name(what)?);
            if !matches!(self.peek().kind, TokenKind::Comma) {
                break;
            }
            self.advance();
        }
        Ok(out)
    }

    fn parse_comma_idents(&mut self, what: &str) -> LangResult<Vec<String>> {
        let mut out = Vec::new();
        loop {
            out.push(self.expect_ident(what)?);
            if !matches!(self.peek().kind, TokenKind::Comma) {
                break;
            }
            self.advance();
        }
        Ok(out)
    }

    fn parse_symbol_name_list(&mut self) -> LangResult<Vec<String>> {
        let mut out = Vec::new();
        loop {
            let tok = self.advance();
            let name = match tok.kind {
                TokenKind::Word(w) => {
                    validate_binding_name(tok.line, &w, "symbol name")?;
                    w
                }
                TokenKind::Int(w) => w,
                TokenKind::Grained { raw, .. } => raw,
                other => {
                    return Err(LangError::at(
                        tok.line,
                        format!("Expected symbol name, but found {other}."),
                    ));
                }
            };
            out.push(name);
            if matches!(self.peek().kind, TokenKind::Comma) {
                self.advance();
            } else if matches!(
                self.peek().kind,
                TokenKind::Word(_) | TokenKind::Int(_) | TokenKind::Grained { .. }
            ) {
                // Also allow space-separated symbol lists like `c d e : Type`.
            } else {
                break;
            }
        }
        Ok(out)
    }

    fn expect_op_name_for(&mut self, notation: Notation) -> LangResult<String> {
        let tok = self.advance();
        match notation {
            Notation::Call => match tok.kind {
                TokenKind::Word(w) => {
                    validate_binding_name(tok.line, &w, "call operation name")?;
                    Ok(w)
                }
                other => Err(LangError::at(
                    tok.line,
                    format!(
                        "`op call` requires a word name (like `effect` or `add`), not {other}. Use `op infix` or `op prefix` for operator symbols."
                    ),
                )),
            },
            Notation::Prefix => match tok.kind {
                TokenKind::Minus => Ok("-".into()),
                TokenKind::SymOp(w) => Ok(w),
                TokenKind::Word(w) => {
                    validate_binding_name(tok.line, &w, "prefix operation name")?;
                    Ok(w)
                }
                other => Err(LangError::at(
                    tok.line,
                    format!(
                        "`op prefix` requires `-`, a symbol operator (like `~`), or a word name (like `neg`), not {other}."
                    ),
                )),
            },
            Notation::Infix => match tok.kind {
                TokenKind::Plus => Ok("+".into()),
                TokenKind::Minus => Ok("-".into()),
                TokenKind::Star => Ok("*".into()),
                TokenKind::Slash => Ok("/".into()),
                TokenKind::SymOp(w) => Ok(w),
                TokenKind::Word(w) => {
                    validate_infix_word_name(tok.line, &w)?;
                    Ok(w)
                }
                other => Err(LangError::at(
                    tok.line,
                    format!("Expected an infix operation name or symbol, but found {other}."),
                )),
            },
        }
    }

    fn expect_op_name(&mut self) -> LangResult<String> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Word(w) | TokenKind::SymOp(w) => Ok(w),
            TokenKind::Plus => Ok("+".into()),
            TokenKind::Minus => Ok("-".into()),
            TokenKind::Star => Ok("*".into()),
            TokenKind::Slash => Ok("/".into()),
            other => Err(LangError::at(
                tok.line,
                format!("Expected an operation name or symbol, but found {other}."),
            )),
        }
    }

    fn parse_space_claim(&mut self, in_if_clause: bool) -> LangResult<SpaceClaim> {
        let left = self.parse_space_expr(in_if_clause)?;
        let tok = self.advance();
        match tok.kind {
            TokenKind::Eq => Ok(SpaceClaim::Equal(
                left,
                self.parse_space_expr(in_if_clause)?,
            )),
            TokenKind::NotEq => Ok(SpaceClaim::Distinct(
                left,
                self.parse_space_expr(in_if_clause)?,
            )),
            other => Err(LangError::at(
                tok.line,
                format!("Expected '=' or '!=' in claim, but found {other}."),
            )),
        }
    }

    /// Parse one zero-law expression inside a `space` or `proof`.
    ///
    /// Unparenthesized chains of two infix operations (such as `A + B + C`) are
    /// rejected with a plain-English error so grouping is never assumed.
    fn parse_space_expr(&mut self, stop_at_then: bool) -> LangResult<SpaceExpr> {
        let line = self.line();
        self.check_expr_depth(line, 1)?;
        self.expr_depth = self.expr_depth.saturating_add(1);
        let result = self.parse_space_expr_inner(stop_at_then);
        self.expr_depth = self.expr_depth.saturating_sub(1);
        result
    }

    fn parse_space_expr_inner(&mut self, stop_at_then: bool) -> LangResult<SpaceExpr> {
        let left = self.parse_space_term()?;
        let Some(op) = self.peek_space_infix_op(stop_at_then) else {
            return Ok(left);
        };
        let op_line = self.line();
        self.advance();
        let right = self.parse_space_term()?;

        if let Some(op2) = self.peek_space_infix_op(stop_at_then) {
            return Err(LangError::at(
                op_line,
                format!(
                    "Ambiguous grouping with \"{op}\" and \"{op2}\": add parentheses like `(A {op} B) {op2} C` or `A {op} (B {op2} C)` because zero-law spaces never assume associativity."
                ),
            ));
        }

        Ok(SpaceExpr::Infix {
            op,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    fn peek_space_infix_op(&self, stop_at_then: bool) -> Option<String> {
        match &self.peek().kind {
            TokenKind::Plus => Some("+".into()),
            TokenKind::Minus => Some("-".into()),
            TokenKind::Star => Some("*".into()),
            TokenKind::Slash => Some("/".into()),
            TokenKind::SymOp(s) => Some(s.clone()),
            TokenKind::Word(w) => {
                if is_reserved_infix_word(w) || (stop_at_then && w == "then") {
                    None
                } else {
                    Some(w.clone())
                }
            }
            _ => None,
        }
    }

    fn parse_space_term(&mut self) -> LangResult<SpaceExpr> {
        let mut prefixes: Vec<String> = Vec::new();
        loop {
            let line = self.line();
            match &self.peek().kind {
                TokenKind::Minus => {
                    self.advance();
                    prefixes.push("-".into());
                    self.check_expr_depth(line, prefixes.len())?;
                }
                TokenKind::SymOp(op) => {
                    let op = op.clone();
                    self.advance();
                    prefixes.push(op);
                    self.check_expr_depth(line, prefixes.len())?;
                }
                _ => break,
            }
        }
        let added_depth = prefixes.len();
        self.expr_depth = self.expr_depth.saturating_add(added_depth);
        let atom_res = self.parse_space_primary();
        self.expr_depth = self.expr_depth.saturating_sub(added_depth);
        let mut expr = atom_res?;
        for op in prefixes.into_iter().rev() {
            expr = SpaceExpr::Prefix {
                op,
                arg: Box::new(expr),
            };
        }
        Ok(expr)
    }

    fn parse_space_primary(&mut self) -> LangResult<SpaceExpr> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::LParen => {
                // Inside parentheses, `then` is allowed as an ordinary infix op.
                let inner = self.parse_space_expr(false)?;
                self.expect_token(TokenKind::RParen, "')'")?;
                Ok(inner)
            }
            TokenKind::Int(digits) => Ok(SpaceExpr::Atom(digits)),
            TokenKind::Grained { raw, .. } => Ok(SpaceExpr::Atom(raw)),
            TokenKind::Word(name) => {
                if matches!(self.peek().kind, TokenKind::LParen) {
                    self.advance();
                    let mut args = Vec::new();
                    if !matches!(self.peek().kind, TokenKind::RParen) {
                        loop {
                            args.push(self.parse_space_expr(false)?);
                            if !matches!(self.peek().kind, TokenKind::Comma) {
                                break;
                            }
                            self.advance();
                        }
                    }
                    self.expect_token(TokenKind::RParen, "')'")?;
                    Ok(SpaceExpr::Call { op: name, args })
                } else {
                    Ok(SpaceExpr::Atom(name))
                }
            }
            other => Err(LangError::at(
                tok.line,
                format!("Expected a space expression, but found {other}."),
            )),
        }
    }

    // -------------------------------------------------------------------------
    // Proofs (Layer 0)
    // -------------------------------------------------------------------------

    fn parse_proof(&mut self, line: usize) -> LangResult<ProofDecl> {
        let mut goals = Vec::new();
        loop {
            goals.push(self.parse_goal_claim()?);
            self.skip_newlines();
            if !self.consume_word("and") {
                break;
            }
            self.skip_newlines();
        }
        self.expect_word("in")?;
        let space_name = self.expect_string("space name")?;
        let vars = if self.consume_word("for") {
            self.parse_typed_var_list()?
        } else {
            BTreeMap::new()
        };
        let (steps, conclusions) = self.parse_proof_body(true)?;
        self.expect_stmt_end()?;
        Ok(ProofDecl {
            line,
            goals,
            space_name,
            vars,
            steps,
            conclusions,
        })
    }

    fn parse_goal_claim(&mut self) -> LangResult<ProofClaim> {
        // Allow wrapping an entire goal claim in parentheses, e.g. `((1 + 1) != 1)` or `(x = 4a)`.
        if matches!(self.peek().kind, TokenKind::LParen) {
            let saved = self.pos;
            self.advance();
            if let Ok(claim) = self.parse_proof_claim() {
                if matches!(self.peek().kind, TokenKind::RParen) {
                    self.advance();
                    return Ok(claim);
                }
            }
            self.pos = saved;
        }
        self.parse_proof_claim()
    }

    fn parse_numbered_steps(&mut self) -> LangResult<Vec<NumberedStep>> {
        let (steps, _) = self.parse_proof_body(false)?;
        Ok(steps)
    }

    fn parse_proof_body(
        &mut self,
        require_conclusion: bool,
    ) -> LangResult<(Vec<NumberedStep>, Vec<ConclusionItem>)> {
        self.skip_newlines();
        self.expect_token(TokenKind::LBrace, "'{' to open proof steps")?;
        self.skip_newlines();
        let mut steps = Vec::new();
        let mut expected = 1usize;

        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            if matches!(
                &self.peek().kind,
                TokenKind::Word(w) if w == "Conclusion" || w == "conclusion"
            ) {
                break;
            }
            let sline = self.line();
            let number = self.expect_usize("step")?;
            self.expect_token(TokenKind::Dot, "'.' after step number")?;
            if number != expected {
                return Err(LangError::at(
                    sline,
                    format!("Expected step {expected}., but found step {number}."),
                ));
            }
            let claim = if self.consume_word("by") {
                None
            } else {
                let parsed = self.parse_proof_claim()?;
                self.expect_word("by")?;
                Some(parsed)
            };
            let reason = self.parse_proof_reason(claim.is_none())?;
            self.expect_stmt_end()?;
            steps.push(NumberedStep {
                line: sline,
                number,
                claim,
                reason,
            });
            expected = expected.saturating_add(1);
            self.skip_newlines();
        }

        let conclusions = if require_conclusion {
            let tline = self.line();
            if !(self.consume_word("Conclusion") || self.consume_word("conclusion")) {
                return Err(LangError::at(
                    tline,
                    "Expected a closing `Conclusion: ...` line before `}` stating which line proved each goal.",
                ));
            }
            self.expect_token(TokenKind::Colon, "':' after `Conclusion`")?;
            let parsed = self.parse_conclusion_items(tline)?;
            self.expect_stmt_end()?;
            self.skip_newlines();
            parsed
        } else {
            Vec::new()
        };

        self.expect_token(TokenKind::RBrace, "'}' to close proof steps")?;
        Ok((steps, conclusions))
    }

    fn parse_conclusion_items(&mut self, line: usize) -> LangResult<Vec<ConclusionItem>> {
        if self.consume_word("from") {
            let _ = self.consume_word("lines");
            let mut items = Vec::new();
            loop {
                let _ = self.consume_word("line");
                let step = self.expect_usize("step")?;
                items.push(ConclusionItem {
                    line,
                    claim: None,
                    from_step: step,
                });
                if !matches!(self.peek().kind, TokenKind::Comma) {
                    break;
                }
                self.advance();
            }
            return Ok(items);
        }

        let mut items = Vec::new();
        loop {
            let iline = self.line();
            let claim = self.parse_goal_claim()?;
            self.expect_word("from")?;
            let _ = self.consume_word("line");
            let from_step = self.expect_usize("step")?;
            items.push(ConclusionItem {
                line: iline,
                claim: Some(claim),
                from_step,
            });
            self.skip_newlines();
            if !self.consume_word("and") {
                break;
            }
            self.skip_newlines();
        }
        Ok(items)
    }

    fn parse_proof_claim(&mut self) -> LangResult<ProofClaim> {
        if self.consume_word("contradiction") {
            return Ok(ProofClaim::Contradiction);
        }
        let left = self.parse_space_expr(false)?;
        let line = self.line();
        match &self.peek().kind {
            TokenKind::Eq => {
                self.advance();
                let right = self.parse_space_expr(false)?;
                Ok(ProofClaim::Equal(left, right))
            }
            TokenKind::NotEq => {
                self.advance();
                let right = self.parse_space_expr(false)?;
                Ok(ProofClaim::Distinct(left, right))
            }
            TokenKind::Word(w) if w == "has" => {
                self.advance();
                if self.consume_word("same") {
                    self.expect_word("structure")?;
                    self.expect_word("as")?;
                    let right = self.parse_space_expr(false)?;
                    Ok(ProofClaim::SameStructure(left, right))
                } else if self.consume_word("different") {
                    self.expect_word("structure")?;
                    self.expect_word("from")?;
                    let right = self.parse_space_expr(false)?;
                    Ok(ProofClaim::DifferentStructure(left, right))
                } else {
                    Err(LangError::at(
                        line,
                        "Expected `same structure as` or `different structure from` after `has`.",
                    ))
                }
            }
            other => Err(LangError::at(
                line,
                format!(
                    "Expected `=`, `!=`, `has same structure as`, or `has different structure from` in proof claim, but found {other}."
                ),
            )),
        }
    }

    fn parse_step_ref(&mut self, what: &str) -> LangResult<StepRef> {
        if self.consume_word("assumption") {
            return Ok(StepRef::Assumption);
        }
        let _ = self.consume_word("line");
        Ok(StepRef::Number(self.expect_usize(what)?))
    }

    fn parse_step_ref_list(&mut self, what: &str) -> LangResult<Vec<StepRef>> {
        let grouped = matches!(self.peek().kind, TokenKind::LParen);
        if grouped {
            self.advance();
        }
        let _ = self.consume_word("lines");
        let mut refs = Vec::new();
        if !(grouped && matches!(self.peek().kind, TokenKind::RParen)) {
            loop {
                refs.push(self.parse_step_ref(what)?);
                if !matches!(self.peek().kind, TokenKind::Comma) {
                    break;
                }
                self.advance();
            }
        }
        if grouped {
            self.expect_token(TokenKind::RParen, "')'")?;
        }
        Ok(refs)
    }

    fn parse_two_step_refs(&mut self, reason_name: &str) -> LangResult<(StepRef, StepRef)> {
        let line = self.line();
        let _ = self.consume_word("on");
        let refs = self.parse_step_ref_list("step")?;
        match refs.as_slice() {
            [a, b] => Ok((*a, *b)),
            _ => Err(LangError::at(
                line,
                format!(
                    "`by {reason_name}` expects exactly 2 step references, but got {}.",
                    refs.len()
                ),
            )),
        }
    }

    fn parse_proof_reason(&mut self, is_compact: bool) -> LangResult<ProofReason> {
        if self.consume_word("same") {
            if is_compact {
                let expr = self.parse_space_expr(false)?;
                return Ok(ProofReason::Same(Some(expr)));
            }
            return Ok(ProofReason::Same(None));
        }
        if self.consume_word("flip") {
            let _ = self.consume_word("on");
            return Ok(ProofReason::Flip(self.parse_step_ref("step")?));
        }
        if self.consume_word("chain") {
            let (a, b) = self.parse_two_step_refs("chain")?;
            return Ok(ProofReason::Chain(a, b));
        }
        if self.consume_word("replace") {
            let op = self.expect_op_name()?;
            let _ = self.consume_word("on");
            let refs = self.parse_step_ref_list("step")?;
            return Ok(ProofReason::Replace { op, steps: refs });
        }
        if self.consume_word("tree") {
            return Ok(ProofReason::Tree);
        }
        if self.consume_word("arithmetic") {
            return Ok(ProofReason::Arithmetic);
        }
        if self.consume_word("conflict") {
            let (eq, neq) = self.parse_two_step_refs("conflict")?;
            return Ok(ProofReason::Conflict(eq, neq));
        }
        if self.consume_word("contradiction") {
            let cline = self.line();
            if self.subproof_depth >= MAX_SUBPROOF_DEPTH {
                return Err(LangError::at(
                    cline,
                    format!(
                        "Contradiction subproof nesting exceeds the safety limit of {MAX_SUBPROOF_DEPTH}."
                    ),
                ));
            }
            self.skip_newlines();
            self.expect_word("assuming")?;
            let assumption_left = self.parse_space_expr(false)?;
            self.expect_token(TokenKind::Eq, "'=' in `assuming <left> = <right>`")?;
            let assumption_right = self.parse_space_expr(false)?;
            self.subproof_depth = self.subproof_depth.saturating_add(1);
            let steps_res = self.parse_numbered_steps();
            self.subproof_depth = self.subproof_depth.saturating_sub(1);
            let steps = steps_res?;
            return Ok(ProofReason::Contradiction {
                assumption_left,
                assumption_right,
                steps,
            });
        }
        let rule = self.expect_ident("rule or proof reason")?;
        let bindings = if matches!(self.peek().kind, TokenKind::LParen) {
            self.parse_bindings()?
        } else {
            BTreeMap::new()
        };
        let because_of = if self.consume_word("because") {
            let _ = self.consume_word("of");
            self.parse_step_ref_list("condition step")?
        } else {
            Vec::new()
        };
        Ok(ProofReason::ByRule {
            rule,
            bindings,
            because_of,
        })
    }

    fn parse_bindings(&mut self) -> LangResult<BTreeMap<String, SpaceExpr>> {
        self.expect_token(TokenKind::LParen, "'('")?;
        let mut bindings = BTreeMap::new();
        if !matches!(self.peek().kind, TokenKind::RParen) {
            loop {
                let bline = self.line();
                let vname = self.expect_ident("variable name")?;
                self.expect_token(TokenKind::Eq, "'='")?;
                let expr = self.parse_space_expr(false)?;
                if bindings.insert(vname.clone(), expr).is_some() {
                    return Err(LangError::at(
                        bline,
                        format!("Variable \"{vname}\" was bound more than once."),
                    ));
                }
                if !matches!(self.peek().kind, TokenKind::Comma) {
                    break;
                }
                self.advance();
            }
        }
        self.expect_token(TokenKind::RParen, "')'")?;
        Ok(bindings)
    }
}

static EOF_TOKEN: Token = Token {
    line: 0,
    kind: TokenKind::Eof,
};

fn push_cond_children<'a>(
    cond: &'a CondExpr,
    depth: usize,
    stack: &mut Vec<(&'a ArithExpr, usize)>,
) {
    match cond {
        CondExpr::Equal(a, b)
        | CondExpr::NotEqual(a, b)
        | CondExpr::Less(a, b)
        | CondExpr::LessEq(a, b)
        | CondExpr::Greater(a, b)
        | CondExpr::GreaterEq(a, b)
        | CondExpr::SameProportion(a, b) => {
            stack.push((a, depth));
            stack.push((b, depth));
        }
    }
}

/// Compute the true height of an [`ArithExpr`] AST iteratively (without recursion).
fn arith_expr_height(root: &ArithExpr) -> usize {
    let mut max_h = 0usize;
    let mut stack: Vec<(&ArithExpr, usize)> = vec![(root, 1)];
    while let Some((node, depth)) = stack.pop() {
        if depth > max_h {
            max_h = depth;
        }
        let next = depth.saturating_add(1);
        match node {
            ArithExpr::Int { .. } | ArithExpr::Grained { .. } | ArithExpr::Var { .. } => {}
            ArithExpr::Pos { inner, .. }
            | ArithExpr::Neg { inner, .. }
            | ArithExpr::Combine { inner, .. }
            | ArithExpr::Simplify { inner, .. }
            | ArithExpr::Direction { inner, .. }
            | ArithExpr::PropOf { inner, .. } => stack.push((inner, next)),
            ArithExpr::Add { left, right, .. }
            | ArithExpr::Sub { left, right, .. }
            | ArithExpr::Mul { left, right, .. }
            | ArithExpr::Div { left, right, .. }
            | ArithExpr::Pow {
                base: left,
                exp: right,
                ..
            }
            | ArithExpr::Measure {
                total: left,
                step: right,
                ..
            }
            | ArithExpr::Apply {
                change: left,
                target: right,
                ..
            }
            | ArithExpr::Cancel {
                factor: left,
                ratio: right,
                ..
            }
            | ArithExpr::Index {
                target: left,
                index: right,
                ..
            }
            | ArithExpr::Range {
                start: left,
                end: right,
                ..
            } => {
                stack.push((left, next));
                stack.push((right, next));
            }
            ArithExpr::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                push_cond_children(cond, next, &mut stack);
                stack.push((then_branch, next));
                stack.push((else_branch, next));
            }
            ArithExpr::Repeat {
                times, start, body, ..
            } => {
                stack.push((times, next));
                stack.push((start, next));
                stack.push((body, next));
            }
            ArithExpr::Map { list, body, .. } => {
                stack.push((list, next));
                stack.push((body, next));
            }
            ArithExpr::Zip {
                left, right, body, ..
            } => {
                stack.push((left, next));
                stack.push((right, next));
                stack.push((body, next));
            }
            ArithExpr::Call { args, .. } => {
                for a in args {
                    stack.push((a, next));
                }
            }
            ArithExpr::List { items, .. } => {
                for item in items {
                    stack.push((item, next));
                }
            }
        }
    }
    max_h
}
