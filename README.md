# aquifer

Layered, format-agnostic configuration for Rust: a normalized `ConfigValue` tree, a
placeholder grammar (`${KEY}` / `${KEY:default}`) resolved through a `Resolver` chain while
deserializing, and staged, all-or-nothing reload.

> **Status: pre-release.** This crate was split out of
> [`upwell-config`](https://github.com/upwell-rs/upwell/tree/master/crates/config) with its
> full history (`git filter-repo`; upwell commit references in messages are rewritten to
> `upwell-rs/upwell#N`). It has no dependency on upwell; upwell integrates it (aquifer#14).
> The roadmap is tracked in the [issues](https://github.com/upwell-rs/aquifer/issues).

```rust,ignore
use aquifer::{ConfigManager, ConfigProperties, Reloader, Toml};

#[derive(serde::Deserialize)]
struct Server {
    port: u16,
}

impl ConfigProperties for Server {
    const NAME: &'static str = "Server";
}

let manager = ConfigManager::<Toml>::load_in("config".as_ref(), &[])?;
let reloader = Reloader::new(manager);
let server = reloader.bind::<Server>("server")?;

let staged = reloader.stage()?;          // re-read every source, nothing published yet
for change in staged.changed() {
    println!("{} changed", change.path);
}
staged.commit()?;                        // publish atomically; drop `staged` to abort

println!("port {}", server.get().port);
```

## Layout

| Path | Crate |
|---|---|
| `/` (root) | `aquifer`, the configuration core. |
| `crates/*` | Companion crates (`aquifer-toml`, `aquifer-tokio`, ...) as they are split out (aquifer#11). |

The root crate holds two layers. The **parser** is the format-agnostic core: a normalized
`ConfigValue` tree, the placeholder grammar, a `Resolver` chain and a `from_value`
deserializer that resolves placeholders *while* deserializing. On top of it, `ConfigManager`
discovers and merges `application[-<profile>].<ext>` files, and `Reloader` re-reads them and
publishes changed values into typed `Live<T>` handles: staged, inspectable, and committed
atomically with no locks.

## Feature flags (`aquifer`)

| Feature | Default | Effect |
|---|---|---|
| `toml` | yes | TOML sources. |
| `yaml` | no | YAML sources (`serde_yaml_ng`). |
| `watch` | no | File watching and reload on change (`notify`). |
| `dirs` | yes | Application directories with native or XDG layouts (`etcetera`). |

## Development

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo nextest run --workspace --all-features
```

## License

MIT
