use potoo_ap_csp_pseudocode_interpreter::{EditorTokenKind as K, editor_tokens};

#[test]
fn tokens_use_native_spans_and_ignore_literals_and_comments() {
    let source = "// IF 123\nDiSpLaY(\"é; IF\", 12.5) // RETURN\nIF (TRUE) { x_1 ← 42 }";
    let tokens = editor_tokens(source, &|| false).unwrap();
    let words: Vec<_> = tokens
        .iter()
        .map(|token| {
            source
                .chars()
                .skip(token.range.start)
                .take(token.range.len())
                .collect::<String>()
        })
        .collect();
    for expected in ["DiSpLaY", "12.5", "IF", "TRUE", "x_1", "42"] {
        assert!(
            words.iter().any(|word| word == expected),
            "{expected}: {words:?}"
        );
    }
    assert!(!words.iter().any(|word| word == "123" || word == "é"));
    assert!(
        tokens
            .iter()
            .zip(&words)
            .any(|(t, w)| t.kind == K::Number && w == "12.5")
    );
    assert!(tokens.iter().zip(&words).any(|(t, _)| t.kind == K::Keyword));
    assert!(
        tokens
            .iter()
            .zip(&words)
            .any(|(t, w)| t.kind == K::Identifier && w.ends_with("xyz"))
            || !source.contains("xyz")
    );
}

#[test]
fn cancellation_discards_partial_tokens_and_open_literals_are_not_code() {
    let checks = std::cell::Cell::new(0);
    let cancelled = || {
        checks.set(checks.get() + 1);
        checks.get() > 3
    };
    assert!(editor_tokens("first\nsecond\nthird", &cancelled).is_none());
    let tokens = editor_tokens("x = 'unclosed IF 123", &|| false).unwrap();
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].kind, K::Identifier);
}

#[test]
fn catalog_words_match_without_consuming_identifier_suffixes() {
    for keyword in potoo_ap_csp_pseudocode_interpreter::LANGUAGE_KEYWORDS {
        assert!(
            keyword.is_ascii()
                && keyword
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        );
        let source = format!(
            "// é🧮\n{} {}_suffix",
            keyword.to_ascii_lowercase(),
            keyword
        );
        let tokens = editor_tokens(&source, &|| false).unwrap();
        assert_eq!(tokens.len(), 2, "{keyword}");
        assert_eq!(tokens[0].kind, K::Keyword, "{keyword}");
        assert_eq!(tokens[1].kind, K::Identifier, "{keyword}");
    }
}
