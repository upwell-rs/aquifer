use super::Alpha;
use crate::ConfigValue;
use crate::format::{AnyFormat, FormatId};

#[test]
fn a_format_id_is_its_name() {
    let id = FormatId::new("toml");

    assert_eq!(id.as_str(), "toml");
    assert_eq!(id.to_string(), "toml");
}

#[test]
fn an_erased_format_keeps_its_id_extensions_and_parser() {
    let format = AnyFormat::of::<Alpha>();

    assert_eq!(format.id(), FormatId::new("alpha"));
    assert_eq!(format.extensions(), ["a", "shared"]);

    let parsed = format
        .parse("ignored")
        .expect("the test format always parses");

    assert_eq!(
        parsed,
        ConfigValue::parsed_str("alpha").expect("a plain string")
    );
}
