use aquifer::Config;
use serde::Deserialize;

#[derive(Deserialize, Config)]
struct App {
    #[config(nested)]
    name: String,
}

fn main() {}
