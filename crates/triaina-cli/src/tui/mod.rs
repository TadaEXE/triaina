//! Terminal-only session state. The same Host applies scheduled events in batch mode.
#[cfg(test)]
mod tests;
mod view;
use super::{Command, Host, Result, T, location, parse_command};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::{
    collections::VecDeque,
    io,
    time::{Duration, Instant},
};

const HISTORY: usize = 160;

struct Signal {
    name: String,
    key: Option<char>,
    value: String,
    queued: Option<String>,
    history: VecDeque<char>,
}

struct Entry {
    tick: i64,
    message: String,
    fault: bool,
}

#[derive(Default)]
struct Editor {
    text: String,
    cursor: usize,
    history: VecDeque<String>,
    back: usize,
    draft: String,
}

impl Editor {
    fn submit(&mut self) -> String {
        let line = std::mem::take(&mut self.text);
        self.cursor = 0;
        self.back = 0;
        self.draft.clear();
        if !line.is_empty() && self.history.front() != Some(&line) {
            self.history.push_front(line.clone());
            self.history.truncate(64);
        }
        line
    }
    fn edit(&mut self, key: KeyCode) {
        let before = || {
            self.text[..self.cursor]
                .char_indices()
                .next_back()
                .map_or(0, |(i, _)| i)
        };
        match key {
            KeyCode::Left => self.cursor = before(),
            KeyCode::Right => {
                self.cursor += self.text[self.cursor..]
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8)
            }
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.text.len(),
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor = before();
                self.text.remove(self.cursor);
            }
            KeyCode::Delete if self.cursor < self.text.len() => {
                self.text.remove(self.cursor);
            }
            KeyCode::Char(c) if !c.is_control() => {
                self.text.insert(self.cursor, c);
                self.cursor += c.len_utf8();
            }
            KeyCode::Up | KeyCode::Down => {
                if self.back == 0 {
                    self.draft.clone_from(&self.text)
                }
                self.back = if key == KeyCode::Up {
                    (self.back + 1).min(self.history.len())
                } else {
                    self.back.saturating_sub(1)
                };
                self.text = if self.back == 0 {
                    self.draft.clone()
                } else {
                    self.history[self.back - 1].clone()
                };
                self.cursor = self.text.len();
            }
            KeyCode::Esc => {
                self.text.clear();
                self.cursor = 0;
                self.back = 0;
            }
            _ => (),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Overlay {
    Help,
    Signals,
}

struct App {
    host: Host,
    signals: Vec<Signal>,
    log: VecDeque<Entry>,
    editor: Editor,
    running: bool,
    remaining: u32,
    graph: Option<view::graph::Graph>,
    overlay: Option<Overlay>,
    scroll: u16,
    offset: usize,
    log_offset: usize,
    error: Option<String>,
}

fn symbols(value: &[T]) -> String {
    value.iter().map(|t| t.symbol()).collect()
}

impl App {
    fn new(host: Host, ticks: u32) -> Self {
        let mut app = Self {
            host,
            signals: vec![],
            log: VecDeque::new(),
            editor: Editor::default(),
            running: false,
            remaining: ticks,
            graph: None,
            overlay: None,
            scroll: 0,
            offset: 0,
            log_offset: 0,
            error: None,
        };
        app.capture();
        app
    }
    fn note(&mut self, message: String, fault: bool) {
        self.log.push_front(Entry {
            tick: self.host.sim.completed_tick(),
            message,
            fault,
        });
        self.log.truncate(HISTORY);
        self.log_offset = 0;
    }
    fn capture(&mut self) {
        let sim = &self.host.sim;
        let mut changes = vec![];
        let inputs = sim
            .connected_inputs()
            .map(|(i, v)| (i.name.as_str(), i.key, v));
        let outputs = sim
            .circuit()
            .outputs()
            .iter()
            .zip(sim.outputs())
            .map(|(o, v)| (o.label.as_str(), None, v));
        for (i, (name, key, v)) in inputs.chain(outputs).enumerate() {
            let value = symbols(&v);
            if i == self.signals.len() {
                self.signals.push(Signal {
                    name: name.into(),
                    key,
                    value: String::new(),
                    queued: None,
                    history: VecDeque::new(),
                });
            }
            let signal = &mut self.signals[i];
            let changed = value != signal.value;
            if changed || (self.host.every && key.is_none()) {
                changes.push((
                    format!(
                        "{name}  {}{value}",
                        if signal.value.is_empty() {
                            String::new()
                        } else {
                            format!("{} → ", signal.value)
                        }
                    ),
                    v.contains(&T::Error),
                ));
            }
            let mark = if v.len() == 1 {
                v[0].symbol()
            } else if v.contains(&T::Error) {
                'e'
            } else if changed {
                '◆'
            } else {
                '·'
            };
            signal.history.push_back(mark);
            if signal.history.len() > HISTORY {
                signal.history.pop_front();
            }
            signal.value = value;
            signal.queued = u32::try_from(sim.completed_tick() + 1)
                .ok()
                .and_then(|next| self.host.events.get(&next))
                .and_then(|events| {
                    events
                        .iter()
                        .rev()
                        .find(|(n, _)| key.is_some() && n == name)
                })
                .map(|(_, v)| symbols(v));
        }
        let mut faults = vec![];
        for (id, drivers) in sim.faults() {
            if self.host.faults.binary_search(&id).is_err() {
                let sources = drivers
                    .into_iter()
                    .map(|span| location(&self.host.ws, span))
                    .collect::<Vec<_>>()
                    .join(", ");
                changes.push((format!("Fault on net {id} · {sources}"), true));
            }
            faults.push(id);
        }
        for id in &self.host.faults {
            if faults.binary_search(id).is_err() {
                changes.push((format!("Net {id} cleared"), false));
            }
        }
        self.host.faults = faults;
        for (text, fault) in changes {
            self.note(text, fault)
        }
    }

