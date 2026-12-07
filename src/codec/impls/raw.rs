//! The raw subtree itself, which has no serde impl and so keeps this one under `serde-blanket`.

use crate::codec::{Codec, ConfigReader};
use crate::error::TemplateError;
use crate::resolve::Resolve;
use crate::value::ConfigValue;

/// The raw subtree, cloned as it stands: nothing in it is resolved.
impl Codec for ConfigValue {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(reader.node.clone())
    }
}
