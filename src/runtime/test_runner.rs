//! Bounded test execution uses the same scheduler as interactive benches.
use super::simulation::Simulation;
use crate::compiler::{TestPlan, ast::Event};

pub fn run_test(plan: &TestPlan, limit: u32) -> Result<(), String> {
    match plan {
        TestPlan::Table(cases) => {
            for (index, (circuit, expected)) in cases.iter().enumerate() {
                let mut simulation = Simulation::new(circuit.clone());
                for _ in 0..limit {
                    if simulation.idle() {
                        break;
                    }
                    simulation.step();
                }
                if !simulation.idle() {
                    return Err(format!("Row {} exceeded the tick limit", index + 1));
                }
                let actual = simulation.outputs();
                if &actual != expected {
                    return Err(format!(
                        "Row {} expected {expected:?}, got {actual:?}",
                        index + 1
                    ));
                }
            }
        }
        TestPlan::Sequential {
            circuit,
            until,
            script,
            expect,
        } => {
            if *until >= limit {
                return Err(format!("Test needs more than {limit} ticks"));
            }
            let mut simulation = Simulation::new(circuit.clone());
            let mut script = script.iter().peekable();
            let mut expected = expect.iter();
            let mut previous = simulation.outputs();
            for tick in 0..=*until {
                while let Some(e) = script.next_if(|e| e.tick == tick) {
                    simulation.set_input(&e.name, &e.value)?
                }
                simulation.step();
                let outputs = simulation.outputs();
                for (i, v) in outputs.iter().enumerate() {
                    if previous[i] != *v {
                        let actual = Event {
                            tick,
                            name: circuit.outputs()[i].name.clone(),
                            value: v.clone(),
                        };
                        let wanted = expected.next();
                        if wanted != Some(&actual) {
                            return Err(format!("Expected {wanted:?}, got {actual:?}"));
                        }
                    }
                }
                previous = outputs;
            }
            if let Some(e) = expected.next() {
                return Err(format!("Missing output change {e:?}"));
            }
        }
    }
    Ok(())
}
