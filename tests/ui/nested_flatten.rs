use aquifer::Config;
use serde::Deserialize;

#[derive(Deserialize, Config)]
struct Database {
    #[config(default = "4")]
    pool: u16,
}

#[derive(Deserialize, Config)]
struct App {
    #[serde(flatten)]
    #[config(nested)]
    database: Database,
}

fn main() {}
