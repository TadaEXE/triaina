//! Concrete trit lanes in written order. Multiple lanes can share a net.
use crate::common::{gate::TruthTable, span::Span, trit::StatefulTrit};
use std::sync::Arc;

pub type NetId = usize;
pub type DriverId = usize;

#[derive(Debug, Clone)]
pub(crate) enum Kind {
    Source,
    Clock { period: u32, rise: u32 },
    Gate(Arc<TruthTable>),
    Register,
}

#[derive(Debug)]
pub(crate) struct Driver {
    pub name: Arc<str>,
    pub index: Option<usize>,
    pub kind: Kind,
    pub inputs: Vec<NetId>,
    pub net: NetId,
    pub initial: StatefulTrit,
    pub origin: Span,
}

#[derive(Default, Debug)]
pub(crate) struct Net {
    pub drivers: Vec<DriverId>,
    pub consumers: Vec<DriverId>,
}

#[derive(Debug)]
pub struct Input {
    pub name: String,
    pub key: Option<char>,
    pub(crate) drivers: Vec<DriverId>,
}

#[derive(Debug)]
pub struct Output {
    pub name: String,
    pub label: String,
    pub nets: Vec<NetId>,
}

#[derive(Debug, Default)]
pub struct Circuit {
    pub(crate) drivers: Vec<Driver>,
    pub(crate) nets: Vec<Net>,
    pub(crate) clocks: Vec<DriverId>,
    pub(crate) inputs: Vec<Input>,
    pub(crate) outputs: Vec<Output>,
}

impl Circuit {
    pub fn inputs(&self) -> &[Input] {
        &self.inputs
    }
    pub fn outputs(&self) -> &[Output] {
        &self.outputs
    }
    pub fn net_count(&self) -> usize {
        self.nets.len()
    }

    /// Table tests require an acyclic combinational circuit.
    pub fn combinational(&self) -> bool {
        if self
            .drivers
            .iter()
            .any(|d| matches!(d.kind, Kind::Register | Kind::Clock { .. }))
        {
            return false;
        }
        let mut pending: Vec<usize> = self.drivers.iter().map(|d| d.inputs.len()).collect();
        let mut remaining: Vec<_> = self.nets.iter().map(|n| n.drivers.len()).collect();
        let mut ready: Vec<_> = pending
            .iter()
            .enumerate()
            .filter_map(|(id, &n)| (n == 0).then_some(id))
            .collect();
        let mut count = 0;
        while let Some(id) = ready.pop() {
            count += 1;
            let net = self.drivers[id].net;
            remaining[net] -= 1;
            if remaining[net] == 0 {
                for &next in &self.nets[net].consumers {
                    pending[next] -= 1;
                    if pending[next] == 0 {
                        ready.push(next);
                    }
                }
            }
        }
        count == self.drivers.len()
    }
}

impl Input {
    pub fn width(&self) -> usize {
        self.drivers.len()
    }
}

/// Borrowed topology for inspection. IDs are local to this compiled circuit.
pub struct Node<'a> {
    pub name: &'a str,
    pub index: Option<usize>,
    pub kind: NodeKind,
    pub inputs: &'a [NetId],
    pub output: NetId,
    pub origin: Span,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NodeKind {
    Input,
    Literal,
    Clock,
    Gate,
    Register,
}

impl Circuit {
    pub fn nodes(&self) -> impl Iterator<Item = (DriverId, Node<'_>)> {
        self.drivers
            .iter()
            .enumerate()
            .map(|(id, d)| (id, Self::node_view(d)))
    }
    pub fn node(&self, id: DriverId) -> Option<Node<'_>> {
        self.drivers.get(id).map(Self::node_view)
    }
    fn node_view(driver: &Driver) -> Node<'_> {
        let kind = match driver.kind {
            Kind::Source if driver.name.is_empty() => NodeKind::Literal,
            Kind::Source => NodeKind::Input,
            Kind::Gate(_) => NodeKind::Gate,
            Kind::Clock { .. } => NodeKind::Clock,
            Kind::Register => NodeKind::Register,
        };
        Node {
            name: &driver.name,
            index: driver.index,
            kind,
            inputs: &driver.inputs,
            output: driver.net,
            origin: driver.origin,
        }
    }
}
