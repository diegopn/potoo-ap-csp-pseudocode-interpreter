use std::collections::HashMap;
use std::sync::Arc;

use super::{Direction, Execution, Host, RuntimeError, Value};
use crate::analysis::CheckedProgram;
use crate::ast::{Procedure, Stmt};

mod evaluation;
mod helpers;

use helpers::checked_index;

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
    procedures: Arc<HashMap<String, Arc<Procedure>>>,
    normalized_names: Arc<HashMap<String, String>>,
    steps: usize,
    call_depth: usize,
    step_limit: usize,
    terminated_by_robot: bool,
}

impl<H: Host> Interpreter<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            globals: HashMap::new(),
            procedures: Arc::new(HashMap::new()),
            normalized_names: Arc::new(HashMap::new()),
            steps: 0,
            call_depth: 0,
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
        self.procedures = Arc::clone(&program.0.procedures);
        self.normalized_names = Arc::clone(&program.0.normalized_names);
        self.steps = 0;
        self.call_depth = 0;
        self.terminated_by_robot = false;
        let mut scope = Scope::default();
        let flow = match self.execute_block(&program.0.statements, &mut scope) {
            Err(_) if self.terminated_by_robot => Flow::Terminate,
            result => result?,
        };
        if matches!(flow, Flow::Return(_)) {
            return Err(self.error("RETURN cannot be used outside a procedure"));
        }
        Ok(Execution {
            variables: std::mem::take(&mut self.globals),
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
        if self.host.observes_lines() {
            if let Some(location) = location {
                let mut variables = HashMap::new();
                if self.host.captures_variables() {
                    variables.clone_from(&self.globals);
                    if let Some(local) = &scope.local {
                        variables.extend(local.clone());
                    }
                }
                self.host
                    .on_line(location.line, location.column, &variables)
                    .map_err(|message| self.error(&message))?;
            }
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
                    let len = match self.variable_ref(name, scope) {
                        Some(Value::List(items)) => items.len(),
                        Some(_) => return Err(self.error("indexed assignment requires a list")),
                        None => return Err(self.error(&format!("unknown variable `{name}`"))),
                    };
                    let slot = checked_index(index, len)?;
                    self.list_mut(name, scope)
                        .expect("an indexed assignment target remains a list")[slot] = value;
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
                if Self::boolean(&self.evaluate(condition, scope)?)? {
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
            Stmt::RepeatUntil { condition, body } => {
                while !Self::boolean(&self.evaluate(condition, scope)?)? {
                    self.tick()?;
                    match self.execute_block(body, scope)? {
                        Flow::Continue => {}
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Continue)
            }
            Stmt::ForEach { item, list, body } => {
                let Value::List(values) = self.evaluate(list, scope)? else {
                    return Err(self.error("FOR EACH requires a list"));
                };
                for value in values {
                    self.poll_stop()?;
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
}
