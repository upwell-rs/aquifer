//! The raw subtree itself. Not under `serde-blanket`, whose blanket impl it would conflict with.

use crate::ConfigValue;
use crate::codec::{Codec, ConfigReader};
use crate::error::TemplateError;
use crate::resolve::Resolve;

/// The raw subtree, cloned as it stands: nothing in it is resolved.
impl Codec for ConfigValue {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(reader.node.clone())
    }
}
