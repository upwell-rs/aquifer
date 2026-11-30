# Error ownership (aquifer#10)

Every public error type has one owning module, covers one family of failures, and nests the
errors below it as a typed `#[source]`.

| Type | Module | Covers |
| --- | --- | --- |
| `ConfigError` | `managed` | Loading, merging and binding: file I/O, parse, unsupported format, missing path, placeholder substitution, and a resolver failure while reading a load-time key (`UPWELL_PROFILES`). |
| `TemplateError` / `TemplateErrorKind` | `error` | Template parsing, placeholder resolution, typed deserialization, and a format parser rejecting source text (`Syntax`). |
| `ProviderError` | `provider` | A `Resolver` that owns a key but cannot answer: `NotFound`, `Auth`, `Timeout`, `Unavailable`. |
| `ReloadError` | `reload` | Re-reading, re-binding and committing a staged reload. |
| `ConfigOverlayError` | `managed::overlay` | Recording one overlay assignment: bad path, bad template, out-of-range number. |
| `DirectoriesError` | `dirs` | Resolving application directories (`dirs` feature): no home, invalid name. |

## Nesting

```text
ReloadError ──Load/Bind──▶ ConfigError ──Parse/Substitution──▶ TemplateError ──▶ TemplateErrorKind
                                │                                                   ├─ Provider ──▶ ProviderError ──▶ cause
                                │                                                   └─ Syntax ─────▶ toml::de::Error / serde_yaml_ng::Error
                                └──Provider──▶ ProviderError ──▶ cause
ConfigOverlayError ──InvalidValue──▶ TemplateError
```

`ProviderError` is separate from `TemplateError`: a resolver does not know which placeholder
it answers, so `TemplateErrorKind::Provider` adds the placeholder key and `ConfigError::Provider`
adds the load-time key.

## Resolver semantics

`Ok(None)` means "no value here": the chain continues and a placeholder default may apply.
`Err(ProviderError)` means the resolver owns the key but cannot answer, including
`NotFound` for a deleted secret. It stops the chain (fail closed), later resolvers are not
consulted and the placeholder default is not used.

## Rules

1. Sources stay typed through `#[source]`; an error is never flattened with `to_string()`.
   Only a failure with no typed origin (a YAML number that cannot be represented, a
   `serde::de::Error::custom` message) is a `Message(String)`.
2. Messages never contain resolved values, which commonly hold credentials and are logged on
   reload. Errors name keys, paths and failure kinds only. A `ProviderError` cause must follow
   the same rule.
3. Aquifer's errors never name upwell. Upwell maps them in its own adapter (aquifer#14).
4. The drivers keep the typed `ReloadTarget::Error` (and tokio's `JoinError`) and log them with
   `%error`; `TriggerError` (#7) owns starting and re-arming and names causes, never values.

`tests/baseline/harness.rs` maps `ConfigError` and `ReloadError` to a test-owned `Failure`
kind, so a new variant needs at most a mapping edit there (today the wildcard arm maps
`ConfigError::Provider` to `Failure::Other`).
