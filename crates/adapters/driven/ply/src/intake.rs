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

use std::path::{Component, Path as FsPath, PathBuf};

use coded_diagnostic::{code, Arg, Diagnostic};
use process_env::EnvSnapshot;
use tidemark_files::Value;

use crate::{Graph, GraphBuilder, Path, PlyError, Segment};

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
    fn coerce(&self, _path: &[String], raw: &str) -> Value {
        Value::Str(raw.to_string())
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
        Lists {
            separator: separator.to_string(),
            keys: keys
                .into_iter()
                .map(|key| key.as_ref().to_ascii_lowercase())
                .collect(),
        }
    }
}

impl Coerce for Lists {
    fn coerce(&self, path: &[String], raw: &str) -> Value {
        let dotted = path.join(".").to_ascii_lowercase();
        if self.keys.contains(&dotted) {
            Value::Seq(
                raw.split(self.separator.as_str())
                    .map(|item| Value::Str(item.trim().to_string()))
                    .collect(),
            )
        } else {
            Value::Str(raw.to_string())
        }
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
    let flavor = env.flavor();
    // (the name as given, the name past the prefix, the value)
    let mut found: Vec<(&str, &str, &str)> = Vec::new();
    let mut errors = Vec::new();
    for (name, value) in env.vars() {
        // A name that is not UTF-8 is no config (config-rs skips it too).
        let Some(name) = name.to_str() else { continue };
        if !flavor.env_has_prefix(name, rules.prefix) {
            continue;
        }
        let Some(past) = name.get(rules.prefix.len()..).filter(|p| !p.is_empty()) else {
            continue;
        };
        if value.is_empty() {
            continue;
        }
        if rules
            .only
            .is_some_and(|only| !only.iter().any(|o| o.eq_ignore_ascii_case(past)))
        {
            continue;
        }
        match value.to_str() {
            Some(value) => found.push((name, past, value)),
            None => errors.push(IntakeError::NotUtf8 {
                name: name.to_string(),
            }),
        }
    }
    found.sort_by(|a, b| a.0.cmp(b.0));
    let mut layer = Value::Map(Vec::new());
    for (name, past, raw) in found {
        let renamed = rules.rename.map_or_else(|| past.to_string(), |f| f(past));
        let words: Vec<String> = renamed.split(SEPARATOR).map(str::to_lowercase).collect();
        if words.iter().any(String::is_empty) {
            errors.push(IntakeError::EmptyKeySegment {
                name: name.to_string(),
            });
            continue;
        }
        match adopt(below, &words) {
            Ok(path) => {
                let value = coerce.coerce(&path, raw);
                set_at(&mut layer, &path, value);
            }
            Err(keys) => errors.push(IntakeError::AmbiguousKey {
                name: name.to_string(),
                keys,
            }),
        }
    }
    Read {
        value: layer,
        errors,
    }
}

/// `words` as the path they name below: each key that a key of the tree
/// matches ignoring case is that key as the tree spells it, the rest are
/// as given. `Err` names the keys of a level that two matched.
fn adopt(below: &Value, words: &[String]) -> Result<Vec<String>, String> {
    let mut path = Vec::new();
    let mut level = Some(below);
    for word in words {
        let hits: Vec<&(String, Value)> = match level {
            Some(Value::Map(entries)) => entries
                .iter()
                .filter(|(key, _)| key.to_lowercase() == *word)
                .collect(),
            _ => Vec::new(),
        };
        match hits.as_slice() {
            [] => {
                path.push(word.clone());
                level = None;
            }
            [(key, value)] => {
                path.push(key.clone());
                level = Some(value);
            }
            _ => {
                let mut keys: Vec<&str> = hits.iter().map(|(k, _)| k.as_str()).collect();
                keys.sort_unstable();
                return Err(keys.join(", "));
            }
        }
    }
    Ok(path)
}

/// `value` set at `path` of the mapping `root`, the mappings on the way
/// created (one that is not a mapping is replaced by one).
fn set_at(root: &mut Value, path: &[String], value: Value) {
    let Some((first, rest)) = path.split_first() else {
        return;
    };
    let Value::Map(entries) = root else {
        return;
    };
    let at = match entries.iter().position(|(k, _)| k == first) {
        Some(at) => at,
        None => {
            entries.push((first.clone(), Value::Null));
            entries.len() - 1
        }
    };
    let child = &mut entries[at].1;
    if rest.is_empty() {
        *child = value;
        return;
    }
    if !matches!(child, Value::Map(_)) {
        *child = Value::Map(Vec::new());
    }
    set_at(child, rest, value);
}

/// The `--config-set` layer: each `path=value` entry set at its path. An
/// entry with no `=`, an empty path, a path that is not ply's grammar or has
/// a segment that is not a key, is an error naming it; the rest are read.
/// The entries are sorted by path; a repeated path keeps its last value.
pub fn overrides_layer(entries: &[String], coerce: &dyn Coerce) -> Read {
    let mut errors = Vec::new();
    // (path as typed, its keys, the value text), a repeat replacing.
    let mut set: Vec<(&str, Vec<String>, &str)> = Vec::new();
    for entry in entries {
        let Some((typed, raw)) = entry.split_once('=') else {
            errors.push(IntakeError::NotAnOverride {
                entry: entry.clone(),
            });
            continue;
        };
        if typed.is_empty() {
            errors.push(IntakeError::EmptyOverridePath {
                entry: entry.clone(),
            });
            continue;
        }
        let path = match Path::parse(typed) {
            Ok(path) => path,
            Err(cause) => {
                errors.push(IntakeError::BadOverridePath {
                    entry: entry.clone(),
                    cause,
                });
                continue;
            }
        };
        let keys: Option<Vec<String>> = path
            .segments()
            .iter()
            .map(|segment| match segment {
                Segment::Key(key) => Some(key.clone()),
                _ => None,
            })
            .collect();
        let Some(keys) = keys else {
            let segment = path
                .segments()
                .iter()
                .find(|s| !matches!(s, Segment::Key(_)))
                .map(ToString::to_string)
                .unwrap_or_default();
            errors.push(IntakeError::NotAKeyPath {
                entry: entry.clone(),
                segment,
            });
            continue;
        };
        match set.iter_mut().find(|(t, _, _)| *t == typed) {
            Some(existing) => existing.2 = raw,
            None => set.push((typed, keys, raw)),
        }
    }
    set.sort_by(|a, b| a.0.cmp(b.0));
    let mut layer = Value::Map(Vec::new());
    for (_, keys, raw) in set {
        let value = coerce.coerce(&keys, raw);
        set_at(&mut layer, &keys, value);
    }
    Read {
        value: layer,
        errors,
    }
}

/// A file layer the caller read: `tree` is `None` when there was no file.
///
/// A file layer has two names. Its ROLE ([`HOME`], [`PROJECT`], or the
/// caller's own) is its identity: what a [`LayerFilter`] is called with, what
/// [`IntakeError::DuplicateLayer`] compares and what [`Intaken::layers`]
/// looks it up by. Its PATH is what a person is shown, in the graph's
/// origins ([`Graph::layer_name`](crate::Graph::layer_name), so in decode
/// errors) and in the errors that name the layer, so a config problem names
/// the exact file. A layer that is no file (`default`, `env`,
/// `--config-set`) is shown by its plain name.
#[derive(Clone, Debug)]
pub struct FileLayer {
    /// The layer's role.
    pub role: String,
    /// Where the file is or would be: intake reads nothing, so it only
    /// names the file. A relative path is resolved first, lexically (no
    /// filesystem access, no symlinks: `std::path::absolute`) against the
    /// current directory the [`EnvSnapshot`] holds; the resolved path is what
    /// the layer stores, what is trimmed and what is shown.
    pub path: PathBuf,
    pub tree: Option<Value>,
    /// A missing required file is [`IntakeError::RequiredLayerMissing`]; a
    /// missing optional one is no layer (config-rs's `File::required`).
    pub required: bool,
}

impl FileLayer {
    /// A file that may be absent: the home's and the project's.
    pub fn optional(
        role: impl Into<String>,
        path: impl Into<PathBuf>,
        tree: Option<Value>,
    ) -> FileLayer {
        FileLayer {
            role: role.into(),
            path: path.into(),
            tree,
            required: false,
        }
    }

