use potoo_ap_csp_pseudocode_interpreter::{check, parse};

#[test]
fn public_api_parses_and_checks_for_each_program() {
    let program = parse("sum ← 0\nFOR EACH item IN [1, 2, 3] {\n  sum ← sum + item\n}")
        .expect("reference FOR EACH program should parse");
    check(program).expect("reference FOR EACH program should pass checking");
}
