use aquifer::Defaults;

static DEFAULTS: Defaults = aquifer::defaults!("config/defaults.conf", format = Xml);

fn main() {
    let _ = &DEFAULTS;
}
