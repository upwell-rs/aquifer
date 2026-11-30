//! The run loop: runs a plan round by round, reads what it requests, and merges the layers.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use tracing::{debug, trace};

use super::origin::{Origin, Presence};
use super::plan::{Context, Flow, Phase, Plan, Probe, Read, Request, Requests, Round};
use crate::format::FormatSet;
use crate::managed::{ConfigError, merge_into};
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
    /// The plan's state after its last round.
    pub(crate) plan: P,
}

/// A failed run: its error, and the hints recorded up to the failure, so a reload that failed
/// still watches what it looked at (a missing required file included).
#[derive(Debug)]
pub(crate) struct Failed {
    /// Boxed, so a `Result` carrying it stays small.
    pub(crate) error: Box<ConfigError>,
    pub(crate) watch: Vec<WatchHint>,
}

impl From<Failed> for ConfigError {
    fn from(failed: Failed) -> Self {
        *failed.error
    }
}

/// Runs `plan` from an empty table for a run that reads with the format set `S`, resolving
/// with `resolvers`.
///
/// An absent required source is [`ConfigError::MissingSource`], a plan still continuing after
/// [`MAX_ROUNDS`] is [`ConfigError::RoundLimit`], and layering a probe of another run is
/// [`ConfigError::UnknownProbe`]. Every error comes as a [`Failed`] with the hints recorded
/// before it.
pub(crate) fn run<S: FormatSet, P: Plan<S>>(
    mut plan: P,
    phase: Phase,
    resolvers: &ResolverChain,
) -> Result<Run<P>, Failed> {
    let mut layers = Layers::new(NEXT_RUN.fetch_add(1, Ordering::Relaxed));

    match rounds::<S, P>(&mut plan, &mut layers, phase, resolvers) {
        Ok(()) => Ok(Run {
            root: layers.root,
            origins: layers.origins,
            watch: layers.watch,
            plan,
        }),

        Err(error) => Err(Failed {
            error: Box::new(error),
            watch: layers.watch,
        }),
    }
}

/// Runs `plan`'s rounds into `layers` until it is done. A failing round's own watch hints
/// are kept; the requests it queued are not handled.
fn rounds<S: FormatSet, P: Plan<S>>(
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

    Err(ConfigError::RoundLimit { limit: MAX_ROUNDS })
}

/// A run's progress: the merged tree, its layers' origins, the hints recorded so far, and every
/// source read so far, at its probe index.
struct Layers {
    run: u64,
    root: ConfigValue,
    origins: Vec<Origin>,
    watch: Vec<WatchHint>,
    reads: Vec<Read>,
}

impl Layers {
    fn new(run: u64) -> Self {
        Self {
            run,
            root: ConfigValue::Table(Vec::new()),
            origins: Vec::new(),
            watch: Vec::new(),
            reads: Vec::new(),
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

                    let value = source.read()?;

                    if value.is_none() {
                        match source.presence() {
                            Presence::Required => {
                                return Err(ConfigError::MissingSource { origin });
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
                    });
                }

                Request::Layer { probe, without } => self.layer(probe, without.as_deref())?,
            }
        }

        Ok(start..self.reads.len())
    }

    /// Merges a copy of what `probe` read, since a probe may be layered again, without the
    /// top-level key `without`.
    fn layer(&mut self, probe: Probe, without: Option<&str>) -> Result<(), ConfigError> {
        let read = match self.reads.get(probe.index) {
            Some(read) if probe.run == self.run => read,
            _ => return Err(ConfigError::UnknownProbe),
        };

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
