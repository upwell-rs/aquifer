use serde::Deserialize;

use super::*;
use crate::{ConfigManager, Reloader, Toml};

const CONFIG: &str = "[app.server]\nport = 8080\n";

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Server {
    port: u16,
}

impl ConfigProperties for Server {
    const NAME: &'static str = "Server";
}

impl ConfigPath for Server {
    const PATH: &'static str = "app.server";
}

fn manager() -> ConfigManager<Toml> {
    ConfigManager::<Toml>::from_str(CONFIG).expect("parse config")
}

#[test]
fn a_declared_binding_is_bound_at_the_declared_path() {
    let binding = ConfigBinding::declared::<Server>();

    assert_eq!(binding.path, "app.server");
    assert_eq!(binding.type_name, "Server");
}

#[test]
fn get_declared_reads_the_declared_path() {
    let manager = manager();

    let server = manager.get_declared::<Server>().expect("read server");

    assert_eq!(server, Server { port: 8080 });
}

#[test]
fn with_declared_registers_the_type_at_the_declared_path() {
    let manager = manager().with_declared::<Server>();

    let paths: Vec<&str> = manager
        .bindings()
        .iter()
        .map(|binding| binding.path.as_str())
        .collect();

    assert_eq!(paths, ["app.server"]);
}

#[test]
fn bind_declared_reads_the_declared_path() {
    let reloader = Reloader::new(manager());

    let server = reloader.bind_declared::<Server>().expect("bind server");

    assert_eq!(*server.get(), Server { port: 8080 });
}
