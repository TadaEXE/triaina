use triaina::common::trit::StatefulTrit;
use triaina::compiler::ast::*;
use triaina::compiler::parser::grammar;

#[test]
fn parse_trit_states() {
    let trit = grammar::TritParser::new().parse("+").unwrap();
    assert_eq!(trit, StatefulTrit::Positive);
    let trit = grammar::TritParser::new().parse("-").unwrap();
    assert_eq!(trit, StatefulTrit::Negative);
    let trit = grammar::TritParser::new().parse("0").unwrap();
    assert_eq!(trit, StatefulTrit::Zero);
    let trit = grammar::TritParser::new().parse("e").unwrap();
    assert_eq!(trit, StatefulTrit::Error);
    let trit = grammar::TritParser::new().parse("u").unwrap();
    assert_eq!(trit, StatefulTrit::Unknown);
    let trit = grammar::TritParser::new().parse("z").unwrap();
    assert_eq!(trit, StatefulTrit::HighZ);
}

#[test]
fn parse_gate_pattern() {
    let gate_pattern = grammar::GatePatternParser::new().parse("(+)").unwrap();
    assert_eq!(
        gate_pattern,
        vec![GatePattern::Trit(StatefulTrit::Positive)]
    );
    let gate_pattern = grammar::GatePatternParser::new().parse("(+, _)").unwrap();
    assert_eq!(
        gate_pattern,
        vec![
            GatePattern::Trit(StatefulTrit::Positive),
            GatePattern::Wildcard
        ]
    );
    let gate_pattern = grammar::GatePatternParser::new()
        .parse("(_, 0, _)")
        .unwrap();
    assert_eq!(
        gate_pattern,
        vec![
            GatePattern::Wildcard,
            GatePattern::Trit(StatefulTrit::Zero),
            GatePattern::Wildcard
        ]
    );
}

#[test]
fn parse_gate_row() {
    let gate_row = grammar::GateRowParser::new().parse("(+, _) >> z;").unwrap();
    assert_eq!(
        gate_row,
        GateRow {
            pattern: vec![
                GatePattern::Trit(StatefulTrit::Positive),
                GatePattern::Wildcard
            ],
            output: StatefulTrit::HighZ
        }
    );
}
