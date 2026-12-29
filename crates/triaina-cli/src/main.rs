//! Native host. Filesystem and terminal access stay outside the core library.
mod reload;
mod tui;
use reload::{Files, Reload};

use std::{
    collections::BTreeMap,
    env,
    io::{self, BufRead, IsTerminal},
    path::Path,
    process::ExitCode,
    time::{Duration, Instant},
};
use triaina::{
    common::{
        diagnostic::Diagnostic,
        span::{FileId, Span},
        trit::StatefulTrit as T,
    },
    compiler::{
        self, Program,
        ast::{Definition, Located},
        parser::parse_file,
        resolve::import_path,
    },
    runtime::{simulation::Simulation, test_runner::run_test},
    workspace::{PositionEncoding, Workspace},
};

const HELP: &str = "Usage:
  triaina check FILE
  triaina test FILE [--limit TICKS]
  triaina tui FILE [--bench NAME] [--hz N]
  triaina run FILE [--bench NAME] [--ticks N] [--at TICK:KEYVALUE]... [--every-step] [--hz N] [--interactive]

Run emits the initial snapshot at tick -1 and changes after each tick.
Without --ticks, run advances one tick (zero in interactive mode).
Example: triaina run examples/counter.tri --ticks 101 --at 20:t+ --at 45:t0
Use tui or run --interactive for the live dashboard. Type :help for controls.";
type Result<T> = std::result::Result<T, String>;

