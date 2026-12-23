//! Write targets: which files are writable, the candidates a run records, and the read
//! override an edit is staged through.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tempfile::TempDir;

use super::engine::{load, scripted};
use super::{Lines, Pairs, table, write};
use crate::ResolverChain;
use crate::format::{ConfigFormats, Format, Nil};
use crate::managed::{ConfigError, ConfigErrorKind};
use crate::sources::engine::{Run, run_overriding};
use crate::sources::write::{Candidate, ReadOverride, default_candidate, targets};
use crate::sources::{File, Files, Flow, Narrowing, Phase, Plan, Source, WriteTarget};

/// The candidate for `path`, written with `F`.
fn candidate<F: Format>(path: impl Into<PathBuf>, present: bool) -> Candidate {
    Candidate {
        target: WriteTarget::new(path, F::ID),
        reader: F::ID,
        present,
    }
}

/// The write target of each file `files` tries in a run that reads with `S`.
fn file_targets<S: ConfigFormats, N: Narrowing>(files: &Files<N>) -> Vec<Option<WriteTarget>> {
    files
        .files::<S>()
        .expect("the files resolve")
        .iter()
        .map(Source::write_target)
        .collect()
}

/// Runs `plan` with `staged` in place of the disk.
fn load_overriding<P: Plan<Nil>>(plan: P, staged: ReadOverride) -> Result<Run<P>, ConfigError> {
    run_overriding::<Nil, P>(plan, Phase::Load, &ResolverChain::empty(), None, staged)
        .map_err(ConfigError::from)
}

#[test]
fn a_file_is_a_write_target_only_when_marked() {
    let unmarked = File::new("app.lines", Lines);
    let marked = File::new("app.lines", Lines).writable();

    assert_eq!(unmarked.write_target(), None);
    assert_eq!(
        marked.write_target(),
        Some(WriteTarget::new("app.lines", Lines::ID))
    );
    assert_eq!(
        Arc::new(marked).write_target(),
        Some(WriteTarget::new("app.lines", Lines::ID)),
        "a shared source forwards its target"
    );
}

#[test]
fn a_file_targets_the_format_that_reads_it() {
    let by_extension = |path: &str| {
        File::<(Lines, Pairs)>::by_extension(path)
            .expect("a format claims the extension")
            .writable()
            .write_target()
    };

    assert_eq!(
        by_extension("app.lines"),
        Some(WriteTarget::new("app.lines", Lines::ID)),
        "the first format claiming the extension"
    );
    assert_eq!(
        by_extension("app.pairs"),
        Some(WriteTarget::new("app.pairs", Pairs::ID))
    );
    assert_eq!(
        File::new("app.pairs", Lines).writable().write_target(),
        Some(WriteTarget::new("app.pairs", Lines::ID)),
        "a named format, whatever the extension"
    );
    assert_eq!(
        File::<Nil>::first("app.lines").writable().write_target(),
        None,
        "no format reads it"
    );
}

#[test]
fn a_writable_search_marks_every_file_it_tries() {
    let dir = Path::new("config");
    let target = |name: &str, format| Some(WriteTarget::new(dir.join(name), format));

    let marked = Files::new(dir, "app").writable();

    assert_eq!(
        file_targets::<(Lines, Pairs), _>(&marked),
        [
            target("app.lines", Lines::ID),
            target("app.pairs", Pairs::ID)
        ]
    );
    assert_eq!(
        file_targets::<(Lines, Pairs), _>(&Files::new(dir, "app")),
        [None, None]
    );
    assert_eq!(
        file_targets::<Nil, _>(&marked.clone().formats::<Pairs>()),
        [
            target("app.pairs", Pairs::ID),
            target("app.lines", Pairs::ID)
        ],
        "narrowing keeps the mark"
    );
    assert_eq!(
        file_targets::<Nil, _>(&Files::exact(dir.join("app.pairs")).writable().format(Lines)),
        [target("app.pairs", Lines::ID)],
        "a named format keeps the mark"
    );
}

#[test]
fn a_run_records_each_layered_target_present_or_absent_in_merge_order() {
    let dir = TempDir::new().expect("create a temp dir");
    let shipped = write(dir.path(), "shipped.lines", "a = 1\n");
    let user = dir.path().join("user.lines");
    let local = write(dir.path(), "local.lines", "b = 2\n");

    let run = load(scripted({
        let (shipped, user, local) = (shipped.clone(), user.clone(), local.clone());

        move |_, requests| {
            requests.push(File::new(&shipped, Lines));
            requests.push(File::new(&user, Lines).optional().writable());
            requests.push(File::new(&local, Lines).writable());

            Ok(Flow::Done)
        }
    }))
    .expect("the run succeeds");

    assert_eq!(
        run.writable,
        [
            candidate::<Lines>(&user, false),
            candidate::<Lines>(&local, true)
        ]
    );
}

