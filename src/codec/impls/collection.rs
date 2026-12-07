//! Sequences, sets and string-keyed maps.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, Hash};

use crate::codec::{Codec, ConfigReader};
use crate::error::TemplateError;
use crate::resolve::Resolve;

/// Decodes every element of an array node into `C`, in order.
fn collect_seq<R, T, C>(reader: ConfigReader<'_, '_, R>) -> Result<C, TemplateError>
where
    R: Resolve,
    T: Codec,
    C: Default + Extend<T>,
{
    let mut seq = reader.seq()?;
    let mut collected = C::default();

    while let Some(element) = seq.next() {
        collected.extend([T::decode(element)?]);
    }

    Ok(collected)
}

/// Decodes every entry of a table node into `C`, in the table's order, so a repeated key
/// keeps its last value.
fn collect_map<R, T, C>(reader: ConfigReader<'_, '_, R>) -> Result<C, TemplateError>
where
    R: Resolve,
    T: Codec,
    C: Default + Extend<(String, T)>,
{
    let mut map = reader.map()?;
    let mut collected = C::default();

    while let Some((key, value)) = map.next() {
        collected.extend([(key.to_owned(), T::decode(value)?)]);
    }

    Ok(collected)
}

impl<T: Codec> Codec for Vec<T> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        collect_seq(reader)
    }
}

impl<T: Codec> Codec for VecDeque<T> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        collect_seq(reader)
    }
}

impl<T: Codec + Ord> Codec for BTreeSet<T> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        collect_seq(reader)
    }
}

impl<T: Codec + Eq + Hash, S: BuildHasher + Default> Codec for HashSet<T, S> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        collect_seq(reader)
    }
}

impl<T: Codec> Codec for BTreeMap<String, T> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        collect_map(reader)
    }
}

impl<T: Codec, S: BuildHasher + Default> Codec for HashMap<String, T, S> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        collect_map(reader)
    }
}