fn main() -> ExitCode {
    match execute(env::args().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn location(ws: &Workspace, span: Span) -> String {
    let Some(doc) = ws.document(span.source.file) else {
        return "<unknown>".into();
    };
    match doc.position(span.range.start, PositionEncoding::Utf8) {
        Some(p) => format!("{}:{}:{}", doc.path(), p.line + 1, p.character + 1),
        None => doc.path().into(),
    }
}

fn report(ws: &Workspace, d: Diagnostic) -> String {
    let mut text = format!("{}: {:?}: {}", location(ws, d.primary), d.code, d.message);
    for (span, note) in d.related {
        text.push_str(&format!("\n  {}: {note}", location(ws, span)))
    }
    text
}

fn imports(defs: Vec<Located<Definition>>, paths: &mut Vec<String>) {
    for def in defs {
        match def.value {
            Definition::Import(path) => paths.push(path),
            Definition::Namespace(_, v) => imports(v, paths),
            _ => (),
        }
    }
}

fn load(ws: &mut Workspace, file: &str, files: &mut Files) -> Result<FileId> {
    let absolute = std::path::absolute(file).map_err(|e| format!("{file}: {e}"))?;
    let root = absolute.ancestors().last().unwrap_or(Path::new("/"));
    let entry = absolute
        .strip_prefix(root)
        .map_err(|e| e.to_string())?
        .to_str()
        .ok_or("Expected UTF-8 path")?
        .replace('\\', "/");
    let mut pending = vec![entry.clone()];
    while let Some(path) = pending.pop() {
        if ws.lookup(&path).is_some() {
            continue;
        }
        let source = files.read(&root.join(&path))?;
        let id = ws.add_file(&path, source).map_err(|e| format!("{e:?}"))?;
        let doc = ws.document(id).ok_or("Missing source")?;
        let mut paths = Vec::new();
        imports(parse_file(doc).map_err(|e| report(ws, e))?, &mut paths);
        for relative in paths {
            pending.push(
                import_path(&path, &relative)
                    .ok_or_else(|| format!("Invalid import {relative}"))?,
            );
        }
    }
    ws.lookup(&entry)
        .ok_or_else(|| "Missing root document".into())
}

fn number(n: &str) -> Result<u32> {
    n.parse()
        .map_err(|_| format!("Expected an unsigned tick count, got {n}"))
}

fn compile_file(path: &str, files: &mut Files) -> Result<(Workspace, Program)> {
    let mut ws = Workspace::default();
    let file = load(&mut ws, path, files)?;
    let program = compiler::compile(&ws, ws.document(file).ok_or("Missing entry file")?)
        .map_err(|e| report(&ws, e))?;
    Ok((ws, program))
}

fn execute(mut args: impl Iterator<Item = String>) -> Result<()> {
    let command = args.next().unwrap_or_default();
    if matches!(command.as_str(), "--help" | "-h" | "help") {
        println!("{HELP}");
        return Ok(());
    }
    if !matches!(command.as_str(), "run" | "tui" | "check" | "test") {
        return Err(HELP.into());
    }
    let path = args.next().ok_or(HELP)?;
    let mut files = Files::default();
    let (ws, program) = compile_file(&path, &mut files)?;
    match command.as_str() {
        "run" | "tui" => {
            return run(
                ws,
                program,
                Reload::new(path, files),
                args,
                command == "tui",
            );
        }
        "test" => {
            let limit = match args.next().as_deref() {
                Some("--limit") => number(&args.next().ok_or(HELP)?)?,
                None => 1_000_000,
                _ => return Err(HELP.into()),
            };
            if args.next().is_some() {
                return Err(HELP.into());
            }
            if program.tests.is_empty() {
                return Err("No tests found".into());
            }
            let mut failed = 0;
            for (name, plan) in &program.tests {
                match run_test(plan, limit) {
                    Ok(()) => println!("[OK] {name}"),
                    Err(e) => {
                        eprintln!("[FAILED] {name}: {e}");
                        failed += 1
                    }
                }
            }
            if failed > 0 {
                return Err(format!("{failed} test(s) failed"));
            }
        }
        _ => {
            if args.next().is_some() {
                return Err(HELP.into());
            }
            println!(
                "Checked {path} ({} benches, {} tests)",
                program.benches.len(),
                program.tests.len()
            );
        }
    }
    Ok(())
}

fn record(sim: &Simulation, text: &str) -> Result<(String, Vec<T>)> {
    let mut chars = text.chars();
    let key = chars.next().ok_or("Empty input")?;
    let input = sim
        .circuit()
        .inputs()
        .iter()
        .find(|i| i.key == Some(key))
        .ok_or_else(|| format!("Unknown key {key}"))?;
    let value: Vec<_> = chars
        .map(T::from_symbol)
        .collect::<Option<_>>()
        .ok_or("Invalid trit")?;
    if input.width() != value.len() {
        return Err(format!(
            "Expected {} trits for {}",
            input.width(),
            input.name
        ));
    }
    Ok((input.name.clone(), value))
}

const DEFAULT_HZ: u32 = 10;

fn parse_hz(text: &str) -> Result<u32> {
    text.trim()
        .parse::<u32>()
        .ok()
        .filter(|n| (1..=1_000_000_000).contains(n))
        .ok_or_else(|| "Expected a whole number from 1 to 1000000000 Hz".into())
}

struct Host {
    ws: Workspace,
    bench: String,
    reload: Reload,
    schedule: Vec<(u32, String)>,
    sim: Simulation,
    previous: Vec<Vec<T>>,
    events: BTreeMap<u32, Vec<(String, Vec<T>)>>,
    hz: Option<u32>,
    last_start: Option<Instant>,
    every: bool,
    faults: Vec<usize>,
}
impl Host {
    fn interval(&self, continuous: bool) -> Option<Duration> {
        self.hz
            .or(continuous.then_some(DEFAULT_HZ))
            .map(|hz| Duration::from_nanos(1_000_000_000u64.div_ceil(hz.into())))
    }

    fn rate_command(&mut self, rate: Option<u32>) -> String {
        if let Some(hz) = rate {
            self.hz = Some(hz);
        }
        match self.hz {
            Some(hz) => format!("Tick rate: {hz} Hz"),
            None => format!("Playback: {DEFAULT_HZ} Hz · manual advances unpaced"),
        }
    }

    fn list_io(&mut self) {
        let tick = self.sim.completed_tick();
        for (input, value) in self.sim.connected_inputs() {
            if let Some(key) = input.key {
                let text: String = value.into_iter().map(T::symbol).collect();
                println!("{tick} input {} [{key}] {text}", input.name);
            }
        }
        self.show(true);
    }

    fn show(&mut self, force: bool) {
        let now = self.sim.outputs();
        let tick = self.sim.completed_tick();
        for (i, value) in now.iter().enumerate() {
            if force || self.every || self.previous.get(i) != Some(value) {
                let text: String = value.iter().map(|t| t.symbol()).collect();
                println!("{tick} {} {text}", self.sim.circuit().outputs()[i].label);
            }
        }
        self.previous = now;
        let mut faults = vec![];
        for (id, drivers) in self.sim.faults() {
            if force || self.faults.binary_search(&id).is_err() {
                let sources = drivers
                    .into_iter()
                    .map(|s| location(&self.ws, s))
                    .collect::<Vec<_>>()
                    .join(", ");
                eprintln!("tick {tick}: fault on net {id}, drivers at {sources}");
            }
            faults.push(id);
        }
        self.faults = faults;
    }
    fn tick(&mut self) -> Result<()> {
        let tick =
            u32::try_from(self.sim.completed_tick() + 1).map_err(|_| "Tick limit reached")?;
        if let Some(records) = self.events.get(&tick) {
            for (name, value) in records {
                self.sim.set_input(name, value)?;
            }
        }
        self.sim.step();
        Ok(())
    }

    fn advance(&mut self, n: u32) -> Result<()> {
        for _ in 0..n {
            if let Some(interval) = self.interval(false) {
                if let Some(start) = self.last_start {
                    std::thread::sleep(interval.saturating_sub(start.elapsed()));
                }
                self.last_start = Some(Instant::now());
            }
            self.tick()?;
            self.show(false);
        }
        Ok(())
    }
}

fn run(
    ws: Workspace,
    program: Program,
    reload: Reload,
    mut args: impl Iterator<Item = String>,
    dashboard: bool,
) -> Result<()> {
    let (mut bench, mut ticks, mut every, mut interactive) = (None, None, false, dashboard);
    let mut hz = None;
    let mut raw = vec![];
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bench" => bench = Some(args.next().ok_or(HELP)?),
            "--ticks" => ticks = Some(number(&args.next().ok_or(HELP)?)?),
            "--every-step" => every = true,
            "--hz" => hz = Some(parse_hz(&args.next().ok_or(HELP)?)?),
            "--interactive" => interactive = true,
            "--at" => {
                let event = args.next().ok_or(HELP)?;
                let (tick, text) = event.split_once(':').ok_or(HELP)?;
                raw.push((number(tick)?, text.to_owned()));
            }
            _ => return Err(format!("Unknown option {arg}\n{HELP}")),
        }
    }
    let benches = &program.benches;
    let (name, circuit) = match bench {
        Some(n) => benches
            .get_key_value(&n)
            .ok_or_else(|| format!("Unknown bench {n}"))?,
        None if benches.len() == 1 => benches.first_key_value().unwrap(),
        None if benches.is_empty() => return Err("No benches found".into()),
        _ => {
            return Err(format!(
                "Select --bench from {:?}",
                benches.keys().collect::<Vec<_>>()
            ));
        }
    };
    let ticks = ticks.unwrap_or(if interactive { 0 } else { 1 });
    let mut host = Host {
        ws,
        bench: name.clone(),
        reload,
        schedule: raw,
        sim: Simulation::new(circuit.clone()),
        events: BTreeMap::new(),
        hz,
        last_start: None,
        every,
        previous: vec![],
        faults: vec![],
    };
    for (tick, text) in &host.schedule {
        let event = record(&host.sim, text)?;
        if !interactive && *tick >= ticks {
            return Err(format!(
                "Event at tick {tick} is outside the requested {ticks} ticks"
            ));
        }
        host.events.entry(*tick).or_default().push(event);
    }
    if interactive && io::stdin().is_terminal() && io::stdout().is_terminal() {
        return tui::run(host, ticks);
    }
    if dashboard {
        return Err(
            "The dashboard needs a terminal. Use run --interactive for piped commands.".into(),
        );
    }
    host.show(true);
    host.advance(ticks)?;
    if interactive {
        interactive_session(&mut host)?;
    }
    Ok(())
}

