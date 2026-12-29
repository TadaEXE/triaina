use triaina::common::trit::{ConnectionTrit as Net, StatefulTrit::*};
use triaina::runtime::connection::resolve_trit;

#[test]
fn floating_and_released_nets_are_unknown() {
    assert_eq!(resolve_trit([]), Net::Unknown);
    assert_eq!(resolve_trit([HighZ, HighZ]), Net::Unknown);
}

#[test]
fn agreeing_drivers_and_release_preserve_the_drive() {
    for value in [Negative, Zero, Positive] {
        assert_eq!(
            resolve_trit([value, HighZ, value]),
            Net::try_from(value).unwrap()
        );
    }
}

#[test]
fn faults_and_shorts_take_priority_over_unknowns() {
    assert_eq!(resolve_trit([Zero, Unknown]), Net::Unknown);
    assert_eq!(resolve_trit([Unknown, HighZ, Error]), Net::Error);
    for a in [Negative, Zero, Positive] {
        for b in [Negative, Zero, Positive] {
            if a != b {
                assert_eq!(resolve_trit([Unknown, a, b]), Net::Error);
                assert_eq!(resolve_trit([a, Unknown, b]), Net::Error);
                assert_eq!(resolve_trit([a, b, Unknown]), Net::Error);
            }
        }
    }
}
