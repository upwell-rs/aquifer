//! The six kinds of application directory.

/// A kind of application directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DirKind {
    /// Configuration files (`application.toml`, ...).
    Config,
    /// Persistent application data.
    Data,
    /// Discardable cached data.
    Cache,
    /// State that persists but is not user data (logs, history).
    State,
    /// Runtime files (sockets, pid files).
    Runtime,
    /// Temporary files. Shared with other applications under the native and XDG layouts.
    Tmp,
}

impl DirKind {
    /// Every kind, in the order [`Directories::entries`](super::Directories::entries) lists
    /// them.
    pub const ALL: [Self; 6] = [
        Self::Config,
        Self::Data,
        Self::Cache,
        Self::State,
        Self::Runtime,
        Self::Tmp,
    ];

    /// The kind's label: its `${@<label>}` placeholder name and its directory name under a
    /// [`Rooted`](super::Rooted) layout.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Config => "config",
            Self::Data => "data",
            Self::Cache => "cache",
            Self::State => "state",
            Self::Runtime => "runtime",
            Self::Tmp => "tmp",
        }
    }

    /// Whether the directory may hold application-private state, so
    /// [`ensure`](super::Directories::ensure) creates it accessible to the current user only.
    pub const fn is_private(self) -> bool {
        !matches!(self, Self::Tmp)
    }

    pub(crate) const fn index(self) -> usize {
        self as usize
    }
}
