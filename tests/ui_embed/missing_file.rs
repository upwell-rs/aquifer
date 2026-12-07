use aquifer::Defaults;

static DEFAULTS: Defaults = aquifer::defaults!("config/does-not-exist.toml");

fn main() {
    let _ = &DEFAULTS;
}
