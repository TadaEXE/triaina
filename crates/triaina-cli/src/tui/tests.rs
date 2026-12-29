use super::*;
use ratatui::{Terminal, backend::TestBackend};
use triaina::{compiler::compile, runtime::simulation::Simulation, workspace::Workspace};

fn workspace(source: &str) -> Workspace {
    let mut ws = Workspace::default();
    ws.add_file("test.tri", source.to_owned()).unwrap();
    ws
}
fn app(ws: Workspace) -> App {
    let program = compile(&ws, ws.document(ws.lookup("test.tri").unwrap()).unwrap()).unwrap();
    let circuit = program.benches.first_key_value().unwrap().1.clone();
    App::new(
        Host {
            ws,
            bench: "count".into(),
            reload: crate::Reload::new("test.tri".into(), crate::Files::default()),
            schedule: vec![],
            sim: Simulation::new(circuit),
            previous: vec![],
            events: Default::default(),
            hz: None,
            last_start: None,
            every: false,
            faults: vec![],
        },
        0,
    )
}

fn press(app: &mut App, key: KeyCode) -> bool {
    app.key(KeyEvent::new(key, KeyModifiers::NONE)).unwrap()
}

fn submit(app: &mut App, text: &str) -> bool {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
    press(app, KeyCode::Enter)
}

fn screen(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| view::draw(frame, app)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

const COUNTER: &str = include_str!("../../../../examples/counter.tri");

#[test]
fn queued_input_step_and_inspection() {
    let ws = workspace(COUNTER);
    let mut a = app(ws);
    let first = screen(&a, 96, 24);
    for label in [
        "TRIAINA",
        "PAUSED",
        "TICK -1",
        "SIGNALS",
        "[t] t_key",
        "ACTIVITY",
        "CONTROLS",
    ] {
        assert!(first.contains(label), "{label}");
    }
    submit(&mut a, "t+");
    assert_eq!(a.signals[0].value, "0");
    assert_eq!(a.signals[0].queued.as_deref(), Some("+"));
    press(&mut a, KeyCode::Tab);
    a.update().unwrap();
    assert_eq!(a.signals[0].value, "+");
    assert!(a.signals[0].queued.is_none());
    submit(&mut a, ":25");
    while a.remaining > 0 {
        a.update().unwrap();
    }
    assert_eq!(a.host.sim.completed_tick(), 25);
    assert_eq!(a.signals[1].value, "+");
    submit(&mut a, ":ls");
    assert!(screen(&a, 80, 24).contains("INSPECT"));
    press(&mut a, KeyCode::Esc);
    submit(&mut a, ":r");
    assert_eq!(a.signals[1].history.len(), 1);
    assert!(submit(&mut a, ":q"));
}

#[test]
fn playback_and_help_are_interruptible() {
    let ws = workspace(COUNTER);
    let mut a = app(ws);
    press(&mut a, KeyCode::Char(' '));
    assert!(a.running);
    a.update().unwrap();
    press(&mut a, KeyCode::F(1));
    assert!(!a.running);
    assert!(screen(&a, 80, 25).contains("HELP"));
    press(&mut a, KeyCode::Esc);
    submit(&mut a, ":1000000");
    press(&mut a, KeyCode::F(5));
    assert_eq!(a.remaining, 0);
    assert!(screen(&a, 33, 10).contains("Resize"));
    assert!(screen(&a, 42, 13).contains("SIGNALS"));
}

#[test]
fn faults_and_wide_buses_have_an_untruncated_inspector() {
    let ws = workspace(
        r#"bench("conflict") { output("wide") bus;
        '0000000000000000000' >> bus; '+000000000000000000' >> bus;
    }"#,
    );
    let mut a = app(ws);
    assert!(screen(&a, 80, 24).contains("1 FAULT"));
    submit(&mut a, ":show");
    let details = screen(&a, 80, 24);
    assert!(details.contains("e000000000000000000"));
    assert!(details.contains("test.tri:2:"));
}

#[test]
fn unicode_command_history_preserves_partial_input() {
    let mut editor = Editor::default();
    for c in "⚡+".chars() {
        editor.edit(KeyCode::Char(c))
    }
    editor.edit(KeyCode::Left);
    editor.edit(KeyCode::Backspace);
    assert_eq!(editor.submit(), "+");
    editor.edit(KeyCode::Char(':'));
    editor.edit(KeyCode::Up);
    assert_eq!(editor.text, "+");
    editor.edit(KeyCode::Down);
    assert_eq!(editor.text, ":");
}

#[test]
fn changing_hz_preserves_playback_and_tick() {
    let ws = workspace(COUNTER);
    let mut a = app(ws);
    submit(&mut a, ":hz");
    assert_eq!(a.host.interval(false), None);
    assert_eq!(a.host.interval(true), Some(Duration::from_millis(100)));
    press(&mut a, KeyCode::F(5));
    submit(&mut a, ":hz 50");
    assert!(a.running);
    assert_eq!(a.host.interval(true), Some(Duration::from_millis(20)));
    assert_eq!(a.host.sim.completed_tick(), -1);
    assert!(screen(&a, 96, 24).contains("50 Hz"));
    submit(&mut a, ":hz");
    assert_eq!(a.log.front().unwrap().message, "Tick rate: 50 Hz");
    for invalid in [":hz 0", ":hz 1.5", ":hz 1000000001", ":hz abc"] {
        assert!(parse_command(&a.host.sim, invalid).is_err());
    }
    assert_eq!(a.host.hz, Some(50));
}

