use triaina::{
    common::{diagnostic::Diagnostic, trit::StatefulTrit::*},
    compiler::{Program, compile},
    runtime::{simulation::Simulation, test_runner::run_test},
    workspace::Workspace,
};

fn build(text: &str) -> Result<Program, Diagnostic> {
    let mut ws = Workspace::default();
    let id = ws.add_file("root.tri", text.into()).unwrap();
    compile(&ws, ws.document(id).unwrap())
}
fn sim(text: &str) -> Simulation {
    Simulation::new(build(text).unwrap().benches["demo"].clone())
}

#[test]
fn language_examples_compile_and_tests_pass() {
    let source = include_str!("../README.md")
        .split("```tri\n")
        .skip(1)
        .map(|s| s.split_once("```").unwrap().0)
        .collect::<Vec<_>>()
        .join("\n");
    let program = build(&source).unwrap();
    assert_eq!(program.tests.len(), 2);
    for plan in program.tests.values() {
        run_test(plan, 101).unwrap();
    }
    assert!(run_test(&program.tests["counter steps"], 100).is_err());
}

#[test]
fn transparent_fanout_shorts_release_and_reset() {
    let mut s = sim(r#"bench("demo"){
        input('a',+) a; input('b',z) b;
        output("x") x; output("y") y;
        a >> x; a >> y; b >> y;
    }"#);
    assert_eq!(s.completed_tick(), -1);
    assert_eq!(s.outputs(), vec![vec![Positive]; 2]);
    s.set_input("b", &[Negative]).unwrap();
    s.step();
    assert_eq!(s.outputs(), vec![vec![Error]; 2]);
    assert_eq!(s.faults().next().unwrap().1.len(), 2);
    s.set_input("b", &[HighZ]).unwrap();
    s.step();
    assert_eq!(s.faults().count(), 0);
    s.reset();
    assert_eq!(s.completed_tick(), -1);
    assert_eq!(s.outputs(), vec![vec![Positive]; 2]);
}

#[test]
fn clock_samples_sources_before_simultaneous_gate_commit() {
    let mut s = sim(r#"
    gate(1) pass { (+) >> +; (-) >> -; (0) >> 0; }
    bench("demo") with(register(-) direct, register(-) delayed){
        clock(2,50) clk; input('a') a;
        output("d") d; output("g") g;
        clk >> direct.in.1; clk >> delayed.in.1;
        a >> direct.in.0; a >> pass >> delayed.in.0;
        direct.out >> d; delayed.out >> g;
    }"#);
    s.step();
    s.set_input("a", &[Negative]).unwrap();
    s.set_input("a", &[Positive]).unwrap();
    s.step();
    assert_eq!(s.outputs(), vec![vec![Positive], vec![Zero]]);
    s.advance(2);
    assert_eq!(s.outputs(), vec![vec![Positive]; 2]);
}

#[test]
fn vector_specialization_slicing_padding_and_adapter_order() {
    let mut s = sim(r#"
    block(in data:#n,out bus:#m) pad {
        #assert(#m >= #n);
        #repeat('z',#m - #n) % data[::-1] >> bus;
    }
    bench("demo") {
        output("A") a; output("B") b;
        @pair >> |$1,$0| >> |a,b|;
        '0+' >> pad >> @wide:4;
        '++-' >> pad >> @same:3;
        |@same,@wide| >> @pair;
    }"#);
    s.step();
    assert_eq!(
        s.outputs(),
        vec![
            vec![Unknown, Unknown, Positive, Zero],
            vec![Negative, Positive, Positive]
        ]
    );
}

#[test]
fn feedback_runs_one_stage_per_tick() {
    let mut s = sim(r#"
        gate(2) toggle {
          (+,_) >> +;
          (_, +) >> -;
          (_, -) >> +;
          (_, _) >> 0;
        }
        bench("demo") {
          input('s',+) start; output("q") q;
          |start,q| >> toggle >> q;
        }"#);
    s.step();
    assert_eq!(s.outputs()[0], [Positive]);
    s.set_input("start", &[Zero]).unwrap();
    s.advance(51);
    assert_eq!(s.outputs()[0], [Negative]);
    assert!(!s.idle());
}

#[test]
fn imported_namespace_and_cycle_detection() {
    let mut ws = Workspace::default();
    let root = ws
        .add_file(
            "src/main.tri",
            r#"import "../lib.tri"; bench("demo") { output("Q") q; 0 >> ::lib::high >> q; }"#
                .into(),
        )
        .unwrap();
    let lib = ws
        .add_file(
            "lib.tri",
            "namespace lib { gate(1) high { (_) >> +; } }".into(),
        )
        .unwrap();
    let program = compile(&ws, ws.document(root).unwrap()).unwrap();
    let mut s = Simulation::new(program.benches["demo"].clone());
    s.step();
    assert_eq!(s.outputs()[0], [Positive]);
    ws.update_file(lib, "import \"src/main.tri\";".into())
        .unwrap();
    assert!(compile(&ws, ws.document(root).unwrap()).is_err());
}

#[test]
fn invalid_topologies_return_diagnostics() {
    for text in [
        r#"block(in a:1,out b:2) bad { a >> b; }"#,
        r#"block(in a:1,out b:1) bad { a >> bad >> b; }"#,
        r#"bench("demo") with(register(0) r) { 0 >> r.in.0; + >> r.in.1; }"#,
        r#"block(in a:1,out b:1) pass {a >> b;} bench("d") with(pass x) {}"#,
        r#"bench("demo") { clock(3,50) clk; }"#,
        r#"bench("demo") { output("Q") q; '0+'[::0] >> q; }"#,
        r#"bench("demo") { output("Q") q; #repeat(z, #(1/0)) >> q; }"#,
    ] {
        assert!(build(text).is_err(), "{text}")
    }
}

#[test]
fn expressions_and_quoted_scalars() {
    let p = build(
        r#"
    gate(#(3/2*2-2)) pass { ('0') >> '0'; (_) >> '+'; }
    test("fraction") until #(4/2) {
        output("A") a;
        script { 0: t 0; 1: t +; }
        t >> pass >> a;
        expect { 0: a 0; 1: a +; }
    }
    "#,
    )
    .unwrap();
    run_test(&p.tests["fraction"], 3).unwrap();
}

#[test]
fn table_tests_reject_cycles_and_sequential_tests_compare_all_changes() {
    assert!(
        build(
            r#"gate(1) hold { (_) >> +; }
        block(in a:1, out q:1) cyclic { q >> hold >> q; }
        test("bad") cyclic { (0) >> (+); }"#
        )
        .is_err()
    );
    let p = build(
        r#"test("missing") until 1 {
        output("A") a; script { 0: t +; 1: t -; }
        t >> a; expect { 0: a +; }
    }"#,
    )
    .unwrap();
    assert!(run_test(&p.tests["missing"], 2).is_err());
}

#[test]
fn connected_inputs_exclude_unused_keys_and_preserve_driver_values() {
    let s = sim(r#"bench("demo") {
        input('a', 'z+') a; input('b') unused; input('c', '0-') c;
        output("bus") bus;
        a >> bus; c >> bus;
    }"#);
    let inputs: Vec<_> = s.connected_inputs().map(|(i, v)| (i.key, v)).collect();
    assert_eq!(
        inputs,
        vec![
            (Some('a'), vec![HighZ, Positive]),
            (Some('c'), vec![Zero, Negative])
        ]
    );
    assert_eq!(s.outputs(), vec![vec![Zero, Error]]);
}
