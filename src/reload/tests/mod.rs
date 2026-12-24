//! Reloader behaviour: binding, change detection, failures and commit races, over the shared
//! fixtures defined here.

mod bind;
mod publish;
mod stage;

use std::borrow::Cow;
use std::fs;
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use tempfile::TempDir;

use super::Reloader;
use crate::{Config, ConfigManager, Files, ProviderError, Resolver, ResolverChain, Toml};

#[derive(Debug, Clone, PartialEq, Deserialize, Config)]
struct Server {
    port: u16,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Config)]
struct Client {
    port: u16,
}

/// A resolver whose `PORT` value a test can change between reloads.
#[derive(Clone)]
struct PortResolver(Arc<Mutex<String>>);

impl Resolver for PortResolver {
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        let value = self.0.lock().expect("port resolver lock").clone();

        Ok((key == "PORT").then_some(Cow::Owned(value)))
    }
}

/// A config directory with one `application.toml` and a reloader over it.
struct Fixture {
    dir: TempDir,
    reloader: Reloader<Toml>,
}

impl Fixture {
    fn new(contents: &str) -> Self {
        Self::with_resolvers(contents, ResolverChain::empty())
    }

    fn with_resolvers(contents: &str, resolvers: ResolverChain) -> Self {
        let dir = tempfile::Builder::new()
            .prefix("aquifer-reload-")
            .tempdir()
            .expect("create a temp config dir");

        fs::write(dir.path().join("application.toml"), contents).expect("write the config");

        let manager = ConfigManager::builder()
            .formats::<Toml>()
            .resolvers(resolvers)
            .plan(Files::new(dir.path(), "application"))
            .load()
            .expect("initial load");

        Self {
            dir,
            reloader: Reloader::new(manager),
        }
    }

    fn write(&self, contents: &str) {
        fs::write(self.dir.path().join("application.toml"), contents).expect("rewrite the config");
    }
}
