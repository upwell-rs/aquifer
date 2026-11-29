//! Layer precedence for directory loads: `application` first, then each active
//! `application-<profile>` in order, each deep-merged over the result so far.

use crate::harness::{Fixture, Formats, Tree, int, list, load_dir, table, text};

/// One precedence scenario: files on disk, the active profiles, and the merged tree.
struct Case {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    env_profiles: Option<&'static str>,
    explicit: &'static [&'static str],
    expected: fn() -> Tree,
}

const BASE_AND_TWO_PROFILES: &[(&str, &str)] = &[
    ("application.toml", "x = \"base\"\nbase_only = 1\n"),
    ("application-dev.toml", "x = \"dev\"\n"),
    ("application-eu.toml", "x = \"eu\"\n"),
];

const CASES: &[Case] = &[
    Case {
        name: "base only",
        files: &[("application.toml", "x = 1\n")],
        env_profiles: None,
        explicit: &[],
        expected: || table(&[("x", int(1))]),
    },
    Case {
        name: "an active profile overrides the base and keeps its other keys",
        files: BASE_AND_TWO_PROFILES,
        env_profiles: None,
        explicit: &["dev"],
        expected: || table(&[("x", text("dev")), ("base_only", int(1))]),
    },
    Case {
        name: "inactive profile files are not read",
        files: BASE_AND_TWO_PROFILES,
        env_profiles: None,
        explicit: &[],
        expected: || table(&[("x", text("base")), ("base_only", int(1))]),
    },
    Case {
        name: "the later profile wins (dev, eu)",
        files: BASE_AND_TWO_PROFILES,
        env_profiles: None,
        explicit: &["dev", "eu"],
        expected: || table(&[("x", text("eu")), ("base_only", int(1))]),
    },
    Case {
        name: "the later profile wins (eu, dev)",
        files: BASE_AND_TWO_PROFILES,
        env_profiles: None,
        explicit: &["eu", "dev"],
        expected: || table(&[("x", text("dev")), ("base_only", int(1))]),
    },
    Case {
        name: "UPWELL_PROFILES alone activates profiles",
        files: BASE_AND_TWO_PROFILES,
        env_profiles: Some("dev"),
        explicit: &[],
        expected: || table(&[("x", text("dev")), ("base_only", int(1))]),
    },
    Case {
        name: "UPWELL_PROFILES precede explicit profiles, so an explicit profile wins a clash",
        files: BASE_AND_TWO_PROFILES,
        env_profiles: Some("eu"),
        explicit: &["dev"],
        expected: || table(&[("x", text("dev")), ("base_only", int(1))]),
    },
    Case {
        name: "UPWELL_PROFILES entries are trimmed and empty entries dropped",
        files: BASE_AND_TWO_PROFILES,
        env_profiles: Some(" dev , ,eu "),
        explicit: &[],
        expected: || table(&[("x", text("eu")), ("base_only", int(1))]),
    },
    Case {
        name: "a repeated profile is merged again at its later position",
        files: BASE_AND_TWO_PROFILES,
        env_profiles: None,
        explicit: &["dev", "eu", "dev"],
        expected: || table(&[("x", text("dev")), ("base_only", int(1))]),
    },
    Case {
        name: "an active profile with no file is skipped",
        files: BASE_AND_TWO_PROFILES,
        env_profiles: None,
        explicit: &["missing"],
        expected: || table(&[("x", text("base")), ("base_only", int(1))]),
    },
    Case {
        name: "nested tables merge key by key",
        files: &[
            ("application.toml", "[server]\nhost = \"base\"\nport = 1\n"),
            ("application-dev.toml", "[server]\nport = 2\n"),
        ],
        env_profiles: None,
        explicit: &["dev"],
        expected: || table(&[("server", table(&[("host", text("base")), ("port", int(2))]))]),
    },
    Case {
        name: "an array replaces the whole lower array",
        files: &[
            ("application.toml", "hosts = [1, 2, 3]\n"),
            ("application-dev.toml", "hosts = [9]\n"),
        ],
        env_profiles: None,
        explicit: &["dev"],
        expected: || table(&[("hosts", list(&[int(9)]))]),
    },
    Case {
        name: "a scalar replaces a lower table",
        files: &[
            ("application.toml", "[db]\nhost = \"h\"\n"),
            ("application-dev.toml", "db = \"url\"\n"),
        ],
        env_profiles: None,
        explicit: &["dev"],
        expected: || table(&[("db", text("url"))]),
    },
    Case {
        name: "a table replaces a lower scalar",
        files: &[
            ("application.toml", "db = \"url\"\n"),
            ("application-dev.toml", "[db]\nhost = \"h\"\n"),
        ],
        env_profiles: None,
        explicit: &["dev"],
        expected: || table(&[("db", table(&[("host", text("h"))]))]),
    },
];

#[test]
fn directory_loads_merge_layers_in_precedence_order() {
    for case in CASES {
        let fixture = Fixture::with(case.files);

        let loaded = load_dir(&fixture, Formats::Toml, case.env_profiles, case.explicit);

        assert_eq!(loaded, Ok((case.expected)()), "case: {}", case.name);
    }
}

/// With every format enabled, each stem merges its files in parser order (`toml`, `yaml`,
/// `yml`), and the stem order (base, then profiles) dominates the extension order.
#[cfg(feature = "yaml")]
#[test]
fn dynamic_loads_merge_extensions_in_parser_order_within_each_stem() {
    let cases: &[Case] = &[
        Case {
            name: "yaml overrides toml for the same stem",
            files: &[
                ("application.toml", "x = \"toml\"\nfrom_toml = 1\n"),
                ("application.yaml", "x: yaml\n"),
            ],
            env_profiles: None,
            explicit: &[],
            expected: || table(&[("x", text("yaml")), ("from_toml", int(1))]),
        },
        Case {
            name: "yml overrides yaml for the same stem",
            files: &[
                ("application.yaml", "x: yaml\n"),
                ("application.yml", "x: yml\n"),
            ],
            env_profiles: None,
            explicit: &[],
            expected: || table(&[("x", text("yml"))]),
        },
        Case {
            name: "a toml profile overrides a yaml base",
            files: &[
                ("application.yaml", "x: base-yaml\n"),
                ("application-dev.toml", "x = \"dev-toml\"\n"),
            ],
            env_profiles: None,
            explicit: &["dev"],
            expected: || table(&[("x", text("dev-toml"))]),
        },
    ];

    for case in cases {
        let fixture = Fixture::with(case.files);

        let loaded = load_dir(&fixture, Formats::Dynamic, case.env_profiles, case.explicit);

        assert_eq!(loaded, Ok((case.expected)()), "case: {}", case.name);
    }
}
