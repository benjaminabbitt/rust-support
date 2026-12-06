//! Configuration INTAKE: the layers a family tool builds, in one order and
//! under one set of names, so a value's origin names its source.
//!
//! Lowest first: [`DEFAULT`] (the tool's defaults), the files the caller read
//! (conventionally [`HOME`] then [`PROJECT`], then any file named explicitly),
//! [`ENV`] (variables under a prefix), [`CONFIG_SET`] (`--config-set
//! path=value`). [`intake`] returns the [`GraphBuilder`] with those layers
//! added, so the caller still registers its overlays and builds.
//!
//! Intake reads no file and parses no text: a file is an already-upcast
//! [`Value`], handed in by the caller. What it owns is the part that was
//! copied from tool to tool:
//!
//! - **Environment** ([`env_layer`]). The convention is the one of config-rs
//!   (`Environment::collect`, `src/env.rs`, with `separator("__")` and
//!   `ignore_empty(true)`) and figment (`providers/env.rs`, `Env::split`,
//!   `Env::only`, `Env::map`), not those crates: a variable's name past the
//!   prefix is lowercased, split at `__` into the keys of the path, and a
//!   single `_` stays inside a key. `DEMO__ENGINES__CLAUDE_CODE__COMMAND` is
//!   `engines.claude_code.command`. An EMPTY variable is unset. A variable
//!   whose name is not UTF-8 is skipped; a value that is not, under the
//!   prefix, is refused. The prefix is matched as the host's
//!   `os::Flavor` compares names (any case on Windows).
//! - **Case.** A name lost its case on the way, so each key of it is matched
//!   case-insensitively against the keys the layers below already hold, and
//!   ADOPTS the casing of the one it finds; a key nothing below holds is
//!   created lowercase, as config-rs and figment emit it. That is how a
//!   mixed-case key of a file (`MyCoder`) is reached from the environment: by
//!   its name in any case. Two keys of the tree that differ only in case
//!   and both match are a refusal ([`IntakeError::AmbiguousKey`]), never a
//!   guess. A key with a character a variable name cannot spell (`-`) is
//!   reached through [`EnvRules::rename`], or by `--config-set`.
//! - **Flags** ([`overrides_layer`]). `path=value` splits at the FIRST `=`;
//!   the path is ply's own grammar ([`Path::parse`]), made of keys only, its
//!   case kept as typed (a flag is not lossy, so nothing is adopted); a
//!   repeated path keeps its last value.
//! - **Values are text**, unless the caller's [`Coerce`] says otherwise PER
//!   KEY: [`Text`] (the default of the family) never splits, [`Lists`] splits
//!   the keys it is told are lists (config-rs's `with_list_parse_key`,
//!   `list_separator`). A comma in a string key stays a comma.
//! - **Not owned here:** schema validation of a value, the guessing of which
//!   `_` of a name is a separator, trust rules (they are a [`LayerFilter`]
//!   the caller supplies), and any file I/O.

// Phase 1: signatures only, bodies are `todo!()`.
#![allow(unused_variables, dead_code, clippy::todo)]

use coded_diagnostic::{code, Arg, Diagnostic};
use process_env::EnvSnapshot;
use tidemark_files::Value;

use crate::{GraphBuilder, PlyError};

/// The layer of the tool's own defaults: the bottom of the graph (config-rs's
/// `set_default`, figment's `Serialized::defaults`).
pub const DEFAULT: &str = "default";
/// The conventional name of the user's file layer.
pub const HOME: &str = "home";
/// The conventional name of the project's file layer.
pub const PROJECT: &str = "project";
/// The layer of the variables under the prefix.
pub const ENV: &str = "env";
/// The layer of the `--config-set` entries.
pub const CONFIG_SET: &str = "--config-set";
/// What separates the keys of a path in a variable's name.
pub const SEPARATOR: &str = "__";

/// Why a value is read as text, or as a list: decided PER KEY, by the
/// caller. `path` is the keys the value will be set at, case as resolved.
pub trait Coerce {
    /// `raw` as the value set at `path`.
    fn coerce(&self, path: &[String], raw: &str) -> Value;
}

impl<F: Fn(&[String], &str) -> Value> Coerce for F {
    fn coerce(&self, path: &[String], raw: &str) -> Value {
        self(path, raw)
    }
}

/// Every value is its text ([`Value::Str`]); nothing splits.
#[derive(Clone, Copy, Default, Debug)]
pub struct Text;

impl Coerce for Text {
    fn coerce(&self, path: &[String], raw: &str) -> Value {
        todo!()
    }
}

