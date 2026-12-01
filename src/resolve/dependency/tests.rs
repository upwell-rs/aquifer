use super::*;

fn placeholder(raw: &str) -> Placeholder {
    crate::ConfigStr::parse(raw)
        .expect("valid template")
        .as_full()
        .expect("one full placeholder")
        .clone()
}

#[test]
fn a_dependency_matches_only_the_value_it_was_recorded_with() {
    let placeholder = placeholder("${DB_PASSWORD}");

    let dependency = ResolvedDependency::new(&placeholder, "hunter2");

    assert!(dependency.matches("hunter2"));
    assert!(!dependency.matches("hunter3"));
    assert!(!dependency.matches(""));
}

#[test]
fn a_dependency_keeps_no_plaintext_copy_of_its_value() {
    let placeholder = placeholder("${DB_PASSWORD}");

    let dependency = ResolvedDependency::new(&placeholder, "hunter2");

    let printed = format!("{dependency:?}");

    assert!(printed.contains("DB_PASSWORD"), "{printed}");
    assert!(!printed.contains("hunter2"), "{printed}");
}

#[test]
fn fingerprints_are_stable_within_a_process() {
    let first = Fingerprint::of("hunter2");

    let second = Fingerprint::of("hunter2");

    assert_eq!(first, second);
    assert_ne!(first, Fingerprint::of("hunter3"));
}
