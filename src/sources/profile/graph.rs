//! One run's files as a graph: the root, the profiles, and the files they include.
//!
//! Discovery is breadth-first, one level per round: each round reads what the last one
//! probed, and probes the includes those files list. Ordering is depth-first: the root's group,
//! then one group per profile, each its include closure in post-order.

use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::PathBuf;

use super::super::files::{Files, Narrowing};
use super::super::origin::Origin;
use super::super::pattern::FilePattern;
use super::super::plan::{Probe, Read, Requests, Round};
use crate::ConfigValue;
use crate::format::ConfigFormats;
use crate::managed::{ConfigError, ConfigErrorKind, IncludeError};

/// The most distinct files one run may include.
const MAX_INCLUDES: usize = 256;

/// The node of the root, the first one added.
const ROOT: usize = 0;

/// How a run follows includes: names resolve through `pattern` beside `root`.
pub(super) struct Rules<'a, N> {
    pub(super) root: &'a Files<N>,
    pub(super) pattern: &'a FilePattern,
    pub(super) key: Option<&'a str>,
    pub(super) depth: usize,
}

/// The files one run found so far.
#[derive(Clone, Debug, Default)]
pub(super) struct Graph {
    nodes: Vec<Node>,
    by_stem: HashMap<PathBuf, usize>,
    /// The node of each probe requested last round, in request order.
    pending: Vec<usize>,
    /// The groups to layer: the root, then each profile, repeats included.
    heads: Vec<usize>,
    /// How many nodes only an include brought.
    included: usize,
}

/// One file stem and every candidate of it.
#[derive(Clone, Debug)]
struct Node {
    /// The directory and base name every candidate shares.
    stem: PathBuf,
    /// Each candidate as searched, with its probe and whether the file exists.
    reads: Vec<Searched>,
    /// The nodes this one includes, in declaration order.
    includes: Vec<usize>,
    /// Levels below the root or a profile.
    depth: usize,
    /// The first file that included this node, and the name it used.
    included_by: Option<(Origin, String)>,
}

/// One candidate of a node as read.
#[derive(Clone, Debug)]
struct Searched {
    origin: Origin,
    probe: Option<Probe>,
    present: bool,
}

/// An include name as a file listed it.
struct Listed {
    origin: Origin,
    position: usize,
    name: String,
}

impl Graph {
    /// A graph of `root` alone, its candidates probed for a run that reads with `S`.
    pub(super) fn new<S: ConfigFormats, N: Narrowing>(
        root: &Files<N>,
        requests: &mut Requests,
    ) -> Result<Self, ConfigError> {
        let mut graph = Self::default();

        graph.head::<S, N>(root.clone(), requests)?;

        Ok(graph)
    }

    /// Adds a group for the file stem of `files`, probing it unless it is already a node.
    pub(super) fn head<S: ConfigFormats, N: Narrowing>(
        &mut self,
        files: Files<N>,
        requests: &mut Requests,
    ) -> Result<(), ConfigError> {
        let id = match self.by_stem.get(&stem(&files)) {
            Some(&id) => id,
            None => self.add::<S, N>(files, 0, None, requests)?,
        };

        self.heads.push(id);

        Ok(())
    }

    /// Whether the root has no file.
    pub(super) fn root_is_absent(&self) -> bool {
        self.nodes[ROOT].is_absent()
    }

    /// Takes in what the last round probed, returning the node of each read.
    pub(super) fn record<S: ConfigFormats>(&mut self, round: &Round<'_, S>) -> Vec<usize> {
        let ids = mem::take(&mut self.pending);

        for (read, &id) in round.previous().iter().zip(&ids) {
            self.nodes[id].reads.push(Searched {
                origin: read.origin().clone(),
                probe: read.probe(),
                present: read.value().is_some(),
            });
        }

        ids
    }

    /// Probes the includes that the reads `ids` list, in declaration order; a node with
    /// several candidates lists theirs in search order.
    pub(super) fn follow<S: ConfigFormats, N: Narrowing>(
        &mut self,
        round: &Round<'_, S>,
        ids: Vec<usize>,
        rules: &Rules<'_, N>,
        requests: &mut Requests,
    ) -> Result<(), ConfigError> {
        let Some(key) = rules.key else {
            return Ok(());
        };

        for (read, id) in round.previous().iter().zip(ids) {
            for entry in include_names(round, read, key)? {
                let child = self.include::<S, N>(id, entry, rules, requests)?;

                self.nodes[id].includes.push(child);
            }
        }

        Ok(())
    }

