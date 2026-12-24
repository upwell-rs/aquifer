//! Plans built from other plans: a static chain, sources and plans chosen at runtime, and a
//! plan with its type erased. Each runs under the run's format set `S`, which stays a type.

use std::fmt;
use std::mem;
use std::sync::Arc;

use super::plan::{Flow, Nothing, Plan, Read, Requests, Round};
use super::source::Source;
use crate::format::{ConfigFormats, Enabled};
use crate::managed::ConfigError;

/// Runs `A` to completion, then `B`, so `B`'s layers win. `B` sees everything `A` merged in
/// [`Round::merged`]; its round numbers start from 0 and its [`Round::previous`] starts empty.
#[derive(Clone, Debug)]
pub struct Chain<A, B> {
    first: A,
    second: B,
    /// The round `second` started in, once `first` finished.
    second_from: Option<usize>,
}

impl<A, B> Chain<A, B> {
    /// `first`, then `second`.
    pub fn new(first: A, second: B) -> Self {
        Self {
            first,
            second,
            second_from: None,
        }
    }
}

impl<S: ConfigFormats, A: Plan<S>, B: Plan<S>> Plan<S> for Chain<A, B> {
    /// A first plan that finishes having requested nothing hands the same round to the second,
    /// so an empty plan costs no round. Otherwise the second starts in the next round, where it
    /// sees those requests merged.
    fn round(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        if round.index() == 0 {
            self.second_from = None;
        }

        let start = match self.second_from {
            Some(start) => start,
            None => {
                let before = requests.len();

                if self.first.round(round, requests)? == Flow::Continue {
                    return Ok(Flow::Continue);
                }

                if requests.len() > before {
                    self.second_from = Some(round.index() + 1);

                    return Ok(Flow::Continue);
                }

                self.second_from = Some(round.index());

                round.index()
            }
        };
        let index = round.index() - start;
        let previous: &[Read] = if index == 0 { &[] } else { round.previous() };

        self.second.round(&round.scoped(index, previous), requests)
    }
}

/// Sources chosen at runtime, all requested in one round, in order. Each carries its parser, so
/// this is a plan under every format set.
#[derive(Clone, Default)]
pub struct Sources(pub Vec<Arc<dyn Source>>);

impl<S: ConfigFormats> Plan<S> for Sources {
    fn round(
        &mut self,
        _round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        for source in &self.0 {
            requests.push(Arc::clone(source));
        }

        Ok(Flow::Done)
    }
}

impl fmt::Debug for Sources {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let origins: Vec<_> = self.0.iter().map(|source| source.origin()).collect();

        f.debug_tuple("Sources").field(&origins).finish()
    }
}

/// A plan of a run with the format set `S`, with its type erased: what a manager stores, and
/// how runtime code builds a list of plans. Only the plan is erased; `S` stays a type.
pub struct BoxedPlan<S = Enabled>(Box<dyn ErasedPlan<S>>);

impl<S: ConfigFormats> BoxedPlan<S> {
    /// Erases `plan`.
    pub fn new(plan: impl Plan<S>) -> Self {
        Self(Box::new(plan))
    }
}

impl<S: ConfigFormats> Clone for BoxedPlan<S> {
    fn clone(&self) -> Self {
        Self(self.0.clone_box())
    }
}

impl<S> fmt::Debug for BoxedPlan<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BoxedPlan").finish_non_exhaustive()
    }
}

impl<S: ConfigFormats> Plan<S> for BoxedPlan<S> {
    fn round(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        self.0.round(round, requests)
    }
}

/// [`Plan`] without `Clone` as a supertrait, so it can be a trait object.
trait ErasedPlan<S>: Send + Sync {
    fn round(&mut self, round: &Round<'_, S>, requests: &mut Requests)
    -> Result<Flow, ConfigError>;

    fn clone_box(&self) -> Box<dyn ErasedPlan<S>>;
}

impl<S: ConfigFormats, P: Plan<S>> ErasedPlan<S> for P {
    fn round(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        Plan::round(self, round, requests)
    }

    fn clone_box(&self) -> Box<dyn ErasedPlan<S>> {
        Box::new(self.clone())
    }
}

/// Plans of a run with the format set `S`, chosen at runtime and run in order, so a later
/// plan's layers win.
pub struct Plans<S = Enabled>(pub Vec<BoxedPlan<S>>);

impl<S: ConfigFormats> Plan<S> for Plans<S> {
    /// Runs as a [`Chain`] of its plans. At round 0 the list folds into that chain, which keeps
    /// the progress between rounds that a plain list has no room for; folding it again is a
    /// no-op.
    fn round(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        if round.index() == 0 {
            let chain = mem::take(&mut self.0)
                .into_iter()
                .reduce(|first, second| BoxedPlan::new(Chain::new(first, second)))
                .unwrap_or_else(|| BoxedPlan::new(Nothing));

            self.0 = vec![chain];
        }

        Plan::round(&mut self.0[0], round, requests)
    }
}

impl<S: ConfigFormats> Clone for Plans<S> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<S> Default for Plans<S> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<S> fmt::Debug for Plans<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Plans").field(&self.0).finish()
    }
}
