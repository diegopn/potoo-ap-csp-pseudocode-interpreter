/// A token for source presentation. Ranges count Unicode characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorToken {
    pub range: std::ops::Range<usize>,
    pub kind: EditorTokenKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorTokenKind {
    Keyword,
    Number,
    Identifier,
}

/// Returns lexer tokens, including identifiers not in the language catalog.
/// Open strings and comments are excluded. Cancellation discards partial results.
pub fn editor_tokens(source: &str, cancelled: &dyn Fn() -> bool) -> Option<Vec<EditorToken>> {
    let mut result = Vec::new();
    let mut base = 0;
    for line in source.split('\n') {
        if cancelled() {
            return None;
        }

        let ascii = line.is_ascii();
        let (mut character_cursor, mut byte_cursor) = (0, 0);
        let mut interrupted = false;
        let collect = |range: std::ops::Range<usize>, word: bool| {
            if cancelled() {
                interrupted = true;
                return;
            }
            let kind = if !word {
                EditorTokenKind::Number
            } else {
                let start_byte = if ascii {
                    range.start
                } else {
                    let Some(distance) = range.start.checked_sub(character_cursor) else {
                        interrupted = true;
                        return;
                    };
                    let Some((offset, _)) = line[byte_cursor..].char_indices().nth(distance) else {
                        interrupted = true;
                        return;
                    };
                    byte_cursor += offset;
                    character_cursor = range.start;
                    byte_cursor
                };
                // Native identifiers and the keyword catalog contain ASCII words.
                let Some(word) = line.get(start_byte..start_byte + range.len()) else {
                    interrupted = true;
                    return;
                };
                if crate::LANGUAGE_KEYWORDS
                    .iter()
                    .any(|keyword| word.eq_ignore_ascii_case(keyword))
                {
                    EditorTokenKind::Keyword
                } else {
                    EditorTokenKind::Identifier
                }
            };
            result.push(EditorToken {
                range: base + range.start..base + range.end,
                kind,
            });
        };
        crate::syntax::Lexer::new(line).lex_for_editor(collect, cancelled)?;
        if interrupted {
            return None;
        }
        base += if ascii {
            line.len()
        } else {
            line.chars().count()
        } + 1;
    }
    (!cancelled()).then_some(result)
}
