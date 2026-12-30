#[derive(Debug)]
enum Kind {
    Name(String),
    Symbol(char),
    Other,
}

type Token = (usize, Kind);

// Token columns and source slices use character and byte offsets respectively.
fn offsets(source: &str) -> Vec<usize> {
    source
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(source.len()))
        .collect()
}

fn group(
    source: &str,
    tokens: &[Token],
    open: usize,
    bytes: &[usize],
) -> Option<(Vec<String>, usize)> {
    let mut start = *bytes.get(tokens.get(open)?.0)?; // just after the opening parenthesis
    let mut stack = Vec::new();
    let mut args = Vec::new();
    for (index, (column, kind)) in tokens.iter().enumerate().skip(open + 1) {
        let at = *bytes.get(column.checked_sub(1)?)?;
        match kind {
            Kind::Symbol('(' | '[') => {
                if let Kind::Symbol(c) = kind {
                    stack.push(*c);
                }
            }
            Kind::Symbol(')') if stack.is_empty() => {
                let last = source.get(start..at)?.trim();
                if !last.is_empty() {
                    args.push(last.to_owned());
                }
                return Some((args, index + 1));
            }
            Kind::Symbol(')' | ']') => {
                let expected = if matches!(kind, Kind::Symbol(')')) {
                    '('
                } else {
                    '['
                };
                if stack.pop() != Some(expected) {
                    return None;
                }
            }
            Kind::Symbol(',') if stack.is_empty() => {
                args.push(source.get(start..at)?.trim().to_owned());
                start = *bytes.get(*column)?;
            }
            _ => {}
        }
    }
    None
}

fn parenthesized(
    source: &str,
    tokens: &[Token],
    name_at: usize,
) -> Option<(String, Vec<String>, usize)> {
    let (Kind::Name(name), _) = (&tokens.get(name_at)?.1, tokens.get(name_at)?.0) else {
        return None;
    };
    if !matches!(tokens.get(name_at + 1)?.1, Kind::Symbol('(')) {
        return None;
    }
    let bytes = offsets(source);
    let (arguments, next) = group(source, tokens, name_at + 1, &bytes)?;
    Some((name.clone(), arguments, next))
}

use crate::syntax::{Lexer, TokenKind as T};

// Return the spelling of a parenthesized call and its original argument text.
// Positions are one-based Unicode columns on the selected source line.
pub fn call_at(source: &str, line: usize, column: usize) -> Option<(String, Vec<String>)> {
    let raw = source.lines().nth(line.checked_sub(1)?)?;
    let tokens: Vec<Token> = Lexer::new(raw)
        .lex_for_inspection(&|| false)
        .ok()?
        .into_iter()
        .map(|token| {
            let kind = match token.kind {
                T::Ident(name) => Kind::Name(name),
                T::LeftParen => Kind::Symbol('('),
                T::RightParen => Kind::Symbol(')'),
                T::LeftBracket => Kind::Symbol('['),
                T::RightBracket => Kind::Symbol(']'),
                T::Comma => Kind::Symbol(','),
                _ => Kind::Other,
            };
            (token.span.column, kind)
        })
        .collect();
    let index = tokens.iter().position(|(at, _)| *at >= column)?;
    let (name, arguments, _) = parenthesized(raw, &tokens, index)?;
    Some((name, arguments))
}

#[cfg(test)]
mod tests {
    use super::call_at;

    #[test]
    fn preserves_nested_arguments_and_unicode_columns() {
        let source = "DISPLAY('🙂'); foo([1, 2], bar('a,b', 3), 'é') // trailing";
        let column = "DISPLAY('🙂'); ".chars().count() + 1;
        assert_eq!(
            call_at(source, 1, column),
            Some((
                "foo".into(),
                vec!["[1, 2]".into(), "bar('a,b', 3)".into(), "'é'".into()]
            ))
        );
        assert_eq!(call_at("foo(1, [2)", 1, 1), None);
        assert_eq!(call_at("foo(1", 1, 1), None);
        assert_eq!(call_at("foo()", 1, 1), Some(("foo".into(), vec![])));
    }
}
