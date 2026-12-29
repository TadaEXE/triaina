use crate::common::trit::StatefulTrit;
use std::ops::Range;

/// Parser-local offsets. The enclosing document supplies the file and revision.
#[derive(Debug, PartialEq, Eq)]
pub struct Located<T> {
    pub range: Range<usize>,
    pub value: T,
}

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

#[derive(Debug, PartialEq, Eq)]
pub struct RowSyntax {
    pub pattern: Vec<Located<GatePattern>>,
    pub output: Located<StatefulTrit>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Gate {
    pub identifier: Located<String>,
    pub arity: Located<Expr>,
    pub rows: Vec<Located<RowSyntax>>,
}

pub type Value = Vec<StatefulTrit>;

#[derive(Debug)]
pub enum Definition {
    Gate(Gate),
    Block(String, Vec<Port>, Body),
    Bench(String, Body),
    Sequential(String, Expr, Body),
    Table(String, String, Vec<(Vec<Value>, Vec<Value>)>),
    Namespace(String, Vec<Located<Definition>>),
    Import(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Number(i64),
    Param(String),
    Binary(Box<Expr>, char, Box<Expr>),
}

#[derive(Debug)]
pub struct Port {
    pub input: bool,
    pub name: String,
    pub width: Option<Expr>,
}

#[derive(Debug)]
pub struct Body {
    pub instances: Vec<(Instance, String)>,
    pub statements: Vec<Located<Statement>>,
}

#[derive(Debug)]
pub enum Instance {
    Block(String),
    Register(Value),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub tick: u32,
    pub name: String,
    pub value: Value,
}

#[derive(Debug)]
pub enum Statement {
    Wire(Vec<Signal>),
    Input(char, String, Value),
    Output(String, String),
    Clock(Expr, Expr, String),
    Assert(Expr, String, Expr),
    Script(Vec<Event>),
    Expect(Vec<Event>),
}

#[derive(Debug, Clone)]
pub enum Signal {
    Name(String),
    Literal(Value),
    Bundle(Vec<Signal>),
    Concat(Vec<Signal>),
    Member(u32),
    Label(String, Option<u32>, Vec<Expr>),
    Slice(Box<Signal>, Slice),
    Repeat(Box<Signal>, Expr),
}

#[derive(Debug, Clone)]
pub enum Slice {
    Index(Expr),
    Range(Option<Expr>, Option<Expr>, Option<Expr>),
}
