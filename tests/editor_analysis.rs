use potoo_ap_csp_pseudocode_interpreter::{EditorConstruct as C, editor_analysis};

#[test]
fn projects_native_procedures_calls_and_open_blocks() {
    let source = "PROCEDURE work(a, b) {\n  DISPLAY(a)\n}\nwork(1, 2)\nIF (TRUE) {\n  DISPLAY(3)";
    let procedure = editor_analysis(source, 1, &|| false).unwrap();
    assert_eq!(procedure.construct, C::Procedure);
    assert_eq!(
        procedure
            .parameters
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    let call = editor_analysis(source, 4, &|| false).unwrap().call.unwrap();
    assert_eq!(
        (call.member.as_str(), call.arguments),
        ("work", vec!["1".to_owned(), "2".to_owned()])
    );
    assert_eq!(
        editor_analysis(source, 6, &|| false).unwrap().construct,
        C::Output
    );
    assert!(editor_analysis(source, 1, &|| true).is_none());
}
