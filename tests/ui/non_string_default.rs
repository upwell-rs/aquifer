use aquifer::Config;
use serde::Deserialize;

#[derive(Deserialize, Config)]
struct Http {
    #[config(default = 8080)]
    port: u16,
}

fn main() {}
