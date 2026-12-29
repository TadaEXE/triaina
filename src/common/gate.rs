//! Validated, single-position gate logic. The caller applies it per vector position.
use super::trit::{ConnectionTrit, LogicalTrit, StatefulTrit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateOutput {
    Drive(LogicalTrit),
    Release,
}

impl From<GateOutput> for StatefulTrit {
    fn from(value: GateOutput) -> Self {
        match value {
            GateOutput::Drive(trit) => trit.into(),
            GateOutput::Release => Self::HighZ,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateRowPattern {
    Trit(LogicalTrit),
    Wildcard,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TruthTableError {
    InvalidArity,
    ResourceLimit,
    DuplicatePattern,
    IncompleteTable,
}

/// Entries use base-three indices in declaration order (-, 0, +).
#[derive(Debug)]
pub struct TruthTable {
    arity: u32,
    entries: Vec<GateOutput>,
}

fn digit(trit: LogicalTrit) -> usize {
    match trit {
        LogicalTrit::Negative => 0,
        LogicalTrit::Zero => 1,
        LogicalTrit::Positive => 2,
    }
}

// Depth is bounded by the checked 3^arity table size. Visit only matching entries.
fn visit(pattern: &[GateRowPattern], index: usize, f: &mut impl FnMut(usize)) {
    match pattern.split_first() {
        None => f(index),
        Some((GateRowPattern::Trit(t), rest)) => visit(rest, index * 3 + digit(*t), f),
        Some((GateRowPattern::Wildcard, rest)) => {
            for d in 0..3 {
                visit(rest, index * 3 + d, f);
            }
        }
    }
}

pub struct TableBuilder {
    arity: u32,
    entries: Vec<Option<GateOutput>>,
    remaining: usize,
}

impl TableBuilder {
    pub fn new(arity: u32, max_entries: u32) -> Result<Self, TruthTableError> {
        if arity == 0 {
            return Err(TruthTableError::InvalidArity);
        }
        let count = 3u32
            .checked_pow(arity)
            .filter(|&n| n <= max_entries)
            .ok_or(TruthTableError::ResourceLimit)? as usize;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(count)
            .map_err(|_| TruthTableError::ResourceLimit)?;
        entries.resize(count, None);
        Ok(Self {
            arity,
            entries,
            remaining: count,
        })
    }

    pub fn add_row(
        &mut self,
        pattern: &[GateRowPattern],
        result: GateOutput,
    ) -> Result<(), TruthTableError> {
        if pattern.len() != self.arity as usize {
            return Err(TruthTableError::InvalidArity);
        }
        let before = self.remaining;
        if before > 0 {
            visit(pattern, 0, &mut |index| {
                if self.entries[index].is_none() {
                    self.entries[index] = Some(result);
                    self.remaining -= 1;
                }
            });
        }
        if before == self.remaining && !pattern.contains(&GateRowPattern::Wildcard) {
            return Err(TruthTableError::DuplicatePattern);
        }
        Ok(())
    }

    pub fn finish(self) -> Result<TruthTable, TruthTableError> {
        let entries = self
            .entries
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or(TruthTableError::IncompleteTable)?;
        Ok(TruthTable {
            arity: self.arity,
            entries,
        })
    }
}

impl TruthTable {
    pub fn arity(&self) -> u32 {
        self.arity
    }

    pub fn evaluate(&self, inputs: &[ConnectionTrit]) -> Result<StatefulTrit, TruthTableError> {
        if inputs.len() != self.arity as usize {
            return Err(TruthTableError::InvalidArity);
        }
        if inputs.contains(&ConnectionTrit::Error) {
            return Ok(StatefulTrit::Error);
        }
        let pattern: Vec<_> = inputs
            .iter()
            .map(|&input| match LogicalTrit::try_from(input) {
                Ok(trit) => GateRowPattern::Trit(trit),
                Err(()) => GateRowPattern::Wildcard,
            })
            .collect();
        let mut result = None;
        visit(&pattern, 0, &mut |index| {
            let value = self.entries[index].into();
            result = Some(match result {
                Some(previous) if previous != value => StatefulTrit::Unknown,
                _ => value,
            });
        });
        Ok(result.unwrap_or(StatefulTrit::Unknown))
    }
}
