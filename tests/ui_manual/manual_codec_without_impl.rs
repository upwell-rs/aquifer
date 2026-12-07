use aquifer::Config;
use serde::Deserialize;

#[derive(Deserialize, Config)]
#[config(codec = manual)]
struct Http {
    port: u16,
}

fn main() {}