    /// A file that must be there: one named explicitly.
    pub fn required(
        role: impl Into<String>,
        path: impl Into<PathBuf>,
        tree: Option<Value>,
    ) -> FileLayer {
        FileLayer {
            role: role.into(),
            path: path.into(),
            tree,
            required: true,
        }
    }
}

/// Runs on each file layer's tree, by the layer's role, before it is merged:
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
    /// The layers added, lowest first, each by role and as shown: the way
    /// from the name a graph prints for an origin back to the role a caller
    /// looks a layer up by.
    pub layers: Vec<IntakeLayer>,
}

/// One layer added: its role, and what the graph calls it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IntakeLayer {
    /// [`DEFAULT`], [`ENV`], [`CONFIG_SET`], or a file's role.
    pub role: String,
    /// What [`Graph::layer_name`](crate::Graph::layer_name) says of it: the
    /// plain role, or for a file the rendered path.
    pub shown: String,
    /// The file's full absolute path, resolved: what to open. `None` for a
    /// layer that is no file.
    pub path: Option<PathBuf>,
}

/// The graph's layers in precedence order: defaults, the files (each through
/// the filter), the environment (matched against the merged layers below it),
/// the flags.
///
/// ```
/// use ply::intake::{intake, EnvRules, FileLayer, Sources, Text, HOME};
/// use ply::path;
/// use process_env::EnvSnapshot;
/// use tidemark_files::Value;
///
/// let home = Value::Map(vec![("name".into(), Value::Str("home".into()))]);
/// let env = EnvSnapshot::of([("DEMO_CONFIG__NAME", "from env")]);
/// let sets = ["name=from flag".to_string()];
/// let taken = intake(Sources {
///     defaults: None,
///     files: vec![
///         FileLayer::optional(HOME, os::fixture("/home/u/.demo/config.yaml"), Some(home)),
///         FileLayer::optional("project", os::fixture("/work/.demo/config.yaml"), None),
///     ],
///     env: &env,
///     env_rules: EnvRules { prefix: "DEMO_CONFIG__", only: None, rename: None },
///     config_set: &sets,
///     coerce: &Text,
///     filter: &mut |_layer, _tree| {},
/// });
/// assert!(taken.errors.is_empty());
/// let graph = taken.builder.build().unwrap();
/// let leaf = graph.get(&path!("name")).unwrap().leaves().remove(0);
/// // the flag wins, and the origin names it
/// assert_eq!(graph.layer_name(leaf.origin), "--config-set");
/// ```
pub fn intake(sources: Sources<'_>) -> Intaken {
    let Sources {
        defaults,
        files,
        env,
        env_rules,
        config_set,
        coerce,
        filter,
    } = sources;
    let mut errors = Vec::new();
    let mut stack = Stack::default();
    if let Some(defaults) = defaults {
        stack.add(DEFAULT, DEFAULT.to_string(), None, defaults);
    }
    stack.add_files(files, env, filter, &mut errors);
    let below = merged(&stack.layers);
    let from_env = env_layer(env, &env_rules, &below, coerce);
    let from_flags = overrides_layer(config_set, coerce);
    errors.extend(from_env.errors);
    errors.extend(from_flags.errors);
    for (name, read) in [(ENV, from_env.value), (CONFIG_SET, from_flags.value)] {
        if matches!(&read, Value::Map(entries) if !entries.is_empty()) {
            stack.add(name, name.to_string(), None, read);
        }
    }
    let builder = stack
        .layers
        .into_iter()
        .fold(Graph::builder(), |builder, (name, tree)| {
            builder.layer(name, tree)
        });
    Intaken {
        builder,
        errors,
        layers: stack.table,
    }
}

