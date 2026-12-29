use super::{
    ast::*,
    lower::Builder,
    resolve::{Component, Library},
    semantic::{Result, error},
};
use crate::{
    circuit::executable::Circuit,
    workspace::{Document, Workspace},
};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default, Debug)]
pub struct Program {
    pub benches: BTreeMap<String, Arc<Circuit>>,
    pub tests: BTreeMap<String, TestPlan>,
}

#[derive(Debug)]
pub enum TestPlan {
    Table(Vec<(Arc<Circuit>, Vec<Value>)>),
    Sequential {
        circuit: Arc<Circuit>,
        until: u32,
        script: Vec<Event>,
        expect: Vec<Event>,
    },
}

/// Compile an entry document and its direct and transitive dependencies.
pub fn compile(ws: &Workspace, root: &Document) -> Result<Program> {
    let mut lib = Library::default();
    lib.load(ws, root)?;
    let mut program = Program::default();
    for block in lib.blocks() {
        // Check unused definitions too. Generic widths may require an actual caller.
        let mut builder = Builder::new(&lib);
        builder.block(block)?;
        builder.check_definition()?;
    }
    for entry in &lib.entries {
        let span = entry.span;
        let name = entry.name.clone();
        let ns = &entry.ns;
        match &entry.definition {
            Definition::Bench(_, body) => {
                let mut builder = Builder::new(&lib);
                builder.entry(ns, body, span)?;
                program.benches.insert(name, builder.finish(span)?);
            }
            Definition::Sequential(_, until, body) => {
                let until = super::semantic::constant(until, span)?;
                let mut builder = Builder::new(&lib);
                builder.entry(ns, body, span)?;
                let circuit = builder.finish(span)?;
                let mut script = vec![];
                let mut expect = vec![];
                for item in &body.statements {
                    match &item.value {
                        Statement::Script(events) => script = events.clone(),
                        Statement::Expect(events) => expect = events.clone(),
                        _ => (),
                    }
                }
                script.sort_by_key(|e| e.tick);
                for e in &expect {
                    if !circuit
                        .outputs()
                        .iter()
                        .any(|o| o.name == e.name && o.nets.len() == e.value.len())
                    {
                        return Err(error(
                            span,
                            format!("Invalid expected output or width: {}", e.name),
                        ));
                    }
                }
                if script.iter().chain(&expect).any(|e| e.tick > until) {
                    return Err(error(span, "Event beyond final tick"));
                }
                program.tests.insert(
                    name,
                    TestPlan::Sequential {
                        circuit,
                        until,
                        script,
                        expect,
                    },
                );
            }
            Definition::Table(_, block, rows) => {
                let Some(Component::Block(block)) = lib.lookup(ns, block, span.source) else {
                    return Err(error(span, format!("Unknown block {block}")));
                };
                let mut cases = Vec::new();
                for (inputs, expected) in rows {
                    let mut builder = Builder::new(&lib);
                    builder.table_case(block, inputs, expected, span)?;
                    let circuit = builder.finish(span)?;
                    if !circuit.combinational() {
                        return Err(error(
                            span,
                            "Table tests require acyclic, register-free circuits",
                        ));
                    }
                    cases.push((circuit, expected.clone()));
                }
                program.tests.insert(name, TestPlan::Table(cases));
            }
            _ => unreachable!(),
        }
    }
    Ok(program)
}
