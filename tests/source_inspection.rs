use potoo_ap_csp_pseudocode_interpreter::{SourceConstruct as C, inspect_source, parse};

#[test]
fn reports_native_constructs_and_identifiers_in_open_blocks() {
    let source = "PROCEDURE double(n) { RETURN n * 2 }\nitems ← [1, 2]\nFOR EACH item IN items {\n  DISPLAY(item)\n  total ← item\n";
    assert!(parse(source).is_err());
    let info = inspect_source(source, &|| false).unwrap();
    assert_eq!(info.identifiers, ["double", "item", "items", "n", "total"]);
    assert_eq!(info.lines[0].construct, C::Procedure);
    assert_eq!(info.lines[0].parameters, ["n"]);
    assert_eq!(info.lines[1].construct, C::Return);
    assert_eq!(info.lines[2].construct, C::Assignment);
    assert_eq!(info.lines[3].construct, C::Loop);
    assert_eq!(info.lines[4].construct, C::Output);
    assert_eq!((info.lines[4].line, info.lines[4].column), (4, 3));
}

#[test]
fn skips_invalid_lines_and_recovers_after_missing_open_brace() {
    let source = "bad <- @\nfirst <- 1\nIF (TRUE)\nsecond <- 2\nDISPLAY(\"not <- code\")\nlast <-";
    assert!(parse(source).is_err());
    let info = inspect_source(source, &|| false).unwrap();
    assert_eq!(info.identifiers, ["first", "second"]);
    assert_eq!(
        info.lines.iter().map(|line| line.line).collect::<Vec<_>>(),
        [2, 4, 5]
    );
    assert_eq!(info.lines[2].construct, C::Output);
}

#[test]
fn distinguishes_calls_assignments_and_input_without_lexical_guesses() {
    let source = "displayCount <- INPUT()\nAPPEND(items, 1)\nDISPLAY(\"x <- y\")\nIF (TRUE) {\n  RETURN 1\n}";
    let info = inspect_source(source, &|| false).unwrap();
    let constructs = info
        .lines
        .iter()
        .map(|line| line.construct)
        .collect::<Vec<_>>();
    assert_eq!(
        constructs,
        [C::Assignment, C::Call, C::Output, C::Decision, C::Return]
    );
    assert_eq!(
        inspect_source("INPUT()", &|| false).unwrap().lines[0].construct,
        C::Input
    );
}

#[test]
fn cancellation_does_not_return_partial_facts() {
    let calls = std::cell::Cell::new(0);
    let info = inspect_source("x <- 1\ny <- 2", &|| {
        calls.set(calls.get() + 1);
        calls.get() >= 3
    });
    assert!(info.is_none());
}

#[test]
fn repeated_targets_are_listed_once_in_sorted_order() {
    let program = parse("z ← 1\nx ← 2\nz ← 3\nPROCEDURE f(a) { x ← a }\n").unwrap();
    assert_eq!(program.declared_identifiers(), ["a", "f", "x", "z"]);
}
