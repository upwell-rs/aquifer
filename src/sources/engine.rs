//! The run loop: runs a plan round by round, reads what it requests, and merges the layers.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use tracing::{debug, trace};

use super::origin::{Origin, Presence};
use super::plan::{Context, Flow, Phase, Plan, Probe, Read, Request, Requests, Round};
use super::source::Source;
#[cfg(feature = "write")]
use super::write::{Candidate, ReadOverride};
use crate::format::ConfigFormats;
use crate::managed::{BaseLayer, ConfigError, ConfigErrorKind, merge_into};
use crate::{ConfigValue, ResolverChain, WatchHint};

/// The most rounds a plan may take, so a plan that never finishes fails instead of spinning.
pub(crate) const MAX_ROUNDS: usize = 64;

/// The id of the next run, so a probe kept across runs is recognised as foreign.
static NEXT_RUN: AtomicU64 = AtomicU64::new(0);

/// What a successful run produced.
pub(crate) struct Run<P> {
    /// Every layer, merged in order, placeholders unresolved.
    pub(crate) root: ConfigValue,
    /// The origin of each layer, in merge order.
    pub(crate) origins: Vec<Origin>,
    /// What to watch: the plan's own hints and every requested source's, present or not,
    /// deduplicated in first-seen order.
    pub(crate) watch: Vec<WatchHint>,
    /// The write target of every layered source that has one, present or absent, in merge
    /// order.
    #[cfg(feature = "write")]
    pub(crate) writable: Vec<Candidate>,
    /// The plan's state after its last round.
    pub(crate) plan: P,
}

/// A failed run: its error, and the hints recorded up to the failure, so a reload that failed
/// still watches what it looked at (a missing required file included).
#[derive(Debug)]
pub(crate) struct Failed {
    pub(crate) error: ConfigError,
    pub(crate) watch: Vec<WatchHint>,
}

impl From<Failed> for ConfigError {
    fn from(failed: Failed) -> Self {
        failed.error
    }
}

/// Runs `plan` from `base`, or an empty table without one, for a run that reads with the format
/// set `S`, resolving with `resolvers`. The base is the run's first layer, so the plan sees it.
///
/// An absent required source is [`ConfigErrorKind::MissingSource`], a plan still continuing after
/// [`MAX_ROUNDS`] is [`ConfigErrorKind::RoundLimit`], and layering a probe of another run is
/// [`ConfigErrorKind::UnknownProbe`]. Every error comes as a [`Failed`] with the hints recorded
/// before it.
pub(crate) fn run<S: ConfigFormats, P: Plan<S>>(
    plan: P,
    phase: Phase,
    resolvers: &ResolverChain,
    base: Option<&BaseLayer>,
) -> Result<Run<P>, Failed> {
    run_in::<S, P>(plan, phase, resolvers, Layers::new(base))
}

/// Like [`run`], with `staged` in place of the disk for the source whose write target is its
/// file.
#[cfg(feature = "write")]
pub(crate) fn run_overriding<S: ConfigFormats, P: Plan<S>>(
    plan: P,
    phase: Phase,
    resolvers: &ResolverChain,
    base: Option<&BaseLayer>,
    staged: ReadOverride,
) -> Result<Run<P>, Failed> {
    let mut layers = Layers::new(base);

    layers.staged = Some(staged);

    run_in::<S, P>(plan, phase, resolvers, layers)
}

/// Runs `plan` into `layers`.
fn run_in<S: ConfigFormats, P: Plan<S>>(
    mut plan: P,
    phase: Phase,
    resolvers: &ResolverChain,
    mut layers: Layers,
) -> Result<Run<P>, Failed> {
    match rounds::<S, P>(&mut plan, &mut layers, phase, resolvers) {
        Ok(()) => Ok(Run {
            root: layers.root,
            origins: layers.origins,
            watch: layers.watch,
            #[cfg(feature = "write")]
            writable: layers.writable,
            plan,
        }),

        Err(error) => Err(Failed {
            error,
            watch: layers.watch,
        }),
    }
}

