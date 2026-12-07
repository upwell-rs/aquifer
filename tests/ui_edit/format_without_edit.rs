use aquifer::format::{Cons, EditSet, Format, FormatId, Nil};
use aquifer::{ConfigValue, TemplateError};

/// A format that reads, but cannot write settings back.
struct NoEdit;

impl Format for NoEdit {
    const ID: FormatId = FormatId::new("no-edit");
    const EXTENSIONS: &'static [&'static str] = &["no-edit"];

    fn parse(_text: &str) -> Result<ConfigValue, TemplateError> {
        Ok(ConfigValue::Null)
    }
}

/// Stands in for the write-back API, which exists only on an `EditSet`.
fn writes_back<S: EditSet>() {}

fn main() {
    writes_back::<Cons<NoEdit, Nil>>();
}
