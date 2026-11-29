use aquifer::Config;
use serde::Deserialize;

#[derive(Deserialize, Config)]
struct Http {
    #[config(path = "app.http")]
    port: u16,
}

fn main() {}
