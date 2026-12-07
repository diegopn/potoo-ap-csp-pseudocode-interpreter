use std::collections::HashMap;

use super::helpers::checked_index;
use super::*;
use crate::ast::{BinaryOp, Expr, UnaryOp};

impl<H: Host> Interpreter<H> {
    pub(super) fn evaluate(
        &mut self,
        expr: &Expr,
        scope: &mut Scope,
    ) -> Result<Value, RuntimeError> {
        match expr {
            Expr::Number(n) => Ok(Value::Number(*n)),
            Expr::String(s) => Ok(Value::String(s.clone())),
            Expr::Boolean(b) => Ok(Value::Boolean(*b)),
            Expr::Variable(name) => {
                if is_direction_name(name) {
                    let normalized_name = self
                        .normalized_names
                        .get(name)
                        .map(String::as_str)
                        .unwrap_or(name);
                    Ok(Value::String(normalized_name.to_owned()))
                } else {
                    self.variable(name, scope)
                }
            }
            Expr::List(values) => values
                .iter()
                .map(|e| self.evaluate(e, scope))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::List),
            Expr::Index(value, index) => {
                if let Expr::Variable(name) = value.as_ref()
                    && !is_direction_name(name)
                    && is_side_effect_free(index)
                {
                    let len = match self.variable_ref(name, scope) {
                        Some(Value::List(items)) => items.len(),
                        Some(_) => return Err(self.error("indexing requires a list")),
                        None => return Err(self.error(&format!("unknown variable `{name}`"))),
                    };
                    let index = Self::list_index(self.evaluate(index, scope)?)?;
                    let slot = checked_index(index, len)?;
                    let Some(Value::List(items)) = self.variable_ref(name, scope) else {
                        unreachable!("a side-effect-free index cannot change the list")
                    };
                    return Ok(items[slot].clone());
                }
                let Value::List(items) = self.evaluate(value, scope)? else {
                    return Err(self.error("indexing requires a list"));
                };
                let index = Self::list_index(self.evaluate(index, scope)?)?;
                Ok(items[checked_index(index, items.len())?].clone())
            }
            Expr::Unary(op, value) => {
                let value = self.evaluate(value, scope)?;
                match op {
                    UnaryOp::Negate => Ok(Value::Number(-Self::number(value)?)),
                    UnaryOp::Not => Ok(Value::Boolean(!Self::boolean(value)?)),
                }
            }
            Expr::Binary(left, op, right) => {
                let left = self.evaluate(left, scope)?;
                if matches!(op, BinaryOp::And) && !Self::boolean(left.clone())? {
                    return Ok(Value::Boolean(false));
                }
                if matches!(op, BinaryOp::Or) && Self::boolean(left.clone())? {
                    return Ok(Value::Boolean(true));
                }
                let right = self.evaluate(right, scope)?;
                self.binary(left, *op, right)
            }
            Expr::Call(name, args) => self.call(name, args, scope),
        }
    }

    fn call(
        &mut self,
        name: &str,
        args: &[Expr],
        scope: &mut Scope,
    ) -> Result<Value, RuntimeError> {
        match builtin_name(name) {
            Some("DISPLAY") => {
                self.arity(name, args, 1)?;
                let value = self.evaluate(&args[0], scope)?;
                self.host.display(&value).map_err(|e| self.error(&e))?;
                Ok(Value::Null)
            }
            Some("INPUT") => {
                self.arity(name, args, 0)?;
                self.host.input().map_err(|e| self.error(&e))
            }
            Some("RANDOM") => {
                self.arity(name, args, 2)?;
                let lo = Self::integer(self.evaluate(&args[0], scope)?)?;
                let hi = Self::integer(self.evaluate(&args[1], scope)?)?;
                if lo > hi {
                    return Err(self.error("RANDOM lower bound exceeds upper bound"));
                }
                Ok(Value::Number(
                    self.host
                        .random_integer(lo, hi)
                        .map_err(|e| self.error(&e))? as f64,
                ))
            }
            Some("LENGTH") => {
                self.arity(name, args, 1)?;
                self.list_length(&args[0], scope)
                    .map(|length| Value::Number(length as f64))
            }
            Some(kind @ ("APPEND" | "INSERT" | "REMOVE")) => self.mutate_list(kind, args, scope),
            Some("CAN_MOVE") => {
                self.arity(name, args, 1)?;
                let direction = Self::direction(self.evaluate(&args[0], scope)?)?;
                let robot = match self.host.robot() {
                    Some(robot) => robot,
                    None => {
                        return Err(Self::runtime_error(
                            "no robot grid was provided by the host",
                        ));
                    }
                };
                let can_move = robot.can_move(direction);
                Ok(Value::Boolean(can_move))
            }
            Some(kind @ ("MOVE_FORWARD" | "ROTATE_LEFT" | "ROTATE_RIGHT")) => {
                self.arity(name, args, 0)?;
                let robot = match self.host.robot() {
                    Some(robot) => robot,
                    None => {
                        return Err(Self::runtime_error(
                            "no robot grid was provided by the host",
                        ));
                    }
                };
                match kind {
                    "MOVE_FORWARD" => {
                        if !robot.move_forward() {
                            self.terminated_by_robot = true;
                        }
                    }
                    "ROTATE_LEFT" => robot.rotate_left(),
                    _ => robot.rotate_right(),
                }
                Ok(Value::Null)
            }
            None => {
                let key = self
                    .normalized_names
                    .get(name)
                    .map(String::as_str)
                    .unwrap_or(name);
                let Some(procedure) = self.procedures.get(key).cloned() else {
                    return Err(self.error(&format!("unknown procedure `{name}`")));
                };
                self.arity(name, args, procedure.parameters.len())?;
                let mut local = HashMap::new();
                for (param, arg) in procedure.parameters.iter().zip(args) {
                    let key = self
                        .normalized_names
                        .get(param)
                        .map(String::as_str)
                        .unwrap_or(param)
                        .to_owned();
                    local.insert(key, self.evaluate(arg, scope)?);
                }
                let mut procedure_scope = Scope { local: Some(local) };
                match self.execute_block(&procedure.body, &mut procedure_scope)? {
                    Flow::Return(value) => Ok(value),
                    Flow::Continue => Ok(Value::Null),
                    Flow::Terminate => Ok(Value::Null),
                }
            }
            Some(_) => unreachable!("builtin_name only returns known built-ins"),
        }
    }

    fn mutate_list(
        &mut self,
        kind: &str,
        args: &[Expr],
        scope: &mut Scope,
    ) -> Result<Value, RuntimeError> {
        let arity = if kind == "INSERT" { 3 } else { 2 };
        self.arity(kind, args, arity)?;
        let Expr::Variable(name) = &args[0] else {
            return Err(self.error("list operation requires a list variable as its first argument"));
        };
        let can_mutate_in_place = match kind {
            "APPEND" => is_side_effect_free(&args[1]),
            "INSERT" => is_side_effect_free(&args[1]) && is_side_effect_free(&args[2]),
            "REMOVE" => is_side_effect_free(&args[1]),
            _ => false,
        };
        if can_mutate_in_place {
            let len = match self.variable_ref(name, scope) {
                Some(Value::List(items)) => items.len(),
                Some(_) => return Err(self.error("list operation requires a list")),
                None => return Err(self.error(&format!("unknown variable `{name}`"))),
            };
            match kind {
                "APPEND" => {
                    let item = self.evaluate(&args[1], scope)?;
                    self.list_mut(name, scope)
                        .expect("a side-effect-free append target remains a list")
                        .push(item);
                }
                "INSERT" => {
                    let position = Self::list_index(self.evaluate(&args[1], scope)?)?;
                    let item = self.evaluate(&args[2], scope)?;
                    let slot = checked_index(position, len)?;
                    self.list_mut(name, scope)
                        .expect("a side-effect-free insertion target remains a list")
                        .insert(slot, item);
                }
                "REMOVE" => {
                    let position = Self::list_index(self.evaluate(&args[1], scope)?)?;
                    let slot = checked_index(position, len)?;
                    self.list_mut(name, scope)
                        .expect("a side-effect-free removal target remains a list")
                        .remove(slot);
                }
                _ => unreachable!(),
            }
            return Ok(Value::Null);
        }
        let mut value = self.variable(name, scope)?;
        let Value::List(items) = &mut value else {
            return Err(self.error("list operation requires a list"));
        };
        match kind {
            "APPEND" => {
                let item = self.evaluate(&args[1], scope)?;
                items.push(item);
            }
            "INSERT" => {
                let position = Self::list_index(self.evaluate(&args[1], scope)?)?;
                let item = self.evaluate(&args[2], scope)?;
                let slot = checked_index(position, items.len())?;
                items.insert(slot, item);
            }
            "REMOVE" => {
                let position = Self::list_index(self.evaluate(&args[1], scope)?)?;
                let slot = checked_index(position, items.len())?;
                items.remove(slot);
            }
            _ => unreachable!(),
        }
        self.assign(name, value, scope);
        Ok(Value::Null)
    }

    fn list_length(&mut self, expression: &Expr, scope: &mut Scope) -> Result<usize, RuntimeError> {
        if let Expr::Variable(name) = expression
            && !is_direction_name(name)
        {
            return match self.variable_ref(name, scope) {
                Some(Value::List(items)) => Ok(items.len()),
                Some(_) => Err(self.error("LENGTH requires a list")),
                None => Err(self.error(&format!("unknown variable `{name}`"))),
            };
        }
        match self.evaluate(expression, scope)? {
            Value::List(items) => Ok(items.len()),
            _ => Err(self.error("LENGTH requires a list")),
        }
    }

    fn binary(&self, left: Value, op: BinaryOp, right: Value) -> Result<Value, RuntimeError> {
        use BinaryOp::*;
        match op {
            Equal => Ok(Value::Boolean(left == right)),
            NotEqual => Ok(Value::Boolean(left != right)),
            Add => match (left, right) {
                (Value::Number(a), Value::Number(b)) => Ok(Value::Number(a + b)),
                (Value::String(mut a), Value::String(b)) => {
                    a.push_str(&b);
                    Ok(Value::String(a))
                }
                _ => Err(self.error("`+` requires two numbers or two strings")),
            },
            Subtract => Ok(Value::Number(Self::number(left)? - Self::number(right)?)),
            Multiply => Ok(Value::Number(Self::number(left)? * Self::number(right)?)),
            Divide => {
                let divisor = Self::number(right)?;
                if divisor == 0.0 {
                    Err(self.error("division by zero"))
                } else {
                    Ok(Value::Number(Self::number(left)? / divisor))
                }
            }
            Mod => {
                let a = Self::integer(left)?;
                let b = Self::integer(right)?;
                if a < 0 || b <= 0 {
                    Err(self.error("MOD requires a nonnegative dividend and a positive divisor"))
                } else {
                    Ok(Value::Number((a % b) as f64))
                }
            }
            Less | LessEqual | Greater | GreaterEqual => {
                let result = match (&left, &right) {
                    (Value::Number(a), Value::Number(b)) => match op {
                        Less => a < b,
                        LessEqual => a <= b,
                        Greater => a > b,
                        _ => a >= b,
                    },
                    (Value::String(a), Value::String(b)) => match op {
                        Less => a < b,
                        LessEqual => a <= b,
                        Greater => a > b,
                        _ => a >= b,
                    },
                    _ => {
                        return Err(self.error(
                            "ordered comparison requires values of the same comparable type",
                        ));
                    }
                };
                Ok(Value::Boolean(result))
            }
            And => Ok(Value::Boolean(
                Self::boolean(left)? && Self::boolean(right)?,
            )),
            Or => Ok(Value::Boolean(
                Self::boolean(left)? || Self::boolean(right)?,
            )),
        }
    }
}

fn builtin_name(name: &str) -> Option<&'static str> {
    [
        "DISPLAY",
        "INPUT",
        "RANDOM",
        "LENGTH",
        "APPEND",
        "INSERT",
        "REMOVE",
        "CAN_MOVE",
        "MOVE_FORWARD",
        "ROTATE_LEFT",
        "ROTATE_RIGHT",
    ]
    .into_iter()
    .find(|builtin| name.eq_ignore_ascii_case(builtin))
}

fn is_direction_name(name: &str) -> bool {
    ["left", "right", "forward", "backward"]
        .iter()
        .any(|direction| name.eq_ignore_ascii_case(direction))
}

fn is_side_effect_free(expression: &Expr) -> bool {
    match expression {
        Expr::Number(_) | Expr::String(_) | Expr::Boolean(_) | Expr::Variable(_) => true,
        Expr::List(items) => items.iter().all(is_side_effect_free),
        Expr::Index(list, index) => is_side_effect_free(list) && is_side_effect_free(index),
        Expr::Unary(_, value) => is_side_effect_free(value),
        Expr::Binary(left, _, right) => is_side_effect_free(left) && is_side_effect_free(right),
        Expr::Call(..) => false,
    }
}
