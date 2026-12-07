//! The serde bridge: `Serde<T>` and `codec_via_serde!`, at the top level and inside a native
//! read, with the same placeholders and errors as any other read.

use serde::Deserialize;

use super::{read, s, table};
use crate::{Codec, ConfigReader, Resolve, Serde, TemplateError};

/// A type that is only `Deserialize`, as one from another crate would be.
#[derive(Debug, PartialEq, Deserialize)]
struct Endpoint {
    host: String,
    port: u16,
}

/// A serde enum of this crate's own, given a `Codec` by the macro.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Fast,
    Safe,
}

crate::codec_via_serde!(Mode);

/// A native read that holds serde values, directly and optionally. The optional one is read
/// through `field`, which works under `serde-blanket` too, where `Option<Serde<T>>` is no
/// `Codec`: `Option`'s impl then comes from serde, and `Serde<T>` is not `Deserialize`.
#[derive(Debug, PartialEq)]
struct Service {
    endpoint: Serde<Endpoint>,
    fallback: Option<Serde<Endpoint>>,
    mode: Mode,
}

impl Codec for Service {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(Self {
            endpoint: reader.get("endpoint")?,
            fallback: reader.field("fallback").map(Serde::decode).transpose()?,
            mode: reader.get("mode")?,
        })
    }
}

fn endpoint(port: &str) -> crate::ConfigValue {
    table([("host", s("${NAME}")), ("port", s(port))])
}

#[test]
fn serde_wraps_a_deserialize_type_and_resolves_its_placeholders() {
    let node = endpoint("${PORT}");

    let (decoded, resolved) = read(&node, Serde::<Endpoint>::decode);

    assert_eq!(
        decoded.expect("reads through serde").0,
        Endpoint {
            host: "svc".to_string(),
            port: 8080
        }
    );
    assert_eq!(resolved.len(), 2);
}

#[test]
fn serde_values_sit_inside_a_native_read() {
    let node = table([("endpoint", endpoint("${PORT}")), ("mode", s("safe"))]);

    let (decoded, _) = read(&node, Service::decode);

    assert_eq!(
        decoded.expect("reads natively around serde"),
        Service {
            endpoint: Serde(Endpoint {
                host: "svc".to_string(),
                port: 8080
            }),
            fallback: None,
            mode: Mode::Safe,
        }
    );
}

#[test]
fn a_serde_failure_is_stamped_with_the_path_of_the_native_read() {
    let node = table([("endpoint", endpoint("${NAME}")), ("mode", s("fast"))]);

    let (decoded, _) = read(&node, Service::decode);

    assert_eq!(
        decoded.expect_err("the port is not a number").to_string(),
        "at 'endpoint.port': cannot parse resolved value as u16"
    );
}

#[test]
fn an_absent_serde_value_is_missing_like_any_other() {
    let node = table([("mode", s("fast"))]);

    let (decoded, _) = read(&node, Service::decode);

    assert_eq!(
        decoded.expect_err("the endpoint is required").to_string(),
        "at 'endpoint': missing value"
    );
}
