//! Check source rows in order and lower them to an executable truth table.
use super::ast::{Gate, GatePattern};
use crate::common::{
    diagnostic::{Diagnostic, DiagnosticCode as Code},
    gate::{GateOutput, GateRowPattern, TableBuilder, TruthTable, TruthTableError},
    span::{Span, Spanned, TextRange},
    trit::{LogicalTrit, StatefulTrit},
};

#[derive(Debug, Clone, Copy)]
pub struct CompileLimits {
    pub max_truth_table_entries: u32,
}

impl Default for CompileLimits {
    fn default() -> Self {
        Self {
            max_truth_table_entries: 1_000_000,
        }
    }
}

#[derive(Debug)]
pub struct CompiledGate {
    pub identifier: Spanned<String>,
    pub declaration: Span,
    pub table: TruthTable,
}

pub fn compile_gate(
    gate: &Spanned<Gate>,
    limits: CompileLimits,
) -> Result<CompiledGate, Diagnostic> {
    let span = |r: &std::ops::Range<usize>| Span {
        source: gate.span.source,
        range: TextRange {
            start: r.start as u32,
            end: r.end as u32,
        },
    };
    let ast = &gate.value;
    let arity = super::semantic::constant(&ast.arity.value, span(&ast.arity.range))?;
    let mut table = TableBuilder::new(arity, limits.max_truth_table_entries).map_err(|err| {
        let primary = span(&ast.arity.range);
        match err {
            TruthTableError::InvalidArity => {
                Diagnostic::error(Code::InvalidArity, primary, "Gate arity must be positive")
            }
            _ => Diagnostic::error(
                Code::ResourceLimit,
                primary,
                "Gate truth table exceeds the available entry budget",
            ),
        }
    })?;
    for row in &ast.rows {
        if row.value.pattern.len() != arity as usize {
            let mut diagnostic = Diagnostic::error(
                Code::InvalidArity,
                span(&row.range),
                format!("Expected {arity} inputs, found {}", row.value.pattern.len()),
            );
            diagnostic
                .related
                .push((span(&ast.arity.range), "Declared arity".into()));
            return Err(diagnostic);
        }
        let mut pattern = Vec::new();
        for input in &row.value.pattern {
            pattern.push(match input.value {
                GatePattern::Wildcard => GateRowPattern::Wildcard,
                GatePattern::Trit(t) => {
                    GateRowPattern::Trit(LogicalTrit::try_from(t).map_err(|_| {
                        Diagnostic::error(
                            Code::InvalidPattern,
                            span(&input.range),
                            "Expected -, 0, + or _",
                        )
                    })?)
                }
            });
        }
        let output = &row.value.output;
        let result = match output.value {
            StatefulTrit::HighZ => GateOutput::Release,
            t => GateOutput::Drive(LogicalTrit::try_from(t).map_err(|_| {
                Diagnostic::error(
                    Code::InvalidOutput,
                    span(&output.range),
                    "Expected -, 0, + or z",
                )
            })?),
        };
        table.add_row(&pattern, result).map_err(|_| {
            Diagnostic::error(
                Code::DuplicatePattern,
                span(&row.range),
                "An earlier row already assigned this combination",
            )
        })?;
    }
    let table = table.finish().map_err(|_| {
        Diagnostic::error(
            Code::IncompleteTable,
            gate.span,
            "Gate does not cover every known input combination",
        )
    })?;
    Ok(CompiledGate {
        declaration: gate.span,
        identifier: Spanned {
            span: span(&ast.identifier.range),
            value: ast.identifier.value.clone(),
        },
        table,
    })
}
