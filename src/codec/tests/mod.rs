//! `ConfigReader` and the built-in `Codec` impls: fixtures shared by the topic modules.

use std::collections::HashMap;

use crate::resolve::ResolvedDependency;
use crate::{ConfigReader, ConfigValue, MapResolver, ResolveCtx, ResolverChain, TemplateError};

#[cfg(feature = "serde")]
mod absent;
#[cfg(feature = "serde")]
mod agreement;
#[cfg(feature = "serde")]
mod bridge;
#[cfg(feature = "serde")]
mod budgets;
mod reader;

/// How long the `deep.*` chain in the fixture root is: longer than the resolution depth
/// limit of 64.
const DEEP_CHAIN: usize = 70;

/// The values the fixture resolvers answer with.
const RESOLVED: [(&str, &str); 9] = [
    ("PORT", "8080"),
    ("NEG", "-1"),
    ("BIG", "300"),
    ("FLAG", "true"),
    ("NAME", "svc"),
    ("PI", "3.5"),
    ("CH", "x"),
    ("IP", "::1"),
    ("EMPTY", ""),
];

/// A string leaf parsed for placeholders.
fn s(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("valid template")
}

fn int(n: i128) -> ConfigValue {
    ConfigValue::Int(n)
}

#[cfg(feature = "serde")]
fn float(f: f64) -> ConfigValue {
    ConfigValue::Float(f)
}

fn arr<const N: usize>(items: [ConfigValue; N]) -> ConfigValue {
    ConfigValue::Array(items.into())
}

fn table<const N: usize>(entries: [(&str, ConfigValue); N]) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

/// The tree that property-path placeholders resolve against: plain values under `app`, a
/// reference cycle under `cycle` and a chain longer than the depth limit under `deep`.
fn fixture_root() -> ConfigValue {
    let deep = (0..DEEP_CHAIN)
        .map(|index| (format!("k{index}"), s(&format!("${{deep.k{}}}", index + 1))))
        .chain([(format!("k{DEEP_CHAIN}"), s("end"))])
        .collect();

    table([
        (
            "app",
            table([
                ("port", int(8080)),
                ("name", s("${NAME}")),
                ("list", arr([int(1), int(2)])),
            ]),
        ),
        (
            "cycle",
            table([("a", s("${cycle.b}")), ("b", s("${cycle.a}"))]),
        ),
        ("deep", ConfigValue::Table(deep)),
    ])
}

fn fixture_resolvers() -> ResolverChain {
    let values: HashMap<String, String> = RESOLVED
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();

    ResolverChain(vec![Box::new(MapResolver(values))])
}

/// Runs `read` over `node` with a fresh context on the fixture root and resolvers, and
/// returns its result with the placeholders it resolved.
fn read<T>(
    node: &ConfigValue,
    read: impl FnOnce(ConfigReader<'_, '_, ResolverChain>) -> Result<T, TemplateError>,
) -> (Result<T, TemplateError>, Vec<ResolvedDependency>) {
    let root = fixture_root();
    let resolvers = fixture_resolvers();
    let mut ctx = ResolveCtx::new(&root, &resolvers);

    let result = read(ConfigReader::new(node, &mut ctx));

    (result, ctx.into_resolved_dependencies())
}
