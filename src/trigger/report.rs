//! The log lines of triggered reloads, shared by every driver.
//!
//! Nothing here takes a config value or a panic payload: a payload can quote one.

use std::error::Error;
use std::fmt::Display;

use tracing::{error, info, warn};

use super::{ReloadCause, ReloadSummary, TriggerError};

pub(crate) fn reloaded(cause: ReloadCause, summary: ReloadSummary, coalesced: u32) {
    info!(
        target: "aquifer",
        cause = cause.as_str(),
        generation = summary.generation,
        changed = summary.changed,
        coalesced,
        "configuration reloaded"
    );
}

pub(crate) fn failed(cause: ReloadCause, error: &dyn Display) {
    error!(
        target: "aquifer",
        cause = cause.as_str(),
        %error,
        "configuration reload failed"
    );
}

pub(crate) fn panicked(cause: ReloadCause) {
    error!(
        target: "aquifer",
        cause = cause.as_str(),
        "configuration reload panicked; driver remains active"
    );
}

#[cfg(feature = "tokio")]
pub(crate) fn cancelled(cause: ReloadCause) {
    error!(
        target: "aquifer",
        cause = cause.as_str(),
        "configuration reload task was cancelled"
    );
}

pub(crate) fn rearm_failed(error: &TriggerError) {
    let source = error.source().map(ToString::to_string);

    warn!(
        target: "aquifer",
        %error,
        source = source.as_deref(),
        "failed to re-arm a config watcher; keeping its previous set"
    );
}

pub(crate) fn rearm_panicked() {
    warn!(
        target: "aquifer",
        "a config watcher panicked while re-arming; keeping its previous set"
    );
}
