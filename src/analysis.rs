use crate::ast::{Expr, Program, Stmt};
use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Debug)]
pub struct CheckedProgram(pub(crate) Program);

pub fn check(program: Program) -> Result<CheckedProgram, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    for procedure in program.procedures.values() {
        let mut names = std::collections::HashSet::new();
        for name in &procedure.parameters {
            if !names.insert(name.to_ascii_lowercase()) {
                diagnostics.push(Diagnostic {
                    span: Span::default(),
                    message: format!(
                        "duplicate parameter `{name}` in procedure `{}`",
                        procedure.name
                    ),
                });
            }
        }
        check_statements(&procedure.body, &program, true, &mut diagnostics);
    }
    check_statements(&program.statements, &program, false, &mut diagnostics);
    if diagnostics.is_empty() {
        Ok(CheckedProgram(program))
    } else {
        Err(diagnostics)
    }
}

fn check_statements(
    statements: &[Stmt],
    program: &Program,
    in_procedure: bool,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for statement in statements {
        let statement = match statement {
            Stmt::Located(_, statement) => statement.as_ref(),
            statement => statement,
        };
        match statement {
            Stmt::Located(_, _) => {
                unreachable!("located statements are unwrapped before checking")
            }
            Stmt::Assign { index, value, .. } => {
                if let Some(index) = index {
                    check_expression(index, program, diagnostics);
                }
                check_expression(value, program, diagnostics);
            }
            Stmt::Expression(expression) => check_expression(expression, program, diagnostics),
            Stmt::If {
                condition,
                then_body,
                else_body,
            } => {
                check_expression(condition, program, diagnostics);
                check_statements(then_body, program, in_procedure, diagnostics);
                check_statements(else_body, program, in_procedure, diagnostics);
            }
            Stmt::RepeatTimes { count, body } => {
                check_expression(count, program, diagnostics);
                check_statements(body, program, in_procedure, diagnostics);
            }
            Stmt::RepeatUntil { condition, body } => {
                check_expression(condition, program, diagnostics);
                check_statements(body, program, in_procedure, diagnostics);
            }
            Stmt::ForEach { list, body, .. } => {
                check_expression(list, program, diagnostics);
                check_statements(body, program, in_procedure, diagnostics);
            }
            Stmt::Return(expression) => {
                if !in_procedure {
                    diagnostics.push(Diagnostic {
                        span: Span::default(),
                        message: "RETURN is only valid inside a procedure".into(),
                    });
                }
                check_expression(expression, program, diagnostics);
            }
        }
    }
}

fn check_expression(expression: &Expr, program: &Program, diagnostics: &mut Vec<Diagnostic>) {
    match expression {
        Expr::List(items) => {
            for item in items {
                check_expression(item, program, diagnostics);
            }
        }
        Expr::Index(list, index) => {
            check_expression(list, program, diagnostics);
            check_expression(index, program, diagnostics);
        }
        Expr::Unary(_, value) => check_expression(value, program, diagnostics),
        Expr::Binary(left, _, right) => {
            check_expression(left, program, diagnostics);
            check_expression(right, program, diagnostics);
        }
        Expr::Call(name, args) => {
            for arg in args {
                check_expression(arg, program, diagnostics);
            }
            let expected = match name.to_ascii_uppercase().as_str() {
                "DISPLAY" | "LENGTH" | "CAN_MOVE" => Some(1),
                "INPUT" | "MOVE_FORWARD" | "ROTATE_LEFT" | "ROTATE_RIGHT" => Some(0),
                "RANDOM" | "APPEND" | "REMOVE" => Some(2),
                "INSERT" => Some(3),
                _ => program
                    .procedures
                    .get(&name.to_ascii_lowercase())
                    .map(|p| p.parameters.len()),
            };
            match expected {
                Some(arity) if arity == args.len() => {}
                Some(arity) => diagnostics.push(Diagnostic {
                    span: Span::default(),
                    message: format!(
                        "`{name}` expects {arity} argument(s), received {}",
                        args.len()
                    ),
                }),
                None => diagnostics.push(Diagnostic {
                    span: Span::default(),
                    message: format!("unknown procedure `{name}`"),
                }),
            }
        }
        Expr::Number(_) | Expr::String(_) | Expr::Boolean(_) | Expr::Variable(_) => {}
    }
}