fn show_help(host: &Host) {
    eprintln!(
        "Interactive commands
  :step or :s        Advance one tick
  :advance N or :N   Advance N ticks
  :show or :ls       Show connected inputs and outputs without advancing
  :hz [N]            Show the tick rate or set it to N Hz
  :reload            Recompile and restart the selected bench
  :watch             Toggle automatic reload on file changes
  :reset or :r       Return to tick -1 and clear pending manual inputs
  :help or :?        Show this menu
  :quit or :q        Exit"
    );
    if !host.every {
        eprintln!(
            "Only changed outputs print automatically. Use :ls to inspect inputs and outputs."
        );
    }
    for input in host.sim.circuit().inputs() {
        if let Some(key) = input.key {
            eprintln!(
                "  {key}{}    Set {} on the next tick (key {key:?}, width {}, symbols -0+uez)",
                if input.width() <= 16 {
                    "+".repeat(input.width())
                } else {
                    "<value>".into()
                },
                input.name,
                input.width()
            );
        }
    }
}

enum Command {
    Help,
    Advance(u32),
    Hz(Option<u32>),
    Show,
    Reset,
    Reload,
    Watch,
    Graph,
    Quit,
    Input(String, Vec<T>),
}

fn parse_command(sim: &Simulation, line: &str) -> Result<Command> {
    if let Some(command) = line.strip_prefix(':') {
        if let Ok((name, value)) = record(sim, line) {
            return Ok(Command::Input(name, value));
        }
        return match command.trim() {
            "help" | "?" => Ok(Command::Help),
            "step" | "s" => Ok(Command::Advance(1)),
            "show" | "ls" => Ok(Command::Show),
            "quit" | "q" => Ok(Command::Quit),
            "hz" => Ok(Command::Hz(None)),
            s if s.starts_with("hz ") => parse_hz(&s[3..]).map(|n| Command::Hz(Some(n))),
            "reload" => Ok(Command::Reload),
            "graph" => Ok(Command::Graph),
            "watch" => Ok(Command::Watch),
            "reset" | "r" => Ok(Command::Reset),
            "advance" => Err("Usage: :advance N (for example, :advance 10)".into()),
            s if s.starts_with("advance ")
                || (!s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())) =>
            {
                number(s.strip_prefix("advance ").unwrap_or(s).trim()).map(Command::Advance)
            }
            _ => Err(format!("Unknown command {line}. Type :help for commands.")),
        };
    }
    record(sim, line).map(|(name, value)| Command::Input(name, value))
}

