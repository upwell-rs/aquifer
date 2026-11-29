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
| `crates/aquifer` | The configuration core (today still including the upwell adapter layer). |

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
