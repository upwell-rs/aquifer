# aquifer

Layered, format-agnostic configuration for Rust: a normalized `ConfigValue` tree, a
placeholder grammar (`${KEY}` / `${KEY:default}`) resolved through a `Resolver` chain while
deserializing, and staged, all-or-nothing reload.

> **Status: extraction in progress.** This crate was split out of
> [`upwell-config`](https://github.com/upwell-rs/upwell/tree/master/crates/config) with its
> full history (`git filter-repo`; upwell commit references in messages are rewritten to
> `upwell-rs/upwell#N`). It still carries the upwell DI and reload integration and depends on
> `upwell-*` crates by git, so it is not yet published. The design work to make it a
> standalone, framework-free crate is tracked in the
> [issues](https://github.com/upwell-rs/aquifer/issues), starting with
> [#1](https://github.com/upwell-rs/aquifer/issues/1).

## Layout

| Path | Crate |
|---|---|
| `/` (root) | `aquifer`, the configuration core. |
| `crates/*` | Companion crates (`aquifer-toml`, `aquifer-tokio`, ...) as they are split out (aquifer#11). |

Today the root crate still holds two layers. The **parser** is the format-agnostic core: a
normalized `ConfigValue` tree, the placeholder grammar, a `Resolver` chain and a `from_value`
deserializer that resolves placeholders *while* deserializing. The **managed** layer
(`src/managed`, plus `condition` and `schema`) is the upwell integration: `Cfg<T>`,
`ConfigManager`, `ConfigStore` and the `ConfigReloader` staging engine. It moves back to
`upwell-config` as an adapter (aquifer#14).

## Feature flags (`aquifer`)

| Feature | Default | Effect |
|---|---|---|
| `toml` | yes | TOML sources. |
| `yaml` | no | YAML sources (`serde_yaml_ng`). |
| `watch` | no | File watching and reload on change (`notify`). |
| `di-check` | no | Compile-time DI provider checks (upwell integration). |

## Development

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo nextest run --workspace --all-features
```

## License

MIT
