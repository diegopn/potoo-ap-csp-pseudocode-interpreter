use std::collections::HashMap;
use std::sync::Arc;

use super::lexer::{Lexer, Token, TokenKind};
use crate::ast::{BinaryOp, Expr, Procedure, Program, Stmt, UnaryOp};
use crate::diagnostic::Diagnostic;

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    expression_depth: usize,
    expression_operators: usize,
    block_depth: usize,
    normalized_names: HashMap<String, String>,
    recover: bool,
}

impl Parser {
    fn parse(tokens: Vec<Token>, recover: bool) -> Result<Program, Diagnostic> {
        let mut parser = Self {
            tokens,
            at: 0,
            expression_depth: 0,
            expression_operators: 0,
            block_depth: 0,
            normalized_names: HashMap::new(),
            recover,
        };
        let mut procedures = HashMap::new();
        let mut statements = Vec::new();
        parser.separators();
        while !parser.is(&TokenKind::Eof) {
            let start_line = parser.current().span.line;
            if parser.word("PROCEDURE") {
                match parser.procedure() {
                    Ok(procedure) => {
                        let key = parser
                            .normalized_names
                            .get(&procedure.name)
                            .cloned()
                            .unwrap_or_else(|| procedure.name.to_ascii_lowercase());
                        if procedures.insert(key, Arc::new(procedure)).is_some() && !recover {
                            return Err(parser.error("procedure is declared more than once"));
                        }
                    }
                    Err(_) if recover => parser.recover_statement(false, start_line),
                    Err(error) => return Err(error),
                }
            } else {
                match parser.statement() {
                    Ok(statement) => statements.push(statement),
                    Err(_) if recover => parser.recover_statement(false, start_line),
                    Err(error) => return Err(error),
                }
            }
            parser.separators();
        }
        let normalized_names = Arc::new(parser.normalized_names);
        Ok(Program {
            procedures: Arc::new(procedures),
            normalized_names,
            statements,
        })
    }

    fn procedure(&mut self) -> Result<Procedure, Diagnostic> {
        let span = self.current().span;
        self.expect_word("PROCEDURE")?;
        let name = self.identifier()?;
        self.expect(&TokenKind::LeftParen, "expected `(` after procedure name")?;
        let mut parameters = Vec::new();
        if !self.is(&TokenKind::RightParen) {
            loop {
                parameters.push(self.identifier()?);
                if !self.take(&TokenKind::Comma) {
                    break;
                }
            }
        }
        self.expect(
            &TokenKind::RightParen,
            "expected `)` after procedure parameters",
        )?;
        let body = self.block()?;
        Ok(Procedure {
            span,
            name,
            parameters,
            body,
        })
    }

    fn statement(&mut self) -> Result<Stmt, Diagnostic> {
        self.separators();
        let span = self.current().span;
        let statement = self.statement_kind()?;
        Ok(Stmt::Located(span, Box::new(statement)))
    }

    fn statement_kind(&mut self) -> Result<Stmt, Diagnostic> {
        if self.word("IF") {
            self.advance();
            let condition = self.parenthesized_expression()?;
            let then_body = self.block()?;
            self.separators();
            let else_body = if self.word("ELSE") {
                self.advance();
                self.block()?
            } else {
                Vec::new()
            };
            return Ok(Stmt::If {
                condition,
                then_body,
                else_body,
            });
        }
        if self.word("REPEAT") {
            self.advance();
            if self.word("UNTIL") {
                self.advance();
                let condition = self.parenthesized_expression()?;
                return Ok(Stmt::RepeatUntil {
                    condition,
                    body: self.block()?,
                });
            }
            let count = self.expression(0)?;
            self.expect_word("TIMES")?;
            return Ok(Stmt::RepeatTimes {
                count,
                body: self.block()?,
            });
        }
        if self.word("FOR") {
            self.advance();
            self.expect_word("EACH")?;
            let item = self.identifier()?;
            self.expect_word("IN")?;
            let list = self.expression(0)?;
            return Ok(Stmt::ForEach {
                item,
                list,
                body: self.block()?,
            });
        }
        if self.word("RETURN") {
            self.advance();
            let parenthesized = self.take(&TokenKind::LeftParen);
            let expression = self.expression(0)?;
            if parenthesized {
                self.expect(
                    &TokenKind::RightParen,
                    "expected closing parenthesis after RETURN",
                )?;
            }
            return Ok(Stmt::Return(expression));
        }
        if let TokenKind::Ident(name) = self.current().kind.clone() {
            self.remember_name(&name);
            let saved = self.at;
            self.advance();
            let index = if self.take(&TokenKind::LeftBracket) {
                let idx = self.expression(0)?;
                self.expect(&TokenKind::RightBracket, "expected `]` after list index")?;
                Some(idx)
            } else {
                None
            };
            if self.take(&TokenKind::Assign) {
                let value = self.expression(0)?;
                return Ok(Stmt::Assign { name, index, value });
            }
            self.at = saved;
        }
        let expression = self.expression(0)?;
        if matches!(expression, Expr::Call(_, _)) {
            Ok(Stmt::Expression(expression))
        } else {
            Err(self.error("expected assignment or procedure call"))
        }
    }

