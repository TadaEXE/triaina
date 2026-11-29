use std::collections::HashMap;

use crate::common::trit::{LogicalTrit, StatefulTrit};

#[derive(Debug)]
pub struct Gate {
    pub identifier: String,
    pub arity: usize,
    pub rows: Vec<GateRow>,
}

#[derive(Debug, Clone)]
pub struct GateRow {
    pub arity: usize,
    pub pattern: Vec<GateRowPattern>,
    pub result: LogicalTrit,
}

impl GateRow {
    pub fn wildcard_count(self) -> usize {
        let mut i = 0;
        for p in self.pattern {
            match p {
                GateRowPattern::Trit(_) => (),
                GateRowPattern::Wildcard => i += 1,
            }
        }

        i
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateRowPattern {
    Trit(LogicalTrit),
    Wildcard,
}

#[derive(Debug)]
struct TruthTableRow {
    pub pattern: Vec<LogicalTrit>,
    pub result: StatefulTrit,
}

impl TruthTableRow {
    pub fn get_matches(self, grp: Vec<GateRowPattern>) -> Vec<usize> {
        let mut result = Vec::new();
        let mut i = 0;

        for p in grp {
            match p {
                GateRowPattern::Trit(lt) => {
                    if lt == self.pattern[i] {
                        result.push(i);
                    }
                }
                GateRowPattern::Wildcard => (),
            }
            i += 1;
        }

        result
    }

    pub fn check_wildcard_full_match(self, grp: Vec<GateRowPattern>) -> Option<Vec<usize>> {
        let mut i = 0;
        let mut result = Vec::new();

        for p in grp {
            match p {
                GateRowPattern::Trit(lt) => {
                    if lt != self.pattern[i] {
                        return None;
                    }
                }
                GateRowPattern::Wildcard => result.push(i),
            }
            i += 1;
        }

        Some(result)
    }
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
    pub table: HashMap<Vec<LogicalTrit>, LogicalTrit>,
    rows: Vec<TruthTableRow>,
    space_map: Vec<u8>,
}

impl TruthTable {
    pub fn new(arity: usize) -> Self {
        Self {
            arity,
            table: HashMap::new(),
            rows: Vec::new(),
            space_map: vec![3; arity],
        }
    }

    pub fn add_row(self, row: GateRow) -> Result<(), TruthTableError> {
        if row.pattern.len() != self.arity {
            return Err(TruthTableError::InvalidArity {
                expected: self.arity,
                actual: row.pattern.len(),
            });
        }

        if row.clone().wildcard_count() > 0 {
            let fills = Vec::new();
            let fills = Self::create_all_possible_wildcard_fills(row.pattern, 0, &fills);
            // convert fills to Vec<Vec<LogicalTrit>>
        }

        Ok(())
    }

    fn create_all_possible_wildcard_fills(
        grp: Vec<GateRowPattern>,
        i: usize,
        results: &Vec<Vec<GateRowPattern>>,
    ) -> Vec<Vec<GateRowPattern>> {
        if i == grp.len() {
            return results.to_vec();
        }

        if grp[i] == GateRowPattern::Wildcard {
            let mut nres = Vec::new();
            for r in results {
                let mut tmp = r.to_owned();
                tmp[i] = GateRowPattern::Trit(LogicalTrit::Zero);
                nres.push(tmp.clone());
                tmp[i] = GateRowPattern::Trit(LogicalTrit::Negative);
                nres.push(tmp.clone());
                tmp[i] = GateRowPattern::Trit(LogicalTrit::Positive);
                nres.push(tmp.clone());
            }
            nres
        } else {
            Self::create_all_possible_wildcard_fills(grp, i + 1, &results)
        }
    }

    fn get_availability(self, pattern: Vec<GateRowPattern>) {
        for row in self.rows {}
    }
}
