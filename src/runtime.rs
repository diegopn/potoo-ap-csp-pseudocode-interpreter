use std::collections::HashMap;
use std::fmt;

use crate::analysis::CheckedProgram;
use crate::ast::{BinaryOp, Expr, Procedure, Stmt, UnaryOp};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Boolean(bool),
    String(String),
    List(Vec<Value>),
    Null,
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(n)
                if n.fract() == 0.0
                    && *n >= i64::MIN as f64
                    && *n < 9_223_372_036_854_775_808.0 =>
            {
                write!(f, "{}", *n as i64)
            }
            Self::Number(n) => write!(f, "{n}"),
            Self::Boolean(b) => write!(f, "{}", if *b { "true" } else { "false" }),
            Self::String(s) => write!(f, "{s}"),
            Self::List(items) => {
                write!(f, "[")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{item}")?;
                }
                write!(f, "]")
            }
            Self::Null => write!(f, "null"),
        }
    }
}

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

    /// Called before each source statement with its one-based location and visible variables.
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeError {
    pub message: String,
}
impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for RuntimeError {}

#[derive(Clone, Debug)]
enum Flow {
    Continue,
    Return(Value),
    Terminate,
}

#[derive(Default)]
struct Scope {
    local: Option<HashMap<String, Value>>,
}

pub struct Interpreter<H: Host> {
    host: H,
    globals: HashMap<String, Value>,
    procedures: HashMap<String, Procedure>,
    steps: usize,
    step_limit: usize,
    terminated_by_robot: bool,
}

