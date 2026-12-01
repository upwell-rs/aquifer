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
use aquifer::{Config, ConfigManager, Reloader, Toml};

/// The HTTP server.
#[derive(serde::Deserialize, Config)]
#[config(path = "server")]
struct Server {
    /// Port to listen on.
    #[config(default = "${PORT:8080}")]
    port: u16,
}

let manager = ConfigManager::<Toml>::load_in("config".as_ref(), &[])?;
let reloader = Reloader::new(manager);
let server = reloader.bind_declared::<Server>()?;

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
| `crates/aquifer-macros` | `#[derive(Config)]`, re-exported as `aquifer::Config`. |
| `crates/*` | Companion crates for heavy dependencies, as they are split out (aquifer#11). Formats and profiles are features of `aquifer` instead. |

The root crate holds two layers. The **parser** is the format-agnostic core: a normalized
`ConfigValue` tree, the placeholder grammar, a `Resolver` chain and a `from_value`
deserializer that resolves placeholders *while* deserializing. On top of it, `ConfigManager`
discovers and merges `application[-<profile>].<ext>` files, and `Reloader` re-reads them and
publishes changed values into typed `Live<T>` handles: staged, inspectable, and committed
atomically with no locks.

`#[derive(Config)]` gives a config type its full static schema as constants: fields with
their serde names, types, docs, defaults and declaration positions, so editor tooling can
offer completions and validation without running the application. `#[config(path = "..")]`
also declares where the type lives, for `get_declared` and the other `*_declared` APIs.

## Feature flags (`aquifer`)

| Feature | Default | Effect |
|---|---|---|
| `toml` | yes | `format::toml` and `Toml`, which joins the `Enabled` format set. |
| `yaml` | no | `format::yaml` and `Yaml` (`serde_yaml_ng`), which joins the `Enabled` format set. |
| `json` | no | `format::json` and `Json` (`.json`, `serde_json`), which joins the `Enabled` format set. |
| `json5` | no | `format::json5` and `Json5` (`.json5`, `json5`), which joins the `Enabled` format set. |
| `ron` | no | `format::ron` and `Ron` (`.ron`, `ron`), which joins the `Enabled` format set. |
| `sonic-rs` | no | `format::sonic` and `SonicJson` (`.json`, `sonic-rs`), which joins the `Enabled` format set ahead of `Json`: with both on, `.json` files parse with `sonic-rs`. |
| `watch` | no | `watch::NotifyWatcher` and `Reloader::watch()`: reload when a config file changes (`notify`), with no async runtime. |
| `tokio` | no | `aquifer::tokio`: `ReloadDriver` on a tokio runtime and a `SIGHUP` trigger (`tokio`). |
| `dirs` | yes | Application directories with native or XDG layouts (`etcetera`). |
| `derive` | yes | `#[derive(Config)]` with static schema and defaults (`aquifer-macros`). |

By default, `ConfigManager` and `Reloader` read with `Enabled`, the format set built from every
active format feature, in the order of the table above. To read one specific format, name it:
`ConfigManager<Toml>`, or a set such as `Cons<Toml, Json>`. Don't rely on `Enabled` for that,
since turning on another format feature, possibly through a dependency, changes it. With a
single format feature on, `ConfigManager` and `ConfigManager<Toml>` are the same type.

Reloads can be requested by anything that implements `Trigger` or `Watcher`, and a
`ReloadDriver` (std-only, on its own thread; or the tokio one) runs them one at a time with
bursts coalesced. Nothing is stored in `ConfigManager`: starting a driver returns a handle, and
dropping it stops the triggers.

```rust,ignore
let _watching = reloader.watch()?; // `watch` feature: reload on file changes, no runtime
```

## Development

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo nextest run --workspace --all-features
```

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
