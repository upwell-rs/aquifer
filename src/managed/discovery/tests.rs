//! The profile selection of a directory load: when it is resolved and what a failure stops.

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tempfile::TempDir;

use super::super::{ConfigError, ConfigErrorKind, ConfigManager, ConfigOverlay};
use crate::sources::tests::{Lines, table, write};
use crate::sources::{FilePattern, Files, Origin, ProfilePlan, Select, Selector};
use crate::{ProviderError, Resolver, ResolverChain};

/// `application` in `dir` with the profiles of `UPWELL_PROFILES`, over `Lines`.
fn load_ambient(
    dir: &Path,
    resolvers: ResolverChain,
) -> Result<ConfigManager<(Lines,)>, ConfigError> {
    let pattern = FilePattern::new("{base}-{name}").expect("the pattern is valid");
    let select = Select::all([Selector::Env("UPWELL_PROFILES".into())]);

    ConfigManager::builder()
        .formats::<(Lines,)>()
        .resolvers(resolvers)
        .plan(ProfilePlan::new(Files::new(dir, "application"), pattern).profiles(select))
        .load()
}

/// Answers `UPWELL_PROFILES` with `dev` and counts how often it is asked.
struct CountingProfiles(Arc<AtomicUsize>);

impl Resolver for CountingProfiles {
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        if key != "UPWELL_PROFILES" {
            return Ok(None);
        }

        self.0.fetch_add(1, Ordering::SeqCst);

        Ok(Some(Cow::Borrowed("dev")))
    }
}

/// Fails every lookup.
struct Failing;

impl Resolver for Failing {
    fn resolve(&self, _key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        Err(ProviderError::unavailable())
    }
}

#[test]
fn a_reload_keeps_the_load_selection() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "application.lines", "name = base\n");
    let profile = write(dir.path(), "application-dev.lines", "name = dev\n");
    let lookups = Arc::new(AtomicUsize::new(0));

    let resolvers = ResolverChain(vec![Box::new(CountingProfiles(Arc::clone(&lookups)))]);
    let manager = load_ambient(dir.path(), resolvers).expect("the load succeeds");

    let reread = manager
        .reread(&ConfigOverlay::default())
        .expect("the reread succeeds");

    assert_eq!(
        lookups.load(Ordering::SeqCst),
        1,
        "only the load resolves UPWELL_PROFILES"
    );
    assert_eq!(reread.root, table(&[("name", "dev")]));
    assert_eq!(reread.sources, [base, profile].map(Origin::File));
}

#[test]
fn ambient_selection_failure_reads_no_file() {
    let dir = TempDir::new().expect("create a temp dir");
    write(
        dir.path(),
        "application.lines",
        "not a line of the format\n",
    );

    let resolvers = ResolverChain(vec![Box::new(Failing)]);

    let error = load_ambient(dir.path(), resolvers)
        .err()
        .expect("a failing resolver fails the load");

    assert!(
        matches!(error.kind(), ConfigErrorKind::Provider { key, .. } if key == "UPWELL_PROFILES"),
        "a malformed file read first would be a parse error: {error:?}"
    );
}
