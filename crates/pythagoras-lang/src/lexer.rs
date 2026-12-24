//! Zero-dependency lexer for `.ptg` source files.
//!
//! Recognizes glued grained literals (`3a`, `47mm`, `12px^2`, `12px·tick`),
//! curly-brace blocks (`{ ... }`), parenthesized grouping (`( ... )`),
//! line comments (`# ...`), and immediately rejects decimal fractions (`4.7`).

use core::fmt;

use crate::error::{LangError, LangResult};

/// A single lexical token paired with its 1-based source line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// 1-based source line number.
    pub line: usize,
    /// Token payload.
    pub kind: TokenKind,
}

/// Token kinds in `.ptg`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    /// Base-10 whole number (`0`, `47`, `1000`).
    Int(String),
    /// Glued grained quantity (`3a`, `47mm`, `12px^2`, `12px·tick`).
    Grained {
        /// Base-10 whole digits.
        digits: String,
        /// Unit factors `(grain_name, positive_exponent)`.
        factors: Vec<(String, u32)>,
        /// Original source text (also usable as a symbol name inside `space`/`proof`).
        raw: String,
    },
    /// Identifier or keyword (`let`, `grains`, `flip_A`, `Path`).
    Word(String),
    /// Quoted string literal (`"Two Light Switches"`).
    Str(String),
    /// Symbolic math operator (`★`, `·`, `⊕`, etc.).
    SymOp(String),
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `,`
    Comma,
    /// `:`
    Colon,
    /// `.`
    Dot,
    /// `->`
    Arrow,
    /// `==`
    EqEq,
    /// `!=`
    NotEq,
    /// `<=`
    LtEq,
    /// `>=`
    GtEq,
    /// `<`
    Lt,
    /// `>`
    Gt,
    /// `=`
    Eq,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// Explicit newline boundary (used to separate statements cleanly).
    Newline,
    /// End of input.
    Eof,
}

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(d) => write!(f, "\"{d}\""),
            Self::Grained { raw, .. } => write!(f, "\"{raw}\""),
            Self::Word(w) => write!(f, "\"{w}\""),
            Self::Str(s) => write!(f, "\"{s}\""),
            Self::SymOp(s) => write!(f, "'{s}'"),
            Self::LBrace => write!(f, "'{{'"),
            Self::RBrace => write!(f, "'}}'"),
            Self::LBracket => write!(f, "'['"),
            Self::RBracket => write!(f, "']'"),
            Self::LParen => write!(f, "'('"),
            Self::RParen => write!(f, "')'"),
            Self::Comma => write!(f, "','"),
            Self::Colon => write!(f, "':'"),
            Self::Dot => write!(f, "'.'"),
            Self::Arrow => write!(f, "'->'"),
            Self::EqEq => write!(f, "'=='"),
            Self::NotEq => write!(f, "'!='"),
            Self::LtEq => write!(f, "'<='"),
            Self::GtEq => write!(f, "'>='"),
            Self::Lt => write!(f, "'<'"),
            Self::Gt => write!(f, "'>'"),
            Self::Eq => write!(f, "'='"),
            Self::Plus => write!(f, "'+'"),
            Self::Minus => write!(f, "'-'"),
            Self::Star => write!(f, "'*'"),
            Self::Slash => write!(f, "'/'"),
            Self::Newline => write!(f, "end of line"),
            Self::Eof => write!(f, "end of file"),
        }
    }
}

