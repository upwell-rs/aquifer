//! One read keeps one context: the budgets and the record of resolved placeholders span the
//! native and serde halves of a value.

use super::{arr, read, s, table};
use crate::{Codec, ConfigReader, ConfigValue, Resolve, TemplateError, TemplateErrorKind};

/// A list read through serde inside a native read.
struct Bridged(Vec<String>);

impl Codec for Bridged {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        reader.serde().map(Bridged)
    }
}

/// A value whose `native` field decodes natively and whose `bridged` field goes through serde.
struct Split {
    native: Vec<String>,
    bridged: Bridged,
}

impl Codec for Split {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(Self {
            native: reader.get("native")?,
            bridged: reader.get("bridged")?,
        })
    }
}

fn split(native: usize, bridged: usize) -> ConfigValue {
    table([
        ("native", ConfigValue::Array(vec![s("${NAME}"); native])),
        ("bridged", ConfigValue::Array(vec![s("${NAME}"); bridged])),
    ])
}

#[test]
fn the_lookup_budget_spans_native_and_serde_reads() {
    let native_only = split(3_000, 0);
    let bridged_only = split(0, 1_100);
    let both = split(3_000, 1_100);

    let (native, _) = read(&native_only, Split::decode);
    let (bridged, _) = read(&bridged_only, Split::decode);
    let (combined, _) = read(&both, Split::decode);

    assert_eq!(native.expect("under budget").native.len(), 3_000);
    assert_eq!(bridged.expect("under budget").bridged.0.len(), 1_100);
    let error = combined.err().expect("the two halves share one budget");
    assert!(matches!(error, TemplateError::Bare(_)), "{error:?}");
    assert!(
        matches!(
            error.kind(),
            TemplateErrorKind::ResolutionBudgetExceeded { limit: 4_096 }
        ),
        "{error:?}"
    );
}

#[test]
fn the_dependency_record_spans_native_and_serde_reads() {
    let tree = table([
        ("native", arr([s("${NAME}")])),
        ("bridged", arr([s("${PORT}"), s("${UNSET:x}")])),
    ]);

    let (result, resolved) = read(&tree, Split::decode);

    let value = result.expect("decodes");
    assert_eq!(value.native, ["svc"]);
    assert_eq!(value.bridged.0, ["8080", "x"]);
    let keys: Vec<&str> = resolved
        .iter()
        .map(|dependency| dependency.placeholder.key.as_str())
        .collect();
    assert_eq!(keys, ["NAME", "PORT", "UNSET"]);
}
