use super::scheduler::Scheduler;
use crate::{
    circuit::executable::*,
    common::{
        span::Span,
        trit::{ConnectionTrit as C, StatefulTrit as T},
    },
};
use std::sync::Arc;

pub struct Simulation {
    circuit: Arc<Circuit>,
    state: Scheduler,
    tick: i64,
    pending: Vec<(DriverId, T)>,
}

impl Simulation {
    pub fn new(circuit: Arc<Circuit>) -> Self {
        let state = Scheduler::new(&circuit);
        Self {
            circuit,
            state,
            tick: -1,
            pending: Vec::new(),
        }
    }
    pub fn reset(&mut self) {
        *self = Self::new(self.circuit.clone());
    }
    pub fn circuit(&self) -> &Circuit {
        &self.circuit
    }
    pub fn completed_tick(&self) -> i64 {
        self.tick
    }
    pub fn idle(&self) -> bool {
        self.pending.is_empty() && self.state.queue.is_empty() && self.circuit.clocks.is_empty()
    }
    pub fn set_input(&mut self, name: &str, value: &[T]) -> Result<(), String> {
        let input = self
            .circuit
            .inputs
            .iter()
            .find(|i| i.name == name)
            .ok_or_else(|| format!("Unknown input {name}"))?;
        if value.len() != input.drivers.len() {
            return Err(format!("Expected {} trits for {name}", input.drivers.len()));
        }
        self.pending
            .extend(input.drivers.iter().copied().zip(value.iter().copied()));
        Ok(())
    }
    /// Current contribution before electrical resolution (including high impedance).
    pub fn inspect_driver(&self, id: DriverId) -> Option<T> {
        self.state.values.get(id).copied()
    }

    pub fn inspect_net(&self, id: NetId) -> Option<C> {
        self.state.nets.get(id).copied()
    }
    /// Committed source values in declaration order, before electrical resolution.
    /// Omit inputs whose lanes have no consumer, other driver or observed output.
    pub fn connected_inputs(&self) -> impl Iterator<Item = (&Input, Vec<T>)> + '_ {
        self.circuit
            .inputs
            .iter()
            .filter(|input| {
                input.drivers.iter().any(|&id| {
                    let net_id = self.circuit.drivers[id].net;
                    let net = &self.circuit.nets[net_id];
                    !net.consumers.is_empty()
                        || net.drivers.len() > 1
                        || self
                            .circuit
                            .outputs
                            .iter()
                            .any(|o| o.nets.contains(&net_id))
                })
            })
            .map(|input| {
                let value = input
                    .drivers
                    .iter()
                    .map(|&id| self.state.values[id])
                    .collect();
                (input, value)
            })
    }

    pub fn outputs(&self) -> Vec<Vec<T>> {
        self.circuit
            .outputs
            .iter()
            .map(|o| o.nets.iter().map(|&n| self.state.nets[n].into()).collect())
            .collect()
    }
    pub fn faults(&self) -> impl Iterator<Item = (NetId, Vec<Span>)> + '_ {
        self.state.faults.iter().map(|&net| {
            (
                net,
                self.circuit.nets[net]
                    .drivers
                    .iter()
                    .filter(|&&id| self.state.values[id] != T::HighZ)
                    .map(|&id| self.circuit.drivers[id].origin)
                    .collect(),
            )
        })
    }
    pub fn step(&mut self) {
        self.tick += 1;
        self.state.step(
            &self.circuit,
            self.tick as u64,
            std::mem::take(&mut self.pending),
        );
    }
    pub fn advance(&mut self, count: u32) {
        for _ in 0..count {
            self.step();
        }
    }
}