/// The keys that are lists, and what separates their items: a value for a
/// listed key is split at `separator`, each item trimmed, blank items kept;
/// every other key is text. Keys are dotted paths, compared ASCII
/// case-insensitively.
#[derive(Clone, Debug)]
pub struct Lists {
    separator: String,
    keys: Vec<String>,
}

impl Lists {
    /// `keys` (`roots`, `engines.claude.args`) are lists whose items are
    /// separated by `separator`.
    pub fn new<S: AsRef<str>>(separator: &str, keys: impl IntoIterator<Item = S>) -> Lists {
        todo!()
    }
}

impl Coerce for Lists {
    fn coerce(&self, path: &[String], raw: &str) -> Value {
        todo!()
    }
}

/// Which variables become config, and under what names.
#[derive(Clone, Copy)]
pub struct EnvRules<'a> {
    /// What a variable's name starts with, whole (`DEMO_CONFIG__`): matched
    /// as the snapshot's flavor compares names, and taken off.
    pub prefix: &'a str,
    /// When set, the only names past the prefix that may be config
    /// (figment's `Env::only`), compared ASCII case-insensitively and BEFORE
    /// [`EnvRules::rename`]. A variable under the prefix that is not listed
    /// is ignored, as figment ignores it: no error.
    pub only: Option<&'a [&'a str]>,
    /// Rewrites a name past the prefix, as the process gave it, into the
    /// name that is split at [`SEPARATOR`] (figment's `Env::map`).
    pub rename: Option<&'a dyn Fn(&str) -> String>,
}

/// What reading one layer came to: its tree (empty when nothing was set) and
/// what was refused. A refused entry sets nothing; the rest are read.
#[derive(Clone, PartialEq, Debug)]
pub struct Read {
    pub value: Value,
    pub errors: Vec<IntakeError>,
}

/// The environment's layer: every variable of `env` under `rules.prefix`
/// that is not empty, sorted by name, each set at its path. `below` is the
/// merged layers under it, where names are matched to existing keys (see the
/// module's note on case); a mapping that is not one is no match.
pub fn env_layer(
    env: &EnvSnapshot,
    rules: &EnvRules<'_>,
    below: &Value,
    coerce: &dyn Coerce,
) -> Read {
    todo!()
}

/// The `--config-set` layer: each `path=value` entry set at its path. An
/// entry with no `=`, an empty path, a path that is not ply's grammar or has
/// a segment that is not a key, is an error naming it; the rest are read.
/// The entries are sorted by path; a repeated path keeps its last value.
pub fn overrides_layer(entries: &[String], coerce: &dyn Coerce) -> Read {
    todo!()
}

/// A file layer the caller read: `tree` is `None` when there was no file.
#[derive(Clone, Debug)]
pub struct FileLayer {
    /// The layer's name: [`HOME`], [`PROJECT`], or the caller's own (the
    /// file's path, for one named explicitly).
    pub name: String,
    pub tree: Option<Value>,
    /// A missing required file is [`IntakeError::RequiredLayerMissing`]; a
    /// missing optional one is no layer (config-rs's `File::required`).
    pub required: bool,
}

impl FileLayer {
    /// A file that may be absent: the home's and the project's.
    pub fn optional(name: impl Into<String>, tree: Option<Value>) -> FileLayer {
        todo!()
    }

    /// A file that must be there: one named explicitly.
    pub fn required(name: impl Into<String>, tree: Option<Value>) -> FileLayer {
        todo!()
    }
}

/// Runs on each file layer's tree, by the layer's name, before it is merged:
/// where a trust rule takes keys out (a project may not set them). What it
/// removed is the caller's to say, through what it captured.
pub type LayerFilter<'a> = dyn FnMut(&str, &mut Value) + 'a;

/// Everything [`intake`] reads.
pub struct Sources<'a> {
    /// The bottom layer, [`DEFAULT`].
    pub defaults: Option<Value>,
    /// The files, lowest first.
    pub files: Vec<FileLayer>,
    pub env: &'a EnvSnapshot,
    pub env_rules: EnvRules<'a>,
    /// The `--config-set` entries, as given.
    pub config_set: &'a [String],
    pub coerce: &'a dyn Coerce,
    pub filter: &'a mut LayerFilter<'a>,
}

/// The layers, added and ready for the caller's overlays.
#[must_use]
pub struct Intaken {
    /// A layer is added when it holds something: a file that is absent, an
    /// environment with no variable, no flag add none.
    pub builder: GraphBuilder,
    /// Every refusal, in layer order. Intake never stops at the first.
    pub errors: Vec<IntakeError>,
}

