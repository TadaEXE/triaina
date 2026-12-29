//! Expand instances into buses, solve widths, then merge transparent wires per trit.
use super::{
    ast::*,
    resolve::{Block, Component, Library},
    semantic::*,
};
use crate::{
    circuit::executable::*,
    common::{
        diagnostic::{Diagnostic, DiagnosticCode as Code},
        span::{Span, TextRange},
        trit::StatefulTrit as T,
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

type Chain = Vec<Bus>;
#[derive(Default)]
struct Scope {
    wires: BTreeMap<String, Chain>,
    params: Params,
    labels: BTreeSet<String>,
}
impl Scope {
    fn insert(&mut self, n: String, ids: Chain, s: Span) -> Result<()> {
        if self.wires.insert(n.clone(), ids).is_some() {
            return Err(error(s, format!("Duplicate name {n}")));
        }
        Ok(())
    }
}
#[derive(Default)]
pub(super) struct Interface {
    pub inputs: Vec<(String, Bus)>,
    pub outputs: Vec<(String, Bus)>,
}
struct Pending {
    name: Arc<str>,
    kind: Kind,
    inputs: Chain,
    output: Bus,
    initial: Value,
    origin: Span,
}
pub(super) struct Builder<'a> {
    lib: &'a Library,
    widths: Widths,
    connections: Vec<(Bus, Bus)>,
    constraints: Vec<Constraint>,
    drivers: Vec<Pending>,
    inputs: Vec<(String, Option<char>, Bus)>,
    outputs: Vec<(String, String, Bus)>,
    path: Vec<String>,
    stack: Vec<Span>,
    required: Vec<(Bus, Span, String)>,
    attached: BTreeSet<Bus>,
}

impl<'a> Builder<'a> {
    pub fn new(lib: &'a Library) -> Self {
        Self {
            lib,
            widths: Widths::default(),
            connections: vec![],
            constraints: vec![],
            drivers: vec![],
            inputs: vec![],
            outputs: vec![],
            path: vec![],
            stack: vec![],
            required: vec![],
            attached: BTreeSet::new(),
        }
    }
    fn connect(&mut self, a: &[Bus], b: &[Bus], s: Span) -> Result<()> {
        if a.len() != b.len() {
            return Err(error(
                s,
                format!("Expected {} members, got {}", b.len(), a.len()),
            ));
        }
        for (&a, &b) in a.iter().zip(b) {
            self.widths.unify(a, b, s)?;
            self.connections.push((a, b));
            self.attached.extend([a, b]);
        }
        Ok(())
    }
    fn source(&mut self, value: Value, s: Span, name: &str) -> Result<Bus> {
        let id = self.widths.bus(s);
        self.widths.fix(id, value.len(), s)?;
        self.drivers.push(Pending {
            name: name.into(),
            kind: Kind::Source,
            inputs: vec![],
            output: id,
            initial: value,
            origin: s,
        });
        Ok(id)
    }

    fn annotate(&mut self, id: Bus, e: &Expr, scope: &Scope, s: Span) -> Result<()> {
        match e {
            Expr::Param(p) => {
                let other = scope
                    .params
                    .get(p)
                    .ok_or_else(|| error(s, format!("Unknown parameter #{p}")))?;
                self.widths.unify(id, *other, s)?;
            }
            Expr::Number(n) => self.widths.fix(
                id,
                usize::try_from(*n).map_err(|_| error(s, "Invalid width"))?,
                s,
            )?,
            _ => self.constraints.push(Constraint(
                s,
                scope.params.clone(),
                Operation::Width(id, e.clone()),
            )),
        }
        Ok(())
    }

    pub fn block(&mut self, b: &Block) -> Result<Interface> {
        let s = b.span;
        if self.stack.contains(&s) || self.stack.len() >= 48 {
            return Err(error(s, "Recursive or excessively nested block"));
        }
        self.stack.push(s);
        let mut scope = Scope::default();
        let mut ports = Interface::default();
        for p in &b.ports {
            let id = self.widths.bus(s);
            scope.insert(p.name.clone(), vec![id], s)?;
            if let Some(Expr::Param(n)) = &p.width {
                scope.params.entry(n.clone()).or_insert(id);
            }
            if p.input {
                ports.inputs.push((p.name.clone(), id));
            } else {
                ports.outputs.push((p.name.clone(), id));
            }
        }
        for p in &b.ports {
            if let Some(e) = &p.width {
                self.annotate(scope.wires[&p.name][0], e, &scope, s)?
            }
        }
        self.body(&b.ns, &b.body, &mut scope, s)?;
        for (name, id) in &ports.outputs {
            if !self.attached.contains(id) {
                return Err(error(s, format!("Unconnected block output {name}")));
            }
        }
        self.stack.pop();
        Ok(ports)
    }

    fn instance(&mut self, ns: &str, i: &Instance, s: Span) -> Result<Interface> {
        match i {
            Instance::Block(n) => match self.lib.lookup(ns, n, s.source) {
                Some(Component::Block(b)) => self.block(b),
                _ => Err(error(s, format!("Unknown block {n}"))),
            },
            Instance::Register(value) => {
                let data = self.widths.bus(s);
                let clk = self.widths.bus(s);
                let out = self.widths.bus(s);
                self.widths.fix(data, value.len(), s)?;
                self.widths.fix(out, value.len(), s)?;
                self.widths.fix(clk, 1, s)?;
                self.drivers.push(Pending {
                    name: self.path.join(".").into(),
                    kind: Kind::Register,
                    inputs: vec![data, clk],
                    output: out,
                    initial: value.clone(),
                    origin: s,
                });
                Ok(Interface {
                    inputs: vec![("data".into(), data), ("clk".into(), clk)],
                    outputs: vec![("q".into(), out)],
                })
            }
        }
    }

    pub fn entry(&mut self, ns: &str, body: &Body, s: Span) -> Result<()> {
        self.body(ns, body, &mut Scope::default(), s)
    }

    fn body(&mut self, ns: &str, body: &Body, scope: &mut Scope, origin: Span) -> Result<()> {
        if self.widths.count() > 100_000 {
            return Err(error(origin, "Circuit expansion limit reached"));
        }
        let mut names = BTreeSet::new();
        for (kind, name) in &body.instances {
            if !names.insert(name) || scope.wires.contains_key(name) {
                return Err(error(origin, format!("Duplicate instance {name}")));
            }
            self.path.push(name.clone());
            let mut ports = self.instance(ns, kind, origin)?;
            self.path.pop();
            // A block input may already be wired internally. Check external attachments
            // independently, even when the internal wiring is just a pass-through.
            for (_, id) in &mut ports.inputs {
                let external = self.widths.bus(origin);
                self.widths.unify(*id, external, origin)?;
                self.connections.push((*id, external));
                *id = external;
            }
            for (direction, items) in [("in", &ports.inputs), ("out", &ports.outputs)] {
                for (i, (port, id)) in items.iter().enumerate() {
                    scope.insert(format!("{name}.{direction}.{port}"), vec![*id], origin)?;
                    scope.insert(format!("{name}.{direction}.{i}"), vec![*id], origin)?;
                    if direction == "in" {
                        self.required
                            .push((*id, origin, format!("{name}.in.{port}")));
                    }
                    if direction == "out" && items.len() == 1 {
                        scope.insert(format!("{name}.out."), vec![*id], origin)?
                    }
                }
            }
        }
        let mut wires = vec![];
        for item in &body.statements {
            let s = Span {
                source: origin.source,
                range: TextRange {
                    start: item.range.start as u32,
                    end: item.range.end as u32,
                },
            };
            match &item.value {
                Statement::Input(key, n, initial) => {
                    if self.inputs.iter().any(|(_, k, _)| *k == Some(*key)) {
                        return Err(error(s, "Duplicate input key"));
                    }
                    let id = self.source(initial.clone(), s, n)?;
                    scope.insert(n.clone(), vec![id], s)?;
                    self.inputs.push((n.clone(), Some(*key), id));
                }
                Statement::Output(label, n) => {
                    if self.outputs.iter().any(|(_, l, _)| l == label) {
                        return Err(error(s, "Duplicate output label"));
                    }
                    let id = self.widths.bus(s);
                    scope.insert(n.clone(), vec![id], s)?;
                    self.outputs.push((n.clone(), label.clone(), id));
                }
                Statement::Clock(p, d, n) => {
                    let period = integer(p, &scope.params, &mut self.widths, s)?
                        .and_then(|v| u32::try_from(v).ok())
                        .filter(|&v| v > 0)
                        .ok_or_else(|| error(s, "Invalid clock period"))?;
                    let (num, den) = rational(d, &scope.params, &mut self.widths, s)?
                        .ok_or_else(|| error(s, "Unknown duty cycle"))?;
                    let high = num.checked_mul(i128::from(period));
                    let scale = den.checked_mul(100);
                    let (Some(high), Some(scale)) = (high, scale) else {
                        return Err(error(s, "Clock calculation overflow"));
                    };
                    if high % scale != 0 || high <= 0 || high / scale >= period.into() {
                        return Err(error(s, "Clock phases must have positive integer lengths"));
                    }
                    let id = self.widths.bus(s);
                    self.widths.fix(id, 1, s)?;
                    self.drivers.push(Pending {
                        name: n.as_str().into(),
                        kind: Kind::Clock {
                            period,
                            rise: period - (high / scale) as u32,
                        },
                        inputs: vec![],
                        output: id,
                        initial: vec![T::Negative],
                        origin: s,
                    });
                    scope.insert(n.clone(), vec![id], s)?;
                }
                Statement::Script(events) => {
                    for event in events {
                        if let Some((_, _, id)) =
                            self.inputs.iter().find(|(n, _, _)| n == &event.name)
                        {
                            self.widths.fix(*id, event.value.len(), s)?;
                        } else {
                            let id =
                                self.source(vec![T::Zero; event.value.len()], s, &event.name)?;
                            scope.insert(event.name.clone(), vec![id], s)?;
                            self.inputs.push((event.name.clone(), None, id));
                        }
                    }
                }
                Statement::Assert(a, op, b) => self.constraints.push(Constraint(
                    s,
                    scope.params.clone(),
                    Operation::Assert(a.clone(), op.clone(), b.clone()),
                )),
                Statement::Wire(stages) => {
                    for stage in &stages[1..] {
                        if let Signal::Label(n, None, widths) = stage {
                            if !scope.labels.insert(n.clone()) {
                                return Err(error(s, format!("Duplicate connection @{n}")));
                            }
                            if !widths.is_empty() {
                                let mut ids = vec![];
                                for e in widths {
                                    let id = self.widths.bus(s);
                                    self.annotate(id, e, scope, s)?;
                                    ids.push(id);
                                }
                                scope.insert(format!("@{n}"), ids, s)?;
                            }
                        }
                    }
                    wires.push((stages, s));
                }
                Statement::Expect(_) => (),
            }
        }
        // Delay forward references until the declaring chain's arity is known.
        while !wires.is_empty() {
            let mut deferred = vec![];
            for &(stages, s) in &wires {
                if stages.iter().enumerate().any(|(i, v)| {
                    !(i > 0 && matches!(v, Signal::Label(_, None, _))) && unresolved(v, scope)
                }) {
                    deferred.push((stages, s));
                    continue;
                }
                self.wire(ns, stages, scope, s)?;
            }
            if deferred.len() == wires.len() {
                return Err(error(
                    wires[0].1,
                    "Unknown or circular named chain without an arity annotation",
                ));
            }
            wires = deferred;
        }
        Ok(())
    }
    fn signal(&mut self, v: &Signal, incoming: &[Bus], scope: &Scope, s: Span) -> Result<Chain> {
        let single = |ids: Chain| {
            if ids.len() == 1 {
                Ok(ids[0])
            } else {
                Err(error(s, "Expected one vector"))
            }
        };
        match v {
            Signal::Name(n) => scope.wires.get(n).cloned().ok_or_else(|| {
                Diagnostic::error(Code::UnknownName, s, format!("Unknown endpoint {n}"))
            }),
            Signal::Member(i) => incoming
                .get(*i as usize)
                .map(|&id| vec![id])
                .ok_or_else(|| error(s, "Adapter member out of bounds")),
            Signal::Literal(value) => Ok(vec![self.source(value.clone(), s, "")?]),
            Signal::Label(n, index, annotation) => {
                if !annotation.is_empty() {
                    return Err(error(s, "Width annotation requires a declaration"));
                }
                let ids = scope
                    .wires
                    .get(&format!("@{n}"))
                    .ok_or_else(|| error(s, format!("Unknown connection @{n}")))?;
                match index {
                    None => Ok(ids.clone()),
                    Some(i) => ids
                        .get(*i as usize)
                        .map(|&id| vec![id])
                        .ok_or_else(|| error(s, "Named member out of bounds")),
                }
            }
            Signal::Bundle(items) => {
                let mut out = vec![];
                for item in items {
                    out.extend(self.signal(item, incoming, scope, s)?)
                }
                Ok(out)
            }
            Signal::Concat(items) => {
                let mut parts = vec![];
                for item in items {
                    parts.push(single(self.signal(item, incoming, scope, s)?)?)
                }
                let out = self.widths.bus(s);
                self.constraints.push(Constraint(
                    s,
                    scope.params.clone(),
                    Operation::Concat(out, parts),
                ));
                Ok(vec![out])
            }
            Signal::Repeat(base, _) | Signal::Slice(base, _) => {
                let id = single(self.signal(base, incoming, scope, s)?)?;
                let out = self.widths.bus(s);
                let op = match v {
                    Signal::Repeat(_, e) => Operation::Repeat(out, id, e.clone()),
                    Signal::Slice(_, slice) => Operation::Slice(out, id, slice.clone()),
                    _ => unreachable!(),
                };
                self.constraints
                    .push(Constraint(s, scope.params.clone(), op));
                Ok(vec![out])
            }
        }
    }

    fn wire(&mut self, ns: &str, stages: &[Signal], scope: &mut Scope, s: Span) -> Result<()> {
        let mut current = self.signal(&stages[0], &[], scope, s)?;
        for stage in &stages[1..] {
            match stage {
                Signal::Label(n, None, _) => {
                    let key = format!("@{n}");
                    if let Some(ids) = scope.wires.get(&key) {
                        self.connect(&current, ids, s)?
                    } else {
                        scope.insert(key, current.clone(), s)?
                    }
                }
                Signal::Name(n) if !scope.wires.contains_key(n) => {
                    match self.lib.lookup(ns, n, s.source) {
                        Some(Component::Gate(table)) => {
                            if current.len() != table.arity() as usize {
                                return Err(error(
                                    s,
                                    format!("Gate {n} requires {} inputs", table.arity()),
                                ));
                            }
                            let output = self.widths.bus(s);
                            for &id in &current {
                                self.widths.unify(id, output, s)?
                            }
                            self.drivers.push(Pending {
                                name: self
                                    .path
                                    .iter()
                                    .chain(std::iter::once(n))
                                    .map(String::as_str)
                                    .collect::<Vec<_>>()
                                    .join(".")
                                    .into(),
                                kind: Kind::Gate(table.clone()),
                                inputs: current,
                                output,
                                initial: vec![],
                                origin: s,
                            });
                            current = vec![output];
                        }
                        Some(Component::Block(b)) => {
                            self.path.push(n.clone());
                            let ports = self.block(b)?;
                            self.path.pop();
                            self.connect(
                                &current,
                                &ports.inputs.into_iter().map(|(_, i)| i).collect::<Vec<_>>(),
                                s,
                            )?;
                            current = ports.outputs.into_iter().map(|(_, i)| i).collect();
                        }
                        None => {
                            return Err(Diagnostic::error(
                                Code::UnknownName,
                                s,
                                format!("Unknown stage {n}"),
                            ));
                        }
                    }
                }
                _ => {
                    let next = self.signal(stage, &current, scope, s)?;
                    if !adapter(stage) {
                        self.connect(&current, &next, s)?;
                    }
                    current = next;
                }
            }
        }
        Ok(())
    }

    pub fn table_case(
        &mut self,
        b: &Block,
        values: &[Value],
        expected: &[Value],
        s: Span,
    ) -> Result<()> {
        let ports = self.block(b)?;
        if values.len() != ports.inputs.len() || expected.len() != ports.outputs.len() {
            return Err(error(s, "Table row arity mismatch"));
        }
        for ((_, id), v) in ports.inputs.into_iter().zip(values) {
            let source = self.source(v.clone(), s, "")?;
            self.connect(&[source], &[id], s)?;
        }
        for ((name, id), v) in ports.outputs.into_iter().zip(expected) {
            self.widths.fix(id, v.len(), s)?;
            self.outputs.push((name.clone(), name, id));
        }
        Ok(())
    }

    pub fn check_definition(mut self) -> Result<()> {
        self.solve(false).map(|_| ())
    }

    fn solve(&mut self, concrete: bool) -> Result<LaneLinks> {
        for (id, s, name) in std::mem::take(&mut self.required) {
            if !self.attached.contains(&id) {
                return Err(error(s, format!("Unconnected port {name}")));
            }
        }
        let mut links = vec![];
        let mut mapped = 0;
        while !self.constraints.is_empty() {
            let count = self.constraints.len();
            let mut pending = vec![];
            for constraint in std::mem::take(&mut self.constraints) {
                let before = links.len();
                if !constraint.apply(&mut self.widths, &mut links)? {
                    pending.push(constraint)
                } else if links.len() > before {
                    mapped += links[before].1.len();
                    if mapped > MAX_LANES {
                        return Err(error(constraint.0, "Expanded wiring exceeds lane limit"));
                    }
                }
            }
            if pending.len() == count {
                if !concrete {
                    break;
                }
                return Err(error(pending[0].0, "Unresolved compile-time expression"));
            }
            self.constraints = pending;
        }
        Ok(links)
    }

    pub fn finish(mut self, origin: Span) -> Result<Arc<Circuit>> {
        let links = self.solve(true)?;
        let mut groups = Groups::default();
        let mut lanes: Vec<Vec<usize>> = vec![];
        let mut total = 0;
        for i in 0..self.widths.count() {
            let width = self.widths.require(i)?;
            total += width;
            if total > MAX_LANES {
                return Err(error(origin, "Expanded circuit exceeds lane limit"));
            }
            lanes.push((0..width).map(|_| groups.add()).collect());
        }
        for (a, b) in self.connections {
            for (&i, &j) in lanes[a].iter().zip(&lanes[b]) {
                groups.merge(i, j)
            }
        }
        for (out, parts) in links {
            for (&i, (bus, k)) in lanes[out].iter().zip(parts) {
                groups.merge(i, lanes[bus][k]);
            }
        }
        let mut circuit = Circuit::default();
        let mut ids = BTreeMap::new();
        for id in lanes.iter_mut().flatten() {
            *id = *ids.entry(groups.root(*id)).or_insert_with(|| {
                circuit.nets.push(Net::default());
                circuit.nets.len() - 1
            });
        }
        let mut sources = BTreeMap::new();
        for d in self.drivers {
            let start = circuit.drivers.len();
            if matches!(d.kind, Kind::Source) {
                sources.insert(d.output, start);
            }
            for (lane, &net) in lanes[d.output].iter().enumerate() {
                let id = circuit.drivers.len();
                if matches!(d.kind, Kind::Clock { .. }) {
                    circuit.clocks.push(id)
                }
                let mut inputs = vec![];
                for (i, &bus) in d.inputs.iter().enumerate() {
                    let k = if matches!(d.kind, Kind::Register) && i == 1 {
                        0
                    } else {
                        lane
                    };
                    let input = lanes[bus][k];
                    circuit.nets[input].consumers.push(id);
                    inputs.push(input);
                }
                circuit.nets[net].drivers.push(id);
                circuit.drivers.push(Driver {
                    name: d.name.clone(),
                    index: (lanes[d.output].len() > 1).then(|| lanes[d.output].len() - 1 - lane),
                    kind: d.kind.clone(),
                    inputs,
                    net,
                    initial: d.initial.get(lane).copied().unwrap_or(T::Unknown),
                    origin: d.origin,
                });
            }
        }
        for driver in &circuit.drivers {
            if matches!(driver.kind, Kind::Register) {
                let clocks = &circuit.nets[driver.inputs[1]].drivers;
                if clocks.len() != 1
                    || !matches!(circuit.drivers[clocks[0]].kind, Kind::Clock { .. })
                {
                    return Err(error(
                        driver.origin,
                        "Register requires exactly one clock generator",
                    ));
                }
            }
        }
        for (name, key, id) in self.inputs {
            let start = sources[&id];
            circuit.inputs.push(Input {
                name,
                key,
                drivers: (start..start + lanes[id].len()).collect(),
            });
        }
        for (name, label, id) in self.outputs {
            circuit.outputs.push(Output {
                name,
                label,
                nets: lanes[id].clone(),
            });
        }
        Ok(Arc::new(circuit))
    }
}

fn unresolved(v: &Signal, scope: &Scope) -> bool {
    match v {
        Signal::Label(n, _, _) => !scope.wires.contains_key(&format!("@{n}")),
        Signal::Bundle(items) | Signal::Concat(items) => items.iter().any(|v| unresolved(v, scope)),
        Signal::Slice(v, _) | Signal::Repeat(v, _) => unresolved(v, scope),
        _ => false,
    }
}

fn adapter(v: &Signal) -> bool {
    match v {
        Signal::Member(_) | Signal::Literal(_) | Signal::Label(_, _, _) => true,
        Signal::Bundle(items) | Signal::Concat(items) => items.iter().any(adapter),
        Signal::Slice(v, _) | Signal::Repeat(v, _) => adapter(v),
        Signal::Name(_) => false,
    }
}
