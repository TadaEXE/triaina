use triaina::{
    compiler::{
        gate::{CompileLimits, compile_gate},
        parser::parse_gate,
    },
    workspace::{Position, PositionEncoding::*, Workspace, WorkspaceError},
};

#[test]
fn positions_reject_partial_codepoints_surrogates_and_crlf() {
    let mut ws = Workspace::default();
    let id = ws.add_file("text.tri", "a⚡🦀\r\nα\n".into()).unwrap();
    let doc = ws.document(id).unwrap();
    for encoding in [Utf8, Utf16] {
        for byte in [0, 1, 4, 8, 10, 12, 13] {
            let pos = doc.position(byte, encoding).unwrap();
            assert_eq!(doc.offset(pos, encoding), Some(byte));
        }
        for byte in [2, 6, 9, 14] {
            assert_eq!(doc.position(byte, encoding), None);
        }
    }
    assert_eq!(
        doc.position(8, Utf16),
        Some(Position {
            line: 0,
            character: 4
        })
    );
    assert_eq!(
        doc.offset(
            Position {
                line: 0,
                character: 3
            },
            Utf16
        ),
        None
    );
    assert_eq!(
        doc.offset(
            Position {
                line: 0,
                character: 2
            },
            Utf8
        ),
        None
    );
}

#[test]
fn revisions_preserve_locations_and_reject_stale_spans() {
    let mut ws = Workspace::default();
    let id = ws
        .add_file("logic.tri", "// 🦀\r\ngate(1) rot { (_) >> z; }\n".into())
        .unwrap();
    assert_eq!(ws.lookup("logic.tri"), Some(id));
    assert_eq!(
        ws.add_file("logic.tri", String::new()),
        Err(WorkspaceError::DuplicatePath)
    );
    let doc = ws.document(id).unwrap();
    let gate = compile_gate(&parse_gate(doc).unwrap(), CompileLimits::default()).unwrap();
    assert_eq!(doc.slice(gate.identifier.span), Some("rot"));
    assert_eq!(
        doc.slice(gate.declaration),
        Some("gate(1) rot { (_) >> z; }")
    );
    ws.update_file(id, "gate(4294967296) rot { (_) >> z; }".into())
        .unwrap();
    let doc = ws.document(id).unwrap();
    assert_eq!(doc.slice(gate.identifier.span), None);
    assert_eq!(
        doc.slice(parse_gate(doc).unwrap_err().primary),
        Some("4294967296")
    );
    ws.remove_file(id).unwrap();
    assert_eq!(ws.lookup("logic.tri"), None);
    assert_ne!(ws.add_file("logic.tri", String::new()).unwrap(), id);
}

#[test]
fn syntax_and_semantic_errors_point_to_the_offending_text() {
    for (text, expected) in [
        ("gate(1) ⚡ { (_) >> +; }", "⚡"),
        ("gate(1) bad { (_) >> u; }", "u"),
        ("gate(1) bad { (_) >> +;", ""),
    ] {
        let mut ws = Workspace::default();
        let id = ws.add_file("bad.tri", text.into()).unwrap();
        let doc = ws.document(id).unwrap();
        let err = parse_gate(doc)
            .and_then(|ast| compile_gate(&ast, CompileLimits::default()))
            .unwrap_err();
        assert_eq!(doc.slice(err.primary), Some(expected));
    }
}