impl<H: Host> Interpreter<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            globals: HashMap::new(),
            procedures: HashMap::new(),
            steps: 0,
            step_limit: 1_000_000,
            terminated_by_robot: false,
        }
    }
    pub fn with_step_limit(mut self, limit: usize) -> Self {
        self.step_limit = limit.max(1);
        self
    }
    pub fn host(&self) -> &H {
        &self.host
    }
    pub fn host_mut(&mut self) -> &mut H {
        &mut self.host
    }

    pub fn run(&mut self, program: &CheckedProgram) -> Result<Execution, RuntimeError> {
        self.globals.clear();
        self.procedures = program.0.procedures.clone();
        self.steps = 0;
        self.terminated_by_robot = false;
        let mut scope = Scope::default();
        let flow = self.execute_block(&program.0.statements, &mut scope)?;
        if matches!(flow, Flow::Return(_)) {
            return Err(self.error("RETURN cannot be used outside a procedure"));
        }
        Ok(Execution {
            variables: self.globals.clone(),
            steps: self.steps,
            terminated_by_robot: self.terminated_by_robot || matches!(flow, Flow::Terminate),
        })
    }

    fn execute_block(
        &mut self,
        statements: &[Stmt],
        scope: &mut Scope,
    ) -> Result<Flow, RuntimeError> {
        for statement in statements {
            self.tick()?;
            match self.execute(statement, scope)? {
                Flow::Continue => {}
                flow => return Ok(flow),
            }
            if self.terminated_by_robot {
                return Ok(Flow::Terminate);
            }
        }
        Ok(Flow::Continue)
    }

    fn execute(&mut self, statement: &Stmt, scope: &mut Scope) -> Result<Flow, RuntimeError> {
        let (statement, location) = match statement {
            Stmt::Located(span, statement) => (statement.as_ref(), Some(*span)),
            statement => (statement, None),
        };
        if let Some(location) = location {
            let mut variables = self.globals.clone();
            if let Some(local) = &scope.local {
                variables.extend(local.clone());
            }
            self.host
                .on_line(location.line, location.column, &variables)
                .map_err(|message| self.error(&message))?;
        }
        match statement {
            Stmt::Located(_, _) => {
                unreachable!("located statements are unwrapped before execution")
            }
            Stmt::Assign {
                name, index, value, ..
            } => {
                let value = self.evaluate(value, scope)?;
                if let Some(index) = index {
                    let index = Self::list_index(self.evaluate(index, scope)?)?;
                    let mut target = self.variable(name, scope)?;
                    let Value::List(items) = &mut target else {
                        return Err(self.error("indexed assignment requires a list"));
                    };
                    let slot = checked_index(index, items.len())?;
                    items[slot] = value;
                    self.assign(name, target, scope);
                } else {
                    self.assign(name, value, scope);
                }
                Ok(Flow::Continue)
            }
            Stmt::Expression(expr) => {
                let _ = self.evaluate(expr, scope)?;
                Ok(Flow::Continue)
            }
            Stmt::If {
                condition,
                then_body,
                else_body,
            } => {
                if Self::boolean(self.evaluate(condition, scope)?)? {
                    self.execute_block(then_body, scope)
                } else {
                    self.execute_block(else_body, scope)
                }
            }
            Stmt::RepeatTimes { count, body } => {
                let count = Self::number(self.evaluate(count, scope)?)?;
                if count < 0.0 || count.fract() != 0.0 {
                    return Err(self.error("REPEAT TIMES requires a nonnegative integer"));
                }
                for _ in 0..(count as usize) {
                    self.tick()?;
                    match self.execute_block(body, scope)? {
                        Flow::Continue => {}
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Continue)
            }
            Stmt::RepeatUntil { condition, body } => loop {
                self.tick()?;
                match self.execute_block(body, scope)? {
                    Flow::Continue => {}
                    flow => return Ok(flow),
                }
                if Self::boolean(self.evaluate(condition, scope)?)? {
                    return Ok(Flow::Continue);
                }
            },
            Stmt::ForEach { item, list, body } => {
                let Value::List(values) = self.evaluate(list, scope)? else {
                    return Err(self.error("FOR EACH requires a list"));
                };
                for value in values {
                    self.assign(item, value, scope);
                    match self.execute_block(body, scope)? {
                        Flow::Continue => {}
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Continue)
            }
            Stmt::Return(expr) => Ok(Flow::Return(self.evaluate(expr, scope)?)),
        }
    }

    fn evaluate(&mut self, expr: &Expr, scope: &mut Scope) -> Result<Value, RuntimeError> {
        match expr {
            Expr::Number(n) => Ok(Value::Number(*n)),
            Expr::String(s) => Ok(Value::String(s.clone())),
            Expr::Boolean(b) => Ok(Value::Boolean(*b)),
            Expr::Variable(name) => match name.to_ascii_lowercase().as_str() {
                "left" | "right" | "forward" | "backward" => {
                    Ok(Value::String(name.to_ascii_lowercase()))
                }
                _ => self.variable(name, scope),
            },
            Expr::List(values) => values
                .iter()
                .map(|e| self.evaluate(e, scope))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::List),
            Expr::Index(value, index) => {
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
        let key = name.to_ascii_uppercase();
        match key.as_str() {
            "DISPLAY" => {
                self.arity(name, args, 1)?;
                let value = self.evaluate(&args[0], scope)?;
                self.host.display(&value).map_err(|e| self.error(&e))?;
                Ok(Value::Null)
            }
            "INPUT" => {
                self.arity(name, args, 0)?;
                self.host.input().map_err(|e| self.error(&e))
            }
            "RANDOM" => {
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
            "LENGTH" => {
                self.arity(name, args, 1)?;
                match self.evaluate(&args[0], scope)? {
                    Value::List(items) => Ok(Value::Number(items.len() as f64)),
                    _ => Err(self.error("LENGTH requires a list")),
                }
            }
            "APPEND" | "INSERT" | "REMOVE" => self.mutate_list(&key, args, scope),
            "CAN_MOVE" => {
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
            "MOVE_FORWARD" | "ROTATE_LEFT" | "ROTATE_RIGHT" => {
                self.arity(name, args, 0)?;
                let robot = match self.host.robot() {
                    Some(robot) => robot,
                    None => {
                        return Err(Self::runtime_error(
                            "no robot grid was provided by the host",
                        ));
                    }
                };
                match key.as_str() {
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
            _ => {
                let Some(procedure) = self.procedures.get(&name.to_ascii_lowercase()).cloned()
                else {
                    return Err(self.error(&format!("unknown procedure `{name}`")));
                };
                self.arity(name, args, procedure.parameters.len())?;
                let mut local = HashMap::new();
                for (param, arg) in procedure.parameters.iter().zip(args) {
                    local.insert(param.to_ascii_lowercase(), self.evaluate(arg, scope)?);
                }
                let mut procedure_scope = Scope { local: Some(local) };
                match self.execute_block(&procedure.body, &mut procedure_scope)? {
                    Flow::Return(value) => Ok(value),
                    Flow::Continue => Ok(Value::Null),
                    Flow::Terminate => Ok(Value::Null),
                }
            }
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

    fn variable(&self, name: &str, scope: &Scope) -> Result<Value, RuntimeError> {
        let key = name.to_ascii_lowercase();
        if let Some(value) = scope.local.as_ref().and_then(|values| values.get(&key)) {
            return Ok(value.clone());
        }
        self.globals
            .get(&key)
            .cloned()
            .ok_or_else(|| self.error(&format!("unknown variable `{name}`")))
    }
    fn assign(&mut self, name: &str, value: Value, scope: &mut Scope) {
        let key = name.to_ascii_lowercase();
        if let Some(local) = scope.local.as_mut() {
            if local.contains_key(&key) || !self.globals.contains_key(&key) {
                local.insert(key, value);
            } else {
                self.globals.insert(key, value);
            }
        } else {
            self.globals.insert(key, value);
        }
    }
    fn list_index(value: Value) -> Result<usize, RuntimeError> {
        let n = Self::integer(value)?;
        if n < 1 {
            Err(Self::runtime_error("list indices start at 1"))
        } else {
            Ok(n as usize)
        }
    }
    fn number(value: Value) -> Result<f64, RuntimeError> {
        if let Value::Number(n) = value {
            Ok(n)
        } else {
            Err(Self::runtime_error("expected a number"))
        }
    }
    fn integer(value: Value) -> Result<i64, RuntimeError> {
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
    fn boolean(value: Value) -> Result<bool, RuntimeError> {
        if let Value::Boolean(b) = value {
            Ok(b)
        } else {
            Err(Self::runtime_error("expected a Boolean"))
        }
    }
    fn direction(value: Value) -> Result<Direction, RuntimeError> {
        let Value::String(s) = value else {
            return Err(Self::runtime_error(
                "CAN_MOVE direction must be left, right, forward, or backward",
            ));
        };
        match s.to_ascii_lowercase().as_str() {
            "left" => Ok(Direction::Left),
            "right" => Ok(Direction::Right),
            "forward" => Ok(Direction::Forward),
            "backward" => Ok(Direction::Backward),
            _ => Err(Self::runtime_error(
                "CAN_MOVE direction must be left, right, forward, or backward",
            )),
        }
    }
    fn runtime_error(message: &str) -> RuntimeError {
        RuntimeError {
            message: message.to_owned(),
        }
    }
    fn arity(&self, name: &str, args: &[Expr], expected: usize) -> Result<(), RuntimeError> {
        if args.len() == expected {
            Ok(())
        } else {
            Err(self.error(&format!(
                "`{name}` expects {expected} argument(s), received {}",
                args.len()
            )))
        }
    }
    fn tick(&mut self) -> Result<(), RuntimeError> {
        self.steps += 1;
        if self.steps > self.step_limit {
            Err(self.error("execution step limit exceeded"))
        } else {
            Ok(())
        }
    }
    fn error(&self, message: &str) -> RuntimeError {
        RuntimeError {
            message: message.to_owned(),
        }
    }
}

fn checked_index(index: usize, len: usize) -> Result<usize, RuntimeError> {
    if index == 0 || index > len {
        Err(RuntimeError {
            message: format!("list index {index} is outside 1..={len}; program terminated"),
        })
    } else {
        Ok(index - 1)
    }
}
