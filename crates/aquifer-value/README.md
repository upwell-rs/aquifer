# aquifer-value

The configuration value tree behind [aquifer](https://crates.io/crates/aquifer), and the parsing
that builds it: `ConfigValue` and its `${…}` templates, the `Format` trait and the static
`FormatSet`s, and the built-in formats' parsers (TOML, YAML, JSON, JSON5, RON and sonic-rs JSON),
each behind its feature.

Most applications want `aquifer`, which re-exports all of it at its own paths. This crate exists
so that code which only parses, such as aquifer's macros, parses with exactly the code aquifer
reads files with.

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
