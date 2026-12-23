# aquifer-value

The configuration value tree behind [aquifer](https://crates.io/crates/aquifer), and the parsing
that builds it: `ConfigValue` and its `${…}` templates, and the functions that read a document
into it with a set of formats.

The formats (TOML, YAML, JSON, JSON5, RON and sonic-rs JSON, each behind its feature), the `Format`
trait and the static `FormatSet`s are those of
[upwell-format](https://crates.io/crates/upwell-format), re-exported here. Any type that implements
its `Format` and `Decode<T>` for every `T: DeserializeOwned` loads as a config format.

The `float_roundtrip` feature, off by default and adding no format, makes `Json` decode every float
to the nearest `f64`, at the cost of slower float parsing for every user of `serde_json` in the
build.

A table holds each key once, in every format: a repeated key is an error, and so is a null one. An
error never holds the document's text, nor the parser's own error, which quotes it.

Most applications want `aquifer`, which re-exports all of it at its own paths. This crate exists
so that code which only parses, such as aquifer's macros, parses with exactly the code aquifer
reads files with.

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
