use crate::ast::{Expr, Stmt};
use crate::diagnostic::Span;

/// Syntax facts for an instruction in an AP CSP program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceConstruct {
    Procedure,
    Assignment,
    Call,
    Input,
    Output,
    Decision,
    Loop,
    Return,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceLineInfo {
    pub line: usize,
    pub column: usize,
    pub construct: SourceConstruct,
    pub name: Option<String>,
    pub parameters: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceInspection {
    pub lines: Vec<SourceLineInfo>,
    pub identifiers: Vec<String>,
}

fn collect(statements: &[Stmt], lines: &mut Vec<SourceLineInfo>) {
    for statement in statements {
        let Stmt::Located(span, statement) = statement else {
            continue;
        };
        let (construct, name) = match statement.as_ref() {
            Stmt::Assign { name, .. } => (SourceConstruct::Assignment, Some(name.clone())),
            Stmt::Expression(Expr::Call(name, _)) if name.eq_ignore_ascii_case("DISPLAY") => {
                (SourceConstruct::Output, Some("display".into()))
            }
            Stmt::Expression(Expr::Call(name, _)) if name.eq_ignore_ascii_case("INPUT") => {
                (SourceConstruct::Input, Some("input".into()))
            }
            Stmt::Expression(Expr::Call(name, _)) => (SourceConstruct::Call, Some(name.clone())),
            Stmt::If { .. } => (SourceConstruct::Decision, Some("if".into())),
            Stmt::RepeatTimes { .. } | Stmt::RepeatUntil { .. } => {
                (SourceConstruct::Loop, Some("repeat".into()))
            }
            Stmt::ForEach { .. } => (SourceConstruct::Loop, Some("for".into())),
            Stmt::Return(_) => (SourceConstruct::Return, Some("return".into())),
            _ => continue,
        };
        lines.push(line_info(*span, construct, name, Vec::new()));
        match statement.as_ref() {
            Stmt::If {
                then_body,
                else_body,
                ..
            } => {
                collect(then_body, lines);
                collect(else_body, lines);
            }
            Stmt::RepeatTimes { body, .. }
            | Stmt::RepeatUntil { body, .. }
            | Stmt::ForEach { body, .. } => collect(body, lines),
            _ => {}
        }
    }
}

fn line_info(
    span: Span,
    construct: SourceConstruct,
    name: Option<String>,
    parameters: Vec<String>,
) -> SourceLineInfo {
    SourceLineInfo {
        line: span.line,
        column: span.column,
        construct,
        name,
        parameters,
    }
}

/// Inspect syntax without executing it. Incomplete statements are skipped and
/// open blocks may end at EOF. Strict validation still uses `parse` and `check`.
pub fn inspect_source(source: &str, cancelled: &dyn Fn() -> bool) -> Option<SourceInspection> {
    if cancelled() {
        return None;
    }
    let program = crate::syntax::parse_for_inspection(source, cancelled)?;
    let mut lines = Vec::new();
    collect(&program.statements, &mut lines);
    for procedure in program.procedures.values() {
        if cancelled() {
            return None;
        }
        lines.push(line_info(
            procedure.span,
            SourceConstruct::Procedure,
            Some(procedure.name.clone()),
            procedure.parameters.clone(),
        ));
        collect(&procedure.body, &mut lines);
    }
    lines.sort_by_key(|line| (line.line, line.column));
    let identifiers = program.declared_identifiers();
    (!cancelled()).then_some(SourceInspection { lines, identifiers })
}
