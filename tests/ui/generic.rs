use aquifer::Config;
use serde::Deserialize;

#[derive(Deserialize, Config)]
struct Wrapper<T> {
    value: T,
}

fn main() {}
