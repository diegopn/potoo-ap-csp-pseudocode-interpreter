use std::collections::HashMap;
use std::sync::Arc;

use crate::diagnostic::Span;

#[derive(Clone, Debug)]
pub struct Program {
    pub(crate) procedures: Arc<HashMap<String, Arc<Procedure>>>,
    pub(crate) normalized_names: Arc<HashMap<String, String>>,
    pub(crate) statements: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub(crate) struct Procedure {
    pub(crate) span: Span,
    pub(crate) name: String,
    pub(crate) parameters: Vec<String>,
    pub(crate) body: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub(crate) enum Stmt {
    Located(Span, Box<Stmt>),
    Assign {
        name: String,
        index: Option<Expr>,
        value: Expr,
    },
    Expression(Expr),
    If {
        condition: Expr,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
    },
    RepeatTimes {
        count: Expr,
        body: Vec<Stmt>,
    },
    RepeatUntil {
        condition: Expr,
        body: Vec<Stmt>,
    },
    ForEach {
        item: String,
        list: Expr,
        body: Vec<Stmt>,
    },
    Return(Expr),
}

#[derive(Clone, Debug)]
pub(crate) enum Expr {
    Number(f64),
    String(String),
    Boolean(bool),
    Variable(String),
    List(Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    Unary(UnaryOp, Box<Expr>),
    Binary(Box<Expr>, BinaryOp, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum UnaryOp {
    Negate,
    Not,
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Mod,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
}

impl Program {
    /// Names declared by assignments, loops and procedures, including local parameters.
    pub fn declared_identifiers(&self) -> Vec<String> {
        use std::collections::BTreeSet;

        fn collect<'a>(statements: &'a [Stmt], names: &mut BTreeSet<&'a str>) {
            for statement in statements {
                match statement {
                    Stmt::Located(_, statement) => collect(std::slice::from_ref(statement), names),
                    Stmt::Assign { name, .. } => {
                        names.insert(name.as_str());
                    }
                    Stmt::If {
                        then_body,
                        else_body,
                        ..
                    } => {
                        collect(then_body, names);
                        collect(else_body, names);
                    }
                    Stmt::RepeatTimes { body, .. } | Stmt::RepeatUntil { body, .. } => {
                        collect(body, names);
                    }
                    Stmt::ForEach { item, body, .. } => {
                        names.insert(item.as_str());
                        collect(body, names);
                    }
                    Stmt::Expression(_) | Stmt::Return(_) => {}
                }
            }
        }

        let mut names = BTreeSet::new();
        collect(&self.statements, &mut names);
        for procedure in self.procedures.values() {
            names.insert(procedure.name.as_str());
            names.extend(procedure.parameters.iter().map(String::as_str));
            collect(&procedure.body, &mut names);
        }
        names.into_iter().map(str::to_owned).collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn declared_identifiers_include_nested_targets_and_parameters() {
        let source = "PROCEDURE soma(valor) { RETURN valor }\nlista ← [1]\nFOR EACH item IN lista { total ← item }";
        let program = crate::parse(source).unwrap();
        assert_eq!(
            program.declared_identifiers(),
            ["item", "lista", "soma", "total", "valor"]
        );
    }
}