    fn block(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        if self.block_depth >= 32 {
            return Err(self.error("block nesting limit exceeded"));
        }
        self.block_depth += 1;
        let result = self.block_inner();
        self.block_depth -= 1;
        result
    }

    fn block_inner(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        while self.is(&TokenKind::Newline) {
            self.advance();
        }
        self.expect(&TokenKind::LeftBrace, "expected `{` to begin block")?;
        let mut statements = Vec::new();
        self.separators();
        while !self.is(&TokenKind::RightBrace) && !self.is(&TokenKind::Eof) {
            let start_line = self.current().span.line;
            match self.statement() {
                Ok(statement) => statements.push(statement),
                Err(_) if self.recover => self.recover_statement(true, start_line),
                Err(error) => return Err(error),
            }
            self.separators();
        }
        if !self.recover || !self.is(&TokenKind::Eof) {
            self.expect(&TokenKind::RightBrace, "expected `}` to end block")?;
        }
        Ok(statements)
    }

    fn parenthesized_expression(&mut self) -> Result<Expr, Diagnostic> {
        self.expect(&TokenKind::LeftParen, "expected `(` before condition")?;
        let expr = self.expression(0)?;
        self.expect(&TokenKind::RightParen, "expected `)` after condition")?;
        Ok(expr)
    }

    fn expression(&mut self, min_precedence: u8) -> Result<Expr, Diagnostic> {
        if self.expression_depth >= 32 {
            return Err(self.error("expression nesting limit exceeded"));
        }
        if self.expression_depth == 0 {
            self.expression_operators = 0;
        }
        self.expression_depth += 1;
        let result = self.expression_inner(min_precedence);
        self.expression_depth -= 1;
        result
    }

