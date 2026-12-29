use std::collections::HashMap;

use potoo_ap_csp_pseudocode_interpreter::{Host, Interpreter, RobotGrid, Value, check, parse};

#[derive(Default)]
struct TestHost {
    observe: bool,
    polls: usize,
    stop_at: Option<usize>,
    lines: Vec<usize>,
    output: Vec<Value>,
    robot: Option<Grid>,
}

#[derive(Default)]
struct Grid(usize, bool);

impl RobotGrid for Grid {
    fn can_move(&self, _: potoo_ap_csp_pseudocode_interpreter::Direction) -> bool {
        true
    }
    fn move_forward(&mut self) -> bool {
        self.0 += 1;
        !self.1
    }
    fn rotate_left(&mut self) {}
    fn rotate_right(&mut self) {}
}

impl Host for TestHost {
    fn input(&mut self) -> Result<Value, String> {
        Err("unexpected input".into())
    }
    fn display(&mut self, value: &Value) -> Result<(), String> {
        self.output.push(value.clone());
        Ok(())
    }
    fn random_integer(&mut self, lower: i64, _: i64) -> Result<i64, String> {
        Ok(lower)
    }
    fn observes_lines(&self) -> bool {
        self.observe
    }
    fn should_stop(&mut self) -> bool {
        self.polls += 1;
        self.stop_at == Some(self.polls)
    }
    fn on_line(&mut self, line: usize, _: usize, _: &HashMap<String, Value>) -> Result<(), String> {
        self.lines.push(line);
        Ok(())
    }
    fn robot(&mut self) -> Option<&mut dyn RobotGrid> {
        self.robot.as_mut().map(|grid| grid as &mut dyn RobotGrid)
    }
}

#[test]
fn cancellation_reaches_empty_loops_without_extra_line_events() {
    for source in [
        "REPEAT 100 TIMES {}",
        "REPEAT UNTIL (FALSE) {}",
        "FOR EACH item IN [1, 2, 3, 4, 5, 6, 7, 8] {}",
    ] {
        let program = check(parse(source).unwrap()).unwrap();
        for observe in [false, true] {
            let host = TestHost {
                observe,
                stop_at: Some(4),
                ..TestHost::default()
            };
            let mut interpreter = Interpreter::new(host).with_step_limit(30);
            let result = interpreter.run(&program);
            assert_eq!(result.unwrap_err().message, "execution stopped", "{source}");
            assert_eq!(interpreter.host().polls, 4);
            assert_eq!(interpreter.host().lines.len(), usize::from(observe));
        }
    }
}

#[test]
fn cancellation_propagates_through_procedures_and_list_operations() {
    let source = "PROCEDURE work() {\n  items ← [1, 2]\n  REPEAT 100 TIMES { APPEND(items, 3) }\n  DISPLAY(items)\n}\nwork()\nDISPLAY(99)";
    let program = check(parse(source).unwrap()).unwrap();
    for observe in [false, true] {
        let host = TestHost {
            observe,
            stop_at: Some(8),
            ..TestHost::default()
        };
        let mut interpreter = Interpreter::new(host);
        assert_eq!(
            interpreter.run(&program).unwrap_err().message,
            "execution stopped"
        );
        assert!(interpreter.host().output.is_empty());
        assert_eq!(interpreter.host().polls, 8);
    }
}

#[test]
fn robot_and_line_frequency_are_preserved_with_cooperative_polling() {
    let source = "REPEAT 3 TIMES { MOVE_FORWARD() }\nDISPLAY(7)";
    let program = check(parse(source).unwrap()).unwrap();
    for observe in [false, true] {
        let host = TestHost {
            observe,
            robot: Some(Grid::default()),
            ..TestHost::default()
        };
        let mut interpreter = Interpreter::new(host);
        interpreter.run(&program).unwrap();
        let host = interpreter.host();
        assert_eq!(host.robot.as_ref().unwrap().0, 3);
        assert_eq!(host.output, [Value::Number(7.0)]);
        assert_eq!(
            host.lines,
            if observe { vec![1, 1, 1, 1, 2] } else { vec![] }
        );
        assert!(host.polls > 0);
    }
}

#[test]
fn blocked_robot_stops_before_other_expression_effects() {
    let program = check(parse("x ← MOVE_FORWARD() + INPUT()\nDISPLAY(1)").unwrap()).unwrap();
    let host = TestHost {
        robot: Some(Grid(0, true)),
        ..TestHost::default()
    };
    let mut interpreter = Interpreter::new(host);
    let execution = interpreter.run(&program).unwrap();
    assert!(execution.terminated_by_robot);
    assert!(interpreter.host().output.is_empty());
}
