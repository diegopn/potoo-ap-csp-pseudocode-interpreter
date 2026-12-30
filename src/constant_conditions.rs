use std::collections::HashMap;

use crate::ast::{Expr, Stmt};
use crate::syntax::{Lexer, TokenKind};

/// A condition whose expression is a direct boolean literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstantCondition {
    pub value: bool,
    pub line: usize,
    pub column: usize,
}

/// Find direct literal conditions without evaluating the program.
pub fn constant_conditions(source: &str) -> Vec<ConstantCondition> {
    fn collect(
        statements: &[Stmt],
        literals: &HashMap<usize, Vec<(usize, bool)>>,
        result: &mut Vec<ConstantCondition>,
    ) {
        for statement in statements {
            let Stmt::Located(span, inner) = statement else {
                continue;
            };
            let condition = match inner.as_ref() {
                Stmt::If { condition, .. } | Stmt::RepeatUntil { condition, .. } => Some(condition),
                _ => None,
            };
            if let Some(Expr::Boolean(value)) = condition
                && let Some((column, _)) = literals.get(&span.line).and_then(|line| {
                    line.iter()
                        .find(|(column, literal)| *column >= span.column && literal == value)
                })
            {
                result.push(ConstantCondition {
                    value: *value,
                    line: span.line,
                    column: *column,
                });
            }
            match inner.as_ref() {
                Stmt::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    collect(then_body, literals, result);
                    collect(else_body, literals, result);
                }
                Stmt::RepeatTimes { body, .. }
                | Stmt::RepeatUntil { body, .. }
                | Stmt::ForEach { body, .. } => collect(body, literals, result),
                _ => {}
            }
        }
    }
    let Some(program) = crate::syntax::parse_for_inspection(source, &|| false) else {
        return Vec::new();
    };
    let Ok(tokens) = Lexer::new(source).lex_for_inspection(&|| false) else {
        return Vec::new();
    };
    let mut literals: HashMap<usize, Vec<(usize, bool)>> = HashMap::new();
    for token in tokens {
        if let TokenKind::Ident(name) = token.kind {
            let value = if name.eq_ignore_ascii_case("TRUE") {
                true
            } else if name.eq_ignore_ascii_case("FALSE") {
                false
            } else {
                continue;
            };
            literals
                .entry(token.span.line)
                .or_default()
                .push((token.span.column, value));
        }
    }
    let mut result = Vec::new();
    collect(&program.statements, &literals, &mut result);
    for procedure in program.procedures.values() {
        collect(&procedure.body, &literals, &mut result);
    }
    result.sort_by_key(|condition| (condition.line, condition.column));
    result
}

#[cfg(test)]
mod tests {
    use super::{ConstantCondition, constant_conditions};
    #[test]
    fn only_direct_conditions_are_reported_during_editing() {
        let source = "IF ((TRUE)) {\n  IF (FALSE) { DISPLAY('TRUE') }\n}\nIF (TRUE AND FALSE) {}\nREPEAT UNTIL (FALSE) {\n";
        assert_eq!(
            constant_conditions(source),
            vec![
                ConstantCondition {
                    value: true,
                    line: 1,
                    column: 6
                },
                ConstantCondition {
                    value: false,
                    line: 2,
                    column: 7
                },
                ConstantCondition {
                    value: false,
                    line: 5,
                    column: 15
                },
            ]
        );
    }
}
