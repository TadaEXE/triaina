pub(super) mod graph;
use super::{App, Overlay};
use ratatui::{
    prelude::*,
    widgets::{Block, BorderType, Clear, Paragraph, Wrap},
};

const BG: Color = Color::Rgb(14, 19, 29);
const SURFACE: Color = Color::Rgb(22, 30, 44);
const LINE: Color = Color::Rgb(57, 73, 95);
const MUTED: Color = Color::Rgb(151, 169, 193);
const TEXT: Color = Color::Rgb(230, 237, 246);
const MINT: Color = Color::Rgb(78, 225, 182);
const BLUE: Color = Color::Rgb(122, 184, 255);
const GOLD: Color = Color::Rgb(255, 201, 109);
const RED: Color = Color::Rgb(255, 119, 135);

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { '�' } else { c })
        .collect()
}
fn tone(c: char) -> Color {
    match c {
        '+' => MINT,
        '-' => BLUE,
        '0' => TEXT,
        'e' => RED,
        'u' => GOLD,
        'z' => Color::LightMagenta,
        _ => MUTED,
    }
}
fn panel(title: &str, detail: String) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(LINE)
        .title(format!(" {title} ").fg(TEXT).bold())
        .title(Line::from(format!(" {detail} ").fg(MUTED)).right_aligned())
}
fn put(f: &mut Frame, r: Rect, line: impl Into<Line<'static>>) {
    if !r.is_empty() {
        f.render_widget(line.into(), r)
    }
}
fn header(f: &mut Frame, r: Rect, app: &App) {
    let tick = app.host.sim.completed_tick();
    let faults = app.host.faults.len();
    let (state, color) = if app.running {
        ("▶ RUNNING".to_owned(), MINT)
    } else if app.remaining > 0 {
        (format!("▶ {} LEFT", app.remaining), BLUE)
    } else {
        ("Ⅱ PAUSED".into(), GOLD)
    };
    let mut right = vec![];
    if app.host.reload.watching() {
        right.push(" WATCH ".fg(BG).bg(BLUE).bold());
    }
    if faults > 0 {
        right.push(
            format!(" {faults} FAULT{} ", if faults == 1 { "" } else { "S" })
                .fg(BG)
                .bg(RED)
                .bold(),
        );
    }
    if r.width >= 76 {
        let hz = app.host.hz.unwrap_or(crate::DEFAULT_HZ);
        right.push(format!("  {hz} Hz  ").fg(MUTED));
    }
    right.push(format!(" {state} ").fg(color).bg(SURFACE).bold());
    right.push(format!("  TICK {tick} ").fg(TEXT).bold());
    let right = Line::from(right);
    let [left, end] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(right.width() as u16)]).areas(r);
    put(
        f,
        left,
        Line::from(vec![
            " Ψ TRIAINA ".fg(BG).bg(MINT).bold(),
            "  /  ".fg(MUTED),
            clean(&app.host.bench).fg(TEXT).bold(),
        ]),
    );
    put(f, end, right.right_aligned());
}
fn signals(f: &mut Frame, r: Rect, app: &App) {
    let visible = r.height.saturating_sub(3) as usize;
    let n = app.signals.len();
    let start = app.offset.min(n.saturating_sub(visible));
    let detail = if n > visible {
        format!("{}–{} / {n}  PgUp PgDn", start + 1, start + visible)
    } else {
        format!("{n} connected")
    };
    let block = panel("SIGNALS", detail);
    let inner = block.inner(r);
    f.render_widget(block, r);
    if n == 0 {
        put(f, inner, " No connected inputs or outputs".fg(MUTED));
        return;
    }
    let wide = inner.width >= 62;
    let max_value = app.signals.iter().map(|s| s.value.len()).max().unwrap_or(1);
    let value_width = max_value.clamp(7, if wide { 15 } else { 9 }) as u16;
    let columns = Layout::horizontal([
        Constraint::Length(6),
        Constraint::Length(if wide { 20 } else { 12 }),
        Constraint::Length(value_width + 1),
        Constraint::Length(value_width + 1),
        Constraint::Min(0),
    ]);
    let mut rows = inner.rows();
    let Some(top) = rows.next() else { return };
    let [kind, name, now, next, wave] = columns.areas(top);
    for (area, title) in [
        (kind, " I/O"),
        (name, "SIGNAL"),
        (now, "VALUE"),
        (next, "NEXT"),
    ] {
        put(f, area, title.fg(MUTED).bold());
    }
    if wave.width >= 10 {
        put(f, wave, Line::from("TRACE  → ".fg(MUTED)).right_aligned());
    }
    for (row, signal) in rows.zip(app.signals.iter().skip(start)) {
        let [kind, name, now, next, wave] = columns.areas(row);
        let tag = if signal.key.is_some() {
            " IN".fg(BLUE)
        } else {
            " OUT".fg(MINT)
        };
        put(f, kind, tag.bold());
        let mut label = vec![];
        if let Some(key) = signal.key {
            label.push(clean(&format!("[{key}] ")).fg(BLUE));
        }
        label.push(clean(&signal.name).fg(TEXT));
        put(f, name, Line::from(label));
        let format_value = |v: &str| {
            let cap = value_width as usize;
            let mut cells: Vec<_> = v
                .chars()
                .take(if v.len() > cap { cap - 1 } else { cap })
                .map(|c| c.to_string().fg(tone(c)).bold())
                .collect();
            if v.len() > cap {
                cells.push("…".fg(MUTED))
            }
            Line::from(cells)
        };
        put(f, now, format_value(&signal.value));
        if let Some(v) = &signal.queued {
            put(f, next, format_value(v));
        } else {
            put(f, next, "·".fg(LINE));
        }
        if wave.width >= 10 {
            let width = wave.width.saturating_sub(1) as usize;
            let mut marks = vec![
                "·".repeat(width.saturating_sub(signal.history.len()))
                    .fg(LINE),
            ];
            marks.extend(
                signal
                    .history
                    .iter()
                    .skip(signal.history.len().saturating_sub(width))
                    .map(|&c| {
                        let mark = match c {
                            '+' => "▀",
                            '-' => "▄",
                            '0' => "─",
                            'u' => "?",
                            'z' => "z",
                            'e' => "×",
                            '◆' => "◆",
                            _ => "·",
                        };
                        mark.fg(tone(c))
                    }),
            );
            put(f, wave, Line::from(marks).right_aligned());
        }
    }
}

