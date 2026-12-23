
# Editing a file

With the `write` feature, [`Reloader::edit_file`](crate::Reloader::edit_file) changes a config
file through its format's [`Edit`], which opens the text as a [`Document`]. The built-in formats
keep a file's comments and layout; their editors are `upwell-format`'s, re-exported here. A set
whose formats all edit is an [`EditSet`].

The written text must read back as the edit, or nothing is written and the edit fails with
[`WriteErrorKind::Verify`](crate::WriteErrorKind::Verify). Without the `float_roundtrip` feature,
`Json` may read a float with many digits slightly off, so saving one to a file it reads fails this
way. The feature makes `Json` decode every float to the nearest `f64`; parsing floats then gets
slower for every user of `serde_json` in the build, since cargo shares its features.

A format of your own implements [`Edit`] to be written back. [`Rewrite`] is a ready document that
decodes the file, changes the tree and encodes it again, so it loses comments and layout. It needs
[`Encode<Value>`](Encode) for the writer, which is `Rewrite`'s second parameter: name the format
itself there. Strings reach the encoder as source text, with `${…}` placeholders and escaped `$`s
already in place, so write them as they are.

```
use aquifer::format::{Decode, Edit, Encode, Format, FormatError, FormatId, Rewrite, Value};
use aquifer::sources::File;
use aquifer::{ConfigManager, Reloader};
use serde::de::DeserializeOwned;
use serde::de::value::{Error, MapDeserializer};

/// `key=value` lines.
#[derive(Clone)]
struct Lines;

impl Format for Lines {
    const ID: FormatId = FormatId::new("lines");
    const EXTENSIONS: &'static [&'static str] = &["env"];
}

impl<T: DeserializeOwned> Decode<T> for Lines {
    fn decode(bytes: &[u8]) -> Result<T, FormatError> {
        let text = std::str::from_utf8(bytes).map_err(|_| FormatError::syntax(Self::ID))?;
        let entries = text.lines().filter_map(|line| line.split_once('='));

        T::deserialize(MapDeserializer::<_, Error>::new(entries))
            .map_err(|_| FormatError::data(Self::ID))
    }
}

impl Encode<Value> for Lines {
    fn encode(value: &Value) -> Result<Vec<u8>, FormatError> {
        let refused = || FormatError::data(Self::ID).with_reason("not a flat table of strings");
        let Value::Map(entries) = value else {
            return Err(refused());
        };
        let mut text = String::new();

        for (key, item) in entries {
            let Value::Str(item) = item else {
                return Err(refused().with_path(key.clone()));
            };

            if key.contains(['=', '\n', '\r']) || item.contains(['\n', '\r']) {
                let split = refused().with_reason("a line cannot hold this entry");

                return Err(split.with_path(key.clone()));
            }

            text.push_str(&format!("{key}={item}\n"));
        }

        Ok(text.into_bytes())
    }
}

impl Edit for Lines {
    type Document = Rewrite<Self, Self>;

    fn open(text: &str) -> Result<Self::Document, FormatError> {
        Rewrite::open(text)
    }
}

let dir = tempfile::tempdir()?;
let path = dir.path().join("app.env");

std::fs::write(&path, "mode=light\nhome=${HOME:/root}\n")?;

let manager = ConfigManager::builder()
    .formats::<Lines>()
    .source(File::new(&path, Lines).writable())
    .load()?;
let reloader = Reloader::new(manager);

reloader.edit_file(|file| file.set("mode", "dark"))?;

assert_eq!(std::fs::read_to_string(&path)?, "mode=dark\nhome=${HOME:/root}\n");
assert_eq!(reloader.get::<String>("mode")?, "dark");

let refused = reloader.edit_file(|file| file.set("size", &1))
    .expect_err("the format holds only strings");

assert_eq!(
    refused.to_string(),
    "lines: data error at \"size\": not a flat table of strings"
);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Return a [`FormatError`] with a fixed reason from an editor of your own. Aquifer drops its source,
which could quote the file.
