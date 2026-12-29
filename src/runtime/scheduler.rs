//! Resolve a whole batch before scheduling consumers. Driver-only changes cost no tick.
use super::connection::resolve_trit;
use crate::{
    circuit::executable::*,
    common::trit::{ConnectionTrit as C, StatefulTrit as T},
};
use std::collections::BTreeSet;

pub(super) struct Scheduler {
    pub values: Vec<T>,
    pub nets: Vec<C>,
    pub queue: BTreeSet<DriverId>,
    pub faults: BTreeSet<NetId>,
}

impl Scheduler {
    pub fn new(circuit: &Circuit) -> Self {
        let values: Vec<_> = circuit.drivers.iter().map(|d| d.initial).collect();
        let nets: Vec<_> = circuit
            .nets
            .iter()
            .map(|n| resolve_trit(n.drivers.iter().map(|&id| values[id])))
            .collect();
        let faults = nets
            .iter()
            .enumerate()
            .filter_map(|(i, &t)| (t == C::Error).then_some(i))
            .collect();
        let queue = circuit
            .drivers
            .iter()
            .enumerate()
            .filter_map(|(id, d)| matches!(d.kind, Kind::Gate(_)).then_some(id))
            .collect();
        Self {
            values,
            nets,
            queue,
            faults,
        }
    }

    fn commit(&mut self, circuit: &Circuit, updates: impl IntoIterator<Item = (DriverId, T)>) {
        let mut dirty = BTreeSet::new();
        for (id, value) in updates {
            if self.values[id] != value {
                self.values[id] = value;
                dirty.insert(circuit.drivers[id].net);
            }
        }
        for net in dirty {
            let wiring = &circuit.nets[net];
            let value = resolve_trit(wiring.drivers.iter().map(|&id| self.values[id]));
            if self.nets[net] != value {
                self.nets[net] = value;
                self.queue.extend(&wiring.consumers);
                if value == C::Error {
                    self.faults.insert(net);
                } else {
                    self.faults.remove(&net);
                }
            }
        }
    }

    pub fn step(&mut self, circuit: &Circuit, tick: u64, mut events: Vec<(DriverId, T)>) {
        let mut rising = BTreeSet::new();
        for &id in &circuit.clocks {
            let d = &circuit.drivers[id];
            if let Kind::Clock { period, rise } = d.kind {
                let phase = tick % u64::from(period);
                if phase == u64::from(rise) {
                    events.push((id, T::Positive));
                    rising.insert(d.net);
                } else if phase == 0 {
                    events.push((id, T::Negative));
                }
            }
        }
        self.commit(circuit, events);
        let mut updates = Vec::with_capacity(self.queue.len());
        let mut args = Vec::new();
        for id in std::mem::take(&mut self.queue) {
            let driver = &circuit.drivers[id];
            let next = match &driver.kind {
                Kind::Gate(table) => {
                    args.clear();
                    args.extend(driver.inputs.iter().map(|&i| self.nets[i]));
                    table.evaluate(&args).expect("compiler checked gate arity")
                }
                Kind::Register if rising.contains(&driver.inputs[1]) => {
                    self.nets[driver.inputs[0]].into()
                }
                _ => continue,
            };
            updates.push((id, next));
        }
        self.commit(circuit, updates);
    }
}