/// The layers as they are added: by the name the graph is to show, and the
/// table that says each one's role.
#[derive(Default)]
struct Stack {
    layers: Vec<(String, Value)>,
    table: Vec<IntakeLayer>,
}

impl Stack {
    fn add(&mut self, role: &str, shown: String, path: Option<PathBuf>, tree: Value) {
        self.table.push(IntakeLayer {
            role: role.to_string(),
            shown: shown.clone(),
            path,
        });
        self.layers.push((shown, tree));
    }

    /// The file layers, each through the filter, or refused.
    fn add_files(
        &mut self,
        files: Vec<FileLayer>,
        env: &EnvSnapshot,
        filter: &mut LayerFilter<'_>,
        errors: &mut Vec<IntakeError>,
    ) {
        // Paths are made absolute before anything else: what a layer stores,
        // what is trimmed and what is shown is the resolved path.
        let cwd = env.cwd();
        let resolved: Vec<Result<PathBuf, String>> =
            files.iter().map(|f| resolve(&f.path, &cwd)).collect();
        // Every file of the intake is shown against all the others, the ones
        // that are absent included, so an error and an origin name a file
        // alike.
        let found: Vec<&FsPath> = resolved.iter().filter_map(|r| r.as_deref().ok()).collect();
        let mut rendered = render_files(&found).into_iter();
        let mut roles: Vec<String> = Vec::new();
        for (file, resolved) in files.into_iter().zip(resolved) {
            let absolute = match resolved {
                Ok(absolute) => absolute,
                Err(reason) => {
                    errors.push(IntakeError::LayerPathUnresolved {
                        layer: file.role,
                        path: file.path.display().to_string(),
                        reason,
                    });
                    continue;
                }
            };
            let path = rendered.next().unwrap_or_default();
            let Some(mut tree) = file.tree else {
                if file.required {
                    errors.push(IntakeError::RequiredLayerMissing {
                        layer: file.role,
                        path,
                    });
                }
                continue;
            };
            let taken = [DEFAULT, ENV, CONFIG_SET].contains(&file.role.as_str())
                || roles.contains(&file.role);
            if taken {
                errors.push(IntakeError::DuplicateLayer {
                    layer: file.role,
                    path,
                });
                continue;
            }
            filter(&file.role, &mut tree);
            self.add(&file.role, path, Some(absolute), tree);
            roles.push(file.role);
        }
    }
}