    fn pause(&mut self) {
        self.running = false;
        self.remaining = 0;
    }
    fn toggle(&mut self) {
        if self.running || self.remaining > 0 {
            self.pause()
        } else {
            self.running = true;
        }
    }
    fn restart(&mut self, message: &str) {
        self.pause();

        self.host.faults.clear();
        self.host.last_start = None;
        self.log.clear();
        self.signals.clear();
        self.offset = 0;
        self.capture();
        self.note(message.into(), false);
    }

    fn execute(&mut self, command: Command) -> Result<bool> {
        match command {
            Command::Hz(rate) => {
                let message = self.host.rate_command(rate);
                self.note(message, false);
            }
            Command::Graph => {
                self.graph = if self.graph.is_some() {
                    None
                } else {
                    Some(view::graph::Graph::new(self.host.sim.circuit()))
                };
            }
            Command::Watch => {
                let message = self.host.reload.toggle();
                self.note(message.into(), false);
            }
            Command::Reload => {
                if let Err(message) = self.host.reload() {
                    self.note(format!("Reload failed: {message}"), true);
                    return Ok(false);
                }
                self.error = None;
                if self.graph.is_some() {
                    self.graph = Some(view::graph::Graph::new(self.host.sim.circuit()));
                }
                self.restart("Reloaded at tick -1");
            }
            Command::Quit => return Ok(true),
            Command::Advance(n) => {
                self.running = false;
                self.remaining = n;
            }
            Command::Reset => {
                self.host.sim.reset();
                self.restart("Reset to initial state");
            }
            Command::Help | Command::Show => {
                self.pause();
                self.scroll = 0;
                self.overlay = Some(if matches!(command, Command::Help) {
                    Overlay::Help
                } else {
                    Overlay::Signals
                });
            }
            Command::Input(name, value) => {
                self.host.sim.set_input(&name, &value)?;
                let text = symbols(&value);
                if let Some(s) = self
                    .signals
                    .iter_mut()
                    .find(|s| s.key.is_some() && s.name == name)
                {
                    s.queued = Some(text.clone());
                }
                self.note(
                    format!(
                        "Queued {name} = {text} for tick {}",
                        self.host.sim.completed_tick() + 1
                    ),
                    false,
                );
            }
        }
        Ok(false)
    }

