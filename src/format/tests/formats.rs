use super::{Alpha, AlphaAgain, Beta};
use crate::format::{AnyFormat, FormatId, Formats, Nil};

/// `(extension, format id)` pairs of `formats`, in search order.
fn claims(formats: &Formats) -> Vec<(&'static str, &'static str)> {
    formats
        .extensions()
        .map(|(extension, format)| (extension, format.id().as_str()))
        .collect()
}

#[test]
fn extensions_follow_the_set_order_and_each_appears_once() {
    let formats = Formats::of::<(Alpha, Beta)>();

    assert_eq!(
        claims(&formats),
        [("a", "alpha"), ("shared", "alpha"), ("b", "beta")]
    );
}

#[test]
fn the_earlier_format_wins_a_shared_extension() {
    let formats = Formats::of::<(Beta, Alpha)>();

    assert_eq!(
        formats.for_extension("shared").map(AnyFormat::id),
        Some(FormatId::new("beta"))
    );
}

#[test]
fn a_later_format_with_a_known_id_is_dropped() {
    let formats = Formats::of::<(Alpha, AlphaAgain)>();

    assert_eq!(claims(&formats), [("a", "alpha"), ("shared", "alpha")]);
    assert!(formats.for_extension("again").is_none());
}

#[test]
fn extensions_match_exactly() {
    let formats = Formats::of::<(Alpha,)>();

    assert!(formats.for_extension("a").is_some());
    assert!(formats.for_extension("A").is_none());
    assert!(formats.for_extension(".a").is_none());
    assert!(formats.for_extension("").is_none());
}

#[test]
fn the_enabled_formats_search_toml_then_yaml() {
    let toml: &[(&str, &str)] = &[("toml", "toml")];
    let yaml: &[(&str, &str)] = &[("yaml", "yaml"), ("yml", "yaml")];
    let expected: Vec<(&str, &str)> = [
        cfg!(feature = "toml").then_some(toml),
        cfg!(feature = "yaml").then_some(yaml),
    ]
    .into_iter()
    .flatten()
    .flatten()
    .copied()
    .collect();

    assert_eq!(claims(&Formats::enabled()), expected);
}

#[test]
fn the_empty_set_claims_no_extension() {
    let formats = Formats::of::<Nil>();

    assert!(claims(&formats).is_empty());
}
