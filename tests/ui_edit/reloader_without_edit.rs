use aquifer::format::{Cons, Format, FormatId, Nil};
use aquifer::{ConfigManager, ConfigValue, Reloader, TemplateError};

/// A format that reads, but cannot write settings back.
struct NoEdit;

impl Format for NoEdit {
    const ID: FormatId = FormatId::new("no-edit");
    const EXTENSIONS: &'static [&'static str] = &["no-edit"];

    fn parse(_text: &str) -> Result<ConfigValue, TemplateError> {
        Ok(ConfigValue::Null)
    }
}

fn main() {
    let reloader = Reloader::new(ConfigManager::<Cons<NoEdit, Nil>>::empty());

    let _ = reloader.edit_file(|file| file.set("mode", "dark"));
}
