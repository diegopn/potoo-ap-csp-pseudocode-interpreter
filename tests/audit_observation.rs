use potoo_ap_csp_pseudocode_interpreter::{Host, Interpreter, Value, check, parse};
use std::collections::HashMap;
#[derive(Default)]
struct PositionHost {
    positions: Vec<(usize, usize)>,
    stop: bool,
}
impl Host for PositionHost {
    fn input(&mut self) -> Result<Value, String> {
        Err("unexpected input".into())
    }
    fn display(&mut self, _: &Value) -> Result<(), String> {
        Ok(())
    }
    fn random_integer(&mut self, low: i64, _: i64) -> Result<i64, String> {
        Ok(low)
    }
    fn captures_variables(&self) -> bool {
        false
    }
    fn should_stop(&mut self) -> bool {
        self.stop
    }
    fn on_line(
        &mut self,
        line: usize,
        column: usize,
        variables: &HashMap<String, Value>,
    ) -> Result<(), String> {
        assert!(variables.is_empty());
        self.positions.push((line, column));
        Ok(())
    }
}
#[test]
fn positions_do_not_require_variable_copies_and_cancellation_remains_available() {
    let program =
        check(parse("items ← [1, 2, 3]\nREPEAT 3 TIMES { DISPLAY(1) }").unwrap()).unwrap();
    let mut interpreter = Interpreter::new(PositionHost::default());
    interpreter.run(&program).unwrap();
    assert!(interpreter.host().positions.len() >= 3);
    interpreter.host_mut().stop = true;
    assert_eq!(
        interpreter.run(&program).unwrap_err().message,
        "execution stopped"
    );
}
