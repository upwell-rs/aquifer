#![cfg(all(feature = "derive", feature = "toml"))]

use aquifer::schema::{ConfigShape, FieldSchema, ValueSchema, VariantPayload, VariantSchema};
use aquifer::{Config, ConfigManager, ConfigPath, EnumTag, Toml};
use serde::Deserialize;

/// The HTTP listener.
#[derive(Debug, Deserialize, Config)]
#[serde(rename_all = "camelCase")]
#[config(path = "app.http")]
struct Http {
    /// Port to listen on.
    #[config(default = "${ports.http}")]
    listen_port: u16,
    #[serde(rename = "host")]
    bind_host: String,
    timeout_ms: Option<u64>,
    #[serde(skip)]
    #[allow(dead_code)]
    cache: Vec<u8>,
}

#[derive(Debug, PartialEq, Deserialize, Config)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Transport {
    /// Plain TCP.
    #[config(default)]
    Tcp {
        #[config(default = "7000")]
        port: u16,
    },
    UnixSocket {
        path: String,
    },
    #[serde(skip)]
    #[allow(dead_code)]
    Hidden,
}

#[derive(Debug, Default, Deserialize, Config)]
#[config(name = "Limits")]
struct RequestLimits {
    #[config(default = "10")]
    #[serde(default)]
    max: u32,
}

#[derive(Deserialize, Config)]
struct Server {
    #[allow(dead_code)]
    http: Http,
}

#[derive(Deserialize, Config)]
struct Port(#[allow(dead_code)] u16);

#[derive(Deserialize, Config)]
#[allow(dead_code)]
struct Aliased {
    #[serde(alias = "a", alias = "b")]
    value: u8,
    #[serde(rename = "other", alias = "c")]
    renamed: u8,
    plain: u8,
}

mod facade {
    pub use aquifer as config;
}

#[derive(Deserialize, Config)]
#[config(crate = crate::facade::config, path = "facade")]
struct ThroughFacade {
    #[allow(dead_code)]
    #[config(default = "1")]
    value: u8,
}

fn manager(text: &str) -> ConfigManager<Toml> {
    ConfigManager::<Toml>::from_str(text).expect("parse config")
}

fn struct_fields(shape: ConfigShape) -> &'static [FieldSchema] {
    match shape {
        ConfigShape::Struct(fields) => fields,
        other => panic!("expected a struct shape, got {other:?}"),
    }
}

fn enum_variants(shape: ConfigShape) -> (EnumTag, &'static [VariantSchema]) {
    match shape {
        ConfigShape::Enum { tagging, variants } => (tagging, variants),
        other => panic!("expected an enum shape, got {other:?}"),
    }
}

#[test]
fn a_struct_schema_lists_deserialized_fields_by_their_serde_names() {
    let fields = struct_fields(Http::SCHEMA.shape);

    let names: Vec<&str> = fields.iter().map(|field| field.name).collect();

    assert_eq!(names, ["listenPort", "host", "timeoutMs"]);
    assert_eq!(fields[0].ident, "listen_port");
    assert_eq!(fields[1].declared_type, "String");
    assert_eq!(fields[2].declared_type, "Option<u64>");
}

#[test]
fn a_struct_schema_carries_docs_defaults_and_requiredness() {
    let fields = struct_fields(Http::SCHEMA.shape);

    let source = Http::SCHEMA
        .source
        .expect("a derived schema records its declaration");

    assert_eq!(Http::SCHEMA.docs, "The HTTP listener.");
    assert_eq!(source.item, "Http");
    assert_eq!(source.location.file, file!());

    assert_eq!(fields[0].docs, "Port to listen on.");
    assert_eq!(fields[0].default, Some("${ports.http}"));
    assert!(!fields[0].required, "a defaulted field is not required");
    assert!(fields[1].required, "a plain field is required");
    assert!(!fields[2].required, "an Option field is not required");
}

