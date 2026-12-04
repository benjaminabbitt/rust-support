//! A registry and what loads each of its versions: the part of a tidemark
//! registry that knows no format, completed with the one format here (a JSON
//! value), for a line and for an application's extension alike.

use std::any::Any;
use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde_json::Value;
use tidemark::{MigrateError, Migrated, Obj, Registry, Version, UNSTAMPED};

/// What turns a JSON value into the object of one version.
type Loader = fn(Version, &Value) -> Result<Obj, MigrateError>;

/// The registry of something that carries its version, and a loader for each
/// version of it: `read` loads a value as the type of its version and carries
/// it up to the current one.
pub struct Versions<C> {
    registry: Registry<C>,
    loaders: BTreeMap<Version, Loader>,
}

impl<C: Any> Versions<C> {
    /// `registry`, with no loader yet.
    pub fn new(registry: Registry<C>) -> Versions<C> {
        Versions {
            registry,
            loaders: BTreeMap::new(),
        }
    }

    /// This, with `V` the type a value of `version` is read as.
    #[must_use]
    pub fn load<V: Any + DeserializeOwned>(mut self, version: Version) -> Versions<C> {
        self.loaders.insert(version, load_as::<V>);
        self
    }

    /// The registry.
    pub fn registry(&self) -> &Registry<C> {
        &self.registry
    }

    /// `value`, which is at `version`, read as that version's type and
    /// migrated to the current one.
    ///
    /// # Errors
    /// [`MigrateError::TooNew`] and [`MigrateError::TooOld`] where the
    /// registry does not read `version`, [`MigrateError::NoLoader`] where
    /// nothing loads it, [`MigrateError::Undecodable`] where the value is
    /// not that version's shape, and a step's own failure.
    pub fn read(&self, version: Version, value: &Value) -> Result<Migrated<C>, MigrateError> {
        self.registry.readable(version)?;
        let load = self
            .loaders
            .get(&version)
            .ok_or(MigrateError::NoLoader { version })?;
        self.registry.migrate(load(version, value)?, version)
    }
}

/// The key a version is under, in a line and in an extension.
pub(crate) const STAMP: &str = "tidemark";

/// What a value says of its version.
#[derive(Debug, PartialEq)]
pub(crate) enum Stamp {
    /// A non-negative integer, or [`UNSTAMPED`] where there is no `tidemark`; one too large for a version is the largest,
    /// which no registry reads.
    Version(Version),
    /// A `tidemark` that is not a non-negative integer: what it is.
    Bad(String),
}

/// The version `value` is stamped with.
pub(crate) fn stamp(value: &Value) -> Stamp {
    match value.get(STAMP) {
        None => Stamp::Version(UNSTAMPED),
        Some(found) => match found.as_u64() {
            Some(n) => Stamp::Version(Version::try_from(n).unwrap_or(Version::MAX)),
            None => Stamp::Bad(kind(found)),
        },
    }
}

/// What a bad version is, in a word.
fn kind(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Array(_) => "list".to_string(),
        Value::Object(_) => "mapping".to_string(),
        Value::Bool(_) => "boolean".to_string(),
        Value::Null => "null".to_string(),
    }
}

/// `value` as a `V`.
fn load_as<V: Any + DeserializeOwned>(
    version: Version,
    value: &Value,
) -> Result<Obj, MigrateError> {
    V::deserialize(value)
        .map(|object| Box::new(object) as Obj)
        .map_err(|error| MigrateError::Undecodable {
            version,
            ext_err_txt: error.to_string(),
        })
}

#[cfg(test)]
#[path = "versions.test.rs"]
mod tests;
