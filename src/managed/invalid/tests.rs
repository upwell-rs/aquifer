use super::*;

fn paths(invalid: &Invalid) -> Vec<&str> {
    invalid.iter().map(Violation::path).collect()
}

fn three_violations() -> Invalid {
    let mut invalid = Invalid::new();

    invalid.push("port", "range", "value out of range");
    invalid.push("[3].name", "length", "length out of bounds");
    invalid.push("", "order", "invalid value");

    invalid
}

#[test]
fn under_joins_paths() {
    let invalid = three_violations();

    assert_eq!(
        paths(&invalid.clone().under("server")),
        ["server.port", "server[3].name", "server"]
    );
    assert_eq!(paths(&invalid.under("")), ["port", "[3].name", ""]);
}

#[test]
fn under_keeps_rule_and_message() {
    let invalid = three_violations().under("server");
    let first = invalid.iter().next().expect("three violations");

    assert_eq!(invalid.len(), 3);
    assert_eq!(first.rule(), "range");
    assert_eq!(first.message(), "value out of range");
}

#[test]
fn into_result_is_ok_only_when_empty() {
    let mut invalid = Invalid::new();

    assert!(invalid.is_empty());
    assert_eq!(invalid.clone().into_result(), Ok(()));

    invalid.push("port", "range", "value out of range");

    assert!(!invalid.is_empty());
    assert_eq!(invalid.clone().into_result(), Err(invalid));
}

#[test]
fn display_lists_every_violation() {
    let one = {
        let mut invalid = Invalid::new();

        invalid.push("port", "range", "value out of range");

        invalid
    };

    assert_eq!(
        three_violations().to_string(),
        "3 violations\n  port: range: value out of range\n  [3].name: length: length out of bounds\n  order: invalid value"
    );
    assert_eq!(
        one.to_string(),
        "1 violation\n  port: range: value out of range"
    );
    assert_eq!(
        Invalid::new().to_string(),
        "validation failed without recording a violation"
    );
}