/// The graph's layers in precedence order: defaults, the files (each through
/// the filter), the environment (matched against the merged layers below it),
/// the flags.
pub fn intake(sources: Sources<'_>) -> Intaken {
    todo!()
}

/// The layers merged as the graph merges them, as one tree: what a name is
/// matched against.
fn merged(layers: &[(String, Value)]) -> Value {
    todo!()
}

/// Why an entry, a variable or a layer was refused.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum IntakeError {
    /// A `--config-set` entry with no `=`.
    NotAnOverride { entry: String },
    /// A `--config-set` entry with nothing before its `=`.
    EmptyOverridePath { entry: String },
    /// A `--config-set` path that is not ply's grammar.
    BadOverridePath { entry: String, cause: PlyError },
    /// A `--config-set` path with a segment that is no key (an index, a
    /// virtual `#name`, a `*`): a flag sets a key of a mapping.
    NotAKeyPath { entry: String, segment: String },
    /// A variable whose name has an empty key (`A____B`, a trailing `__`).
    EmptyKeySegment { name: String },
    /// A variable that names a key which two keys of the tree below match,
    /// differing only in case: `keys` are them, sorted, joined by `, `.
    AmbiguousKey { name: String, keys: String },
    /// A variable under the prefix whose value is not UTF-8.
    NotUtf8 { name: String },
    /// A file that must be there and is not.
    RequiredLayerMissing { layer: String },
    /// A file layer named as another layer is, or as one of intake's own
    /// ([`DEFAULT`], [`ENV`], [`CONFIG_SET`]): an origin would name two
    /// sources. The later layer is not added.
    DuplicateLayer { layer: String },
}

impl std::fmt::Display for IntakeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for IntakeError {}

impl Diagnostic for IntakeError {
    fn code(&self) -> &str {
        match self {
            Self::NotAnOverride { .. } => code!("not-an-override"),
            Self::EmptyOverridePath { .. } => code!("empty-override-path"),
            Self::BadOverridePath { .. } => code!("bad-override-path"),
            Self::NotAKeyPath { .. } => code!("not-a-key-path"),
            Self::EmptyKeySegment { .. } => code!("empty-key-segment"),
            Self::AmbiguousKey { .. } => code!("ambiguous-key"),
            Self::NotUtf8 { .. } => code!("not-utf8"),
            Self::RequiredLayerMissing { .. } => code!("required-layer-missing"),
            Self::DuplicateLayer { .. } => code!("duplicate-layer"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            Self::NotAnOverride { entry } | Self::EmptyOverridePath { entry } => {
                vec![("entry", entry.as_str().into())]
            }
            Self::BadOverridePath { entry, cause } => vec![
                ("entry", entry.as_str().into()),
                ("cause", Arg::nested(cause)),
            ],
            Self::NotAKeyPath { entry, segment } => vec![
                ("entry", entry.as_str().into()),
                ("segment", segment.as_str().into()),
            ],
            Self::EmptyKeySegment { name } | Self::NotUtf8 { name } => {
                vec![("name", name.as_str().into())]
            }
            Self::AmbiguousKey { name, keys } => vec![
                ("name", name.as_str().into()),
                ("keys", keys.as_str().into()),
            ],
            Self::RequiredLayerMissing { layer } | Self::DuplicateLayer { layer } => {
                vec![("layer", layer.as_str().into())]
            }
        }
    }
}

/// One value of every error, for the catalog test.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    vec![
        Box::new(IntakeError::NotAnOverride {
            entry: "roots".into(),
        }),
        Box::new(IntakeError::EmptyOverridePath { entry: "=x".into() }),
        Box::new(IntakeError::BadOverridePath {
            entry: "a..b=1".into(),
            cause: PlyError::BadPath {
                path: "a..b".into(),
                at: 2,
                cause: "doc-path-empty-key".into(),
            },
        }),
        Box::new(IntakeError::NotAKeyPath {
            entry: "a[0]=1".into(),
            segment: "[0]".into(),
        }),
        Box::new(IntakeError::EmptyKeySegment {
            name: "DEMO__A____B".into(),
        }),
        Box::new(IntakeError::AmbiguousKey {
            name: "DEMO__AGENTS__MYCODER".into(),
            keys: "MyCoder, mycoder".into(),
        }),
        Box::new(IntakeError::NotUtf8 {
            name: "DEMO__ROOTS".into(),
        }),
        Box::new(IntakeError::RequiredLayerMissing {
            layer: "explicit.yaml".into(),
        }),
        Box::new(IntakeError::DuplicateLayer {
            layer: "project".into(),
        }),
    ]
}

#[cfg(test)]
#[path = "intake.test.rs"]
mod tests;