#[test]
fn graph_tracks_feedback_without_pausing_or_losing_commands() {
    let mut a = app(workspace(COUNTER));
    submit(&mut a, ":graph");
    let display = screen(&a, 100, 24);
    for label in [
        "GRAPH",
        "ff.counter_logic",
        "ff.state",
        "CLK",
        "sys_clk",
        "OUT Q",
        "t_key",
        "RESOLVED",
    ] {
        assert!(display.contains(label), "{label}");
    }
    press(&mut a, KeyCode::Right);
    assert_ne!(display, screen(&a, 100, 24));
    press(&mut a, KeyCode::Left);
    assert_eq!(display, screen(&a, 100, 24));
    submit(&mut a, "t+");
    submit(&mut a, ":26");
    while a.remaining > 0 {
        a.update().unwrap();
    }
    assert!(screen(&a, 100, 24).contains("TICK 25"));
    assert_eq!(a.signals[1].value, "+");
    assert!(screen(&a, 42, 13).contains("GRAPH"));
    press(&mut a, KeyCode::F(2));
    assert!(screen(&a, 100, 24).contains("SIGNALS"));
}

#[test]
fn graph_keeps_distinct_drives_and_resolved_bus_values() {
    let mut a = app(workspace(
        r#"bench("conflict") {
        input('a','z+') a; input('b','0-') b;
        output("bus") out_bus; a >> out_bus; b >> out_bus;
    }"#,
    ));
    submit(&mut a, ":graph");
    let display = screen(&a, 100, 24);
    for label in [
        "z IN", "0 IN", "+ IN", "- IN", "N0 0", "N1 e", "bus[1]", "bus[0]",
    ] {
        assert!(display.contains(label), "{label}");
    }
}

#[test]
fn reload_replaces_only_a_valid_bench_and_refreshes_the_import_watch_set() {
    use crate::{Files, Reload, compile_file, reload::POLL};
    use std::{fs, time::SystemTime};
    let unique = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("triaina-{}-{unique}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("main.tri");
    let gate = dir.join("logic.tri");
    let main = r#"import "logic.tri";
        bench("count") { input('t') t; output("Q") q; t >> drive >> q; }"#;
    fs::write(&path, main).unwrap();
    fs::write(&gate, "gate(1) drive { (_) >> +; }").unwrap();
    let mut files = Files::default();
    let entry = path.to_str().unwrap();
    let (ws, _) = compile_file(entry, &mut files).unwrap();
    let mut a = app(workspace(COUNTER));
    a.host.ws = ws;
    a.host.reload = Reload::new(entry.into(), files);
    a.host.schedule.push((0, "t+".into()));
    submit(&mut a, ":hz 50");
    submit(&mut a, ":graph");
    submit(&mut a, ":reload");
    assert!(screen(&a, 100, 24).contains("drive"));
    submit(&mut a, ":s");
    a.update().unwrap();
    assert_eq!(a.host.sim.completed_tick(), 0);
    assert_eq!(a.signals[0].value, "+");
    submit(&mut a, ":watch");
    assert!(screen(&a, 100, 24).contains("WATCH"));

    let mut now = Instant::now();
    let mut after_save = |a: &mut App| {
        now += POLL;
        assert!(!a.host.reload.poll(now));
        now += POLL;
        assert!(a.host.reload.poll(now));
        a.execute(Command::Reload).unwrap();
        now += POLL;
        assert!(!a.host.reload.poll(now));
    };
    fs::write(&gate, "gate(").unwrap();
    after_save(&mut a);
    assert!(screen(&a, 100, 24).contains("Reload failed"));
    assert_eq!(a.host.sim.completed_tick(), 0);
    assert_eq!(a.signals[1].value, "+");
    fs::write(&gate, "gate(1) drive { (_) >> -; }").unwrap();
    after_save(&mut a);
    assert!(a.host.reload.diagnostic.is_none());
    assert_eq!(a.host.hz, Some(50));
    assert_eq!(a.host.sim.completed_tick(), -1);
    a.host.tick().unwrap();
    assert_eq!(a.host.sim.outputs()[0][0], T::Negative);
    fs::write(&path, main.replace("logic.tri", "new.tri")).unwrap();
    after_save(&mut a);
    assert!(a.host.reload.diagnostic.is_some());
    let new_gate = dir.join("new.tri");
    fs::write(&new_gate, "gate(1) drive { (_) >> 0; }").unwrap();
    after_save(&mut a);
    assert!(a.host.reload.diagnostic.is_none());
    fs::remove_file(gate).unwrap();
    assert!(!a.host.reload.poll(now + POLL));
    assert!(!a.host.reload.poll(now + POLL * 2));
    submit(&mut a, ":watch");
    fs::write(
        &path,
        main.replace("count", "other")
            .replace("logic.tri", "new.tri"),
    )
    .unwrap();
    assert!(!a.host.reload.poll(now + POLL * 3));
    submit(&mut a, ":reload");
    assert!(
        a.host
            .reload
            .diagnostic
            .as_deref()
            .unwrap()
            .contains("no longer exists")
    );
    fs::remove_file(path).unwrap();
    fs::remove_file(new_gate).unwrap();
    fs::remove_dir(dir).unwrap();
}
