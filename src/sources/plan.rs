//! Plans: what decides which sources to read, in rounds.

use std::borrow::Cow;
use std::marker::PhantomData;

use super::source::Source;
use crate::ResolverChain;
use crate::format::{Enabled, FormatSet};
use crate::managed::ConfigError;

/// Whether a plan runs for the initial load or for a reload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// The initial load.
    Load,
    /// A reload of a loaded manager.
    Reload,
}

/// Whether a plan wants another round after the sources it just requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
    /// Run another round once this round's requests are handled.
    Continue,
    /// End the run once this round's requests are handled.
    Done,
}

/// Decides which sources to read, in rounds, for a run that reads with the format set `S`.
///
/// The set is a type, so a plan searches with `S::extensions()` and picks a file's format
/// through `S` statically. Each run starts from a clone of the plan. At round 0 a plan resets
/// its per-run progress; whatever it keeps across round 0 is what it freezes for reloads.
pub(crate) trait Plan<S: FormatSet = Enabled>: Clone + Send + Sync + 'static {
    /// Requests this round's sources into `requests` and says whether to continue.
    fn round(&mut self, round: &Round<'_, S>, requests: &mut Requests)
    -> Result<Flow, ConfigError>;
}

/// What a plan sees in one round of a run that reads with the format set `S`. Carrying `S`
/// lets `plan.round(&round, …)` pick the plan's `Plan<S>` impl by inference.
pub(crate) struct Round<'run, S> {
    index: usize,
    phase: Phase,
    resolvers: &'run ResolverChain,
    formats: PhantomData<fn() -> S>,
}

impl<'run, S: FormatSet> Round<'run, S> {
    pub(super) fn new(index: usize, phase: Phase, resolvers: &'run ResolverChain) -> Self {
        Self {
            index,
            phase,
            resolvers,
            formats: PhantomData,
        }
    }

    /// This plan's round number, from 0.
    pub(crate) fn index(&self) -> usize {
        self.index
    }

    /// Load or reload.
    pub(crate) fn phase(&self) -> Phase {
        self.phase
    }

    /// Looks `key` up in the manager's resolver chain. A resolver failure is
    /// [`ConfigError::Provider`], so a broken provider fails the load instead of selecting
    /// nothing.
    pub(crate) fn resolve(&self, key: &str) -> Result<Option<Cow<'run, str>>, ConfigError> {
        self.resolvers
            .resolve(key)
            .map_err(|source| ConfigError::Provider {
                key: key.to_string(),
                source,
            })
    }
}

/// A source read by a probe in one run, which a later request of that run may layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Probe {
    pub(super) run: u64,
    pub(super) index: usize,
}

/// One request, handled after its round returns.
pub(super) enum Request {
    /// Read a source and keep what it read under the next probe index.
    Read(Box<dyn Source>),
    /// Merge what a probe read.
    Layer(Probe),
}

/// The sink a round requests sources into.
pub(crate) struct Requests {
    run: u64,
    next: usize,
    queue: Vec<Request>,
}

impl Requests {
    /// The requests of a round in run `run`, whose first probe gets index `next`.
    pub(super) fn new(run: u64, next: usize) -> Self {
        Self {
            run,
            next,
            queue: Vec::new(),
        }
    }

    /// Reads `source` after the round and merges it above everything before it: a probe
    /// layered at once.
    pub(crate) fn push(&mut self, source: impl Source) {
        let probe = self.probe(source);

        self.layer(probe);
    }

    /// Reads `source` after the round without merging it, for a later request to layer.
    pub(crate) fn probe(&mut self, source: impl Source) -> Probe {
        let probe = Probe {
            run: self.run,
            index: self.next,
        };

        self.next += 1;
        self.queue.push(Request::Read(Box::new(source)));

        probe
    }

    /// Merges the value `probe` read, without reading it again. A probe may be layered more
    /// than once; each time is one layer.
    pub(crate) fn layer(&mut self, probe: Probe) {
        self.queue.push(Request::Layer(probe));
    }

    /// The requests, in request order.
    pub(super) fn into_queue(self) -> Vec<Request> {
        self.queue
    }
}

/// No rounds: requests nothing. What an empty manager runs.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Nothing;

impl<S: FormatSet> Plan<S> for Nothing {
    fn round(
        &mut self,
        _round: &Round<'_, S>,
        _requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        Ok(Flow::Done)
    }
}

/// One source as a one-round plan, under any format set: the source carries its parser.
#[derive(Clone, Debug)]
pub(crate) struct Single<T>(pub(crate) T);

impl<S: FormatSet, T: Source + Clone> Plan<S> for Single<T> {
    fn round(
        &mut self,
        _round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        requests.push(self.0.clone());

        Ok(Flow::Done)
    }
}
