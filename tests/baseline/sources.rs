//! Required versus optional sources, and which failures a load reports.
//!
//! A directory load treats every file as optional; an exact-file load requires its base file
//! and treats profile siblings as optional. A file that exists but does not parse is always an
//! error.

use crate::harness::{Failure, Fixture, Formats, Tree, empty, int, load_dir, load_exact, table};

/// One source scenario: files on disk, how they are loaded, and the outcome.
struct Case {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    load: Load,
    expected: fn() -> Result<Tree, Failure>,
}

/// How a [`Case`] loads its fixture.
enum Load {
    /// A TOML directory load with these explicit profiles.
    Dir(&'static [&'static str]),
    /// An exact-file load of this file with these explicit profiles.
    Exact(&'static str, &'static [&'static str]),
}

const CASES: &[Case] = &[
    Case {
        name: "a directory without any config file loads an empty tree",
        files: &[],
        load: Load::Dir(&["dev"]),
        expected: || Ok(empty()),
    },
    Case {
        name: "a directory without a base file still applies an active profile",
        files: &[("application-dev.toml", "x = 1\n")],
        load: Load::Dir(&["dev"]),
        expected: || Ok(table(&[("x", int(1))])),
    },
    Case {
        name: "a TOML load ignores YAML files",
        files: &[("application.yaml", "x: 1\n")],
        load: Load::Dir(&[]),
        expected: || Ok(empty()),
    },
    Case {
        name: "a malformed base file fails the directory load",
        files: &[("application.toml", "x = \n")],
        load: Load::Dir(&[]),
        expected: || Err(Failure::Parse),
    },
    Case {
        name: "a malformed active profile fails the directory load",
        files: &[
            ("application.toml", "x = 1\n"),
            ("application-dev.toml", "x = \n"),
        ],
        load: Load::Dir(&["dev"]),
        expected: || Err(Failure::Parse),
    },
    Case {
        name: "a malformed inactive profile is never read",
        files: &[
            ("application.toml", "x = 1\n"),
            ("application-dev.toml", "x = \n"),
        ],
        load: Load::Dir(&[]),
        expected: || Ok(table(&[("x", int(1))])),
    },
    Case {
        name: "an exact load requires its base file",
        files: &[],
        load: Load::Exact("settings.toml", &[]),
        expected: || Err(Failure::Io),
    },
    Case {
        name: "an exact load uses its own stem for profile siblings",
        files: &[
            ("settings.toml", "x = 1\ny = 1\n"),
            ("settings-dev.toml", "x = 2\n"),
        ],
        load: Load::Exact("settings.toml", &["dev"]),
        expected: || Ok(table(&[("x", int(2)), ("y", int(1))])),
    },
    Case {
        name: "an exact load skips a missing profile sibling",
        files: &[("settings.toml", "x = 1\n")],
        load: Load::Exact("settings.toml", &["dev"]),
        expected: || Ok(table(&[("x", int(1))])),
    },
    Case {
        name: "an exact load ignores application-<profile> siblings of another stem",
        files: &[
            ("settings.toml", "x = 1\n"),
            ("application-dev.toml", "x = 2\n"),
        ],
        load: Load::Exact("settings.toml", &["dev"]),
        expected: || Ok(table(&[("x", int(1))])),
    },
    Case {
        name: "an exact load rejects an extension the format does not read",
        files: &[("settings.ini", "x = 1\n")],
        load: Load::Exact("settings.ini", &[]),
        expected: || Err(Failure::UnsupportedFormat),
    },
    Case {
        name: "an exact load rejects a file without an extension",
        files: &[("settings", "x = 1\n")],
        load: Load::Exact("settings", &[]),
        expected: || Err(Failure::UnsupportedFormat),
    },
    Case {
        name: "a malformed exact base file fails the load",
        files: &[("settings.toml", "x = \n")],
        load: Load::Exact("settings.toml", &[]),
        expected: || Err(Failure::Parse),
    },
];

#[test]
fn loads_skip_optional_sources_and_report_required_and_malformed_ones() {
    for case in CASES {
        let fixture = Fixture::with(case.files);

        let loaded = match case.load {
            Load::Dir(explicit) => load_dir(&fixture, Formats::Toml, None, explicit),
            Load::Exact(file, explicit) => load_exact(&fixture, file, explicit),
        };

        assert_eq!(loaded, (case.expected)(), "case: {}", case.name);
    }
}
