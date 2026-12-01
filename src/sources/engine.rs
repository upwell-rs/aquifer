//! The run loop: runs a plan round by round, reads what it requests, and merges the layers.

use std::sync::atomic::{AtomicU64, Ordering};

use tracing::{debug, trace};

use super::origin::{Origin, Presence};
use super::plan::{Flow, Phase, Plan, Probe, Request, Requests, Round};
use crate::format::FormatSet;
use crate::managed::{ConfigError, merge_into};
use crate::{ConfigValue, ResolverChain};

/// The most rounds a plan may take, so a plan that never finishes fails instead of spinning.
pub(crate) const MAX_ROUNDS: usize = 64;

/// The id of the next run, so a probe kept across runs is recognised as foreign.
static NEXT_RUN: AtomicU64 = AtomicU64::new(0);

/// Why a run failed.
#[derive(Debug)]
pub(crate) enum RunError {
    /// The plan or a source failed.
    Config(ConfigError),
    /// A required source is absent.
    Missing(Origin),
    /// The plan still wanted another round after [`MAX_ROUNDS`].
    RoundLimit { limit: usize },
    /// The plan layered a probe it did not read in this run.
    UnknownProbe,
}

impl From<ConfigError> for RunError {
    fn from(error: ConfigError) -> Self {
        Self::Config(error)
    }
}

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
pub(crate) fn run<S: FormatSet, P: Plan<S>>(
    mut plan: P,
    phase: Phase,
    resolvers: &ResolverChain,
) -> Result<Run<P>, RunError> {
    let mut layers = Layers::new(NEXT_RUN.fetch_add(1, Ordering::Relaxed));

    for index in 0..MAX_ROUNDS {
        let round = Round::<S>::new(index, phase, resolvers);
        let mut requests = Requests::new(layers.run, layers.probes.len());
        let flow = plan.round(&round, &mut requests)?;

        for request in requests.into_queue() {
            layers.handle(request)?;
        }

        if flow == Flow::Done {
            return Ok(Run {
                root: layers.root,
                origins: layers.origins,
                plan,
            });
        }
    }

    Err(RunError::RoundLimit { limit: MAX_ROUNDS })
}

/// One source as a run read it; `value` is `None` when it was optional and absent.
struct Probed {
    origin: Origin,
    value: Option<ConfigValue>,
}

/// A run's progress: the merged tree, its layers' origins, and every source read so far.
struct Layers {
    run: u64,
    root: ConfigValue,
    origins: Vec<Origin>,
    probes: Vec<Probed>,
}

impl Layers {
    fn new(run: u64) -> Self {
        Self {
            run,
            root: ConfigValue::Table(Vec::new()),
            origins: Vec::new(),
            probes: Vec::new(),
        }
    }

    fn handle(&mut self, request: Request) -> Result<(), RunError> {
        match request {
            Request::Read(source) => {
                let origin = source.origin().clone();
                let value = source.read()?;

                if value.is_none() {
                    match source.presence() {
                        Presence::Required => return Err(RunError::Missing(origin)),
                        Presence::Optional => {
                            trace!(target: "aquifer", %origin, "config source absent, skipping");
                        }
                    }
                }

                self.probes.push(Probed { origin, value });
            }

            Request::Layer(probe) => self.layer(probe)?,
        }

        Ok(())
    }

    /// Merges a copy of what `probe` read, since a probe may be layered again.
    fn layer(&mut self, probe: Probe) -> Result<(), RunError> {
        let probed = match self.probes.get(probe.index) {
            Some(probed) if probe.run == self.run => probed,
            _ => return Err(RunError::UnknownProbe),
        };

        if let Some(value) = &probed.value {
            merge_into(&mut self.root, value.clone());
            debug!(target: "aquifer", origin = %probed.origin, "merged config source");
            self.origins.push(probed.origin.clone());
        }

        Ok(())
    }
}
