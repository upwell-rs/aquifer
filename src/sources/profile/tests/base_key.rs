//! A base key: profiles named by the root file itself.

use std::borrow::Cow;

use tempfile::TempDir;

use super::{Fixed, execute, load, names, paths, plan, selected, selection_error};
use crate::ResolverChain;
use crate::sources::tests::{table, write};
use crate::sources::{Phase, Select, Selector};

fn by_base_key() -> Select {
    Select::first([Selector::BaseKey(Cow::Borrowed("profiles"))])
}

#[test]
fn a_base_key_string_is_split_and_trimmed() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(
        dir.path(),
        "application.lines",
        "profiles = dev, ,eu\na = base\n",
    );
    let dev = write(dir.path(), "application-dev.lines", "a = dev\n");
    let eu = write(dir.path(), "application-eu.lines", "a = eu\n");

    let run = load(plan(dir.path(), by_base_key())).expect("the run succeeds");

    assert_eq!(selected(&run), names(&["dev", "eu"]));
    assert_eq!(
        run.plan
            .chosen
            .profiles
            .as_ref()
            .map(|chosen| chosen[1].position),
        Some(2),
        "an empty entry still counts"
    );

    assert_eq!(
        run.root,
        table(&[("profiles", "dev, ,eu"), ("a", "eu")]),
        "the key stays in the tree"
    );
    assert_eq!(paths(&run), [base, dev, eu]);
}

#[test]
fn a_base_key_is_read_from_the_root_file_only() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "a = base\n");
    write(dir.path(), "application-dev.lines", "profiles = eu\n");
    write(dir.path(), "application-eu.lines", "a = eu\n");

    let run = load(plan(
        dir.path(),
        Select::all([
            Selector::Given(names(&["dev"])),
            Selector::BaseKey(Cow::Borrowed("profiles")),
        ]),
    ))
    .expect("the run succeeds");

    assert_eq!(
        selected(&run),
        names(&["dev"]),
        "a profile's key selects nothing"
    );
    assert_eq!(run.root, table(&[("a", "base"), ("profiles", "eu")]));
}

#[test]
fn a_base_key_resolves_placeholders() {
    let dir = TempDir::new().expect("create a temp dir");
    write(
        dir.path(),
        "application.lines",
        "region = eu\nprofiles = ${PROFILE}, ${region}\n",
    );
    let resolvers = ResolverChain(vec![Box::new(Fixed("PROFILE", "dev"))]);

    let run = execute(plan(dir.path(), by_base_key()), Phase::Load, &resolvers)
        .expect("the run succeeds");

    assert_eq!(selected(&run), names(&["dev", "eu"]));
}

#[test]
fn a_base_key_yields_to_an_earlier_selector() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "profiles = dev\n");
    let select = Select::first([
        Selector::Given(names(&["cli"])),
        Selector::BaseKey(Cow::Borrowed("profiles")),
    ]);
    let missing = Select::first([
        Selector::BaseKey(Cow::Borrowed("absent")),
        Selector::Given(names(&["cli"])),
    ]);

    let first = load(plan(dir.path(), select)).expect("the run succeeds");
    let fallback = load(plan(dir.path(), missing)).expect("the run succeeds");

    assert_eq!(selected(&first), names(&["cli"]));
    assert_eq!(
        selected(&fallback),
        names(&["cli"]),
        "an absent key yields no name"
    );
}

#[test]
fn an_invalid_base_key_name_is_reported_by_its_key() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "profiles = dev, .hidden\n");

    let error = load(plan(dir.path(), by_base_key()))
        .err()
        .expect("an invalid name fails the load");

    assert_eq!(
        selection_error(&error),
        Some((
            "profiles",
            crate::SelectionError::InvalidName { position: 1 }
        ))
    );
}

#[cfg(feature = "toml")]
mod toml {
    use tempfile::TempDir;

    use super::by_base_key;
    use crate::managed::{ConfigError, ConfigErrorKind, SelectionError};
    use crate::sources::engine::run;
    use crate::sources::tests::write;
    use crate::sources::{FilePattern, Files, Phase, ProfilePlan};
    use crate::{ResolverChain, Toml};

    fn load(root: &str) -> Result<Vec<String>, ConfigError> {
        let dir = TempDir::new().expect("create a temp dir");
        write(dir.path(), "application.toml", root);
        let pattern = FilePattern::new("{base}-{name}").expect("the template is valid");
        let plan = ProfilePlan::new(Files::new(dir.path().to_path_buf(), "application"), pattern)
            .profiles(by_base_key());

        let run = run::<Toml, _>(plan, Phase::Load, &ResolverChain::empty(), None)?;

        Ok(run
            .plan
            .chosen
            .profiles
            .into_iter()
            .flatten()
            .map(|profile| profile.name)
            .collect())
    }

    #[test]
    fn a_base_key_array_is_verbatim() {
        let names = load("profiles = [\"dev\", \"eu\"]\n").expect("the run succeeds");

        assert_eq!(names, ["dev", "eu"]);
    }

    #[test]
    fn a_base_key_of_another_type_is_not_a_list() {
        let cases = [
            "profiles = 1\n",
            "profiles = [\"dev\", 1]\n",
            "[profiles]\ndev = true\n",
        ];

        for root in cases {
            let error = load(root).expect_err("the key is not a list");

            assert!(
                matches!(error.kind(), ConfigErrorKind::InvalidSelection { key, reason: SelectionError::NotAList } if key == "profiles"),
                "{root}: {error:?}"
            );
        }
    }
}
