use std::collections::HashMap;

use super::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Forward,
    Backward,
}

pub trait RobotGrid {
    fn can_move(&self, direction: Direction) -> bool;
    /// Returns `false` without moving when the next square is blocked or outside the grid.
    fn move_forward(&mut self) -> bool;
    fn rotate_left(&mut self);
    fn rotate_right(&mut self);
}

pub trait Host {
    fn input(&mut self) -> Result<Value, String>;
    fn display(&mut self, value: &Value) -> Result<(), String>;
    fn random_integer(&mut self, lower: i64, upper: i64) -> Result<i64, String>;

    /// Requests cooperative cancellation independently of line observation.
    ///
    /// A request ends execution with a runtime error whose message is
    /// `execution stopped`. The default preserves existing host behavior.
    fn should_stop(&mut self) -> bool {
        false
    }

    /// Whether the interpreter should capture source locations and visible variables.
    ///
    /// This defaults to `true` to preserve line events for existing hosts.
    fn observes_lines(&self) -> bool {
        true
    }

    /// Whether line events include a copy of visible variables.
    ///
    /// Return false for position-only events. The default preserves existing hosts.
    fn captures_variables(&self) -> bool {
        true
    }

    /// Called before each source statement when `observes_lines` is true.
    /// Variables are empty when `captures_variables` is false.
    fn on_line(
        &mut self,
        _line: usize,
        _column: usize,
        _variables: &HashMap<String, Value>,
    ) -> Result<(), String> {
        Ok(())
    }

    fn robot(&mut self) -> Option<&mut dyn RobotGrid> {
        None
    }
}

#[derive(Clone, Debug, Default)]
pub struct Execution {
    pub variables: HashMap<String, Value>,
    pub steps: usize,
    pub terminated_by_robot: bool,
}
