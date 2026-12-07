use std::collections::HashMap;

use potoo_ap_csp_pseudocode_interpreter::{Host, Interpreter, Value, check, parse};

#[derive(Default)]
struct TraceHost {
    steps: Vec<(usize, usize, HashMap<String, Value>)>,
}

impl Host for TraceHost {
    fn input(&mut self) -> Result<Value, String> {
        Ok(Value::Null)
    }

    fn display(&mut self, _value: &Value) -> Result<(), String> {
        Ok(())
    }

    fn random_integer(&mut self, lower: i64, _upper: i64) -> Result<i64, String> {
        Ok(lower)
    }

    fn on_line(
        &mut self,
        line: usize,
        column: usize,
        variables: &HashMap<String, Value>,
    ) -> Result<(), String> {
        self.steps.push((line, column, variables.clone()));
        Ok(())
    }
}

#[test]
fn public_api_parses_and_checks_for_each_program() {
    let program = parse("sum ← 0\nFOR EACH item IN [1, 2, 3] {\n  sum ← sum + item\n}")
        .expect("reference FOR EACH program should parse");
    check(program).expect("reference FOR EACH program should pass checking");
}

#[test]
fn host_receives_statement_locations_and_current_variables() {
    let program = parse("score ← 1\nIF (score > 0) {\n  DISPLAY(score)\n}")
        .expect("AP CSP sample should parse");
    let checked = check(program).expect("AP CSP sample should typecheck");
    let mut interpreter = Interpreter::new(TraceHost::default());
    interpreter
        .run(&checked)
        .expect("traced AP CSP program should run");

    let steps = &interpreter.host().steps;
    assert_eq!(steps.len(), 3);
    assert_eq!((steps[0].0, steps[0].1), (1, 1));
    assert_eq!((steps[1].0, steps[1].1), (2, 1));
    assert_eq!((steps[2].0, steps[2].1), (3, 3));
    assert_eq!(steps[2].2.get("score"), Some(&Value::Number(1.0)));
}

#[test]
fn index_expressions_keep_the_list_value_before_side_effects() {
    let program = parse(
        "items ← [1, 2]\nPROCEDURE change() {\n  items[1] ← 7\n  RETURN 1\n}\nresult ← items[change()]",
    )
    .expect("program should parse");
    let checked = check(program).expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(TraceHost::default());

    let execution = interpreter.run(&checked).expect("program should execute");

    assert_eq!(execution.variables.get("result"), Some(&Value::Number(1.0)));
    assert_eq!(
        execution.variables.get("items"),
        Some(&Value::List(vec![Value::Number(7.0), Value::Number(2.0)]))
    );
}

#[test]
fn identifiers_remain_case_insensitive_after_name_normalization() {
    let program = parse(
        "Value ← 1\nPROCEDURE Add(Amount) {\n  VALUE ← value + AMOUNT\n  RETURN vAlUe\n}\nresult ← aDD(VALUE)",
    )
    .expect("program should parse");
    let checked = check(program).expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(TraceHost::default());

    let execution = interpreter.run(&checked).expect("program should execute");

    assert_eq!(execution.variables.get("value"), Some(&Value::Number(2.0)));
    assert_eq!(execution.variables.get("result"), Some(&Value::Number(2.0)));
}

#[test]
fn in_place_list_mutations_preserve_copied_list_values() {
    let program = parse(
        "items ← [1, 2]\ncopy ← items\nAPPEND(items, 3)\nINSERT(items, 2, 4)\nREMOVE(items, 1)",
    )
    .expect("program should parse");
    let checked = check(program).expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(TraceHost::default());

    let execution = interpreter.run(&checked).expect("program should execute");

    assert_eq!(
        execution.variables.get("items"),
        Some(&Value::List(vec![
            Value::Number(4.0),
            Value::Number(2.0),
            Value::Number(3.0),
        ]))
    );
    assert_eq!(
        execution.variables.get("copy"),
        Some(&Value::List(vec![Value::Number(1.0), Value::Number(2.0)]))
    );
}
