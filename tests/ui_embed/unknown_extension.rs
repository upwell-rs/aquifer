use aquifer::Defaults;

static DEFAULTS: Defaults = aquifer::defaults!("config/defaults.ini");

fn main() {
    let _ = &DEFAULTS;
}