/// `path` made absolute against the current directory `cwd`, lexically: no
/// file is touched and no link followed, so a file that is not there still
/// resolves. `Err` is the system's reason.
fn resolve(path: &FsPath, cwd: &std::io::Result<PathBuf>) -> Result<PathBuf, String> {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.as_ref().map_err(ToString::to_string)?.join(path)
    };
    std::path::absolute(joined).map_err(|e| e.to_string())
}

/// How the file layers are shown to a person: THE one place, so the format
/// changes here and nowhere else. Every origin and every error that names a
/// file layer goes through it, once per intake, over all its absolute file
/// paths together. The result is in the order of `paths`.
///
/// Each file is shown from where the files diverge: the longest run of
/// DIRECTORIES they share, by whole path components and never by characters,
/// is left off (`/h/foo/bar/baz` and `/h/foo/biz/baz` are `bar/baz` and
/// `biz/baz`; two files of one directory are their file names). With one
/// file, or with nothing in common but the root (or a drive), a file is
/// shown by its full absolute path.
fn render_files(paths: &[&FsPath]) -> Vec<String> {
    let full = || paths.iter().map(|p| p.display().to_string()).collect();
    if paths.len() < 2 {
        return full();
    }
    let dirs: Vec<Vec<Component<'_>>> = paths
        .iter()
        .map(|p| p.parent().unwrap_or(p).components().collect())
        .collect();
    let first = &dirs[0];
    let shared = (0..first.len())
        .take_while(|&i| dirs.iter().all(|dir| dir.get(i) == Some(&first[i])))
        .count();
    if !first[..shared]
        .iter()
        .any(|part| matches!(part, Component::Normal(_)))
    {
        return full();
    }
    paths
        .iter()
        .map(|p| {
            p.components()
                .skip(shared)
                .collect::<PathBuf>()
                .display()
                .to_string()
        })
        .collect()
}

/// The layers merged as the graph merges them, as one tree: what a name is
/// matched against.
fn merged(layers: &[(String, Value)]) -> Value {
    let none = || Value::Map(Vec::new());
    let graph = layers
        .iter()
        .fold(Graph::builder(), |builder, (name, tree)| {
            builder.layer(name.clone(), tree.clone())
        })
        .build();
    // A graph of layers alone, with no overlay, cannot be refused, and its
    // root decodes as a `Value`: either failing leaves nothing below.
    let Ok(graph) = graph else { return none() };
    graph
        .get(&Path::root())
        .and_then(|root| root.decode::<Value>().ok())
        .unwrap_or_else(none)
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
    RequiredLayerMissing { layer: String, path: String },
    /// A file layer named as another layer is, or as one of intake's own
    /// ([`DEFAULT`], [`ENV`], [`CONFIG_SET`]): an origin would name two
    /// sources. The later layer is not added.
    DuplicateLayer { layer: String, path: String },
    /// A file layer whose relative path could not be made absolute: the
    /// current directory is unreadable, or the path cannot be resolved.
    /// `path` is as given, `reason` the system's. The layer is not added.
    LayerPathUnresolved {
        layer: String,
        path: String,
        reason: String,
    },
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
            Self::LayerPathUnresolved { .. } => code!("layer-path-unresolved"),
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
            Self::RequiredLayerMissing { layer, path } | Self::DuplicateLayer { layer, path } => {
                vec![
                    ("layer", layer.as_str().into()),
                    ("path", path.as_str().into()),
                ]
            }
            Self::LayerPathUnresolved {
                layer,
                path,
                reason,
            } => vec![
                ("layer", layer.as_str().into()),
                ("path", path.as_str().into()),
                ("reason", reason.as_str().into()),
            ],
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
            layer: "explicit".into(),
            path: "/work/explicit.yaml".into(),
        }),
        Box::new(IntakeError::DuplicateLayer {
            layer: "project".into(),
            path: "/work/project.yaml".into(),
        }),
        Box::new(IntakeError::LayerPathUnresolved {
            layer: "project".into(),
            path: ".demo/config.yaml".into(),
            reason: "no current directory".into(),
        }),
    ]
}

#[cfg(test)]
#[path = "intake.test.rs"]
mod tests;