fn activity(f: &mut Frame, r: Rect, app: &App) {
    let detail = if app.log_offset > 0 {
        format!("{} older", app.log_offset)
    } else if app.host.every {
        "every tick".into()
    } else {
        "latest first".into()
    };
    let block = panel("ACTIVITY", detail);
    let inner = block.inner(r);
    f.render_widget(block, r);
    for (i, (row, entry)) in inner
        .rows()
        .zip(app.log.iter().skip(app.log_offset))
        .enumerate()
    {
        let color = if entry.fault {
            RED
        } else if i == 0 {
            TEXT
        } else {
            MUTED
        };
        put(
            f,
            row,
            Line::from(vec![
                format!(" {:>5}  ", entry.tick).fg(if i == 0 { MINT } else { MUTED }),
                clean(&entry.message).fg(color),
            ]),
        );
    }
}

fn editor(f: &mut Frame, r: Rect, app: &App) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(if app.error.is_some() { RED } else { MINT })
        .bg(SURFACE);
    let inner = block.inner(r);
    f.render_widget(block, r);
    let [prompt, text] =
        Layout::horizontal([Constraint::Length(3), Constraint::Min(0)]).areas(inner);
    put(f, prompt, " › ".fg(MINT).bold());
    let input = &app.editor;
    let width = Line::from(&input.text[..input.cursor]).width();
    let shift = width.saturating_sub(text.width.saturating_sub(1) as usize);
    if input.text.is_empty() {
        let sample = app.signals.iter().find_map(|s| {
            s.key
                .filter(|k| !k.is_control() && s.value.len() <= 12)
                .map(|k| format!("{k}{}", "+".repeat(s.value.len())))
        });
        put(
            f,
            text,
            format!(
                "{}:s to step   :10 to advance   :help",
                sample.map_or(String::new(), |s| format!("{s} to set input   "))
            )
            .fg(MUTED),
        );
    } else {
        f.render_widget(
            Paragraph::new(input.text.as_str())
                .fg(TEXT)
                .scroll((0, shift as u16)),
            text,
        );
    }
    if app.overlay.is_none() {
        f.set_cursor_position((text.x + (width - shift) as u16, text.y));
    }
}