#[test]
fn a_field_of_a_derived_type_is_described_by_its_declared_schema() {
    let fields = struct_fields(Server::SCHEMA.shape);

    let value = (fields[0].value)();

    assert!(
        matches!(value, ValueSchema::Config { schema, .. } if schema.docs == "The HTTP listener.")
    );
}

#[test]
fn schema_records_aliases() {
    let fields = struct_fields(Aliased::SCHEMA.shape);

    let aliases: Vec<(&str, &[&str])> = fields
        .iter()
        .map(|field| (field.name, field.aliases))
        .collect();

    assert_eq!(
        aliases,
        [
            ("value", &["a", "b"][..]),
            ("other", &["c"][..]),
            ("plain", &[][..])
        ]
    );
}

#[test]
fn a_tuple_struct_is_described_as_its_value() {
    assert!(matches!(Port::SCHEMA.shape, ConfigShape::Value(_)));
}

#[test]
fn an_enum_schema_reports_its_tagging_and_deserialized_variants() {
    let (tagging, variants) = enum_variants(Transport::SCHEMA.shape);

    let names: Vec<&str> = variants.iter().map(|variant| variant.name).collect();

    assert!(matches!(tagging, EnumTag::Internal { tag: "kind" }));
    assert_eq!(names, ["tcp", "unix_socket"]);
    assert!(variants[0].default && !variants[1].default);
    assert_eq!(variants[0].docs, "Plain TCP.");
    assert!(
        matches!(variants[0].payload, VariantPayload::Struct([port]) if port.default == Some("7000"))
    );
}

#[test]
fn the_name_is_the_type_name_unless_overridden() {
    assert_eq!(Http::NAME, "Http");
    assert_eq!(RequestLimits::NAME, "Limits");
}

#[test]
fn a_declared_path_is_the_config_path() {
    assert_eq!(Http::PATH, "app.http");
}

#[test]
fn field_defaults_fill_missing_fields_through_templates() {
    let manager = manager("[ports]\nhttp = 9000\n\n[app.http]\nhost = \"localhost\"\n");

    let http = manager.get_declared::<Http>().expect("read http");

    assert_eq!(http.listen_port, 9000);
    assert_eq!(http.bind_host, "localhost");
    assert_eq!(http.timeout_ms, None);
}

#[test]
fn the_default_variant_is_used_when_the_config_names_none() {
    let manager = manager("[transport]\n");

    let transport = manager
        .get_config::<Transport>("transport")
        .expect("read transport");

    assert_eq!(transport, Transport::Tcp { port: 7000 });
}

#[test]
fn a_type_deriving_default_keeps_its_own_default_beside_the_config_default() {
    let manager = manager("[limits]\n");

    let limits = manager
        .get_config::<RequestLimits>("limits")
        .expect("read limits");

    assert_eq!(RequestLimits::default().max, 0);
    assert_eq!(limits.max, 10);
}

#[test]
fn a_crate_override_reaches_aquifer_through_a_reexport() {
    let manager = manager("[facade]\n");

    let value = manager
        .get_declared::<ThroughFacade>()
        .expect("read through the facade");

    assert_eq!(value.value, 1);
    assert_eq!(ThroughFacade::PATH, "facade");
}

#[derive(Debug, PartialEq, Deserialize, Config)]
struct OptionalOnly {
    verbose: Option<bool>,
    label: Option<String>,
}

#[test]
fn an_all_option_type_binds_with_its_table_missing() {
    let manager = manager("[other]\n");

    let value = manager
        .get_config::<OptionalOnly>("optional")
        .expect("read optional");

    assert_eq!(
        value,
        OptionalOnly {
            verbose: None,
            label: None
        }
    );
}

#[derive(Debug, Deserialize, Config)]
struct RequiredOnly {
    #[allow(dead_code)]
    name: String,
}

#[test]
fn a_type_with_a_required_field_is_missing_path_when_its_table_is_missing() {
    let manager = manager("[other]\n");

    let error = manager.get_config::<RequiredOnly>("absent").unwrap_err();

    assert!(
        matches!(error.kind(), aquifer::ConfigErrorKind::MissingPath { path } if path == "absent")
    );
}