    fn expression_inner(&mut self, min_precedence: u8) -> Result<Expr, Diagnostic> {
        let mut left = self.prefix()?;
        loop {
            if self.take(&TokenKind::LeftBracket) {
                self.expression_operators += 1;
                if self.expression_operators > 128 {
                    return Err(self.error("expression operator limit exceeded"));
                }
                let index = self.expression(0)?;
                self.expect(&TokenKind::RightBracket, "expected `]` after index")?;
                left = Expr::Index(Box::new(left), Box::new(index));
                continue;
            }
            if self.is(&TokenKind::LeftParen) {
                if let Expr::Variable(name) = left {
                    self.advance();
                    let args = self.arguments_after_open_paren()?;
                    left = Expr::Call(name, args);
                    continue;
                }
            }
            let Some((op, precedence)) = self.binary_operator() else {
                break;
            };
            if precedence < min_precedence {
                break;
            }
            self.expression_operators += 1;
            if self.expression_operators > 128 {
                return Err(self.error("expression operator limit exceeded"));
            }
            self.advance();
            if matches!(self.current().kind, TokenKind::Plus | TokenKind::Minus) {
                return Err(self.error(
                    "parenthesize a signed operand after a binary operator, for example 3 + (-2)",
                ));
            }
            let right = self.expression(precedence + 1)?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn prefix(&mut self) -> Result<Expr, Diagnostic> {
        let token = self.current().clone();
        match token.kind {
            TokenKind::Number(value) => {
                self.advance();
                Ok(Expr::Number(value))
            }
            TokenKind::String(value) => {
                self.advance();
                Ok(Expr::String(value))
            }
            TokenKind::Ident(ref name) if name.eq_ignore_ascii_case("TRUE") => {
                self.advance();
                Ok(Expr::Boolean(true))
            }
            TokenKind::Ident(ref name) if name.eq_ignore_ascii_case("FALSE") => {
                self.advance();
                Ok(Expr::Boolean(false))
            }
            TokenKind::Ident(ref name) if name.eq_ignore_ascii_case("NOT") => {
                self.advance();
                Ok(Expr::Unary(UnaryOp::Not, Box::new(self.expression(3)?)))
            }
            TokenKind::Ident(name) => {
                self.advance();
                self.remember_name(&name);
                Ok(Expr::Variable(name))
            }
            TokenKind::Minus => {
                self.advance();
                Ok(Expr::Unary(UnaryOp::Negate, Box::new(self.expression(6)?)))
            }
            TokenKind::LeftParen => {
                self.advance();
                let expr = self.expression(0)?;
                self.expect(&TokenKind::RightParen, "expected `)`")?;
                Ok(expr)
            }
            TokenKind::LeftBracket => {
                self.advance();
                let mut items = Vec::new();
                if !self.is(&TokenKind::RightBracket) {
                    loop {
                        items.push(self.expression(0)?);
                        if !self.take(&TokenKind::Comma) {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RightBracket, "expected `]` after list literal")?;
                Ok(Expr::List(items))
            }
            _ => Err(Diagnostic {
                span: token.span,
                message: "expected expression".into(),
            }),
        }
    }

    fn arguments_after_open_paren(&mut self) -> Result<Vec<Expr>, Diagnostic> {
        let mut args = Vec::new();
        if !self.is(&TokenKind::RightParen) {
            loop {
                args.push(self.expression(0)?);
                if !self.take(&TokenKind::Comma) {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RightParen, "expected `)` after arguments")?;
        Ok(args)
    }

    fn binary_operator(&self) -> Option<(BinaryOp, u8)> {
        let item = match self.current().kind {
            TokenKind::Ident(ref word) if word.eq_ignore_ascii_case("OR") => (BinaryOp::Or, 1),
            TokenKind::Ident(ref word) if word.eq_ignore_ascii_case("AND") => (BinaryOp::And, 2),
            TokenKind::Equal => (BinaryOp::Equal, 3),
            TokenKind::NotEqual => (BinaryOp::NotEqual, 3),
            TokenKind::Less => (BinaryOp::Less, 3),
            TokenKind::LessEqual => (BinaryOp::LessEqual, 3),
            TokenKind::Greater => (BinaryOp::Greater, 3),
            TokenKind::GreaterEqual => (BinaryOp::GreaterEqual, 3),
            TokenKind::Plus => (BinaryOp::Add, 4),
            TokenKind::Minus => (BinaryOp::Subtract, 4),
            TokenKind::Star => (BinaryOp::Multiply, 5),
            TokenKind::Slash => (BinaryOp::Divide, 5),
            TokenKind::Mod => (BinaryOp::Mod, 5),
            _ => return None,
        };
        Some(item)
    }

    fn identifier(&mut self) -> Result<String, Diagnostic> {
        match self.current().kind.clone() {
            TokenKind::Ident(name) => {
                self.advance();
                self.remember_name(&name);
                Ok(name)
            }
            _ => Err(self.error("expected identifier")),
        }
    }
    fn word(&self, expected: &str) -> bool {
        matches!(&self.current().kind, TokenKind::Ident(s) if s.eq_ignore_ascii_case(expected))
    }
    fn expect_word(&mut self, word: &str) -> Result<(), Diagnostic> {
        if self.word(word) {
            self.advance();
            Ok(())
        } else {
            Err(self.error(&format!("expected `{word}`")))
        }
    }
    fn expect(&mut self, kind: &TokenKind, message: &str) -> Result<(), Diagnostic> {
        if self.take(kind) {
            Ok(())
        } else {
            Err(self.error(message))
        }
    }
    fn take(&mut self, kind: &TokenKind) -> bool {
        if self.is(kind) {
            self.advance();
            true
        } else {
            false
        }
    }
    fn is(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(&self.current().kind) == std::mem::discriminant(kind)
    }
    fn current(&self) -> &Token {
        &self.tokens[self.at.min(self.tokens.len() - 1)]
    }
    fn advance(&mut self) {
        if !self.is(&TokenKind::Eof) {
            self.at += 1;
        }
    }
    fn separators(&mut self) {
        while self.is(&TokenKind::Newline) || self.is(&TokenKind::Semicolon) {
            self.advance();
        }
    }
    fn recover_statement(&mut self, in_block: bool, start_line: usize) {
        if self.current().span.line > start_line {
            return;
        }
        while !self.is(&TokenKind::Newline)
            && !self.is(&TokenKind::Semicolon)
            && !self.is(&TokenKind::RightBrace)
            && !self.is(&TokenKind::Eof)
        {
            self.advance();
        }
        if !in_block && self.is(&TokenKind::RightBrace) {
            self.advance();
        }
    }

    fn error(&self, message: &str) -> Diagnostic {
        Diagnostic {
            span: self.current().span,
            message: message.to_owned(),
        }
    }

    fn remember_name(&mut self, name: &str) {
        if !self.normalized_names.contains_key(name) {
            self.normalized_names
                .insert(name.to_owned(), name.to_ascii_lowercase());
        }
    }
}

pub fn parse(source: &str) -> Result<Program, Vec<Diagnostic>> {
    let tokens = Lexer::new(source).lex().map_err(|e| vec![e])?;
    Parser::parse(tokens, false).map_err(|e| vec![e])
}

pub(crate) fn parse_for_inspection(source: &str, cancelled: &dyn Fn() -> bool) -> Option<Program> {
    let tokens = Lexer::new(source).lex_for_inspection(cancelled).ok()?;
    let program = Parser::parse(tokens, true).ok()?;
    (!cancelled()).then_some(program)
}
