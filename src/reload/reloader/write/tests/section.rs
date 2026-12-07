//! `write_section`: only the leaves that changed reach the file.

use serde::{Deserialize, Serialize};

use super::Fixture;
use crate::Config;
use crate::write::WriteErrorKind;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, Config)]
#[config(path = "server")]
struct Server {
    host: String,
    port: u16,
    name: String,
    level: Option<u8>,
}

const SERVER: &str = "[server]\nlevel = 3\nname = \"old\"\nport = \"${PORT:8080}\"\n";

fn server(port: u16, name: &str, level: Option<u8>) -> Server {
    Server {
        host: "example.com".to_string(),
        port,
        name: name.to_string(),
        level,
    }
}

#[test]
fn write_section_writes_only_the_changed_leaves() {
    let fixture = Fixture::with_env(Some(SERVER), &[("APP_SERVER__HOST", "example.com")]);
    let live = fixture
        .reloader
        .bind_declared::<Server>()
        .expect("bind server");

    let report = fixture
        .reloader
        .write_section(&server(8080, "new", Some(3)))
        .expect("the section is written");

    assert!(report.written);
    assert_eq!(
        fixture.text().as_deref(),
        Some("[server]\nlevel = 3\nname = \"new\"\nport = \"${PORT:8080}\"\n"),
        "the environment's host is not copied, and the unchanged template stays"
    );
    assert_eq!(*live.get(), server(8080, "new", Some(3)));
}

#[test]
fn write_section_removes_a_leaf_the_value_no_longer_has() {
    let fixture = Fixture::with_env(Some(SERVER), &[("APP_SERVER__HOST", "example.com")]);

    fixture
        .reloader
        .write_section(&server(8080, "old", None))
        .expect("the section is written");

    assert_eq!(
        fixture.text().as_deref(),
        Some("[server]\nname = \"old\"\nport = \"${PORT:8080}\"\n")
    );
}

#[test]
fn write_section_refuses_to_replace_a_changed_template() {
    let fixture = Fixture::with_env(Some(SERVER), &[("APP_SERVER__HOST", "example.com")]);

    let refused = fixture
        .reloader
        .write_section(&server(9090, "old", Some(3)));

    assert!(matches!(
        refused.expect_err("the port is a template").kind(),
        WriteErrorKind::Templated { path } if path == "server.port"
    ));
    assert_eq!(fixture.text().as_deref(), Some(SERVER));
}

#[test]
fn write_section_writes_every_leaf_of_a_section_with_no_committed_value() {
    let fixture = Fixture::new(None);

    let report = fixture
        .reloader
        .write_section(&server(80, "web", None))
        .expect("the section is written");

    assert!(report.created);
    assert_eq!(
        fixture.text().as_deref(),
        Some("[server]\nhost = \"example.com\"\nport = 80\nname = \"web\"\n")
    );
}