/// Lex a `.ptg` source string into a finite token stream ending with [`TokenKind::Eof`].
pub fn lex(source: &str) -> LangResult<Vec<Token>> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;

    while let Some(&ch) = chars.get(i) {
        match ch {
            ' ' | '\t' | '\r' => {
                i = i.saturating_add(1);
            }
            '\n' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::Newline,
                });
                line = line.saturating_add(1);
                i = i.saturating_add(1);
            }
            '#' => {
                while let Some(&c) = chars.get(i) {
                    if c == '\n' {
                        break;
                    }
                    i = i.saturating_add(1);
                }
            }
            '{' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::LBrace,
                });
                i = i.saturating_add(1);
            }
            '}' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::RBrace,
                });
                i = i.saturating_add(1);
            }
            '[' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::LBracket,
                });
                i = i.saturating_add(1);
            }
            ']' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::RBracket,
                });
                i = i.saturating_add(1);
            }
            '(' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::LParen,
                });
                i = i.saturating_add(1);
            }
            ')' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::RParen,
                });
                i = i.saturating_add(1);
            }
            ',' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::Comma,
                });
                i = i.saturating_add(1);
            }
            ':' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::Colon,
                });
                i = i.saturating_add(1);
            }
            '.' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::Dot,
                });
                i = i.saturating_add(1);
            }
            '+' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::Plus,
                });
                i = i.saturating_add(1);
            }
            '*' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::Star,
                });
                i = i.saturating_add(1);
            }
            '/' => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::Slash,
                });
                i = i.saturating_add(1);
            }
            '-' => {
                if chars.get(i.saturating_add(1)) == Some(&'>') {
                    tokens.push(Token {
                        line,
                        kind: TokenKind::Arrow,
                    });
                    i = i.saturating_add(2);
                } else {
                    tokens.push(Token {
                        line,
                        kind: TokenKind::Minus,
                    });
                    i = i.saturating_add(1);
                }
            }
            '=' => {
                if chars.get(i.saturating_add(1)) == Some(&'=') {
                    tokens.push(Token {
                        line,
                        kind: TokenKind::EqEq,
                    });
                    i = i.saturating_add(2);
                } else {
                    tokens.push(Token {
                        line,
                        kind: TokenKind::Eq,
                    });
                    i = i.saturating_add(1);
                }
            }
            '!' => {
                if chars.get(i.saturating_add(1)) == Some(&'=') {
                    tokens.push(Token {
                        line,
                        kind: TokenKind::NotEq,
                    });
                    i = i.saturating_add(2);
                } else {
                    return Err(LangError::at(
                        line,
                        "Unexpected '!' (did you mean '!=' for distinctness?).",
                    ));
                }
            }
            '<' => {
                if chars.get(i.saturating_add(1)) == Some(&'=') {
                    tokens.push(Token {
                        line,
                        kind: TokenKind::LtEq,
                    });
                    i = i.saturating_add(2);
                } else {
                    tokens.push(Token {
                        line,
                        kind: TokenKind::Lt,
                    });
                    i = i.saturating_add(1);
                }
            }
            '>' => {
                if chars.get(i.saturating_add(1)) == Some(&'=') {
                    tokens.push(Token {
                        line,
                        kind: TokenKind::GtEq,
                    });
                    i = i.saturating_add(2);
                } else {
                    tokens.push(Token {
                        line,
                        kind: TokenKind::Gt,
                    });
                    i = i.saturating_add(1);
                }
            }
            '"' => {
                i = i.saturating_add(1);
                let mut text = String::new();
                let mut closed = false;
                while let Some(&c) = chars.get(i) {
                    if c == '"' {
                        closed = true;
                        i = i.saturating_add(1);
                        break;
                    }
                    if c == '\\' {
                        let Some(&next) = chars.get(i.saturating_add(1)) else {
                            return Err(LangError::at(
                                line,
                                "Unterminated escape sequence in string literal.",
                            ));
                        };
                        match next {
                            '\\' => text.push('\\'),
                            '"' => text.push('"'),
                            other => {
                                return Err(LangError::at(
                                    line,
                                    format!(
                                        "Unsupported escape sequence '\\{other}' in string literal (use '\\\\' or '\\\"')."
                                    ),
                                ));
                            }
                        }
                        i = i.saturating_add(2);
                        continue;
                    }
                    if c == '\n' || c.is_control() {
                        return Err(LangError::at(
                            line,
                            "String literals cannot span multiple lines or contain control characters.",
                        ));
                    }
                    text.push(c);
                    i = i.saturating_add(1);
                }
                if !closed {
                    return Err(LangError::at(
                        line,
                        "Unterminated string literal (missing '\"').",
                    ));
                }
                tokens.push(Token {
                    line,
                    kind: TokenKind::Str(text),
                });
            }
            c if c.is_ascii_digit() => {
                let start = i;
                let mut digits = String::new();
                while let Some(&d) = chars.get(i) {
                    if d.is_ascii_digit() {
                        digits.push(d);
                        i = i.saturating_add(1);
                    } else {
                        break;
                    }
                }
                // Reject decimal fractions like `4.7` immediately!
                // Note: `1.` followed by space (a numbered proof step) is NOT a decimal fraction.
                if chars.get(i) == Some(&'.')
                    && chars
                        .get(i.saturating_add(1))
                        .is_some_and(char::is_ascii_digit)
                {
                    let mut bad = digits;
                    bad.push('.');
                    let mut j = i.saturating_add(1);
                    while let Some(&d) = chars.get(j) {
                        if d.is_ascii_digit() {
                            bad.push(d);
                            j = j.saturating_add(1);
                        } else {
                            break;
                        }
                    }
                    return Err(LangError::at(
                        line,
                        format!(
                            "Decimal fractions like \"{bad}\" are not allowed in Pythagoras; use an exact ratio (like 47 / 10) or a finer grain."
                        ),
                    ));
                }
                // Check for a glued unit directly after digits: `3a`, `47mm`, `12px^2`, `12px·tick`.
                if chars.get(i).is_some_and(char::is_ascii_alphabetic) {
                    let mut factors = Vec::new();
                    loop {
                        let name = scan_unit_ident(&chars, &mut i);
                        let exp = if chars.get(i) == Some(&'^') {
                            i = i.saturating_add(1);
                            let mut exp_digits = String::new();
                            while let Some(&d) = chars.get(i) {
                                if d.is_ascii_digit() {
                                    exp_digits.push(d);
                                    i = i.saturating_add(1);
                                } else {
                                    break;
                                }
                            }
                            if exp_digits.is_empty() {
                                return Err(LangError::at(
                                    line,
                                    format!("Expected a positive whole exponent after '^' in grain \"{name}\"."),
                                ));
                            }
                            let parsed: u32 = exp_digits.parse().map_err(|_| {
                                LangError::at(
                                    line,
                                    format!(
                                        "Exponent \"^{exp_digits}\" is out of supported range."
                                    ),
                                )
                            })?;
                            if parsed == 0 {
                                return Err(LangError::at(
                                    line,
                                    format!("Exponent on grain \"{name}\" must be at least 1."),
                                ));
                            }
                            parsed
                        } else {
                            1
                        };
                        factors.push((name, exp));
                        if chars.get(i) == Some(&'·')
                            && chars
                                .get(i.saturating_add(1))
                                .is_some_and(char::is_ascii_alphabetic)
                        {
                            i = i.saturating_add(1);
                        } else {
                            break;
                        }
                    }
                    let raw: String = chars.get(start..i).unwrap_or(&[]).iter().collect();
                    tokens.push(Token {
                        line,
                        kind: TokenKind::Grained {
                            digits,
                            factors,
                            raw,
                        },
                    });
                } else {
                    tokens.push(Token {
                        line,
                        kind: TokenKind::Int(digits),
                    });
                }
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let mut word = String::new();
                while let Some(&w) = chars.get(i) {
                    if w.is_ascii_alphanumeric() || w == '_' {
                        word.push(w);
                        i = i.saturating_add(1);
                    } else {
                        break;
                    }
                }
                tokens.push(Token {
                    line,
                    kind: TokenKind::Word(word),
                });
            }
            c if is_symbolic_op(c) => {
                tokens.push(Token {
                    line,
                    kind: TokenKind::SymOp(c.to_string()),
                });
                i = i.saturating_add(1);
            }
            other => {
                return Err(LangError::at(
                    line,
                    format!("Unexpected character '{other}'."),
                ));
            }
        }
    }

    tokens.push(Token {
        line,
        kind: TokenKind::Eof,
    });
    Ok(tokens)
}

fn scan_unit_ident(chars: &[char], i: &mut usize) -> String {
    let mut name = String::new();
    while let Some(&c) = chars.get(*i) {
        if c.is_ascii_alphanumeric() || c == '_' {
            name.push(c);
            *i = i.saturating_add(1);
        } else {
            break;
        }
    }
    name
}

fn is_symbolic_op(c: char) -> bool {
    matches!(
        c,
        '★' | '·' | '⊕' | '⊗' | '∘' | '×' | '∧' | '∨' | '^' | '~' | '¬'
    )
}
