use aquifer::Config;
use serde::Deserialize;

#[derive(Deserialize, Config)]
struct Pool {
    max: u32,
}

#[derive(Deserialize, Config)]
#[config(validate)]
struct Server {
    #[validate(nested)]
    pool: Pool,
}

fn main() {}
