//! Plans: what decides which sources to read, in rounds.

use std::borrow::Cow;
use std::marker::PhantomData;

use serde::de::DeserializeOwned;

use super::origin::Origin;
use super::source::Source;
#[cfg(feature = "write")]
use super::write::WriteTarget;
use crate::format::{Enabled, FormatSet};
use crate::managed::{ConfigError, ConfigErrorKind};
use crate::{ConfigValue, ResolverChain, WatchHint, from_value_in};

/// Whether a plan runs for the initial load or for a reload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The initial load.
    Load,
    /// A reload of a loaded manager.
    Reload,
}

/// Whether a plan wants another round after the sources it just requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Run another round once this round's requests are handled.
    Continue,
    /// End the run once this round's requests are handled.
    Done,
}

/// Decides which sources to read, in rounds, for a run that reads with the format set `S`.
///
/// The set is a type, never a value: a plan searches with `S::extensions()` and builds a file
/// with [`File::<S>::by_extension`](super::File::by_extension), so a file's format is picked
/// through `S` statically. A plan that names no file, or names its formats itself, implements
/// `Plan<S>` for every `S`. By default `S` is [`Enabled`], every active format feature.
///
/// Each run starts from a clone of the plan. At round 0 a plan resets its per-run progress;
/// whatever it keeps across round 0 is what it freezes for reloads.
pub trait Plan<S: FormatSet = Enabled>: Clone + Send + Sync + 'static {
    /// Requests this round's sources into `requests` and says whether to continue.
    fn round(&mut self, round: &Round<'_, S>, requests: &mut Requests)
    -> Result<Flow, ConfigError>;
}

/// What a plan sees in one round of a run that reads with the format set `S`. Carrying `S`
/// lets `plan.round(&round, …)` pick the plan's `Plan<S>` impl by inference.
pub struct Round<'run, S = Enabled> {
    index: usize,
    phase: Phase,
    resolvers: &'run ResolverChain,
    merged: &'run ConfigValue,
    previous: &'run [Read],
    formats: PhantomData<fn() -> S>,
}

/// What the engine hands each round: everything but the round's index and previous reads.
#[derive(Clone, Copy)]
pub(super) struct Context<'run> {
    pub(super) phase: Phase,
    pub(super) resolvers: &'run ResolverChain,
    pub(super) merged: &'run ConfigValue,
}

impl<'run, S: FormatSet> Round<'run, S> {
    pub(super) fn new(index: usize, context: Context<'run>, previous: &'run [Read]) -> Self {
        Self {
            index,
            phase: context.phase,
            resolvers: context.resolvers,
            merged: context.merged,
            previous,
            formats: PhantomData,
        }
    }

    /// This round as a plan inside a chain sees it: its own round number and its own previous
    /// reads.
    pub(super) fn scoped(&self, index: usize, previous: &'run [Read]) -> Self {
        Self {
            index,
            previous,
            ..*self
        }
    }

    /// This plan's round number, from 0 (local to the plan inside a chain).
    pub fn index(&self) -> usize {
        self.index
    }

    /// Load or reload.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Everything merged so far, by every plan, placeholders unresolved.
    pub fn merged(&self) -> &'run ConfigValue {
        self.merged
    }

    /// The sources this plan requested in its previous round, in request order, as read.
    pub fn previous(&self) -> &'run [Read] {
        self.previous
    }

    /// Looks `key` up in the manager's resolver chain. A resolver failure is
    /// [`ConfigErrorKind::Provider`], so a broken provider fails the load instead of selecting
    /// nothing.
    pub fn resolve(&self, key: &str) -> Result<Option<Cow<'run, str>>, ConfigError> {
        self.resolvers.resolve(key).map_err(|source| {
            ConfigErrorKind::Provider {
                key: key.to_string(),
                source,
            }
            .into()
        })
    }

    /// Deserializes `path` of `tree`, resolving placeholders against `tree` and the resolver
    /// chain. `Ok(None)` when the path is absent.
    pub fn get<T: DeserializeOwned>(
        &self,
        tree: &ConfigValue,
        path: &str,
    ) -> Result<Option<T>, ConfigError> {
        let Some(value) = tree.get_path(path) else {
            return Ok(None);
        };

        from_value_in(tree, value, self.resolvers)
            .map(Some)
            .map_err(|source| {
                ConfigErrorKind::Substitution {
                    path: path.to_string(),
                    source,
                }
                .into()
            })
    }
}