    /// Whether files were probed that the next round must take in.
    pub(super) fn is_growing(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Every probe to layer, lowest first: each group's include closure in post-order.
    pub(super) fn order(&self) -> Result<Vec<Probe>, ConfigError> {
        self.check_missing()?;

        let mut layers = Vec::new();

        for &head in &self.heads {
            let mut walk = Walk {
                stack: if head == ROOT { Vec::new() } else { vec![ROOT] },
                emitted: HashSet::new(),
            };

            self.visit(head, &mut walk, &mut layers)?;
        }

        Ok(layers)
    }

    /// The node `entry` names, added and probed when new.
    fn include<S: ConfigFormats, N: Narrowing>(
        &mut self,
        includer: usize,
        entry: Listed,
        rules: &Rules<'_, N>,
        requests: &mut Requests,
    ) -> Result<usize, ConfigError> {
        let failure = |reason| {
            ConfigErrorKind::Include {
                origin: entry.origin.clone(),
                reason,
            }
            .into()
        };
        let files = rules
            .root
            .profile(rules.pattern, &entry.name)
            .map_err(|_| {
                failure(IncludeError::InvalidName {
                    position: entry.position,
                })
            })?;

        if let Some(&id) = self.by_stem.get(&stem(&files)) {
            let node = &mut self.nodes[id];

            node.included_by.get_or_insert((entry.origin, entry.name));

            return Ok(id);
        }

        let depth = self.nodes[includer].depth + 1;

        if depth > rules.depth {
            return Err(failure(IncludeError::TooDeep { limit: rules.depth }));
        }

        if self.included == MAX_INCLUDES {
            return Err(failure(IncludeError::TooMany {
                limit: MAX_INCLUDES,
            }));
        }

        self.included += 1;

        self.add::<S, N>(files, depth, Some((entry.origin, entry.name)), requests)
    }

    fn add<S: ConfigFormats, N: Narrowing>(
        &mut self,
        files: Files<N>,
        depth: usize,
        included_by: Option<(Origin, String)>,
        requests: &mut Requests,
    ) -> Result<usize, ConfigError> {
        let id = self.nodes.len();
        let stem = stem(&files);

        for file in files.files::<S>()? {
            requests.probe(file);
            self.pending.push(id);
        }

        self.by_stem.insert(stem.clone(), id);
        self.nodes.push(Node {
            stem,
            reads: Vec::new(),
            includes: Vec::new(),
            depth,
            included_by,
        });

        Ok(id)
    }

    /// Fails when an included node has no file; a profile's own files are optional.
    fn check_missing(&self) -> Result<(), ConfigError> {
        let missing = self.nodes.iter().find_map(|node| match &node.included_by {
            Some(by) if node.is_absent() => Some((node, by)),
            _ => None,
        });

        let Some((node, (origin, name))) = missing else {
            return Ok(());
        };

        let searched = node
            .reads
            .iter()
            .filter_map(|searched| searched.origin.path()?.extension()?.to_str())
            .map(str::to_string)
            .collect();

        Err(ConfigErrorKind::Include {
            origin: origin.clone(),
            reason: IncludeError::Missing {
                name: name.clone(),
                searched,
            },
        }
        .into())
    }

    /// Emits `id` after its includes, unless this group already did; fails on a cycle.
    fn visit(
        &self,
        id: usize,
        walk: &mut Walk,
        layers: &mut Vec<Probe>,
    ) -> Result<(), ConfigError> {
        if let Some(at) = walk.stack.iter().position(|&on| on == id) {
            let includer = *walk
                .stack
                .last()
                .expect("a cycle has an includer on the stack");
            let mut chain: Vec<Origin> = walk.stack[at..]
                .iter()
                .map(|&on| self.nodes[on].origin())
                .collect();

            chain.push(self.nodes[id].origin());

            return Err(ConfigErrorKind::Include {
                origin: self.nodes[includer].origin(),
                reason: IncludeError::Cycle { chain },
            }
            .into());
        }

        if walk.emitted.contains(&id) {
            return Ok(());
        }

        walk.stack.push(id);

        for &child in &self.nodes[id].includes {
            self.visit(child, walk, layers)?;
        }

        walk.stack.pop();
        walk.emitted.insert(id);
        layers.extend(self.nodes[id].probes());

        Ok(())
    }
}

impl Node {
    /// Every candidate's probe, present or absent: layering an absent one merges nothing, but
    /// records a writable file where it would have merged.
    fn probes(&self) -> impl Iterator<Item = Probe> + '_ {
        self.reads.iter().filter_map(|searched| searched.probe)
    }

    /// Whether no candidate exists.
    fn is_absent(&self) -> bool {
        !self.reads.iter().any(|searched| searched.present)
    }

    /// The first candidate that exists, else the first searched, else the stem.
    fn origin(&self) -> Origin {
        self.reads
            .iter()
            .find(|searched| searched.present)
            .or_else(|| self.reads.first())
            .map_or_else(
                || Origin::File(self.stem.clone()),
                |searched| searched.origin.clone(),
            )
    }
}

/// One group's depth-first walk.
struct Walk {
    /// The nodes being visited; a profile's group starts with the root, which every group
    /// merges above.
    stack: Vec<usize>,
    /// The nodes this group already layered.
    emitted: HashSet<usize>,
}

/// A node's identity: the directory and base name its candidates share.
fn stem<N: Narrowing>(files: &Files<N>) -> PathBuf {
    let (dir, base) = files.base();

    dir.join(base)
}

/// The include names `read` lists under `key`: a name or an array of names, placeholders
/// resolved against the file and the resolver chain.
fn include_names<S: ConfigFormats>(
    round: &Round<'_, S>,
    read: &Read,
    key: &str,
) -> Result<Vec<Listed>, ConfigError> {
    let Some(tree) = read.value() else {
        return Ok(Vec::new());
    };
    let is_text = |value: &ConfigValue| matches!(value, ConfigValue::Str(_));

    let names = match tree.get_path(key) {
        None => Vec::new(),
        Some(ConfigValue::Str(_)) => round.get::<String>(tree, key)?.into_iter().collect(),
        Some(ConfigValue::Array(items)) if items.iter().all(is_text) => {
            round.get::<Vec<String>>(tree, key)?.unwrap_or_default()
        }
        Some(_) => {
            return Err(ConfigErrorKind::Include {
                origin: read.origin().clone(),
                reason: IncludeError::NotAList,
            }
            .into());
        }
    };

    Ok(names
        .into_iter()
        .enumerate()
        .map(|(position, name)| Listed {
            origin: read.origin().clone(),
            position,
            name,
        })
        .collect())
}
