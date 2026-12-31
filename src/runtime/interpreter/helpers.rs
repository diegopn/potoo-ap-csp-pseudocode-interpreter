use super::*;
use crate::ast::Expr;

impl<H: Host> Interpreter<H> {
    pub(super) fn variable(&self, name: &str, scope: &Scope) -> Result<Value, RuntimeError> {
        self.variable_ref(name, scope)
            .cloned()
            .ok_or_else(|| self.error(&format!("unknown variable `{name}`")))
    }

    pub(super) fn variable_ref<'a>(&'a self, name: &str, scope: &'a Scope) -> Option<&'a Value> {
        let key = self
            .normalized_names
            .get(name)
            .map(String::as_str)
            .unwrap_or(name);
        scope
            .local
            .as_ref()
            .and_then(|values| values.get(key))
            .or_else(|| self.globals.get(key))
    }

    pub(super) fn list_mut<'a>(
        &'a mut self,
        name: &str,
        scope: &'a mut Scope,
    ) -> Option<&'a mut Vec<Value>> {
        let key = self
            .normalized_names
            .get(name)
            .map(String::as_str)
            .unwrap_or(name);
        if let Some(local) = scope.local.as_mut() {
            match local.get_mut(key) {
                Some(Value::List(items)) => return Some(items),
                Some(_) => return None,
                None => {}
            }
        }
        match self.globals.get_mut(key) {
            Some(Value::List(items)) => Some(items),
            Some(_) | None => None,
        }
    }

    pub(super) fn assign(&mut self, name: &str, value: Value, scope: &mut Scope) {
        let key = self
            .normalized_names
            .get(name)
            .map(String::as_str)
            .unwrap_or(name);
        if let Some(local) = scope.local.as_mut() {
            if let Some(existing) = local.get_mut(key) {
                *existing = value;
            } else if self.globals.contains_key(key) {
                if let Some(existing) = self.globals.get_mut(key) {
                    *existing = value;
                }
            } else {
                local.insert(key.to_owned(), value);
            }
        } else if let Some(existing) = self.globals.get_mut(key) {
            *existing = value;
        } else {
            self.globals.insert(key.to_owned(), value);
        }
    }

    pub(super) fn list_index(value: Value) -> Result<usize, RuntimeError> {
        let n = Self::integer(value)?;
        if n < 1 {
            Err(Self::runtime_error("list indices start at 1"))
        } else {
            Ok(n as usize)
        }
    }

    pub(super) fn number(value: Value) -> Result<f64, RuntimeError> {
        if let Value::Number(n) = value {
            Ok(n)
        } else {
            Err(Self::runtime_error("expected a number"))
        }
    }

    pub(super) fn integer(value: Value) -> Result<i64, RuntimeError> {
        let n = Self::number(value)?;
        if !n.is_finite()
            || n.fract() != 0.0
            || n < -9_223_372_036_854_775_808.0
            || n >= 9_223_372_036_854_775_808.0
        {
            Err(Self::runtime_error("expected an integer"))
        } else {
            Ok(n as i64)
        }
    }

    pub(super) fn boolean(value: &Value) -> Result<bool, RuntimeError> {
        if let Value::Boolean(b) = value {
            Ok(*b)
        } else {
            Err(Self::runtime_error("expected a Boolean"))
        }
    }

    pub(super) fn direction(value: Value) -> Result<Direction, RuntimeError> {
        let Value::String(s) = value else {
            return Err(Self::runtime_error(
                "CAN_MOVE direction must be left, right, forward, or backward",
            ));
        };
        if s.eq_ignore_ascii_case("left") {
            Ok(Direction::Left)
        } else if s.eq_ignore_ascii_case("right") {
            Ok(Direction::Right)
        } else if s.eq_ignore_ascii_case("forward") {
            Ok(Direction::Forward)
        } else if s.eq_ignore_ascii_case("backward") {
            Ok(Direction::Backward)
        } else {
            Err(Self::runtime_error(
                "CAN_MOVE direction must be left, right, forward, or backward",
            ))
        }
    }

    pub(super) fn runtime_error(message: &str) -> RuntimeError {
        RuntimeError {
            message: message.to_owned(),
        }
    }

    pub(super) fn arity(
        &self,
        name: &str,
        args: &[Expr],
        expected: usize,
    ) -> Result<(), RuntimeError> {
        if args.len() == expected {
            Ok(())
        } else {
            Err(self.error(&format!(
                "`{name}` expects {expected} argument(s), received {}",
                args.len()
            )))
        }
    }

    pub(super) fn poll_stop(&mut self) -> Result<(), RuntimeError> {
        if self.host.should_stop() {
            Err(self.error("execution stopped"))
        } else {
            Ok(())
        }
    }

    pub(super) fn tick(&mut self) -> Result<(), RuntimeError> {
        self.poll_stop()?;
        self.steps += 1;
        if self.steps > self.step_limit {
            Err(self.error("execution step limit exceeded"))
        } else {
            Ok(())
        }
    }

    pub(super) fn error(&self, message: &str) -> RuntimeError {
        RuntimeError {
            message: message.to_owned(),
        }
    }
}

pub(super) fn checked_index(index: usize, len: usize) -> Result<usize, RuntimeError> {
    if index == 0 || index > len {
        Err(RuntimeError {
            message: format!("list index {index} is outside 1..={len}; program terminated"),
        })
    } else {
        Ok(index - 1)
    }
}
