use std::path::PathBuf;

use super::{FilePattern, InvalidName, PatternError};

fn stem(template: &str, base: &str, name: &str) -> PathBuf {
    FilePattern::new(template)
        .expect("the template is valid")
        .stem(base, name)
        .expect("the name is valid")
}

#[test]
fn stem_substitutes_base_and_name() {
    let cases = [
        ("{base}-{name}", "application", "dev", "application-dev"),
        ("{base}.{name}", "dev", "redis", "dev.redis"),
        ("{base}/{name}", "dev", "redis", "dev/redis"),
        ("{{{name}}}", "app", "dev", "{dev}"),
        ("{base}{base}-{name}", "ab", "x", "abab-x"),
        ("{name}", "ignored", "common", "common"),
    ];

    for (template, base, name, expected) in cases {
        assert_eq!(
            stem(template, base, name),
            PathBuf::from(expected),
            "{template}"
        );
    }
}

#[test]
fn a_slash_stem_is_a_relative_path_below_the_directory() {
    let stem = stem("{base}/{name}", "dev", "redis");

    assert!(stem.is_relative());
    assert_eq!(stem.components().count(), 2);
}

#[test]
fn rejected_templates() {
    let cases = [
        ("", PatternError::MissingName),
        ("{base}", PatternError::MissingName),
        ("{name}{name}", PatternError::RepeatedName),
        (
            "{ext}.{name}",
            PatternError::UnknownPlaceholder { position: 0 },
        ),
        (
            "{base}-{nam}",
            PatternError::UnknownPlaceholder { position: 7 },
        ),
        ("{name", PatternError::UnmatchedBrace { position: 0 }),
        ("}{name}", PatternError::UnmatchedBrace { position: 0 }),
        ("/{name}", PatternError::Absolute),
        ("../{name}", PatternError::DotSegment),
        ("./{name}", PatternError::DotSegment),
        ("{base}/../{name}", PatternError::DotSegment),
        ("a//{name}", PatternError::EmptySegment),
        ("{name}/", PatternError::EmptySegment),
        ("{name}.", PatternError::TrailingDot),
    ];

    for (template, expected) in cases {
        assert_eq!(FilePattern::new(template), Err(expected), "{template:?}");
    }
}

#[test]
fn names_follow_the_file_name_rules() {
    let pattern = FilePattern::new("{base}-{name}").expect("the template is valid");
    let valid = ["dev", "eu-west_1", "a.b", "-x", "_", "0"];
    let invalid = [
        ("", 0),
        (".hidden", 0),
        ("a/b", 1),
        ("a b", 1),
        ("dév", 1),
        ("a\\b", 1),
        ("..", 0),
    ];

    for name in valid {
        assert!(pattern.stem("app", name).is_ok(), "{name:?} is valid");
    }

    for (name, position) in invalid {
        assert_eq!(
            pattern.stem("app", name),
            Err(InvalidName { position }),
            "{name:?}"
        );
    }
}

#[test]
fn errors_name_positions_never_names() {
    let error = FilePattern::new("{base}-{name}")
        .expect("valid")
        .stem("app", "se cret")
        .expect_err("a space is invalid");

    assert!(!error.to_string().contains("se cret"), "{error}");
    assert!(error.to_string().contains('2'), "{error}");
}
