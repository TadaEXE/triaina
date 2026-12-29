//! A net is the junction between all contributing drivers and all consumers.
//! Keep only topology here. Values are read from the simulation at render time.
use super::*;
use crate::{Host, T, location};
use triaina::circuit::executable::{Circuit, DriverId, NetId, NodeKind};

#[derive(Clone, Copy)]
enum Sink {
    Port(DriverId, usize),
    Output(usize, usize),
}

#[derive(Default)]
struct Junction {
    drivers: Vec<DriverId>,
    sinks: Vec<Sink>,
    start: usize,
}
impl Junction {
    fn height(&self) -> usize {
        self.drivers.len().max(self.sinks.len()).max(1)
    }
}

pub(in crate::tui) struct Graph {
    nets: Vec<Junction>,
    rows: usize,
    selected: usize,
    trail: Vec<usize>,
}

impl Graph {
    pub(in crate::tui) fn new(circuit: &Circuit) -> Self {
        let mut nets: Vec<_> = (0..circuit.net_count())
            .map(|_| Junction::default())
            .collect();
        for (id, node) in circuit.nodes() {
            nets[node.output].drivers.push(id);
            for (port, &input) in node.inputs.iter().enumerate() {
                nets[input].sinks.push(Sink::Port(id, port));
            }
        }
        for (id, output) in circuit.outputs().iter().enumerate() {
            for (i, &net) in output.nets.iter().enumerate() {
                nets[net]
                    .sinks
                    .push(Sink::Output(id, output.nets.len() - 1 - i));
            }
        }
        let mut rows = 0;
        for net in &mut nets {
            net.start = rows;
            rows += net.height();
        }
        Self {
            nets,
            rows,
            selected: 0,
            trail: vec![],
        }
    }

    fn row(&self, i: usize) -> (NetId, &Junction, usize) {
        let net = self.nets.partition_point(|j| j.start <= i) - 1;
        let junction = &self.nets[net];
        (net, junction, i - junction.start)
    }

    pub(in crate::tui) fn navigate(
        &mut self,
        key: ratatui::crossterm::event::KeyCode,
        circuit: &Circuit,
    ) -> bool {
        use ratatui::crossterm::event::KeyCode::*;
        let end = self.rows.saturating_sub(1);
        match key {
            Up => self.selected = self.selected.saturating_sub(1),
            Down => self.selected = (self.selected + 1).min(end),
            PageUp => self.selected = self.selected.saturating_sub(5),
            PageDown => self.selected = (self.selected + 5).min(end),
            Home => self.selected = 0,
            End => self.selected = end,
            Right if self.rows > 0 => {
                let (_, junction, i) = self.row(self.selected);
                if let Some(&Sink::Port(id, _)) = junction.sinks.get(i)
                    && let Some(node) = circuit.node(id)
                {
                    let dest = &self.nets[node.output];
                    if let Some(index) = dest.drivers.iter().position(|&driver| driver == id) {
                        if self.trail.len() == 256 {
                            self.trail.remove(0);
                        }
                        self.trail.push(self.selected);
                        self.selected = dest.start + index;
                    }
                }
            }
            Left => {
                if let Some(row) = self.trail.pop() {
                    self.selected = row
                }
            }
            _ => return false,
        }
        true
    }
}

fn label(circuit: &Circuit, id: DriverId) -> String {
    let node = circuit.node(id).expect("graph belongs to active circuit");
    let kind = match node.kind {
        NodeKind::Input => "IN",
        NodeKind::Clock => "CLK",
        NodeKind::Literal => "CONST",
        NodeKind::Register => "REG",
        NodeKind::Gate => "GATE",
    };
    let lane = node.index.map_or(String::new(), |i| format!("[{i}]"));
    format!("{kind} #{id} {}{lane}", node.name)
}

fn sink_label(circuit: &Circuit, sink: Sink) -> String {
    match sink {
        Sink::Output(i, lane) => {
            let o = &circuit.outputs()[i];
            let suffix = if o.nets.len() == 1 {
                String::new()
            } else {
                format!("[{lane}]")
            };
            format!("OUT {}{suffix}", clean(&o.label))
        }
        Sink::Port(id, port) => {
            let name = if circuit
                .node(id)
                .is_some_and(|n| n.kind == NodeKind::Register)
            {
                if port == 0 {
                    "data".into()
                } else {
                    "clk".into()
                }
            } else {
                format!("in.{port}")
            };
            format!("{} · {name}", label(circuit, id))
        }
    }
}

