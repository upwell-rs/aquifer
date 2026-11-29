use aquifer::{Config, ConfigManager, Toml};
use serde::Deserialize;

#[derive(Deserialize, Config)]
struct Http {
    port: u16,
}

fn main() {
    let manager = ConfigManager::<Toml>::from_str("").expect("parse config");

    let _ = manager.get_declared::<Http>();
}
