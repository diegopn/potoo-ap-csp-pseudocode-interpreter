//! Interpreter for the College Board's 2026 AP CSP exam-reference pseudocode.

/// Canonical assignment operator.
pub const ASSIGNMENT_OPERATOR: &str = "←";

mod analysis;
mod ast;
mod call;
mod constant_conditions;
mod diagnostic;
mod editor;
mod editor_analysis;
mod editor_expression;
mod editor_tokens;
mod inspection;
mod language_info;
mod runtime;
mod syntax;

pub use analysis::{CheckedProgram, check};
pub use ast::Program;
pub use call::call_at;
pub use constant_conditions::{ConstantCondition, constant_conditions};
pub use diagnostic::{Diagnostic, Span};
pub use editor::{SourceRegion, SourceRegionKind, editor_regions};
pub use editor_analysis::{
    EditorCall, EditorConstruct, EditorDimension, EditorLine, EditorSymbol, editor_analysis,
};
pub use editor_expression::{EditorExpression, editor_expression};
pub use editor_tokens::{EditorToken, EditorTokenKind, editor_tokens};
pub use inspection::{SourceConstruct, SourceInspection, SourceLineInfo, inspect_source};
pub use language_info::{BUILTINS, LANGUAGE_KEYWORDS};
pub use runtime::{Direction, Execution, Host, Interpreter, RobotGrid, RuntimeError, Value};
#[cfg(test)]
pub(crate) use syntax::Lexer;
pub use syntax::parse;

#[cfg(test)]
mod tests {
    use super::{Execution, Host, Interpreter, Lexer, Value, check, parse};

    struct TestHost;

    impl Host for TestHost {
        fn input(&mut self) -> Result<Value, String> {
            Err("unexpected input".into())
        }

        fn display(&mut self, _value: &Value) -> Result<(), String> {
            Ok(())
        }

        fn random_integer(&mut self, lower: i64, _upper: i64) -> Result<i64, String> {
            Ok(lower)
        }
    }

    fn run(source: &str) -> Execution {
        let program = check(parse(source).expect("source should parse"))
            .expect("source should pass semantic checks");
        Interpreter::new(TestHost)
            .run(&program)
            .expect("program should run")
    }

    #[test]
    fn if_block_can_open_on_next_line() {
        let execution = run("IF (TRUE)\n{\n  result ← 7\n}");
        assert_eq!(execution.variables.get("result"), Some(&Value::Number(7.0)));
    }

    #[test]
    fn if_block_accepts_inline_open_brace() {
        let execution = run("IF (TRUE) { result ← 7 }");
        assert_eq!(execution.variables.get("result"), Some(&Value::Number(7.0)));
    }

    #[test]
    fn for_each_block_can_open_on_next_line() {
        let execution = run("total ← 0\nFOR EACH item IN [1, 2]\n{\n  total ← total + item\n}");
        assert_eq!(execution.variables.get("total"), Some(&Value::Number(3.0)));
    }

    #[test]
    fn for_each_block_accepts_inline_open_brace() {
        let execution = run("total ← 0\nFOR EACH item IN [1, 2] { total ← total + item }");
        assert_eq!(execution.variables.get("total"), Some(&Value::Number(3.0)));
    }

    #[test]
    fn repeat_until_block_can_open_on_next_line() {
        let execution = run("count ← 0\nREPEAT UNTIL (count = 2)\n{\n  count ← count + 1\n}");
        assert_eq!(execution.variables.get("count"), Some(&Value::Number(2.0)));
    }

    #[test]
    fn repeat_until_block_accepts_inline_open_brace() {
        let execution = run("count ← 0\nREPEAT UNTIL (count = 2) { count ← count + 1 }");
        assert_eq!(execution.variables.get("count"), Some(&Value::Number(2.0)));
    }

    #[test]
    fn unicode_byte_cursor_preserves_character_offsets() {
        let error = Lexer::new("x ← 1 @")
            .lex()
            .expect_err("the unsupported character should be rejected");

        assert_eq!((error.span.offset, error.span.column), (6, 7));
    }
}
