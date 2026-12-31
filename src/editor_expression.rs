use crate::ast::{Expr, Stmt};
use crate::syntax::{Lexer, TokenKind as T};

/// Original source fragments for a recognized instruction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorExpression {
    pub text: Option<String>,
    pub target: Option<String>,
    /// Byte range of the first integer literal in `text`, excluding any sign.
    pub integer_range: Option<std::ops::Range<usize>>,
}

fn statement_at<'a>(statements: &'a [Stmt], line: usize, column: usize) -> Option<&'a Stmt> {
    for statement in statements {
        if let Stmt::Located(span, inner) = statement {
            if (span.line, span.column) == (line, column) {
                return Some(inner);
            }
            let found = match inner.as_ref() {
                Stmt::If {
                    then_body,
                    else_body,
                    ..
                } => statement_at(then_body, line, column)
                    .or_else(|| statement_at(else_body, line, column)),
                Stmt::RepeatTimes { body, .. }
                | Stmt::RepeatUntil { body, .. }
                | Stmt::ForEach { body, .. } => statement_at(body, line, column),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

fn integer_range(text: &str) -> Option<std::ops::Range<usize>> {
    let tokens = Lexer::new(text)
        .lex_for_inspection(&|| false)
        .ok()?
        .into_iter()
        .map(|token| (token.span.column, matches!(token.kind, T::Number(_))));
    let mut characters = text.char_indices();
    let mut consumed = 0;
    for (column, is_number) in tokens {
        if !is_number {
            continue;
        }
        let index = column.checked_sub(1)?;
        if index < consumed {
            characters = text.char_indices();
            consumed = 0;
        }
        let start = characters.nth(index - consumed)?.0;
        consumed = index + 1;
        let end = start
            + text
                .as_bytes()
                .get(start..)?
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
        if end == start || text.as_bytes().get(end) == Some(&b'.') {
            continue;
        }
        return Some(start..end);
    }
    None
}

fn fragment(chars: &[char], start: usize, end: usize) -> Option<String> {
    let text: String = chars.get(start..end)?.iter().collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Return source text for a parsed statement at a one-based character column.
pub fn editor_expression(source: &str, line: usize, column: usize) -> Option<EditorExpression> {
    let program = crate::syntax::parse_for_inspection(source, &|| false)?;
    let statement = statement_at(&program.statements, line, column).or_else(|| {
        program
            .procedures
            .values()
            .find_map(|procedure| statement_at(&procedure.body, line, column))
    })?;
    let raw = source.lines().nth(line.checked_sub(1)?)?;
    let tokens = Lexer::new(raw).lex_for_inspection(&|| false).ok()?;
    let start = tokens
        .iter()
        .position(|token| token.span.column == column)?;
    let chars: Vec<_> = raw.chars().collect();
    let comment = crate::editor_regions(raw, &|| false)?
        .into_iter()
        .find(|region| region.kind == crate::SourceRegionKind::Comment)
        .map_or(chars.len(), |region| region.range.start);
    let parenthesized = || -> Option<String> {
        let open = tokens
            .iter()
            .enumerate()
            .skip(start)
            .find(|(_, token)| matches!(token.kind, T::LeftParen))?
            .0;
        let mut depth = 0;
        for token in tokens.iter().skip(open) {
            match token.kind {
                T::LeftParen => depth += 1,
                T::RightParen => {
                    depth -= 1;
                    if depth == 0 {
                        return fragment(&chars, tokens[open].span.column, token.span.column - 1);
                    }
                }
                _ => {}
            }
        }
        None
    };
    let end = || -> usize {
        let mut depth = 0_i32;
        for token in tokens.iter().skip(start) {
            match token.kind {
                T::LeftParen | T::LeftBracket => depth += 1,
                T::RightParen | T::RightBracket => depth -= 1,
                T::Semicolon | T::Newline | T::RightBrace | T::Eof if depth == 0 => {
                    return (token.span.column - 1).min(comment);
                }
                _ => {}
            }
        }
        comment
    };
    let mut result = EditorExpression::default();
    match statement {
        Stmt::If { .. } | Stmt::RepeatUntil { .. } => result.text = parenthesized(),
        Stmt::Assign { .. } => {
            let mut depth = 0_i32;
            let operator = tokens
                .iter()
                .enumerate()
                .skip(start)
                .find(|(_, token)| {
                    match token.kind {
                        T::LeftParen | T::LeftBracket => depth += 1,
                        T::RightParen | T::RightBracket => depth -= 1,
                        _ => {}
                    }
                    depth == 0 && matches!(token.kind, T::Assign)
                })?
                .0;
            result.target = fragment(&chars, column - 1, tokens[operator].span.column - 1);
            result.text = fragment(&chars, tokens.get(operator + 1)?.span.column - 1, end());
        }
        Stmt::Expression(Expr::Call(name, _)) if name.eq_ignore_ascii_case("DISPLAY") => {
            result.text = parenthesized()
        }
        Stmt::Expression(Expr::Call(name, _)) if name.eq_ignore_ascii_case("INPUT") => {
            result.target = parenthesized()
        }
        Stmt::Return(_) => {
            let next = tokens.get(start + 1)?;
            result.text = if matches!(next.kind, T::LeftParen) {
                parenthesized()
            } else {
                fragment(&chars, next.span.column - 1, end())
            };
        }
        _ => return None,
    }
    result.integer_range = result.text.as_deref().and_then(integer_range);
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::{EditorExpression, editor_expression};

    #[test]
    fn original_fragments_respect_nested_delimiters_and_comments() {
        let source = "  x[1] ← f('a,b', [2, 3]) // note\nIF ((TRUE)) { DISPLAY('🙂', f(1, 2)) }";
        assert_eq!(
            editor_expression(source, 1, 3),
            Some(EditorExpression {
                target: Some("x[1]".into()),
                integer_range: Some(10..11),
                text: Some("f('a,b', [2, 3])".into()),
            })
        );
        assert_eq!(
            editor_expression(source, 2, 1).unwrap().text.as_deref(),
            Some("(TRUE)")
        );
        let column = "IF ((TRUE)) { ".chars().count() + 1;
        assert_eq!(
            editor_expression(source, 2, column)
                .unwrap()
                .text
                .as_deref(),
            Some("'🙂', f(1, 2)")
        );
    }
}

#[cfg(test)]
mod integer_range_tests {
    use super::integer_range;

    #[test]
    fn skips_strings_and_reals_and_excludes_the_sign() {
        let text = "'é42' + 3.5 + (-12) + 7";
        let start = text.find("12").unwrap();
        assert_eq!(integer_range(text), Some(start..start + 2));
        assert_eq!(integer_range("'12' + 3.0"), None);
        let text = "1.0 + 2.5 + '🙂' + 42";
        let start = text.find("42").unwrap();
        assert_eq!(integer_range(text), Some(start..start + 2));
    }
}
