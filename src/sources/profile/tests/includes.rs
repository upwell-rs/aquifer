//! Includes: discovery, order and the include key. `Lists` reads `key = value` lines where a
//! bracketed value is a list, under two extensions, so a name can have two candidates.

mod errors;

use std::cell::Cell;
use std::path::Path;

use serde::de::value::{Error as ValueError, MapDeserializer, SeqDeserializer};
use serde::de::{DeserializeOwned, Deserializer, IntoDeserializer, Visitor};
use serde::forward_to_deserialize_any;
use tempfile::TempDir;

use super::{Fixed, names};
use crate::format::{Decode, Format, FormatError, FormatId};
use crate::managed::{ConfigError, ConfigErrorKind};
use crate::sources::engine::{Run, run};
use crate::sources::tests::write;
use crate::sources::{FilePattern, Files, Origin, Phase, ProfilePlan, Select};
use crate::{ConfigValue, ResolverChain, WatchHint};

thread_local! {
    /// How many documents `Lists` parsed on this thread.
    static PARSED: Cell<usize> = const { Cell::new(0) };
}

/// `key = value` lines; `[a, b]` is a list of strings, `true` a boolean, anything else a
/// string.
struct Lists;

impl Format for Lists {
    const ID: FormatId = FormatId::new("lists");
    const EXTENSIONS: &'static [&'static str] = &["lists", "more"];
}

impl<T: DeserializeOwned> Decode<T> for Lists {
    fn decode(bytes: &[u8]) -> Result<T, FormatError> {
        PARSED.set(PARSED.get() + 1);

        let text = std::str::from_utf8(bytes).map_err(|_| FormatError::syntax(Self::ID))?;
        let entries = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                let (key, value) = line.split_once('=').expect("a test line has '='");

                (key.trim(), Item::of(value.trim()))
            });

        T::deserialize(MapDeserializer::<_, ValueError>::new(entries))
            .map_err(|_| FormatError::data(Self::ID))
    }
}

/// One value of a [`Lists`] line, read as a serde document.
enum Item<'a> {
    Bool(bool),
    Str(&'a str),
    List(Vec<Item<'a>>),
}

impl<'a> Item<'a> {
    fn of(text: &'a str) -> Self {
        if text == "true" {
            return Self::Bool(true);
        }

        match text
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'))
        {
            Some(items) => Self::List(
                items
                    .split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(Self::of)
                    .collect(),
            ),
            None => Self::Str(text),
        }
    }
}

impl<'de> IntoDeserializer<'de, ValueError> for Item<'_> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

impl<'de> Deserializer<'de> for Item<'_> {
    type Error = ValueError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        match self {
            Self::Bool(value) => visitor.visit_bool(value),
            Self::Str(text) => visitor.visit_str(text),
            Self::List(items) => visitor.visit_seq(SeqDeserializer::new(items.into_iter())),
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier
        ignored_any
    }
}

fn dotted() -> FilePattern {
    FilePattern::new("{base}.{name}").expect("the template is valid")
}

/// Root `dev` in `dir`, with `profiles`, following the `include` key.
fn plan(dir: &Path, profiles: &[&str]) -> ProfilePlan {
    ProfilePlan::new(Files::new(dir.to_path_buf(), "dev"), dotted())
        .profiles(Select::given(names(profiles)))
        .includes("include")
}

fn load_with(
    plan: ProfilePlan,
    resolvers: &ResolverChain,
) -> Result<Run<ProfilePlan>, ConfigError> {
    run::<Lists, _>(plan, Phase::Load, resolvers, None).map_err(ConfigError::from)
}

fn load(plan: ProfilePlan) -> Result<Run<ProfilePlan>, ConfigError> {
    load_with(plan, &ResolverChain::empty())
}

/// The file name of each layer, in merge order.
fn layers(run: &Run<ProfilePlan>) -> Vec<String> {
    run.origins
        .iter()
        .filter_map(Origin::path)
        .filter_map(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}

/// A string leaf as `Lists` parses it.
fn leaf(text: &str) -> ConfigValue {
    ConfigValue::parsed_str(text).expect("a plain string parses")
}

#[test]
fn includes_merge_below_their_includer_and_a_profile_re_merges_its_own() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "include = [redis]\n");
    write(dir.path(), "dev.redis.lists", "include = [caching]\n");
    write(dir.path(), "dev.caching.lists", "include = []\n");
    write(dir.path(), "dev.eu.lists", "include = [caching]\n");

    let run = load(plan(dir.path(), &["eu"])).expect("the run succeeds");

    assert_eq!(
        layers(&run),
        [
            "dev.caching.lists",
            "dev.redis.lists",
            "dev.lists",
            "dev.caching.lists",
            "dev.eu.lists"
        ]
    );
}

