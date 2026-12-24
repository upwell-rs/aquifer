//! A format written outside aquifer: it implements `upwell-format`'s traits and nothing of
//! aquifer's, and loads as a config format.

use serde::de::DeserializeOwned;
use serde::de::value::{Error as ValueError, MapDeserializer};

use crate::ConfigValue;
use crate::format::{
    Cons, Decode, Enabled, Format, FormatError, FormatId, Location, Nil, claims,
    parse_by_extension, writer_by_extension,
};

/// `key=value` lines, in `.env` files.
struct Lines;

impl Format for Lines {
    const ID: FormatId = FormatId::new("lines");
    const EXTENSIONS: &'static [&'static str] = &["env"];
}

impl<T: DeserializeOwned> Decode<T> for Lines {
    fn decode(bytes: &[u8]) -> Result<T, FormatError> {
        let text = std::str::from_utf8(bytes)
            .map_err(|error| FormatError::syntax(Self::ID).with_source(error))?;
        let mut entries = Vec::new();

        for (index, line) in text.lines().enumerate() {
            let entry = line.split_once('=').ok_or_else(|| {
                FormatError::syntax(Self::ID)
                    .with_location(Location {
                        line: index + 1,
                        column: 1,
                    })
                    .with_source(std::io::Error::other(line.to_string()))
            })?;

            entries.push(entry);
        }

        T::deserialize(MapDeserializer::<_, ValueError>::new(entries.into_iter()))
            .map_err(|error| FormatError::data(Self::ID).with_source(error))
    }
}

/// Reads and writes nothing of its own: it claims [`Lines`]'s extension leniently.
struct Loose;

impl Format for Loose {
    const ID: FormatId = FormatId::new("loose");
    const EXTENSIONS: &'static [&'static str] = &["env"];
    const LENIENT: bool = true;
}

impl<T: DeserializeOwned> Decode<T> for Loose {
    fn decode(bytes: &[u8]) -> Result<T, FormatError> {
        Lines::decode([bytes, b"\nloose=yes"].concat().as_slice())
    }
}

fn string(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("a valid template")
}

#[test]
fn a_custom_format_loads_ahead_of_the_built_in_ones() {
    type Set = Cons<Lines, Enabled>;

    let parsed = parse_by_extension::<Set>("env", "host=${HOST:localhost}\nport=80")
        .expect("`.env` is claimed")
        .expect("the document parses");

    assert!(claims::<Set>("env"));
    assert_eq!(
        parsed,
        ConfigValue::Table(vec![
            ("host".to_string(), string("${HOST:localhost}")),
            ("port".to_string(), string("80")),
        ])
    );
}

#[test]
fn a_custom_format_error_keeps_its_location_and_not_its_source() {
    let error = parse_by_extension::<Lines>("env", "a=1\nhunter2")
        .expect("`.env` is claimed")
        .expect_err("the second line has no `=`");

    assert_eq!(error.to_string(), "lines: syntax error at line 2, column 1");
    assert!(!format!("{error:?}").contains("hunter2"), "{error:?}");
}

#[test]
fn a_repeated_key_is_an_error_in_a_custom_format() {
    let error = parse_by_extension::<Lines>("env", "a=1\na=2")
        .expect("`.env` is claimed")
        .expect_err("`a` is repeated");

    assert_eq!(
        error.to_string(),
        "lines: data error: a table key is repeated"
    );
}

#[test]
fn a_lenient_format_reads_and_a_strict_one_writes() {
    type Set = Cons<Lines, Cons<Loose, Nil>>;

    let parsed = parse_by_extension::<Set>("env", "a=1")
        .expect("`.env` is claimed")
        .expect("the document parses");

    assert_eq!(
        parsed,
        ConfigValue::Table(vec![
            ("a".to_string(), string("1")),
            ("loose".to_string(), string("yes")),
        ])
    );
    assert_eq!(writer_by_extension::<Set>("env"), Some(Lines::ID));
}