    fn key(&mut self, key: KeyEvent) -> Result<bool> {
        use KeyCode::*;
        if key.kind == KeyEventKind::Release {
            return Ok(false);
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, Char('c' | 'd')) {
            return Ok(true);
        }
        if self.overlay.is_some() {
            match key.code {
                Up | PageUp => self.scroll = self.scroll.saturating_sub(1),
                Down | PageDown => self.scroll = self.scroll.saturating_add(1),
                Esc | Enter | F(1) => self.overlay = None,
                // Let the next command close the popup and start editing immediately.
                _ => {
                    self.overlay = None;
                    return self.key(key);
                }
            }
            return Ok(false);
        }
        self.error = None;
        if self.editor.text.is_empty()
            && let Some(graph) = &mut self.graph
        {
            if key.code == Esc {
                self.graph = None;
                return Ok(false);
            }
            if graph.navigate(key.code, self.host.sim.circuit()) {
                return Ok(false);
            }
        }
        match key.code {
            F(2) => return self.execute(Command::Graph),
            F(1) => return self.execute(Command::Help),
            F(5) => self.toggle(),
            Char(' ')
                if self.editor.text.is_empty()
                    && !self
                        .host
                        .sim
                        .circuit()
                        .inputs()
                        .iter()
                        .any(|i| i.key == Some(' ')) =>
            {
                self.toggle()
            }
            Tab => return self.execute(Command::Advance(1)),
            PageUp if key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.log_offset = (self.log_offset + 1).min(self.log.len().saturating_sub(1))
            }
            PageDown if key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.log_offset = self.log_offset.saturating_sub(1)
            }
            PageUp => self.offset = self.offset.saturating_sub(1),
            PageDown => self.offset = (self.offset + 1).min(self.signals.len().saturating_sub(1)),
            Esc if self.editor.text.is_empty() => self.pause(),
            Enter => {
                let text = self.editor.submit();
                if text.is_empty() {
                    return Ok(false);
                }
                let command = parse_command(&self.host.sim, &text)?;
                return self.execute(command);
            }
            code => self.editor.edit(code),
        }
        Ok(false)
    }

    // Unpaced batches yield to input and redraw after at most one frame of work.
    fn update(&mut self) -> Result<Duration> {
        let frame = Duration::from_millis(33);
        let start = Instant::now();
        while self.running || self.remaining > 0 {
            let period = self.host.interval(self.running);
            if let (Some(period), Some(last)) = (period, self.host.last_start) {
                let delay = period.saturating_sub(last.elapsed());
                if !delay.is_zero() {
                    return Ok(delay.min(Duration::from_millis(250)));
                }
            }
            self.host.last_start = Some(Instant::now());
            self.host.tick()?;
            self.capture();
            self.remaining = self.remaining.saturating_sub(1);
            if start.elapsed() >= frame {
                return Ok(Duration::ZERO);
            }
        }
        Ok(Duration::from_secs(60))
    }
}

pub(super) fn run(host: Host, ticks: u32) -> Result<()> {
    let mut terminal = ratatui::try_init().map_err(|e| e.to_string())?;
    let result = session(&mut terminal, App::new(host, ticks));
    let restored = ratatui::try_restore();
    result.and(restored).map_err(|e| e.to_string())
}

fn session(terminal: &mut ratatui::DefaultTerminal, mut app: App) -> io::Result<()> {
    loop {
        if app.host.reload.poll(Instant::now()) {
            app.execute(Command::Reload).map_err(io::Error::other)?;
        }
        let wait = app.update().unwrap_or_else(|e| {
            app.pause();
            app.error = Some(e);
            Duration::ZERO
        });
        let wait = if app.host.reload.watching() {
            wait.min(crate::reload::POLL)
        } else {
            wait
        };
        terminal.draw(|frame| view::draw(frame, &app))?;
        if event::poll(wait)?
            && let Event::Key(key) = event::read()?
        {
            match app.key(key) {
                Ok(true) => return Ok(()),
                Err(e) => app.error = Some(e),
                _ => (),
            }
        }
    }
}
