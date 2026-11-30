use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;

use crate::dirs::{DirKind, Directories, Rooted};
use crate::{
    ConfigManager, DirectoriesResolver, Files, MapResolver, Resolver, ResolverChain, Toml,
};

fn socket_in(directories: &Directories<Rooted>) -> String {
    format!("{}/app.sock", directories.path(DirKind::Runtime).display())
}

#[test]
fn a_resolver_converted_from_directories_answers_their_paths() {
    let directories = Directories::from_path("/srv/app");

    let resolver = DirectoriesResolver::from(&directories);

    assert_eq!(
        resolver
            .resolve("@config")
            .expect("the directories resolver never fails")
            .as_deref()
            .map(PathBuf::from),
        Some(directories.config_dir().to_path_buf())
    );
}

#[test]
fn a_manager_with_directories_resolves_directory_placeholders() {
    let directories = Directories::from_path("/srv/app");

    let manager = ConfigManager::<Toml>::from_str("socket = \"${@runtime}/app.sock\"")
        .expect("parse config")
        .with_resolvers(ResolverChain::empty())
        .with_directories(&directories);

    assert_eq!(
        manager.get::<String>("socket").expect("resolve socket"),
        socket_in(&directories)
    );
}

#[cfg(feature = "profiles")]
#[test]
fn a_profile_plan_in_the_config_directory_resolves_its_placeholders() {
    let root = TempDir::new().expect("create root");
    let directories = Directories::from_path(root.path());

    fs::create_dir(directories.config_dir()).expect("create config directory");
    fs::write(
        directories.config_dir().join("application.toml"),
        "level = \"info\"\nsocket = \"${@runtime}/app.sock\"\n",
    )
    .expect("write base config");
    fs::write(
        directories.config_dir().join("application-dev.toml"),
        "level = \"debug\"\n",
    )
    .expect("write profile config");

    let pattern = crate::FilePattern::new("{base}-{name}").expect("the template is valid");
    let root = Files::new(directories.config_dir(), "application");
    let plan = crate::ProfilePlan::new(root, pattern).profiles(crate::Select::given(["dev"]));

    let manager = ConfigManager::builder()
        .formats::<Toml>()
        .resolvers(ResolverChain::empty())
        .directories(&directories)
        .plan(plan)
        .load()
        .expect("load config");

    assert_eq!(manager.get::<String>("level").expect("read level"), "debug");
    assert_eq!(
        manager.get::<String>("socket").expect("resolve socket"),
        socket_in(&directories)
    );
}

#[test]
fn a_builder_with_directories_resolves_their_placeholders_after_its_resolvers() {
    let root = TempDir::new().expect("create root");
    let directories = Directories::from_path(root.path());
    let runtime = MapResolver(HashMap::from([(
        "@runtime".to_string(),
        "/override".to_string(),
    )]));

    fs::create_dir(directories.config_dir()).expect("create config directory");
    fs::write(
        directories.config_dir().join("app.toml"),
        "socket = \"${@runtime}/app.sock\"\ncache = \"${@cache}\"\n",
    )
    .expect("write config");

    let manager = ConfigManager::builder()
        .formats::<Toml>()
        .resolvers(ResolverChain(vec![Box::new(runtime)]))
        .directories(&directories)
        .plan(Files::new(directories.config_dir(), "app"))
        .load()
        .expect("load config");

    assert_eq!(
        manager.get::<String>("socket").expect("resolve socket"),
        "/override/app.sock",
        "an earlier resolver wins"
    );
    assert_eq!(
        manager.get::<PathBuf>("cache").expect("resolve cache"),
        directories.path(DirKind::Cache)
    );
}
