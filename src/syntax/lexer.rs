use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TokenKind {
    Ident(String),
    Number(f64),
    String(String),
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Comma,
    Newline,
    Semicolon,
    Assign,
    Plus,
    Minus,
    Star,
    Slash,
    Mod,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Invalid,
    Eof,
}

#[derive(Clone, Debug)]
pub(crate) struct Token {
    pub(crate) kind: TokenKind,
    pub(crate) span: Span,
}

pub(crate) struct Lexer<'a> {
    source: &'a str,
    at: usize,
    offset: usize,
    line: usize,
    column: usize,
}

impl<'a> Lexer<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            source,
            at: 0,
            offset: 0,
            line: 1,
            column: 1,
        }
    }

    pub(crate) fn lex(self) -> Result<Vec<Token>, Diagnostic> {
        self.lex_with_regions(|_, _, _| {})
    }

    pub(crate) fn lex_with_regions(
        self,
        region: impl FnMut(std::ops::Range<usize>, bool, bool),
    ) -> Result<Vec<Token>, Diagnostic> {
        self.lex_inner(region, |_, _| {}, false, None)
    }

    pub(crate) fn lex_for_inspection(
        self,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Token>, Diagnostic> {
        self.lex_inner(|_, _, _| {}, |_, _| {}, true, Some(cancelled))
    }

    pub(crate) fn lex_for_editor(
        self,
        lexeme: impl FnMut(std::ops::Range<usize>, bool),
        cancelled: &dyn Fn() -> bool,
    ) -> Option<()> {
        self.lex_inner(|_, _, _| {}, lexeme, true, Some(cancelled))
            .ok()?;
        (!cancelled()).then_some(())
    }

    fn lex_inner(
        mut self,
        mut region: impl FnMut(std::ops::Range<usize>, bool, bool),
        mut lexeme: impl FnMut(std::ops::Range<usize>, bool),
        recover: bool,
        cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<Vec<Token>, Diagnostic> {
        let mut tokens = Vec::new();
        while let Some(ch) = self.peek() {
            let span = self.span();
            if cancelled.is_some_and(|check| check()) {
                return Err(Diagnostic {
                    span,
                    message: "inspection cancelled".into(),
                });
            }
            match ch {
                ' ' | '\t' | '\r' => self.skip_horizontal_whitespace(),
                '\n' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::Newline,
                        span,
                    });
                }
                ';' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::Semicolon,
                        span,
                    });
                }
                '/' if self.peek_next() == Some('/') => {
                    let start = self.offset;
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.check_cancelled(cancelled)?;
                        self.advance();
                    }
                    region(start..self.offset, false, false);
                }
                '(' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::LeftParen,
                        span,
                    });
                }
                ')' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::RightParen,
                        span,
                    });
                }
                '{' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::LeftBrace,
                        span,
                    });
                }
                '}' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::RightBrace,
                        span,
                    });
                }
                '[' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::LeftBracket,
                        span,
                    });
                }
                ']' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::RightBracket,
                        span,
                    });
                }
                ',' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::Comma,
                        span,
                    });
                }
                '+' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::Plus,
                        span,
                    });
                }
                '-' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::Minus,
                        span,
                    });
                }
                '*' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::Star,
                        span,
                    });
                }
                '/' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::Slash,
                        span,
                    });
                }
                '<' => {
                    self.advance();
                    if self.peek() == Some('-') {
                        self.advance();
                        tokens.push(Token {
                            kind: TokenKind::Assign,
                            span,
                        });
                    } else if self.peek() == Some('=') {
                        self.advance();
                        tokens.push(Token {
                            kind: TokenKind::LessEqual,
                            span,
                        });
                    } else if self.peek() == Some('>') {
                        self.advance();
                        tokens.push(Token {
                            kind: TokenKind::NotEqual,
                            span,
                        });
                    } else {
                        tokens.push(Token {
                            kind: TokenKind::Less,
                            span,
                        });
                    }
                }
                c if c
                    == crate::ASSIGNMENT_OPERATOR
                        .chars()
                        .next()
                        .unwrap_or_default() =>
                {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::Assign,
                        span,
                    });
                }
                '≤' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::LessEqual,
                        span,
                    });
                }
                '≥' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::GreaterEqual,
                        span,
                    });
                }
                '≠' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::NotEqual,
                        span,
                    });
                }
                '=' => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::Equal,
                        span,
                    });
                }
                '>' => {
                    self.advance();
                    let kind = if self.peek() == Some('=') {
                        self.advance();
                        TokenKind::GreaterEqual
                    } else {
                        TokenKind::Greater
                    };
                    tokens.push(Token { kind, span });
                }
                '!' if self.peek_next() == Some('=') => {
                    self.advance();
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::NotEqual,
                        span,
                    });
                }
                '"' | '\'' => {
                    let start = self.offset;
                    let token = self.string_token(ch, span, cancelled);
                    region(start..self.offset, true, token.is_ok());
                    tokens.push(match token {
                        Ok(token) => token,
                        Err(error) if error.message == "inspection cancelled" => return Err(error),
                        Err(_) if recover => Token {
                            kind: TokenKind::Invalid,
                            span,
                        },
                        Err(error) => return Err(error),
                    });
                }
                c if c.is_ascii_digit() => {
                    let token = match self.number_token(span, cancelled) {
                        Ok(token) => token,
                        Err(error) if error.message == "inspection cancelled" => return Err(error),
                        Err(_) if recover => Token {
                            kind: TokenKind::Invalid,
                            span,
                        },
                        Err(error) => return Err(error),
                    };
                    lexeme(span.offset..self.offset, false);
                    tokens.push(token);
                }
                c if is_ident_start(c) => {
                    let token = self.ident_token(span, cancelled)?;
                    lexeme(span.offset..self.offset, true);
                    tokens.push(token);
                }
                _ if recover => {
                    self.advance();
                    tokens.push(Token {
                        kind: TokenKind::Invalid,
                        span,
                    });
                }
                _ => {
                    return Err(Diagnostic {
                        span,
                        message: format!("unexpected character `{ch}`"),
                    });
                }
            }
        }
        tokens.push(Token {
            kind: TokenKind::Eof,
            span: self.span(),
        });
        let _ = self.source;
        Ok(tokens)
    }

    fn string_token(
        &mut self,
        quote: char,
        span: Span,
        cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<Token, Diagnostic> {
        self.advance();
        let mut value = String::new();
        while let Some(ch) = self.peek() {
            self.check_cancelled(cancelled)?;
            if ch == quote {
                self.advance();
                return Ok(Token {
                    kind: TokenKind::String(value),
                    span,
                });
            }
            if ch == '\n' {
                return Err(Diagnostic {
                    span,
                    message: "unterminated string literal".into(),
                });
            }
            if ch == '\\' {
                self.advance();
                match self.peek() {
                    Some('n') => {
                        self.advance();
                        value.push('\n');
                    }
                    Some('t') => {
                        self.advance();
                        value.push('\t');
                    }
                    Some('\\') => {
                        self.advance();
                        value.push('\\');
                    }
                    Some(c) if c == quote => {
                        self.advance();
                        value.push(c);
                    }
                    Some(c) => {
                        self.advance();
                        value.push(c);
                    }
                    None => break,
                }
            } else {
                value.push(ch);
                self.advance();
            }
        }
        Err(Diagnostic {
            span,
            message: "unterminated string literal".into(),
        })
    }

    fn number_token(
        &mut self,
        span: Span,
        cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<Token, Diagnostic> {
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.check_cancelled(cancelled)?;
            self.advance();
        }
        if self.peek() == Some('.') && self.peek_next().is_some_and(|c| c.is_ascii_digit()) {
            self.advance();
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.check_cancelled(cancelled)?;
                self.advance();
            }
        }
        let text = &self.source[start..self.at];
        if !text.contains('.') && text.parse::<u64>().map_or(true, |n| n >= (1u64 << 53)) {
            return Err(Diagnostic {
                span,
                message: "integer literal is outside the supported exact range".into(),
            });
        }
        let number: f64 = text.parse().map_err(|_| Diagnostic {
            span,
            message: "invalid numeric literal".into(),
        })?;
        if !number.is_finite() || (number.fract() == 0.0 && number.abs() >= (1u64 << 53) as f64) {
            return Err(Diagnostic {
                span,
                message: "numeric literal is outside the supported range".into(),
            });
        }
        Ok(Token {
            kind: TokenKind::Number(number),
            span,
        })
    }

    fn ident_token(
        &mut self,
        span: Span,
        cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<Token, Diagnostic> {
        let start = self.at;
        while self.peek().is_some_and(is_ident_continue) {
            self.check_cancelled(cancelled)?;
            self.advance();
        }
        let name = self.source[start..self.at].to_owned();
        let kind = if name.eq_ignore_ascii_case("MOD") {
            TokenKind::Mod
        } else {
            TokenKind::Ident(name)
        };
        Ok(Token { kind, span })
    }

    fn check_cancelled(&self, cancelled: Option<&dyn Fn() -> bool>) -> Result<(), Diagnostic> {
        if self.offset % 4096 == 0 && cancelled.is_some_and(|check| check()) {
            return Err(Diagnostic {
                span: self.span(),
                message: "inspection cancelled".into(),
            });
        }
        Ok(())
    }

    fn skip_horizontal_whitespace(&mut self) {
        let remaining = &self.source[self.at..];
        let skipped = remaining
            .bytes()
            .take_while(|byte| matches!(byte, b' ' | b'\t' | b'\r'))
            .count();
        self.at += skipped;
        self.offset += skipped;
        self.column += skipped;
    }

    fn peek(&self) -> Option<char> {
        self.source.get(self.at..)?.chars().next()
    }
    fn peek_next(&self) -> Option<char> {
        self.source.get(self.at..)?.chars().nth(1)
    }
    fn span(&self) -> Span {
        Span {
            offset: self.offset,
            line: self.line,
            column: self.column,
        }
    }
    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.at += ch.len_utf8();
        self.offset += 1;
        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(ch)
    }
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}
fn is_ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
