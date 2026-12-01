# Secrets (aquifer#9)

Aquifer must not leak a config value through its own output, and must not keep a plaintext
copy of a resolved value longer than the value itself lives. Version tags from providers (the
third bullet of #9) moved to #8, which redesigns the provider trait.

## `Secret<T>`

`aquifer::Secret<T>` wraps one bound value.

- **Deserialize** forwards to `T::deserialize`, so `Secret<String>`, `Secret<u16>` and
  `Secret<MyType>` bind and coerce exactly like the bare type, through the existing serde path.
- **Debug** prints `Secret(..)`, matching `ResolvedConfig(..)`.
- **Access** is `expose(&self) -> &T` and `into_exposed(self) -> T`; `grep expose` finds every
  read. `new`, `From<T>`, `Clone` (when `T: Clone`) and `Default` (when `T: Default`) are
  provided.
- **Not implemented, by ruling:** `Display`, `Serialize`, `PartialEq`, `Hash`. A secret cannot
  be printed, dumped back out or compared by accident. Without `Display`, `to_string()` does
  not compile instead of silently producing the redacted text where the value was meant.
- **Schema:** `Secret<T>` is a `DescribedValue` with `T`'s shape. `#[derive(Config)]` sets
  `FieldSchema::secret` when the field type names `Secret` anywhere (syntactic, so
  `Option<Secret<String>>` counts and a type alias does not), and `FieldSchema`'s `Debug`
  then shows the default as `".."`. The `default` field itself keeps the template, which is
  compile-time source text, usually a `${KEY}` placeholder.

## No plaintext in reload state

`ResolveCtx` records each placeholder a deserialization pass consumed, so a reload can tell
whether a binding changed. It records the placeholder and a `Fingerprint`: a keyed 64-bit
hash (`std::hash::RandomState`, SipHash, one key per process in a `OnceLock`) of the
resolved value. A reload resolves the placeholder again and compares fingerprints.

This is change detection, not cryptographic protection: a 64-bit hash of a low-entropy value
can be brute-forced by someone who can read the process and call its hasher, and a collision
(about 2⁻⁶⁴) hides one change. The key is per process rather than per manager so that
`ResolveCtx::new` keeps its public signature.

What still holds plaintext, and why:

| Where | Why it stays |
| --- | --- |
| The merged `ConfigValue` tree in `ConfigManager` / reloader `State` | Every read and property-path placeholder resolves against it. It holds source text: a literal in a file, or `${KEY}` when the value comes from a resolver. |
| `ConfigSnapshot::raw` | A clone of the binding's unresolved subtree from that tree, compared to detect file edits. No resolved value. |
| `ResolvedConfig` | Its purpose is to carry rendered values to condition callbacks; its `Debug` is redacted. |
| Resolver outputs and render buffers | Transient `String`s dropped after deserialization, not wiped. |

## `zeroize` feature

Owner's choice: yes, behind an additive feature. `Secret<T>` has no `Drop` in either
configuration, because a `Drop` impl cannot depend on `T: Zeroize`, and a feature must not
change existing behaviour. Instead:

- `impl<T: Zeroize> Zeroize for Secret<T>`: wipe explicitly.
- `impl<T: ZeroizeOnDrop> ZeroizeOnDrop for Secret<T>`: so `Secret<Zeroizing<T>>`, which
  deserializes through zeroize's `serde` feature, wipes on drop.

Trade-off: wipe-on-drop is opt-in per field (`Secret<Zeroizing<String>>`, more to type)
rather than automatic, but there is one secret type, and enabling the feature, even through
another crate, changes nothing for code that does not ask for it. The table above is not
wiped.

## Redaction audit

| Path | Status |
| --- | --- |
| serde's `invalid_type` / `invalid_value` / `unknown_variant` messages via `TemplateError` | **Fixed:** overridden to name the kind of input and the accepted variants, never the input. |
| `ConfigOverlay`'s derived `Debug` | **Fixed:** lists paths only. |
| `FieldSchema`'s `Debug` of a `Secret` field's default | **Fixed:** shown as `".."`. |
| `TemplateErrorKind` coercion errors (`ParseAs`, `OutOfRange`, ...), `Provider`, `MissingPlaceholder` | Already safe: name a type or a key. |
| `tracing` in `resolve`, `managed`, `reload`, `trigger::report` | Already safe: keys, paths, counts; reload failures log the error, covered above. |
| `TemplateErrorKind::Syntax` from format parsers (TOML quotes the offending source line) and the YAML `unrepresentable YAML number` message | **Deferred:** raw source text, not a resolved value, inside `src/format`; needs its own change. |
| `TemplateErrorKind::Message` from a user `Deserialize` impl's own `custom` text | Out of reach: aquifer cannot police another impl's message. |
| `Debug` of `ConfigValue`, `ConfigStr`, `Placeholder`, `DefaultSpec` | By design: they are the raw tree and compile-time defaults, and print it. |