fn controls(f: &mut Frame, r: Rect) {
    let block = panel("CONTROLS", "F1".into());
    let inner = block.inner(r);
    f.render_widget(block, r);
    for (row, (key, description)) in inner.rows().zip([
        (":s", "Step one tick"),
        (":10", "Advance ten"),
        (":hz N", "Set tick rate"),
        (":ls", "Inspect all values"),
        (":r", "Reset"),
        (":?", "Help"),
        (":q", "Quit"),
    ]) {
        put(
            f,
            row,
            Line::from(vec![
                format!(" {key:<6}").fg(BLUE).bold(),
                description.fg(TEXT),
            ]),
        );
    }
    if inner.height >= 9 {
        put(
            f,
            inner.rows().nth(7).unwrap(),
            Line::from(vec![
                " ▀ +    ".fg(MINT),
                "─ 0    ".fg(TEXT),
                "▄ −".fg(BLUE),
            ]),
        );
        put(
            f,
            inner.rows().nth(8).unwrap(),
            Line::from(vec![
                " ? u    ".fg(GOLD),
                "z z    ".fg(Color::LightMagenta),
                "× e".fg(RED),
            ]),
        );
    }
}

fn popup(f: &mut Frame, app: &App, title: &str, lines: Vec<Line<'static>>) {
    let r = f.area();
    let w = r.width.min(76);
    let h = r.height.min(21);
    let popup = Rect::new((r.width - w) / 2, (r.height - h) / 2, w, h);
    f.render_widget(Clear, popup);
    let block = panel(title, "↑↓ scroll   Esc close".into()).border_style(MINT);
    let inner = block.inner(popup);
    let mut text = Vec::new();
    for line in lines {
        if line.width() <= inner.width as usize {
            text.push(line);
            continue;
        }
        let mut row = String::new();
        let mut cells = 0;
        for c in line.to_string().chars() {
            let width = if c.is_ascii() {
                1
            } else {
                Span::raw(c.to_string()).width()
            };
            if cells + width > inner.width as usize {
                text.push(Line::from(std::mem::take(&mut row)));
                cells = 0;
            }
            cells += width;
            row.push(c);
        }
        text.push(Line::from(row));
    }
    let skip = (app.scroll as usize).min(text.len().saturating_sub(inner.height as usize));
    f.render_widget(
        Paragraph::new(text)
            .fg(TEXT)
            .bg(SURFACE)
            .scroll((skip as u16, 0))
            .block(block),
        popup,
    );
}

fn inspect(f: &mut Frame, app: &App) {
    let mut lines = vec![Line::from(
        format!(
            " Tick {}   ·   committed values",
            app.host.sim.completed_tick()
        )
        .fg(MINT),
    )];
    for signal in &app.signals {
        let tag = signal
            .key
            .map_or_else(|| "OUT".into(), |k| clean(&format!("IN [{k}]")));
        lines.push(Line::from(
            format!(
                " {tag}  {}   ·   width {}",
                clean(&signal.name),
                signal.value.len()
            )
            .fg(BLUE),
        ));
        lines.push(format!(" {}", signal.value).into());
        if let Some(value) = &signal.queued {
            lines.push(format!(" Next  {value}").fg(GOLD).into());
        }
    }
    for (id, drivers) in app.host.sim.faults() {
        lines.push(Line::from(format!(" Fault on net {id}").fg(RED)));
        for driver in drivers {
            lines.push(clean(&super::location(&app.host.ws, driver)).into())
        }
    }
    if let Some(message) = &app.host.reload.diagnostic {
        lines.insert(0, Line::from(clean(message).fg(RED)));
    }
    popup(f, app, "INSPECT", lines);
}

