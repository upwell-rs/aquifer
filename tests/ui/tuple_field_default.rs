use aquifer::Config;
use serde::Deserialize;

#[derive(Deserialize, Config)]
struct Port(#[config(default = "8080")] u16);

fn main() {}
