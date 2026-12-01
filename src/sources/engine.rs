//! The run loop: runs a plan round by round, reads what it requests, and merges the layers.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use tracing::{debug, trace};

use super::origin::{Origin, Presence};
use super::plan::{Context, Flow, Phase, Plan, Probe, Read, Request, Requests, Round};
use crate::format::FormatSet;
use crate::managed::{ConfigError, merge_into};
use crate::{ConfigValue, ResolverChain};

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
    /// The plan's state after its last round.
    pub(crate) plan: P,
}

/// Runs `plan` from an empty table for a run that reads with the format set `S`, resolving
/// with `resolvers`.
///
/// An absent required source is [`ConfigError::MissingSource`], a plan still continuing after
/// [`MAX_ROUNDS`] is [`ConfigError::RoundLimit`], and layering a probe of another run is
/// [`ConfigError::UnknownProbe`].
pub(crate) fn run<S: FormatSet, P: Plan<S>>(
    mut plan: P,
    phase: Phase,
    resolvers: &ResolverChain,
) -> Result<Run<P>, ConfigError> {
    let mut layers = Layers::new(NEXT_RUN.fetch_add(1, Ordering::Relaxed));
    let mut previous = 0..0;

    for index in 0..MAX_ROUNDS {
        let context = Context {
            phase,
            resolvers,
            merged: &layers.root,
        };
        let round = Round::<S>::new(index, context, &layers.reads[previous.clone()]);
        let mut requests = Requests::new(layers.run, layers.reads.len());
        let flow = plan.round(&round, &mut requests)?;

        previous = layers.handle_all(requests)?;

        if flow == Flow::Done {
            return Ok(Run {
                root: layers.root,
                origins: layers.origins,
                plan,
            });
        }
    }

    Err(ConfigError::RoundLimit { limit: MAX_ROUNDS })
}

/// A run's progress: the merged tree, its layers' origins, and every source read so far, at
/// its probe index.
struct Layers {
    run: u64,
    root: ConfigValue,
    origins: Vec<Origin>,
    reads: Vec<Read>,
}

impl Layers {
    fn new(run: u64) -> Self {
        Self {
            run,
            root: ConfigValue::Table(Vec::new()),
            origins: Vec::new(),
            reads: Vec::new(),
        }
    }

    /// Handles a round's requests in order and returns the range of reads they made.
    fn handle_all(&mut self, requests: Requests) -> Result<Range<usize>, ConfigError> {
        let start = self.reads.len();

        for request in requests.into_queue() {
            match request {
                Request::Read { source, probe } => {
                    let origin = source.origin().clone();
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
