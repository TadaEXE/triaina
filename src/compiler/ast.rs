use crate::common::trit::{StatefulTrit, TritVector};

#[derive(Debug, PartialEq, Eq)]
pub enum GatePattern {
    Trit(StatefulTrit),
    Wildcard,
}

#[derive(Debug, PartialEq, Eq)]
pub struct GateRow {
    pub pattern: Vec<GatePattern>,
    pub output: StatefulTrit,
}

