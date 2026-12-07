//! Generated documents: random trees written in random RON styles (structs named and anonymous,
//! maps, `Some`, one line or many, trailing commas or not, comments), edited at random paths.
//! Every edit must read back as the file's tree with the edit applied, which `edit` checks.

use super::{Op, edit, int, str, table, tree};
use crate::ConfigValue;

/// A small, seeded xorshift generator, so a failure replays.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % bound as u64).expect("a small bound")
    }

    fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

const KEYS: &[&str] = &["a", "b", "c", "type", "my-key", "port", "x1"];
const TEXTS: &[&str] = &["app", "a ) // not a comment", "(x: 1)", "/* no */", "it's"];

/// A random leaf, or a table while `depth` allows.
fn value(rng: &mut Rng, depth: usize) -> ConfigValue {
    match rng.below(if depth < 3 { 6 } else { 4 }) {
        0 => int(i128::from(rng.next() % 1000)),
        1 => str(rng.pick(TEXTS)),
        2 => ConfigValue::Bool(rng.chance(2)),
        3 => ConfigValue::Array(vec![int(1), str(rng.pick(TEXTS))]),
        _ => random_table(rng, depth + 1),
    }
}

/// A random table of distinct keys, possibly empty.
fn random_table(rng: &mut Rng, depth: usize) -> ConfigValue {
    let mut entries: Vec<(&str, ConfigValue)> = Vec::new();

    for _ in 0..rng.below(4) {
        let key = rng.pick(KEYS);

        if entries.iter().all(|(existing, _)| *existing != key) {
            let item = value(rng, depth);

            entries.push((key, item));
        }
    }

    table(entries)
}

/// `value` as RON text in random styles, at `depth` levels of indentation.
fn write(rng: &mut Rng, value: &ConfigValue, depth: usize, out: &mut String) {
    match value {
        ConfigValue::Table(entries) => write_table(rng, entries, depth, out),
        ConfigValue::Str(text) => {
            out.push_str(&ron::to_string(&text.to_source()).expect("a string"));
        }
        ConfigValue::Array(items) => {
            out.push('[');

            for item in items {
                write(rng, item, depth, out);
                out.push_str(", ");
            }

            out.push(']');
        }
        ConfigValue::Int(int) => out.push_str(&int.to_string()),
        ConfigValue::Bool(b) => out.push_str(&b.to_string()),
        other => unreachable!("the generator makes no {other:?}"),
    }
}

fn write_table(rng: &mut Rng, entries: &[(String, ConfigValue)], depth: usize, out: &mut String) {
    let structure = !entries.is_empty() && !rng.chance(3);
    let wrapped = rng.chance(5);
    let lines = rng.chance(2);
    let trailing = rng.chance(2);
    let indent = "    ".repeat(depth + 1);

    if wrapped {
        out.push_str("Some(");
    }

    out.push_str(match (structure, rng.chance(2)) {
        (true, true) => "Name(",
        (true, false) => "(",
        (false, _) => "{",
    });

    for (index, (key, item)) in entries.iter().enumerate() {
        if lines {
            out.push('\n');
            out.push_str(&indent);

            if rng.chance(4) {
                out.push_str("// about the next entry (\n");
                out.push_str(&indent);
            }
        } else if index > 0 {
            out.push(' ');
        }

        match structure {
            true if key.contains('-') || key == "type" => out.push_str(&format!("r#{key}")),
            true => out.push_str(key),
            false => out.push_str(&format!("\"{key}\"")),
        }

        out.push_str(": ");
        write(rng, item, depth + 1, out);

        if index + 1 < entries.len() || trailing {
            out.push(',');
        }

        if lines && rng.chance(4) {
            out.push_str(" // a note /* ) */");
        } else if rng.chance(6) {
            out.push_str(" /* a /* nested */ note */");
        }
    }

    if lines {
        out.push('\n');
        out.push_str(&"    ".repeat(depth));
    }

    out.push(if structure { ')' } else { '}' });

    if wrapped {
        out.push(')');
    }
}

/// A random path to a table's entry, existing or new, walking only through tables.
fn path(rng: &mut Rng, root: &ConfigValue) -> String {
    let mut segments = Vec::new();
    let mut current = root;

    while let ConfigValue::Table(entries) = current {
        let tables: Vec<&(String, ConfigValue)> = entries
            .iter()
            .filter(|(_, item)| matches!(item, ConfigValue::Table(_)))
            .collect();

        if tables.is_empty() || rng.chance(3) {
            let last = match entries.is_empty() || rng.chance(3) {
                true => rng.pick(KEYS).to_string(),
                false => entries[rng.below(entries.len())].0.clone(),
            };

            segments.push(last);
            break;
        }

        let (key, item) = tables[rng.below(tables.len())];

        segments.push(key.clone());
        current = item;
    }

    segments.join(".")
}

#[test]
fn random_edits_of_random_documents_read_back_as_the_edit() {
    let mut rng = Rng(0x5EED_CAFE_F00D_D00D);

    for _ in 0..400 {
        let root = random_table(&mut rng, 0);
        let mut text = String::new();

        if rng.chance(3) {
            text.push_str("#![enable(implicit_some)]\n// generated\n");
        }

        write(&mut rng, &root, 0, &mut text);

        let mut current = root;

        for _ in 0..3 {
            let target = path(&mut rng, &current);
            let op = if rng.chance(3) {
                Op::Remove(&target)
            } else {
                Op::Set(&target, value(&mut rng, 2))
            };

            text = edit(&text, &[op]);
            current = tree(&text);
        }
    }
}
