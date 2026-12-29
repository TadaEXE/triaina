use super::grammar;
use crate::{
    common::{
        diagnostic::{Diagnostic, DiagnosticCode},
        span::{Span, Spanned, TextRange},
    },
    compiler::ast::{Definition, Gate, Located},
    workspace::Document,
};
use lalrpop_util::ParseError;

/// Parse a single declaration against an immutable source revision.
pub fn parse_gate(doc: &Document) -> Result<Spanned<Gate>, Diagnostic> {
    let declaration = grammar::DeclarationParser::new()
        .parse(doc.text())
        .map_err(|e| diagnostic(doc, e))?;
    Ok(Spanned {
        span: doc.span(declaration.range),
        value: declaration.value,
    })
}

pub fn parse_file(doc: &Document) -> Result<Vec<Located<Definition>>, Diagnostic> {
    grammar::FileParser::new()
        .parse(doc.text())
        .map_err(|e| diagnostic(doc, e))
}

type SyntaxError<'a> =
    ParseError<usize, lalrpop_util::lexer::Token<'a>, (usize, usize, &'static str)>;
fn diagnostic(doc: &Document, err: SyntaxError<'_>) -> Diagnostic {
    let source = doc.id();
    let span = |start: usize, end: usize| Span {
        source,
        range: TextRange {
            start: start as u32,
            end: end as u32,
        },
    };
    let message = err.clone().map_error(|_| "Invalid gate arity").to_string();
    let range = match err {
        ParseError::InvalidToken { location } => {
            let len = doc.text()[location..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
            span(location, location + len)
        }
        ParseError::UnrecognizedEof { location, .. } => span(location, location),
        ParseError::UnrecognizedToken {
            token: (start, _, end),
            ..
        }
        | ParseError::ExtraToken {
            token: (start, _, end),
        } => span(start, end),
        ParseError::User {
            error: (start, end, reason),
        } => {
            return Diagnostic::error(
                if reason.starts_with("Integer") {
                    DiagnosticCode::InvalidArity
                } else {
                    DiagnosticCode::Syntax
                },
                span(start, end),
                reason,
            );
        }
    };
    Diagnostic::error(DiagnosticCode::Syntax, range, message)
}