fn interactive_session(host: &mut Host) -> Result<()> {
    // Keep monitoring imports even when a pipe has no commands ready.
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    loop {
        if host.reload.poll(Instant::now()) {
            reload_session(host);
        }
        let line = if host.reload.watching() {
            match rx.recv_timeout(reload::POLL) {
                Ok(line) => line,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => break,
            }
        } else {
            let Ok(line) = rx.recv() else { break };
            line
        }
        .map_err(|e| e.to_string())?;
        if line.is_empty() {
            continue;
        }
        match parse_command(&host.sim, &line) {
            Ok(Command::Advance(n)) => host.advance(n)?,
            Ok(Command::Input(name, value)) => host.sim.set_input(&name, &value)?,
            Ok(Command::Hz(rate)) => eprintln!("{}", host.rate_command(rate)),
            Ok(Command::Help) => show_help(host),
            Ok(Command::Graph) => eprintln!("Use triaina tui FILE for the graphical viewer."),
            Ok(Command::Watch) => eprintln!("{}", host.reload.toggle()),
            Ok(Command::Reload) => reload_session(host),
            Ok(Command::Reset) => {
                host.sim.reset();
                host.show(true);
            }
            Ok(Command::Show) => host.list_io(),
            Ok(Command::Quit) => break,
            Err(e) => eprintln!("{e}"),
        }
    }
    Ok(())
}

fn reload_session(host: &mut Host) {
    match host.reload() {
        Ok(()) => {
            eprintln!("Reloaded {}", host.bench);
            host.show(true);
        }
        Err(e) => eprintln!("Reload failed · keeping current simulation: {e}"),
    }
}
