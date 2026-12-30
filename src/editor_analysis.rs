/// A construct identified by the native parser for source presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorConstruct {
    Program,
    Function,
    Procedure,
    VariableDeclaration,
    Assignment,
    Call,
    MethodCall,
    Import,
    Input,
    Output,
    Decision,
    Loop,
    Return,
    Unrecognized,
    Other,
}

/// An inclusive array dimension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorDimension {
    pub lower_bound: Option<i64>,
    pub upper_bound: Option<i64>,
}

/// A declaration or parameter in the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorSymbol {
    pub name: String,
    pub type_name: String,
    pub is_constant: bool,
    pub by_reference: bool,
    pub dimensions: Vec<EditorDimension>,
    pub initializer: Option<String>,
}

impl EditorSymbol {
    fn new(name: String, type_name: String) -> Self {
        Self {
            name,
            type_name,
            is_constant: false,
            by_reference: false,
            dimensions: Vec::new(),
            initializer: None,
        }
    }
}

/// A call and its arguments in their original spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorCall {
    pub receiver: Option<String>,
    pub member: String,
    pub arguments: Vec<String>,
    pub library: Option<String>,
}

impl EditorCall {
    fn from_parts((member, arguments): (String, Vec<String>)) -> Self {
        Self {
            receiver: None,
            member,
            arguments,
            library: None,
        }
    }
}

/// Native syntax facts for a physical source line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorLine {
    pub line: usize,
    pub column: usize,
    pub construct: EditorConstruct,
    pub name: Option<String>,
    pub return_type: Option<String>,
    pub parameters: Vec<EditorSymbol>,
    pub variables: Vec<EditorSymbol>,
    pub call: Option<EditorCall>,
}

/// Inspect a line using the execution parser. Incomplete blocks are recovered.
/// Cancellation or an unrecognized line returns `None`.
pub fn editor_analysis(
    source: &str,
    line: usize,
    cancelled: &dyn Fn() -> bool,
) -> Option<EditorLine> {
    let inspection = crate::inspect_source(source, cancelled)?;
    let info = inspection
        .lines
        .into_iter()
        .find(|item| item.line == line)?;
    let construct = match info.construct {
        crate::SourceConstruct::Procedure => EditorConstruct::Procedure,
        crate::SourceConstruct::Assignment => EditorConstruct::Assignment,
        crate::SourceConstruct::Call => EditorConstruct::Call,
        crate::SourceConstruct::Input => EditorConstruct::Input,
        crate::SourceConstruct::Output => EditorConstruct::Output,
        crate::SourceConstruct::Decision => EditorConstruct::Decision,
        crate::SourceConstruct::Loop => EditorConstruct::Loop,
        crate::SourceConstruct::Return => EditorConstruct::Return,
    };
    let call = matches!(construct, EditorConstruct::Call | EditorConstruct::Input)
        .then(|| crate::call_at(source, line, info.column))
        .flatten()
        .map(EditorCall::from_parts);
    let result = EditorLine {
        line: info.line,
        column: info.column,
        construct,
        name: info.name,
        return_type: None,
        parameters: info
            .parameters
            .into_iter()
            .map(|name| EditorSymbol::new(name, "?".into()))
            .collect(),
        variables: Vec::new(),
        call,
    };
    (!cancelled()).then_some(result)
}