fn help(f: &mut Frame, app: &App) {
    let mut lines = vec![
        Line::from(" Simulation".fg(MINT).bold()),
        " Tab    :s   :step           Advance one tick".into(),
        "        :10  :advance 10     Advance ten ticks".into(),
        " :hz    :hz 50               Show rate or set 50 Hz".into(),
        " Space / F5                  Run or pause".into(),
        "        :ls  :show           Inspect signals".into(),
        "        :r   :reset          Restore tick -1".into(),
        " F2     :graph               Toggle live circuit graph".into(),
        "        :reload              Recompile and restart".into(),
        "        :watch               Toggle automatic reload".into(),
        "        :q   :quit           Exit".into(),
        " ↑ ↓  Command history    PgUp PgDn  Scroll signals".into(),
        " Shift + PgUp PgDn  Scroll activity".into(),
        Line::from(
            " Inputs · type a key and its trits, then Enter"
                .fg(BLUE)
                .bold(),
        ),
    ];
    let keys = app
        .host
        .sim
        .circuit()
        .inputs()
        .iter()
        .filter_map(|i| {
            i.key
                .map(|k| clean(&format!("{k} = {} [{}]", i.name, i.width())))
        })
        .collect::<Vec<_>>();
    lines.push(
        format!(
            " {}",
            if keys.is_empty() {
                "No manual inputs".into()
            } else {
                keys.join("   ")
            }
        )
        .into(),
    );
    lines.push(" Values apply on the next step. Input symbols: -0+uez".into());
    lines.push(Line::from(" Trace · newest at right".fg(MINT).bold()));
    lines.push(" ▀ +    ─ 0    ▄ -    ? unknown    z released".into());
    lines.push(" × fault    ◆ vector changed    · unchanged".into());
    popup(f, app, "HELP", lines);
}

pub(super) fn draw(f: &mut Frame, app: &App) {
    let r = f.area();
    f.render_widget(Block::default().bg(BG).fg(TEXT), r);
    if r.width < 42 || r.height < 13 {
        f.render_widget(
            Paragraph::new("Triaina · Resize to 42 × 13 or larger. Ctrl+C exits.")
                .wrap(Wrap { trim: true })
                .fg(GOLD),
            r,
        );
        return;
    }
    let signal_height = (app.signals.len() + 3).clamp(5, (r.height as usize - 8).max(5)) as u16;
    let [top, io, log, status, command, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(signal_height),
        Constraint::Min(2),
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Length(1),
    ])
    .areas(r);
    header(f, top, app);
    if let Some(graph) = &app.graph {
        graph::draw(f, io.union(log), &app.host, graph);
    } else {
        signals(f, io, app);
        if log.width >= 76 && log.height >= 8 {
            let [activity_area, guide] =
                Layout::horizontal([Constraint::Min(0), Constraint::Length(29)]).areas(log);
            activity(f, activity_area, app);
            controls(f, guide);
        } else {
            activity(f, log, app);
        }
    }
    if let Some(err) = &app.error {
        put(f, status, format!(" ! {}", clean(err)).fg(RED));
    } else if let Some(err) = &app.host.reload.diagnostic {
        put(
            f,
            status,
            format!(" ! Reload failed (:ls)  {}", clean(err)).fg(RED),
        );
    } else if app.graph.is_some() {
        put(
            f,
            status,
            " ↑↓ select   → follow   ← back   F2 dashboard".fg(BLUE),
        );
    } else if let Some((tick, _)) = app
        .host
        .events
        .iter()
        .find(|(t, _)| i64::from(**t) > app.host.sim.completed_tick())
    {
        put(
            f,
            status,
            format!(" Next scheduled input   TICK {tick}").fg(GOLD),
        );
    } else {
        put(
            f,
            status,
            " Type a command or input and press Enter".fg(MUTED),
        );
    }
    editor(f, command, app);
    let play_key = if app
        .host
        .sim
        .circuit()
        .inputs()
        .iter()
        .any(|i| i.key == Some(' '))
    {
        " F5 "
    } else {
        " Space "
    };
    let mut hints = vec![];
    for (key, action) in [
        (" Tab ", "Step"),
        (
            play_key,
            if app.running || app.remaining > 0 {
                "Pause"
            } else {
                "Run"
            },
        ),
        (" F1 ", "Help"),
        (" :q ", "Quit"),
        (
            " F2 ",
            if app.graph.is_some() {
                "Dashboard"
            } else {
                "Graph"
            },
        ),
        (
            " ↑↓ ",
            if app.graph.is_some() {
                "Select"
            } else {
                "History"
            },
        ),
        (" :r ", "Reset"),
    ] {
        hints.push(key.fg(BLUE).bold());
        hints.push(format!("{action}  ").fg(MUTED));
    }
    put(f, footer, Line::from(hints));
    match app.overlay {
        Some(Overlay::Help) => help(f, app),
        Some(Overlay::Signals) => inspect(f, app),
        None => (),
    }
}