/// One source as the engine read it.
#[derive(Clone, Debug)]
pub struct Read {
    pub(super) origin: Origin,
    pub(super) value: Option<ConfigValue>,
    pub(super) probe: Option<Probe>,
    /// The source's write target, recorded as a candidate each time the read is layered.
    #[cfg(feature = "write")]
    pub(super) target: Option<WriteTarget>,
}

impl Read {
    /// Where it came from.
    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    /// The source's own tree; `None` when it was optional and absent.
    pub fn value(&self) -> Option<&ConfigValue> {
        self.value.as_ref()
    }

    /// The probe handle, when this read was a probe rather than a push.
    pub fn probe(&self) -> Option<Probe> {
        self.probe
    }
}

/// A source read by a probe in one run, which a later request of that run may layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Probe {
    pub(super) run: u64,
    pub(super) index: usize,
}

/// One request, handled after its round returns.
pub(super) enum Request {
    /// Read a source and keep what it read under the next probe index. `probe` is the handle
    /// shown to the plan, `None` for a push.
    Read {
        source: Box<dyn Source>,
        probe: Option<Probe>,
    },
    /// Merge what a probe read, without the top-level key `without`.
    Layer {
        probe: Probe,
        without: Option<String>,
    },
}

/// The sink a round requests sources into.
pub struct Requests {
    run: u64,
    next: usize,
    queue: Vec<Request>,
    /// What the plan watches itself. Kept beside the queue, so a round that only watches has
    /// requested nothing.
    watch: Vec<WatchHint>,
}

impl Requests {
    /// The requests of a round in run `run`, whose first probe gets index `next`.
    pub(super) fn new(run: u64, next: usize) -> Self {
        Self {
            run,
            next,
            queue: Vec::new(),
            watch: Vec::new(),
        }
    }

    /// Reads `source` after the round and merges it above everything before it: a probe
    /// layered at once.
    pub fn push(&mut self, source: impl Source) {
        let probe = self.read(source, false);

        self.layer(probe);
    }

    /// Reads `source` after the round and shows it to the next round, without merging it.
    pub fn probe(&mut self, source: impl Source) -> Probe {
        self.read(source, true)
    }

    /// Merges the value `probe` read, without reading it again. A probe may be layered more
    /// than once; each time is one layer.
    pub fn layer(&mut self, probe: Probe) {
        self.queue.push(Request::Layer {
            probe,
            without: None,
        });
    }

    /// [`layer`](Self::layer), with the top-level `key` removed from the merged copy.
    pub fn layer_without(&mut self, probe: Probe, key: &str) {
        self.queue.push(Request::Layer {
            probe,
            without: Some(key.to_string()),
        });
    }

    /// Watches something the plan itself looked at, such as a directory it listed. Every
    /// requested source is watched already, through [`Source::watch`].
    pub fn watch(&mut self, hint: WatchHint) {
        self.watch.push(hint);
    }

    /// How many sources and layers this round has requested so far. Watching is no request.
    pub(super) fn len(&self) -> usize {
        self.queue.len()
    }

    /// The requests, in request order, and what the plan watched.
    pub(super) fn into_parts(self) -> (Vec<Request>, Vec<WatchHint>) {
        (self.queue, self.watch)
    }

    fn read(&mut self, source: impl Source, shown: bool) -> Probe {
        let probe = Probe {
            run: self.run,
            index: self.next,
        };

        self.next += 1;
        self.queue.push(Request::Read {
            source: Box::new(source),
            probe: shown.then_some(probe),
        });

        probe
    }
}

/// No rounds: requests nothing. What an empty manager runs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Nothing;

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
pub struct Single<T>(pub T);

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
