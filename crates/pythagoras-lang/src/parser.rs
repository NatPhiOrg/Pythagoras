//! Recursive-descent parser for `.ptg` source files.

use std::collections::BTreeMap;

use pythagoras_core::Notation;

use crate::ast::{
    ArithExpr, CheckExpr, ConclusionItem, GrainDecl, NumberedStep, Program, ProofClaim, ProofDecl,
    ProofReason, SpaceClaim, SpaceDecl, SpaceExpr, SpaceItem, StepRef, Stmt,
};
use crate::error::{LangError, LangResult};
use crate::lexer::{lex, Token, TokenKind};

/// Parse a complete `.ptg` source string into a [`Program`].
pub fn parse(source: &str) -> LangResult<Program> {
    let tokens = lex(source)?;
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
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
            let name = self.expect_ident("variable name after \"let\"")?;
            self.expect_token(TokenKind::Eq, "'='")?;
            let expr = self.parse_arith_expr()?;
            self.expect_stmt_end()?;
            return Ok(Stmt::Let { line, name, expr });
        }
        if self.consume_word("show") {
            let expr = self.parse_arith_expr()?;
            self.expect_stmt_end()?;
            return Ok(Stmt::Show { line, expr });
        }
        if self.consume_word("check") {
            let check = self.parse_check_expr()?;
            self.expect_stmt_end()?;
            return Ok(Stmt::Check { line, check });
        }
        if self.consume_word("space") {
            return Ok(Stmt::Space(self.parse_space(line)?));
        }
        if self.consume_word("prove") {
            return Ok(Stmt::Proof(self.parse_proof(line)?));
        }
        Err(LangError::at(
            line,
            format!(
                "Expected a statement (grains, let, show, check, space, or prove), but found {}.",
                self.peek().kind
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
                let name = self.expect_ident("base grain name")?;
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
        Ok(Stmt::Grains { line, decls })
    }

    // -------------------------------------------------------------------------
    // Check & Arithmetic expressions
    // -------------------------------------------------------------------------

    fn parse_check_expr(&mut self) -> LangResult<CheckExpr> {
        if self.consume_word("same_proportion") {
            self.expect_token(TokenKind::LParen, "'(' after \"same_proportion\"")?;
            let left = self.parse_arith_expr()?;
            self.expect_token(TokenKind::Comma, "','")?;
            let right = self.parse_arith_expr()?;
            self.expect_token(TokenKind::RParen, "')'")?;
            return Ok(CheckExpr::SameProportion(left, right));
        }
        let left = self.parse_arith_expr()?;
        let tok = self.advance();
        match tok.kind {
            TokenKind::EqEq => Ok(CheckExpr::Equal(left, self.parse_arith_expr()?)),
            TokenKind::NotEq => Ok(CheckExpr::NotEqual(left, self.parse_arith_expr()?)),
            other => Err(LangError::at(
                tok.line,
                format!("Expected '==' or '!=' in check statement, but found {other}."),
            )),
        }
    }

    fn parse_arith_expr(&mut self) -> LangResult<ArithExpr> {
        let line = self.line();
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
            let change = self.parse_arith_expr()?;
            self.expect_word("to")?;
            let target = self.parse_arith_expr()?;
            return Ok(ArithExpr::Apply {
                line,
                change: Box::new(change),
                target: Box::new(target),
            });
        }
        if self.consume_word("repeat") {
            let times = self.parse_arith_expr()?;
            self.expect_word("times")?;
            self.expect_word("from")?;
            let start = self.parse_arith_expr()?;
            self.expect_word("with")?;
            let var = self.expect_ident("loop variable name")?;
            self.expect_token(TokenKind::Arrow, "'->'")?;
            let body = self.parse_arith_expr()?;
            return Ok(ArithExpr::Repeat {
                line,
                times: Box::new(times),
                start: Box::new(start),
                var,
                body: Box::new(body),
            });
        }
        self.parse_arith_add()
    }

    fn parse_arith_add(&mut self) -> LangResult<ArithExpr> {
        let mut expr = self.parse_arith_mul()?;
        loop {
            let line = self.line();
            if matches!(self.peek().kind, TokenKind::Plus) {
                self.advance();
                let right = self.parse_arith_mul()?;
                expr = ArithExpr::Add {
                    line,
                    left: Box::new(expr),
                    right: Box::new(right),
                };
            } else if matches!(self.peek().kind, TokenKind::Minus) {
                self.advance();
                let right = self.parse_arith_mul()?;
                expr = ArithExpr::Sub {
                    line,
                    left: Box::new(expr),
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_arith_mul(&mut self) -> LangResult<ArithExpr> {
        let mut expr = self.parse_arith_unary()?;
        loop {
            let line = self.line();
            if matches!(self.peek().kind, TokenKind::Star) {
                self.advance();
                let right = self.parse_arith_unary()?;
                expr = ArithExpr::Mul {
                    line,
                    left: Box::new(expr),
                    right: Box::new(right),
                };
            } else if matches!(self.peek().kind, TokenKind::Slash) {
                self.advance();
                let right = self.parse_arith_unary()?;
                expr = ArithExpr::Div {
                    line,
                    left: Box::new(expr),
                    right: Box::new(right),
                };
            } else if self.consume_word("pair") {
                let right = self.parse_arith_unary()?;
                expr = ArithExpr::Pair {
                    line,
                    left: Box::new(expr),
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_arith_unary(&mut self) -> LangResult<ArithExpr> {
        let line = self.line();
        if matches!(self.peek().kind, TokenKind::Plus) {
            self.advance();
            let inner = self.parse_arith_unary()?;
            return Ok(ArithExpr::Pos {
                line,
                inner: Box::new(inner),
            });
        }
        if matches!(self.peek().kind, TokenKind::Minus) {
            self.advance();
            let inner = self.parse_arith_unary()?;
            return Ok(ArithExpr::Neg {
                line,
                inner: Box::new(inner),
            });
        }
        if self.consume_word("simplify") {
            let inner = self.parse_arith_unary()?;
            return Ok(ArithExpr::Simplify {
                line,
                inner: Box::new(inner),
            });
        }
        if self.consume_word("direction") {
            let inner = self.parse_arith_unary()?;
            return Ok(ArithExpr::Direction {
                line,
                inner: Box::new(inner),
            });
        }
        self.parse_arith_primary()
    }

    fn parse_arith_primary(&mut self) -> LangResult<ArithExpr> {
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
            TokenKind::Word(name) => Ok(ArithExpr::Var {
                line: tok.line,
                name,
            }),
            TokenKind::LParen => {
                let inner = self.parse_arith_expr()?;
                self.expect_token(TokenKind::RParen, "')'")?;
                Ok(inner)
            }
            other => Err(LangError::at(
                tok.line,
                format!(
                    "Expected a number, grained quantity, variable, or '(', but found {other}."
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
                let names = self.parse_comma_idents("kind name")?;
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
                let op_name = self.expect_op_name()?;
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
            } else if self.consume_word("rule") || self.consume_word("distinct") {
                items.push(self.parse_space_rule(iline)?);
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

    fn parse_space_rule(&mut self, line: usize) -> LangResult<SpaceItem> {
        let name = self.expect_ident("rule name")?;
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
                let vname = self.expect_ident("variable name")?;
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
                TokenKind::Word(w) | TokenKind::Int(w) => w,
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
                if w == "and"
                    || w == "assuming"
                    || w == "because"
                    || w == "by"
                    || w == "for"
                    || w == "from"
                    || w == "has"
                    || w == "in"
                    || (stop_at_then && w == "then")
                {
                    None
                } else {
                    Some(w.clone())
                }
            }
            _ => None,
        }
    }

    fn parse_space_term(&mut self) -> LangResult<SpaceExpr> {
        match &self.peek().kind {
            TokenKind::Minus => {
                self.advance();
                let arg = self.parse_space_term()?;
                return Ok(SpaceExpr::Prefix {
                    op: "-".into(),
                    arg: Box::new(arg),
                });
            }
            TokenKind::SymOp(op) => {
                let op = op.clone();
                self.advance();
                let arg = self.parse_space_term()?;
                return Ok(SpaceExpr::Prefix {
                    op,
                    arg: Box::new(arg),
                });
            }
            _ => {}
        }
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
        if self.consume_word("conflict") {
            let (eq, neq) = self.parse_two_step_refs("conflict")?;
            return Ok(ProofReason::Conflict(eq, neq));
        }
        if self.consume_word("contradiction") {
            self.skip_newlines();
            self.expect_word("assuming")?;
            let assumption_left = self.parse_space_expr(false)?;
            self.expect_token(TokenKind::Eq, "'=' in `assuming <left> = <right>`")?;
            let assumption_right = self.parse_space_expr(false)?;
            let steps = self.parse_numbered_steps()?;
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
