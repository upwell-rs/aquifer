use super::*;
use crate::{ConfigManager, ConfigReader, MapResolver};

const CONFIG: &str = r#"
[features]
beta = "${BETA}"
label = "beta-${BETA}"
limit = 3
"#;

fn manager(beta: &str) -> ConfigManager {
    let values = [("BETA".to_string(), beta.to_string())]
        .into_iter()
        .collect();

    ConfigManager::from_str(CONFIG)
        .expect("inline config parses")
        .with_resolvers(ResolverChain(vec![Box::new(MapResolver(values))]))
}

/// Renders `path` and decodes it into `T`; `None` when the path is absent.
fn read<T: Codec>(manager: &ConfigManager, path: &str) -> Option<Result<T, TemplateError>> {
    manager
        .resolve_raw(path)
        .expect("raw path renders")
        .map(|resolved| resolved.decode::<T>())
}

#[test]
fn full_placeholders_coerce_like_config_fields() {
    let manager = manager("true");

    let beta = read::<bool>(&manager, "features.beta");

    assert!(matches!(beta, Some(Ok(true))));
}

#[test]
fn whole_tables_decode_and_absent_paths_are_none() {
    #[derive(Debug, PartialEq)]
    struct Features {
        beta: bool,
        label: String,
        limit: u8,
    }

    impl Codec for Features {
        fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
            Ok(Self {
                beta: reader.get("beta")?,
                label: reader.get("label")?,
                limit: reader.get("limit")?,
            })
        }
    }

    let manager = manager("false");

    let features = read::<Features>(&manager, "features");
    let missing = read::<bool>(&manager, "features.missing");

    assert_eq!(
        features.map(|features| features.expect("features decode")),
        Some(Features {
            beta: false,
            label: "beta-false".to_string(),
            limit: 3,
        })
    );
    assert!(missing.is_none());
}

#[test]
fn a_value_of_the_wrong_type_fails_to_decode() {
    let manager = manager("not-a-bool");

    let beta = read::<bool>(&manager, "features.beta");

    assert!(matches!(beta, Some(Err(_))));
}

#[test]
fn templated_strings_still_only_satisfy_string_targets() {
    let manager = manager("true");

    let as_bool = read::<bool>(&manager, "features.label");
    let as_text = read::<String>(&manager, "features.label");

    assert!(matches!(as_bool, Some(Err(_))));
    assert!(matches!(as_text, Some(Ok(ref label)) if label == "beta-true"));
}

#[test]
fn resolved_config_compares_rendered_values_and_redacts_debug_output() {
    let first = manager("true").resolve_raw("features").expect("renders");
    let same = manager("true").resolve_raw("features").expect("renders");
    let changed = manager("false").resolve_raw("features").expect("renders");

    assert_eq!(first, same);
    assert_ne!(first, changed);
    assert_eq!(format!("{first:?}"), "Some(ResolvedConfig(..))");
}