/// Runs `plan`'s rounds into `layers` until it is done. A failing round's own watch hints
/// are kept; the requests it queued are not handled.
fn rounds<S: ConfigFormats, P: Plan<S>>(
    plan: &mut P,
    layers: &mut Layers,
    phase: Phase,
    resolvers: &ResolverChain,
) -> Result<(), ConfigError> {
    let mut previous = 0..0;

    for index in 0..MAX_ROUNDS {
        let context = Context {
            phase,
            resolvers,
            merged: &layers.root,
        };
        let round = Round::<S>::new(index, context, &layers.reads[previous.clone()]);
        let mut requests = Requests::new(layers.run, layers.reads.len());
        let flow = plan.round(&round, &mut requests);
        let (queue, watch) = requests.into_parts();

        for hint in watch {
            layers.watch(hint);
        }

        let flow = flow?;

        previous = layers.handle_all(queue)?;

        if flow == Flow::Done {
            return Ok(());
        }
    }

    Err(ConfigErrorKind::RoundLimit { limit: MAX_ROUNDS }.into())
}

/// A run's progress: the merged tree, its layers' origins, the hints recorded so far, and every
/// source read so far, at its probe index.
struct Layers {
    run: u64,
    root: ConfigValue,
    origins: Vec<Origin>,
    watch: Vec<WatchHint>,
    reads: Vec<Read>,
    /// The write-target candidates recorded so far, in merge order.
    #[cfg(feature = "write")]
    writable: Vec<Candidate>,
    /// What one source reads instead of the disk.
    #[cfg(feature = "write")]
    staged: Option<ReadOverride>,
}

impl Layers {
    /// The progress of a new run, with an id no other run has, starting from `base` as its
    /// first layer. A base is never a write candidate.
    fn new(base: Option<&BaseLayer>) -> Self {
        let (root, origins) = match base {
            Some(base) => (base.tree().clone(), vec![base.origin().clone()]),
            None => (ConfigValue::Table(Vec::new()), Vec::new()),
        };

        Self {
            run: NEXT_RUN.fetch_add(1, Ordering::Relaxed),
            root,
            origins,
            watch: Vec::new(),
            reads: Vec::new(),
            #[cfg(feature = "write")]
            writable: Vec::new(),
            #[cfg(feature = "write")]
            staged: None,
        }
    }

    /// Records `hint` unless it is recorded already. Linear, since a run has few hints.
    fn watch(&mut self, hint: WatchHint) {
        if !self.watch.contains(&hint) {
            self.watch.push(hint);
        }
    }

    /// Handles a round's requests in order and returns the range of reads they made.
    fn handle_all(&mut self, queue: Vec<Request>) -> Result<Range<usize>, ConfigError> {
        let start = self.reads.len();

        for request in queue {
            match request {
                Request::Read { source, probe } => {
                    let origin = source.origin().clone();

                    if let Some(hint) = source.watch() {
                        self.watch(hint);
                    }

                    let value = self.read(&*source)?;

                    if value.is_none() {
                        match source.presence() {
                            Presence::Required => {
                                return Err(ConfigErrorKind::MissingSource { origin }.into());
                            }
                            Presence::Optional => {
                                trace!(target: "aquifer", %origin, "config source absent, skipping");
                            }
                        }
                    }

                    self.reads.push(Read {
                        origin,
                        value,
                        probe,
                        #[cfg(feature = "write")]
                        target: source.write_target(),
                    });
                }

                Request::Layer { probe, without } => self.layer(probe, without.as_deref())?,
            }
        }

        Ok(start..self.reads.len())
    }

    /// Reads `source`, or takes the staged value when a read override names its file.
    fn read(&self, source: &dyn Source) -> Result<Option<ConfigValue>, ConfigError> {
        #[cfg(feature = "write")]
        if let Some(value) = self
            .staged
            .as_ref()
            .and_then(|staged| staged.value_for(source))
        {
            return Ok(Some(value));
        }

        source.read()
    }

    /// Merges a copy of what `probe` read, since a probe may be layered again, without the
    /// top-level key `without`. A write target is recorded as a candidate here, present or
    /// absent, at the position the source merges or would have merged.
    fn layer(&mut self, probe: Probe, without: Option<&str>) -> Result<(), ConfigError> {
        let read = match self.reads.get(probe.index) {
            Some(read) if probe.run == self.run => read,
            _ => return Err(ConfigErrorKind::UnknownProbe.into()),
        };

        #[cfg(feature = "write")]
        if let Some(target) = &read.target {
            self.writable.push(Candidate {
                target: target.clone(),
                present: read.value.is_some(),
            });
        }

        let Some(value) = &read.value else {
            return Ok(());
        };

        let mut value = value.clone();

        if let (Some(key), ConfigValue::Table(entries)) = (without, &mut value) {
            entries.retain(|(name, _)| name != key);
        }

        merge_into(&mut self.root, value);
        debug!(target: "aquifer", origin = %read.origin, "merged config source");
        self.origins.push(read.origin.clone());

        Ok(())
    }
}
