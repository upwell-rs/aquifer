//! Engine tests: the run loop's rounds and presence policy, and probe-then-layer. The
//! fixtures below are a scripted plan and sources that count their reads.

mod hints;
mod probes;
mod reads;
mod rounds;

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::table;
use crate::format::Nil;
use crate::managed::ConfigError;
use crate::sources::engine::{Failed, Run, run};
use crate::sources::origin::{Origin, Presence};
use crate::sources::source::Source;
use crate::sources::{Flow, Phase, Plan, Requests, Round};
use crate::{ConfigValue, ProviderError, Resolver, ResolverChain, WatchHint};

/// What a scripted plan does in one round.
type Step = dyn Fn(&Round<'_, Nil>, &mut Requests) -> Result<Flow, ConfigError> + Send + Sync;

/// A plan whose rounds are a closure, so each test states its rounds inline.
#[derive(Clone)]
pub(super) struct Scripted(Arc<Step>);

impl Plan<Nil> for Scripted {
    fn round(
        &mut self,
        round: &Round<'_, Nil>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        (self.0)(round, requests)
    }
}

pub(super) fn scripted(
    step: impl Fn(&Round<'_, Nil>, &mut Requests) -> Result<Flow, ConfigError> + Send + Sync + 'static,
) -> Scripted {
    Scripted(Arc::new(step))
}

/// A present source that counts its reads.
#[derive(Clone)]
pub(super) struct Counting {
    origin: Origin,
    value: ConfigValue,
    reads: Arc<AtomicUsize>,
}

impl Counting {
    pub(super) fn new(name: &str, entries: &[(&str, &str)]) -> Self {
        Self {
            origin: Origin::File(PathBuf::from(name)),
            value: table(entries),
            reads: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub(super) fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

impl Source for Counting {
    fn origin(&self) -> &Origin {
        &self.origin
    }

    fn read(&self) -> Result<Option<ConfigValue>, ConfigError> {
        self.reads.fetch_add(1, Ordering::SeqCst);

        Ok(Some(self.value.clone()))
    }

    fn watch(&self) -> Option<WatchHint> {
        file_hint(&self.origin)
    }
}

/// A source that is never there.
#[derive(Clone)]
pub(super) struct Absent {
    origin: Origin,
    presence: Presence,
}

impl Absent {
    pub(super) fn new(name: &str, presence: Presence) -> Self {
        Self {
            origin: Origin::File(PathBuf::from(name)),
            presence,
        }
    }
}

impl Source for Absent {
    fn origin(&self) -> &Origin {
        &self.origin
    }

    fn read(&self) -> Result<Option<ConfigValue>, ConfigError> {
        Ok(None)
    }

    fn presence(&self) -> Presence {
        self.presence
    }

    fn watch(&self) -> Option<WatchHint> {
        file_hint(&self.origin)
    }
}

/// The hint a file at `origin` reports, so the fixtures are watched like files.
fn file_hint(origin: &Origin) -> Option<WatchHint> {
    origin
        .path()
        .map(|path| WatchHint::File(path.to_path_buf()))
}

/// A resolver that owns every key and fails.
pub(super) struct Failing;

impl Resolver for Failing {
    fn resolve(&self, _key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        Err(ProviderError::unavailable())
    }
}

pub(super) fn load<P: Plan<Nil>>(plan: P) -> Result<Run<P>, ConfigError> {
    attempt(plan).map_err(ConfigError::from)
}

/// [`load`], keeping a failed run's hints.
pub(super) fn attempt<P: Plan<Nil>>(plan: P) -> Result<Run<P>, Failed> {
    run::<Nil, P>(plan, Phase::Load, &ResolverChain::empty(), None)
}

pub(super) fn origins<P>(run: &Run<P>) -> Vec<String> {
    run.origins.iter().map(ToString::to_string).collect()
}