#[test]
fn a_diamond_loads_its_shared_file_once_below_every_includer() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "include = [a, b]\n");
    write(dir.path(), "dev.a.lists", "include = [c]\n");
    write(dir.path(), "dev.b.lists", "include = [d, c]\n");
    write(dir.path(), "dev.c.lists", "c = c\n");
    write(dir.path(), "dev.d.lists", "d = d\n");
    PARSED.set(0);

    let run = load(plan(dir.path(), &[])).expect("the run succeeds");

    assert_eq!(
        layers(&run),
        [
            "dev.c.lists",
            "dev.a.lists",
            "dev.d.lists",
            "dev.b.lists",
            "dev.lists"
        ]
    );
    assert_eq!(PARSED.get(), 5, "each file is read once");
}

#[test]
fn a_later_profile_s_include_overrides_an_earlier_profile() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "level = warn\n");
    write(
        dir.path(),
        "dev.debug.lists",
        "include = logging\nlevel = debug\n",
    );
    write(dir.path(), "dev.eu.lists", "include = [logging]\n");
    write(dir.path(), "dev.logging.lists", "level = info\n");

    let run = load(plan(dir.path(), &["debug", "eu"])).expect("the run succeeds");

    assert_eq!(
        layers(&run),
        [
            "dev.lists",
            "dev.logging.lists",
            "dev.debug.lists",
            "dev.logging.lists",
            "dev.eu.lists"
        ]
    );
    assert_eq!(run.root.get_path("level"), Some(&leaf("info")));
}

#[test]
fn a_name_with_two_candidates_layers_both_and_follows_both_lists() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "include = a\n");
    write(dir.path(), "dev.more", "include = [b]\n");
    write(dir.path(), "dev.a.lists", "a = a\n");
    write(dir.path(), "dev.b.more", "b = b\n");

    let run = load(plan(dir.path(), &[])).expect("the run succeeds");

    assert_eq!(
        layers(&run),
        ["dev.a.lists", "dev.b.more", "dev.lists", "dev.more"]
    );
}

#[test]
fn the_include_key_is_stripped_from_the_tree() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "include = [redis]\nname = dev\n");
    write(dir.path(), "dev.redis.lists", "include = []\nport = 1\n");

    let run = load(plan(dir.path(), &[])).expect("the run succeeds");

    assert_eq!(run.root.get_path("include"), None);
    assert_eq!(run.root.get_path("name"), Some(&leaf("dev")));
    assert_eq!(run.root.get_path("port"), Some(&leaf("1")));
}

#[test]
fn without_an_include_key_an_include_is_plain_data() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "include = redis\n");
    let plan = ProfilePlan::new(Files::new(dir.path().to_path_buf(), "dev"), dotted());

    let run = load(plan).expect("the run succeeds");

    assert_eq!(layers(&run), ["dev.lists"]);
    assert_eq!(run.root.get_path("include"), Some(&leaf("redis")));
}

#[test]
fn an_include_resolves_its_placeholders() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "include = ${CACHE}\n");
    write(dir.path(), "dev.redis.lists", "port = 1\n");
    let resolvers = ResolverChain(vec![Box::new(Fixed("CACHE", "redis"))]);

    let run = load_with(plan(dir.path(), &[]), &resolvers).expect("the run succeeds");

    assert_eq!(layers(&run), ["dev.redis.lists", "dev.lists"]);
}

#[test]
fn every_candidate_of_every_include_is_watched_present_or_not() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "include = [redis]\n");
    write(dir.path(), "dev.redis.more", "port = 1\n");

    let run = load(plan(dir.path(), &[])).expect("the run succeeds");

    let watched: Vec<_> = run
        .watch
        .iter()
        .filter_map(|hint| match hint {
            WatchHint::File(path) => path.file_name(),
            _ => None,
        })
        .map(|name| name.to_string_lossy().into_owned())
        .collect();

    assert_eq!(
        watched,
        ["dev.lists", "dev.more", "dev.redis.lists", "dev.redis.more"]
    );
}

#[test]
fn a_reload_follows_an_edited_include_list_and_watches_a_missing_include() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = write(dir.path(), "dev.lists", "a = dev\n");
    let resolvers = ResolverChain::empty();

    let loaded = load(plan(dir.path(), &[])).expect("the load succeeds");
    std::fs::write(&root, "include = [redis]\n").expect("add an include");
    let failed = run::<Lists, _>(loaded.plan.clone(), Phase::Reload, &resolvers, None)
        .err()
        .expect("the include has no file yet");
    write(dir.path(), "dev.redis.lists", "port = 1\n");
    let reloaded =
        run::<Lists, _>(loaded.plan, Phase::Reload, &resolvers, None).expect("the reload succeeds");

    assert!(
        matches!(failed.error.kind(), ConfigErrorKind::Include { .. }),
        "{:?}",
        failed.error
    );
    assert!(
        failed
            .watch
            .contains(&WatchHint::File(dir.path().join("dev.redis.lists"))),
        "the missing include is watched: {:?}",
        failed.watch
    );
    assert_eq!(layers(&reloaded), ["dev.redis.lists", "dev.lists"]);
}
