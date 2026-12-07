use aquifer::{Codec, ConfigReader, ConfigValue, Resolve, ResolverChain, TemplateError, decode};

/// A type with a hand-written `Codec` and no `Deserialize`.
struct Listen {
    port: u16,
}

impl Codec for Listen {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(Self {
            port: reader.get("port")?,
        })
    }
}

fn main() {
    let tree = ConfigValue::Table(vec![("port".to_string(), ConfigValue::Int(80))]);
    let top_level = decode::<Listen>(&tree, &ResolverChain::empty());
    let optional = decode::<Option<Listen>>(&tree, &ResolverChain::empty());

    let _ = (top_level.map(|listen| listen.port), optional);
}
