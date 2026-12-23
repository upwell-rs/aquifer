//! Static render dispatch: which format of a set renders a file of a given extension.

use super::super::{Alpha, Beta, Delta, Gamma};
use crate::ConfigValue;
use crate::format::{Cons, Enabled, Nil, RenderSet};

/// The id of the format of `S` that renders a `.{extension}` file, or `None` when no format
/// of `S` claims the extension.
fn renderer<S: RenderSet>(extension: &str) -> Option<String> {
    S::render_by_extension(extension, &ConfigValue::Null)
        .map(|rendered| rendered.expect("a test format renders any tree"))
}

#[test]
fn the_first_claimant_of_a_shared_extension_renders_it() {
    assert_eq!(
        renderer::<Cons<Alpha, Cons<Beta, Nil>>>("shared").as_deref(),
        Some("alpha")
    );
    assert_eq!(
        renderer::<Cons<Beta, Cons<Alpha, Nil>>>("shared").as_deref(),
        Some("beta")
    );
}

#[test]
fn a_later_format_renders_the_extensions_only_it_claims() {
    assert_eq!(
        renderer::<Cons<Alpha, Cons<Beta, Nil>>>("b").as_deref(),
        Some("beta")
    );
    assert_eq!(renderer::<(Alpha, Beta)>("b").as_deref(), Some("beta"));
}

#[test]
fn a_tuple_renders_like_its_cons_list() {
    assert_eq!(renderer::<(Beta, Alpha)>("shared").as_deref(), Some("beta"));
    assert_eq!(
        renderer::<(Alpha, Beta)>("shared").as_deref(),
        Some("alpha")
    );
    assert_eq!(
        renderer::<(Gamma, Delta, Beta, Alpha)>("shared").as_deref(),
        Some("beta")
    );
    assert_eq!(
        renderer::<Cons<Gamma, (Beta, Alpha)>>("shared").as_deref(),
        Some("beta")
    );
}

#[test]
fn a_single_format_renders_its_own_extensions() {
    assert_eq!(renderer::<Alpha>("a").as_deref(), Some("alpha"));
    assert_eq!(renderer::<Alpha>("b"), None);
}

#[test]
fn an_unclaimed_extension_is_not_rendered() {
    assert_eq!(renderer::<(Alpha, Beta)>("c"), None);
    assert_eq!(renderer::<Cons<Alpha, Nil>>("A"), None);
    assert_eq!(renderer::<Alpha>(".a"), None);
}

#[test]
fn the_empty_set_renders_nothing() {
    assert_eq!(renderer::<Nil>("a"), None);
    assert_eq!(renderer::<Nil>(""), None);
}

/// `Enabled` is a render set under every combination of format features, none included.
#[test]
fn enabled_renders_under_every_feature_combination() {
    let unknown = Enabled::render_by_extension("no-such-format", &ConfigValue::Null);

    assert!(unknown.is_none());
}

/// A set of built-in formats renders each extension with the format that claims it, and that
/// format parses the output back.
#[cfg(all(feature = "toml", feature = "yaml"))]
#[test]
fn a_set_of_built_in_formats_renders_with_the_claimant() {
    use crate::format::parse;
    use crate::{Toml, Yaml};

    let tree = ConfigValue::Table(vec![(
        "url".to_string(),
        ConfigValue::parsed_str("${URL:http://localhost}").expect("a valid template"),
    )]);

    let toml = <Cons<Toml, Cons<Yaml, Nil>>>::render_by_extension("toml", &tree)
        .expect("`.toml` is claimed")
        .expect("TOML writes the tree");
    let yml = <(Toml, Yaml)>::render_by_extension("yml", &tree)
        .expect("`.yml` is claimed")
        .expect("YAML writes the tree");

    assert_eq!(parse::<Toml>(&toml).expect("TOML reads it back"), tree);
    assert_eq!(parse::<Yaml>(&yml).expect("YAML reads it back"), tree);
    assert!(parse::<Toml>(&yml).is_err(), "{yml}");
}

/// With both JSON features on, `.json` renders with `sonic-rs`, as it parses: a tree neither can
/// write is refused by `SonicJson`. Naming `Json` first prefers `serde_json`.
#[cfg(all(feature = "json", feature = "sonic-rs"))]
#[test]
fn json_renders_with_its_first_claimant_sonic_or_serde_json() {
    use crate::format::{Format, Json, SonicJson};

    let tree = ConfigValue::Table(vec![("ratio".to_string(), ConfigValue::Float(f64::NAN))]);

    let by_enabled = Enabled::render_by_extension("json", &tree).expect("`.json` is claimed");
    let by_sonic_first = <(SonicJson, Json)>::render_by_extension("json", &tree).expect("claimed");
    let by_json_first = <(Json, SonicJson)>::render_by_extension("json", &tree).expect("claimed");

    assert_eq!(
        by_enabled.expect_err("NaN is not JSON").format(),
        SonicJson::ID
    );
    assert_eq!(
        by_sonic_first.expect_err("NaN is not JSON").format(),
        SonicJson::ID
    );
    assert_eq!(
        by_json_first.expect_err("NaN is not JSON").format(),
        Json::ID
    );
}

/// `Json5` claims `.json` leniently, so it reads such a file but leaves writing it to `Json`,
/// whatever the order of the set.
#[cfg(all(feature = "json", feature = "json5"))]
#[test]
fn a_lenient_format_leaves_rendering_to_a_strict_claimant() {
    use crate::format::{Format, Json, Json5};

    let tree = ConfigValue::Table(vec![("ratio".to_string(), ConfigValue::Float(f64::NAN))]);

    let by_json5_first = <(Json5, Json)>::render_by_extension("json", &tree).expect("claimed");
    let by_json_first = <(Json, Json5)>::render_by_extension("json", &tree).expect("claimed");
    let alone = Json5::render_by_extension("json", &tree).expect("claimed");

    assert_eq!(
        by_json5_first.expect_err("NaN is not JSON").format(),
        Json::ID
    );
    assert_eq!(
        by_json_first.expect_err("NaN is not JSON").format(),
        Json::ID
    );
    assert!(alone.is_ok(), "the only claimant writes: {alone:?}");
}
