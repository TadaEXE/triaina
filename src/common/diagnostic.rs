use super::span::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Information,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticCode {
    Syntax,
    Wiring,
    DuplicateName,
    UnknownName,
    Width,
    Import,
    InvalidArity,
    InvalidPattern,
    InvalidOutput,
    DuplicatePattern,
    IncompleteTable,
    ResourceLimit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: DiagnosticCode,
    pub message: String,
    pub primary: Span,
    pub related: Vec<(Span, String)>,
}

impl Diagnostic {
    pub fn error(code: DiagnosticCode, primary: Span, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            code,
            message: message.into(),
            primary,
            related: Vec::new(),
        }
    }
}
