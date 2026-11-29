use aquifer::Config;
use serde::Deserialize;

#[derive(Deserialize, Config)]
enum Transport {
    #[config(default)]
    Tcp,
    #[config(default)]
    Udp,
}

fn main() {}
