use aquifer::Config;
use serde::Deserialize;

#[derive(Deserialize, Config)]
#[config(paht = "app.http")]
struct Http {
    port: u16,
}

fn main() {}
