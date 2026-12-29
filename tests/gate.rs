use triaina::{
    common::{
        diagnostic::{Diagnostic, DiagnosticCode as Code},
        trit::{ConnectionTrit as In, StatefulTrit as Out},
    },
    compiler::{
        gate::{CompileLimits, CompiledGate, compile_gate},
        parser::parse_gate,
    },
    workspace::Workspace,
};

fn compile(source: &str) -> Result<CompiledGate, Diagnostic> {
    let mut workspace = Workspace::default();
    let file = workspace.add_file("g.tri", source.into()).unwrap();
    let gate = parse_gate(workspace.document(file).unwrap())?;
    compile_gate(&gate, CompileLimits::default())
}

#[test]
fn first_match_and_independent_unknowns() {
    let gate =
        compile("gate(2) equal { (-,-) >> +; (0,0) >> +; (+,+) >> +; (_,_) >> -; (_,_) >> z; }")
            .unwrap();
    let states = [In::Positive, In::Negative, In::Zero, In::Unknown, In::Error];
    for a in states {
        for b in states {
            let expected = if [a, b].contains(&In::Error) {
                Out::Error
            } else if [a, b].contains(&In::Unknown) {
                Out::Unknown
            } else if a == b {
                Out::Positive
            } else {
                Out::Negative
            };
            assert_eq!(gate.table.evaluate(&[a, b]), Ok(expected));
        }
    }
}

#[test]
fn partial_wildcard_overlap_and_unanimous_release() {
    let table = compile("gate(2) pull { (+,_) >> z; (_,0) >> 0; (_,_) >> z; }")
        .unwrap()
        .table;
    assert_eq!(table.evaluate(&[In::Positive, In::Unknown]), Ok(Out::HighZ));
    assert_eq!(table.evaluate(&[In::Unknown, In::Zero]), Ok(Out::Unknown));
    assert_eq!(table.evaluate(&[In::Negative, In::Zero]), Ok(Out::Zero));
    assert!(table.evaluate(&[In::Positive]).is_err());
}

#[test]
fn invalid_declarations_return_diagnostics() {
    for (source, code) in [
        ("gate(1) bad { (u) >> +; }", Code::InvalidPattern),
        ("gate(1) bad { (_) >> e; }", Code::InvalidOutput),
        (
            "gate(1) bad { (_) >> z; (+) >> +; }",
            Code::DuplicatePattern,
        ),
        ("gate(1) bad { (+) >> +; }", Code::IncompleteTable),
        ("gate(2) bad { (_) >> +; }", Code::InvalidArity),
        ("gate(20) bad { (_) >> +; }", Code::ResourceLimit),
        ("gate(4294967296) bad { (_) >> +; }", Code::InvalidArity),
    ] {
        assert_eq!(compile(source).unwrap_err().code, code, "{source}");
    }
}
