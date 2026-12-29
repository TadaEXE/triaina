//! Document collection and namespace lookup. Hosts populate the workspace.
use super::{
    ast::*,
    gate::{CompileLimits, compile_gate},
    parser::parse_file,
    semantic::{Result, error},
};
use crate::{
    common::{
        diagnostic::{Diagnostic, DiagnosticCode as Code},
        gate::TruthTable,
        span::{SourceId, Span, Spanned},
    },
    workspace::{Document, Workspace},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub(super) struct Block {
    pub ports: Vec<Port>,
    pub body: Body,
    pub ns: String,
    pub span: Span,
}
pub(super) enum Component {
    Gate(Arc<TruthTable>),
    Block(Block),
}
pub(super) struct Entry {
    pub name: String,
    pub ns: String,
    pub span: Span,
    pub definition: Definition,
}

#[derive(Default)]
pub(super) struct Library {
    symbols: BTreeMap<String, (SourceId, Component)>,
    pub entries: Vec<Entry>,
    imports: BTreeMap<SourceId, BTreeSet<SourceId>>,
    active: BTreeSet<String>,
}

fn qualify(ns: &str, name: &str) -> String {
    if ns.is_empty() {
        name.into()
    } else {
        format!("{ns}::{name}")
    }
}

pub fn import_path(from: &str, path: &str) -> Option<String> {
    if path.starts_with('/') || path.is_empty() {
        return None;
    }
    let mut parts: Vec<_> = from.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => (),
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

impl Library {
    pub fn lookup(&self, mut ns: &str, name: &str, source: SourceId) -> Option<&Component> {
        if name.starts_with("::") {
            ns = ""
        }
        let name = name.trim_start_matches("::");
        loop {
            if let Some((file, c)) = self.symbols.get(&qualify(ns, name))
                && (*file == source || self.imports.get(&source).is_some_and(|v| v.contains(file)))
            {
                return Some(c);
            }
            if ns.is_empty() {
                return None;
            }
            ns = ns.rsplit_once("::").map_or("", |v| v.0);
        }
    }

    pub fn load(&mut self, ws: &Workspace, doc: &Document) -> Result<()> {
        if self.imports.contains_key(&doc.id()) {
            return Ok(());
        }
        self.active.insert(doc.path().to_owned());
        self.imports.insert(doc.id(), BTreeSet::new());
        self.collect(ws, doc, "", parse_file(doc)?)?;
        self.active.remove(doc.path());
        Ok(())
    }

    fn collect(
        &mut self,
        ws: &Workspace,
        doc: &Document,
        ns: &str,
        defs: Vec<Located<Definition>>,
    ) -> Result<()> {
        for def in defs {
            let span = doc.span(def.range);
            let (name, component) = match def.value {
                Definition::Namespace(n, items) => {
                    self.collect(ws, doc, &qualify(ns, &n), items)?;
                    continue;
                }
                Definition::Import(path) => {
                    let path = import_path(doc.path(), &path)
                        .ok_or_else(|| error(span, "Invalid import path"))?;
                    if self.active.contains(&path) || self.active.len() >= 64 {
                        return Err(error(span, "Import cycle or excessive import depth"));
                    }
                    let other =
                        ws.lookup(&path)
                            .and_then(|id| ws.document(id))
                            .ok_or_else(|| {
                                Diagnostic::error(
                                    Code::Import,
                                    span,
                                    format!("Missing import {path}"),
                                )
                            })?;
                    self.imports.entry(doc.id()).or_default().insert(other.id());
                    self.load(ws, other)?;
                    continue;
                }
                Definition::Gate(g) => {
                    let gate = compile_gate(&Spanned { span, value: g }, CompileLimits::default())?;
                    (gate.identifier.value, Component::Gate(Arc::new(gate.table)))
                }
                Definition::Block(name, ports, body) => (
                    name,
                    Component::Block(Block {
                        ns: ns.into(),
                        span,
                        ports,
                        body,
                    }),
                ),
                entry => {
                    let name = match &entry {
                        Definition::Bench(n, _)
                        | Definition::Sequential(n, _, _)
                        | Definition::Table(n, _, _) => qualify(ns, n),
                        _ => unreachable!(),
                    };
                    if self.entries.iter().any(|e| e.name == name) {
                        return Err(error(span, format!("Duplicate entry {name}")));
                    }
                    self.entries.push(Entry {
                        name,
                        span,
                        ns: ns.into(),
                        definition: entry,
                    });
                    continue;
                }
            };
            let name = qualify(ns, &name);
            if self
                .symbols
                .insert(name.clone(), (doc.id(), component))
                .is_some()
            {
                return Err(Diagnostic::error(
                    Code::DuplicateName,
                    span,
                    format!("Duplicate definition {name}"),
                ));
            }
        }
        Ok(())
    }

    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.symbols.values().filter_map(|(_, c)| {
            if let Component::Block(b) = c {
                Some(b)
            } else {
                None
            }
        })
    }
}