#[test]
fn only_a_layered_probe_is_a_candidate() {
    let dir = TempDir::new().expect("create a temp dir");
    let layered = write(dir.path(), "layered.lines", "a = 1\n");
    let probed = write(dir.path(), "probed.lines", "b = 2\n");

    let run = load(scripted({
        let (layered, probed) = (layered.clone(), probed.clone());

        move |_, requests| {
            let probe = requests.probe(File::new(&layered, Lines).writable());

            requests.probe(File::new(&probed, Lines).writable());
            requests.layer(probe);
            requests.layer_without(probe, "a");

            Ok(Flow::Done)
        }
    }))
    .expect("the run succeeds");

    assert_eq!(
        run.writable,
        [
            candidate::<Lines>(&layered, true),
            candidate::<Lines>(&layered, true)
        ],
        "each layer records it; the probe never layered is not recorded"
    );
    assert_eq!(
        targets(&run.writable),
        [WriteTarget::new(&layered, Lines::ID)],
        "listed once"
    );
}

#[test]
fn the_default_candidate_is_the_topmost_present_candidate_else_the_first() {
    let lower = candidate::<Lines>("lower.lines", true);
    let upper = candidate::<Lines>("upper.lines", true);
    let missing = candidate::<Lines>("missing.lines", false);
    let later = candidate::<Pairs>("later.pairs", false);

    assert_eq!(default_candidate(&[]), None);
    assert_eq!(
        default_candidate(&[lower.clone(), upper.clone(), missing.clone()]),
        Some(&upper)
    );
    assert_eq!(
        default_candidate(&[missing.clone(), lower.clone()]),
        Some(&lower)
    );
    assert_eq!(default_candidate(&[missing.clone(), later]), Some(&missing));
}

#[test]
fn a_read_override_replaces_the_writable_file_it_names() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "base.lines", "a = disk\n");
    let user = write(dir.path(), "user.lines", "b = disk\n");
    let staged = table(&[("b", "staged")]);
    let plan = scripted({
        let (base, user) = (base.clone(), user.clone());

        move |_, requests| {
            requests.push(File::new(&base, Lines));
            requests.push(File::new(&user, Lines).writable());

            Ok(Flow::Done)
        }
    });

    let run =
        load_overriding(plan.clone(), ReadOverride::new(&user, staged)).expect("the run succeeds");
    let unmarked = load_overriding(plan, ReadOverride::new(&base, table(&[("a", "staged")])))
        .expect("the run succeeds");

    assert_eq!(run.root, table(&[("a", "disk"), ("b", "staged")]));
    assert_eq!(
        unmarked.root,
        table(&[("a", "disk"), ("b", "disk")]),
        "a file that is not writable always reads the disk"
    );
}

#[test]
fn a_read_override_creates_a_missing_file() {
    let dir = TempDir::new().expect("create a temp dir");
    let user = dir.path().join("user.lines");
    let plan = scripted({
        let user = user.clone();

        move |_, requests| {
            requests.push(File::new(&user, Lines).writable());

            Ok(Flow::Done)
        }
    });

    let missing = load(plan.clone())
        .map(|_| ())
        .expect_err("the file is required");
    let run = load_overriding(plan, ReadOverride::new(&user, table(&[("a", "1")])))
        .expect("the staged file is present");

    assert!(matches!(
        missing.kind(),
        ConfigErrorKind::MissingSource { .. }
    ));
    assert_eq!(run.root, table(&[("a", "1")]));
    assert_eq!(run.writable, [candidate::<Lines>(&user, true)]);
}

/// `Json5` reads `.json` files, but a write to one is strict JSON, so the target names `Json`.
#[cfg(all(feature = "json", feature = "json5"))]
#[test]
fn a_json_file_targets_its_writer_rather_than_its_lenient_reader() {
    use crate::{Json, Json5};

    let target = File::<(Json5, Json)>::by_extension("app.json")
        .expect("both claim `.json`")
        .writable()
        .write_target();

    assert_eq!(target, Some(WriteTarget::new("app.json", Json::ID)));
}

/// An edit reads a file as its source does: with the lenient reader of its extension, unless
/// the source names a format.
#[cfg(all(feature = "json", feature = "json5"))]
#[test]
fn a_source_names_the_format_that_reads_its_file() {
    use crate::{Json, Json5};

    let by_extension = File::<(Json5, Json)>::by_extension("app.json").expect("both claim `.json`");
    let shared: Arc<dyn Source> = Arc::new(by_extension.clone().writable());

    assert_eq!(by_extension.read_format(), Some(Json5::ID));
    assert_eq!(shared.read_format(), Some(Json5::ID));
    assert_eq!(File::new("app.json", Json).read_format(), Some(Json::ID));
    assert_eq!(File::new("app", Json).read_format(), Some(Json::ID));
    assert_eq!(File::<Nil>::first("app.json").read_format(), None);
}

/// A source of its own that names no reader: its target's format reads the file.
#[test]
fn a_candidate_without_a_reader_is_read_with_its_targets_format() {
    use crate::sources::Origin;

    struct Own(Origin);

    impl Source for Own {
        fn origin(&self) -> &Origin {
            &self.0
        }

        fn read(&self) -> Result<Option<crate::ConfigValue>, ConfigError> {
            Ok(None)
        }

        fn write_target(&self) -> Option<WriteTarget> {
            Some(WriteTarget::new("own.lines", Lines::ID))
        }
    }

    let source = Own(Origin::File("own.lines".into()));

    assert_eq!(
        Candidate::of(&source, true),
        Some(candidate::<Lines>("own.lines", true))
    );
}
