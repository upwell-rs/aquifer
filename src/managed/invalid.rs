//! The violations a config type's [`validate`](super::Config::validate) hook reports.

#[cfg(feature = "validate")]
mod from_vetter;

use std::fmt;

#[cfg(feature = "validate")]
pub use from_vetter::invalid_from_vetter;

/// Every violation one validation of a config value found, in the order they were found.
///
/// [`Config::validate`](super::Config::validate) returns it, and a failed typed read reports it
/// in [`ConfigErrorKind::Invalid`](super::ConfigErrorKind::Invalid), each path then joined to
/// the binding's. An empty `Invalid` returned as an error is still a failure: its message says
/// that no violation was recorded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Invalid {
    violations: Vec<Violation>,
}

/// One broken rule: where, which rule, and what it requires. It never holds the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    path: String,
    rule: &'static str,
    message: String,
}

impl Invalid {
    /// No violations yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a violation of `rule` at `path`, relative to the validated value (`""` for the
    /// value itself, `port`, `items[3].name`). `message` must not quote the value.
    pub fn push(
        &mut self,
        path: impl Into<String>,
        rule: &'static str,
        message: impl Into<String>,
    ) {
        self.violations.push(Violation {
            path: path.into(),
            rule,
            message: message.into(),
        });
    }

    /// The violations, in the order they were recorded.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Violation> {
        self.violations.iter()
    }

    /// How many violations were recorded.
    pub fn len(&self) -> usize {
        self.violations.len()
    }

    /// Whether no violation was recorded.
    pub fn is_empty(&self) -> bool {
        self.violations.is_empty()
    }

    /// `Ok` when no violation was recorded, so a hand-written hook can end with it.
    pub fn into_result(self) -> Result<(), Self> {
        if self.is_empty() {
            return Ok(());
        }

        Err(self)
    }

    /// Every violation with `prefix` joined in front of its path: `port` under `server` is
    /// `server.port`, `[3].name` is `server[3].name`, and `""` is `server` itself. An empty
    /// prefix changes nothing.
    pub(crate) fn under(mut self, prefix: &str) -> Self {
        if prefix.is_empty() {
            return self;
        }

        for violation in &mut self.violations {
            violation.path = join(prefix, &violation.path);
        }

        self
    }
}

/// `path` under `prefix`, without a dot before an index segment.
fn join(prefix: &str, path: &str) -> String {
    match path {
        "" => prefix.to_string(),
        indexed if indexed.starts_with('[') => format!("{prefix}{indexed}"),
        field => format!("{prefix}.{field}"),
    }
}

/// `<n> violation(s)` and one `<path>: <rule>: <message>` line per violation, or a note that
/// validation failed without recording one.
impl fmt::Display for Invalid {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.violations.len() {
            0 => return formatter.write_str("validation failed without recording a violation"),
            1 => formatter.write_str("1 violation")?,
            count => write!(formatter, "{count} violations")?,
        }

        for violation in &self.violations {
            write!(formatter, "\n  {violation}")?;
        }

        Ok(())
    }
}

impl Violation {
    /// Where the violation is: relative to the validated value from a hook, or the full config
    /// path in a [`ConfigError`](super::ConfigError).
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The rule that failed, such as `range` or `length`.
    pub fn rule(&self) -> &'static str {
        self.rule
    }

    /// What the rule requires, never the value.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// `<path>: <rule>: <message>`, without the path when it is empty.
impl fmt::Display for Violation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.path.is_empty() {
            write!(formatter, "{}: ", self.path)?;
        }

        write!(formatter, "{}: {}", self.rule, self.message)
    }
}

#[cfg(test)]
mod tests;
