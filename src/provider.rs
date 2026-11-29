//! The error a [`Resolver`](crate::Resolver) reports when it owns a key but cannot answer it.

use thiserror::Error;

/// The boxed, typed cause a [`ProviderError`] may carry.
type Cause = Box<dyn std::error::Error + Send + Sync + 'static>;

/// A failure reported by a [`Resolver`](crate::Resolver) for a key it owns.
///
/// Display messages name the failure kind only. They never include a resolved value, since
/// values commonly hold credentials and reload errors are logged. The optional typed cause is
/// reachable through [`std::error::Error::source`].
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ProviderError {
    /// The resolver owns the key but the backing item is gone, such as a deleted secret.
    #[error("the backing item was not found")]
    NotFound {
        /// The underlying cause, if any.
        #[source]
        source: Option<Cause>,
    },

    /// The resolver was not allowed to read the backing item.
    #[error("authentication or authorization failed")]
    Auth {
        /// The underlying cause, if any.
        #[source]
        source: Option<Cause>,
    },

    /// The backing store did not answer in time.
    #[error("the backing store timed out")]
    Timeout {
        /// The underlying cause, if any.
        #[source]
        source: Option<Cause>,
    },

    /// The backing store could not be reached or failed to serve the request.
    #[error("the backing store is unavailable")]
    Unavailable {
        /// The underlying cause, if any.
        #[source]
        source: Option<Cause>,
    },
}

impl ProviderError {
    /// A [`NotFound`](Self::NotFound) error with no cause.
    pub fn not_found() -> Self {
        Self::NotFound { source: None }
    }

    /// An [`Auth`](Self::Auth) error with no cause.
    pub fn auth() -> Self {
        Self::Auth { source: None }
    }

    /// A [`Timeout`](Self::Timeout) error with no cause.
    pub fn timeout() -> Self {
        Self::Timeout { source: None }
    }

    /// An [`Unavailable`](Self::Unavailable) error with no cause.
    pub fn unavailable() -> Self {
        Self::Unavailable { source: None }
    }

    /// Attaches a typed cause, replacing any previous one.
    ///
    /// The cause's own message is part of the error chain, so it must not contain a
    /// resolved value.
    pub fn with_source(mut self, error: impl std::error::Error + Send + Sync + 'static) -> Self {
        let cause: Cause = Box::new(error);

        match &mut self {
            Self::NotFound { source }
            | Self::Auth { source }
            | Self::Timeout { source }
            | Self::Unavailable { source } => *source = Some(cause),
        }

        self
    }
}

#[cfg(test)]
mod tests;