fn columns(r: Rect) -> [Rect; 5] {
    Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(4),
        Constraint::Length(12),
        Constraint::Length(4),
        Constraint::Fill(1),
    ])
    .areas(r)
}

pub(super) fn draw(f: &mut Frame, r: Rect, host: &Host, graph: &Graph) {
    let circuit = host.sim.circuit();
    let block = panel("GRAPH", format!("{} nets · F2 close", graph.nets.len()));
    let inner = block.inner(r);
    f.render_widget(block, r);
    if graph.rows == 0 {
        put(f, inner, " No connected nets".fg(MUTED));
        return;
    }
    let [head, body, detail, source] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    let [left, _, center, _, right] = columns(head);
    put(f, left, " DRIVER".fg(BLUE).bold());
    put(f, center, Line::from("RESOLVED".fg(MUTED)).centered());
    put(f, right, "DESTINATION".fg(MINT).bold());
    // Give small circuits breathing room. Each extra row is another branch.
    let spaced = graph.rows + graph.nets.len() <= body.height as usize;
    let count = body.height as usize;
    let start = graph
        .selected
        .saturating_sub(count / 2)
        .min(graph.rows.saturating_sub(count));
    let mut rows = body.rows();
    for i in start..graph.rows {
        let Some(row) = rows.next() else { break };
        let (net, junction, k) = graph.row(i);
        if spaced && k + 1 == junction.height() {
            rows.next();
        }
        let selected = i == graph.selected;
        let (fg, edge) = if selected {
            (TEXT, MINT)
        } else {
            (MUTED, LINE)
        };
        if selected {
            f.render_widget(Block::default().bg(SURFACE), row);
        }
        let [left, incoming, center, outgoing, right] = columns(row);
        if let Some(&id) = junction.drivers.get(k) {
            let t = host.sim.inspect_driver(id).unwrap().symbol();
            put(
                f,
                left,
                Line::from(vec![
                    format!(" {t} ").fg(tone(t)).bold(),
                    label(circuit, id).fg(fg),
                ]),
            );
            let wire = match (k, junction.drivers.len()) {
                (0, 1) => "───▶",
                (0, _) => "─┬─▶",
                (i, n) if i + 1 == n => "─╯  ",
                _ => "─┤  ",
            };
            put(f, incoming, wire.fg(edge));
        } else if junction.drivers.is_empty() && k == 0 {
            put(f, left, " floating".fg(MUTED));
        }
        let resolved = T::from(host.sim.inspect_net(net).unwrap()).symbol();
        if k == 0 || selected || i == start {
            put(
                f,
                center,
                Line::from(
                    format!(" N{net} {resolved} ")
                        .bg(tone(resolved))
                        .fg(BG)
                        .bold(),
                )
                .centered(),
            );
        }
        if let Some(&sink) = junction.sinks.get(k) {
            let wire = match (k, junction.sinks.len()) {
                (0, 1) => "───▶",
                (0, _) => "─┬─▶",
                (i, n) if i + 1 == n => " ╰─▶",
                _ => " ├─▶",
            };
            put(f, outgoing, wire.fg(edge));
            put(f, right, sink_label(circuit, sink).fg(fg));
        }
    }
    let (net, junction, k) = graph.row(graph.selected);
    let driver = junction.drivers.get(k).or(junction.drivers.first());
    let from = driver.map_or_else(|| "floating".into(), |&id| label(circuit, id));
    let to = junction
        .sinks
        .get(k)
        .or(junction.sinks.first())
        .map_or_else(|| "unused".into(), |&s| sink_label(circuit, s));
    put(
        f,
        detail,
        format!(" {from} → N{net} → {to}").fg(TEXT).bold(),
    );
    if let Some(node) = driver.and_then(|&id| circuit.node(id)) {
        put(
            f,
            source,
            format!(" {}", clean(&location(&host.ws, node.origin))).fg(MUTED),
        );
    }
}
