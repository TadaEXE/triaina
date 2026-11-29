use crate::{
    common::trit::{LogicalTrit, StatefulTrit}, compiler::ast::{GatePattern, GateRow},
};

#[derive(Debug)]
pub struct Gate {
    pub identifier: String,
    pub arity: usize,
    pub rows: Vec<GateRow>,
}

struct TruthTableRow {
    pub pattern: Vec<LogicalTrit>,
    pub result: StatefulTrit,
}

#[derive(Debug)]
pub enum TruthTableError {
    InvalidArity { expected: usize, actual: usize },
    DuplicatePattern,
    OverlappingPattern,
    TableFull,
}

pub struct TruthTable {
    pub arity: usize,
    pub rows: Vec<TruthTableRow>,
}

impl TruthTable {
    pub fn new(arity: usize) -> Self {
        Self {
            arity,
            rows: Vec::new(),
        }
    }

    pub fn add_row(self, row: GateRow) -> Result<(), TruthTableError> {
        if row.pattern.len() != self.arity {
            return Err(TruthTableError::InvalidArity {
                expected: self.arity,
                actual: row.pattern.len(),
            });
        }
        for p in &row.pattern {
        }
    }
}
