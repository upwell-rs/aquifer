use aquifer::Config;
use serde::Deserialize;

#[derive(Deserialize, Config)]
#[config(validate)]
enum Mode {
    Fast,
    Slow,
}

fn main() {}
