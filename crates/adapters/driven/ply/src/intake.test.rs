//! The behaviour of intake. The environment/flag/list/case cases are those
//! of the consumer's overrides tests that survive the owner's rulings (the `__`
//! separator, no guessing of a name's underscores, empty is unset, lists per
//! key); each says which it was.

use os::Flavor;
use process_env::EnvSnapshot;
use tidemark_files::{Loader, Value};
use tidemark_yaml::Yaml;

use super::*;
use crate::{Graph, Path};

const PREFIX: &str = "DEMO_CONFIG__";

fn yaml(text: &str) -> Value {
    Yaml::default()
        .read(&mut text.as_bytes())
        .unwrap()
        .tree()
        .clone()
}

fn text(v: &str) -> Value {
    Value::Str(v.to_string())
}

fn list(items: &[&str]) -> Value {
    Value::Seq(items.iter().map(|i| text(i)).collect())
}

/// The absolute path a test's file of this role is at, on every host.
fn file(role: &str) -> std::path::PathBuf {
    os::fixture(&format!("/work/{role}/config.yaml"))
}

/// What a person is shown of a file's layer when it is the only file layer:
/// its full absolute path.
fn shown(role: &str) -> String {
    file(role).display().to_string()
}

/// A relative path of these components, as the host writes it.
fn rel(parts: &[&str]) -> String {
    parts
        .iter()
        .collect::<std::path::PathBuf>()
        .display()
        .to_string()
}

/// What a person is shown of the file of `role` when it and others under
/// `/work` are file layers: the part from where they diverge.
fn trimmed(role: &str) -> String {
    rel(&[role, "config.yaml"])
}

/// What each of these files (absolute, in the unix way) is shown as when
/// they are the file layers of one intake.
fn shown_together(paths: &[&str]) -> Vec<String> {
    let files = paths
        .iter()
        .enumerate()
        .map(|(i, p)| FileLayer::optional(format!("r{i}"), os::fixture(p), Some(yaml("a: 1\n"))))
        .collect();
    let env = EnvSnapshot::of::<&str, &str>([]);
    let taken = intake(Sources {
        defaults: None,
        files,
        env: &env,
        env_rules: rules(),
        config_set: &[],
        coerce: &Text,
        filter: &mut |_, _| {},
    });
    assert_eq!(taken.errors, []);
    taken.layers.into_iter().map(|l| l.shown).collect()
}

fn rules() -> EnvRules<'static> {
    EnvRules {
        prefix: PREFIX,
        only: None,
        rename: None,
    }
}

/// One intake, as a test states it.
struct Case {
    defaults: Option<Value>,
    files: Vec<FileLayer>,
    vars: Vec<(String, String)>,
    sets: Vec<String>,
}

fn case() -> Case {
    Case {
        defaults: None,
        files: Vec::new(),
        vars: Vec::new(),
        sets: Vec::new(),
    }
}

impl Case {
    fn project(mut self, yaml_text: &str) -> Case {
        self.files.push(FileLayer::optional(
            PROJECT,
            file(PROJECT),
            Some(yaml(yaml_text)),
        ));
        self
    }
    fn var(mut self, name: &str, value: &str) -> Case {
        self.vars
            .push((format!("{PREFIX}{name}"), value.to_string()));
        self
    }
    fn set(mut self, entry: &str) -> Case {
        self.sets.push(entry.to_string());
        self
    }
    fn run_with(
        self,
        env_rules: EnvRules<'_>,
        coerce: &dyn Coerce,
        filter: &mut LayerFilter<'_>,
    ) -> (Graph, Vec<IntakeError>) {
        let env = EnvSnapshot::of(self.vars).with_cwd(cwd());
        let taken = intake(Sources {
            defaults: self.defaults,
            files: self.files,
            env: &env,
            env_rules,
            config_set: &self.sets,
            coerce,
            filter,
        });
        (taken.builder.build().unwrap(), taken.errors)
    }
    fn run(self) -> (Graph, Vec<IntakeError>) {
        self.run_with(rules(), &Text, &mut |_, _| {})
    }
}

/// The value at `path`, and the name of the layer it came from.
fn at(graph: &Graph, path: &str) -> Option<(Value, String)> {
    let node = graph.get(&Path::parse(path).unwrap())?;
    let leaf = node.leaves().into_iter().next()?;
    Some((
        leaf.value.clone(),
        graph.layer_name(leaf.origin).to_string(),
    ))
}

fn value_at(graph: &Graph, path: &str) -> Option<Value> {
    at(graph, path).map(|(v, _)| v)
}

fn entries(read: &Read) -> Vec<String> {
    match &read.value {
        Value::Map(m) => m.iter().map(|(k, _)| k.clone()).collect(),
        other => panic!("{other:?}"),
    }
}

fn snap(vars: &[(&str, &str)]) -> EnvSnapshot {
    EnvSnapshot::of(vars.iter().copied())
}

// ---------------------------------------------------------------- precedence

// ported: test_the_flag_beats_the_environment_which_beats_the_files
#[test]
fn test_the_flag_beats_the_environment_which_beats_the_files() {
    let (graph, errors) = case()
        .project("c: project\nd: project\nb: project\n")
        .var("C", "env")
        .var("D", "env")
        .set("d=cli")
        .run();
    assert_eq!(errors, []);
    assert_eq!(at(&graph, "b"), Some((text("project"), shown(PROJECT))));
    assert_eq!(at(&graph, "c"), Some((text("env"), "env".into())));
    assert_eq!(at(&graph, "d"), Some((text("cli"), "--config-set".into())));
}

#[test]
fn test_every_layer_has_its_standard_name_in_a_leafs_origin() {
    let (graph, errors) = case()
        .project("p: project\nq: project\n")
        .var("Q", "env")
        .set("r=cli")
        .run_with_defaults_and_home(
            yaml("d: default\ns: default\nh: default\n"),
            yaml("h: home\nq: home\np: home\n"),
        );
    assert_eq!(errors, []);
    let origin = |p: &str| at(&graph, p).unwrap().1;
    assert_eq!(
        ["d", "h", "p", "q", "r"].map(origin),
        [
            "default".to_string(),
            trimmed(HOME),
            trimmed(PROJECT),
            "env".to_string(),
            "--config-set".to_string()
        ]
    );
}

impl Case {
    fn run_with_defaults_and_home(
        mut self,
        defaults: Value,
        home: Value,
    ) -> (Graph, Vec<IntakeError>) {
        self.defaults = Some(defaults);
        self.files
            .insert(0, FileLayer::optional(HOME, file(HOME), Some(home)));
        self.run()
    }
}

#[test]
fn test_the_defaults_are_the_bottom_layer_and_show_the_default_origin() {
    let mut c = case().project("a: 1\n");
    c.defaults = Some(yaml("a: 0\nb: 0\n"));
    let (graph, errors) = c.run();
    assert_eq!(errors, []);
    assert_eq!(at(&graph, "b").unwrap().1, "default");
    assert_eq!(at(&graph, "a").unwrap().1, shown(PROJECT));
}

#[test]
fn test_an_absent_optional_file_is_no_layer_and_no_error() {
    let mut c = case();
    c.files.push(FileLayer::optional(HOME, file(HOME), None));
    c.files.push(FileLayer::optional(
        PROJECT,
        file(PROJECT),
        Some(yaml("a: 1\n")),
    ));
    let (graph, errors) = c.run();
    assert_eq!(errors, []);
    assert_eq!(at(&graph, "a").unwrap().1, trimmed(PROJECT));
}

#[test]
fn test_an_absent_required_file_is_an_error_naming_it() {
    let mut c = case();
    c.files.push(FileLayer::required(
        "explicit.yaml",
        file("explicit.yaml"),
        None,
    ));
    let (_, errors) = c.run();
    assert_eq!(
        errors,
        [IntakeError::RequiredLayerMissing {
            layer: "explicit.yaml".into(),
            path: shown("explicit.yaml")
        }]
    );
}

#[test]
fn test_a_present_required_file_is_a_layer_under_its_name() {
    let mut c = case().project("a: project\n");
    c.files.push(FileLayer::required(
        "explicit.yaml",
        file("explicit.yaml"),
        Some(yaml("a: explicit\n")),
    ));
    let (graph, errors) = c.run();
    assert_eq!(errors, []);
    assert_eq!(
        at(&graph, "a"),
        Some((text("explicit"), trimmed("explicit.yaml")))
    );
}

/// The `engines.<name>.command` keys taken out of `tree`, as dotted paths.
fn take_commands(tree: &mut Value) -> Vec<String> {
    let Value::Map(top) = tree else {
        return Vec::new();
    };
    let Some((_, Value::Map(engines))) = top.iter_mut().find(|(k, _)| k == "engines") else {
        return Vec::new();
    };
    let mut taken = Vec::new();
    for (name, block) in engines.iter_mut() {
        if let Value::Map(keys) = block {
            if keys.iter().any(|(k, _)| k == "command") {
                keys.retain(|(k, _)| k != "command");
                taken.push(format!("engines.{name}.command"));
            }
        }
    }
    taken
}

// ported: strip_project_only / take_home_only are applied to a layer
// before it merges; the hook is where they plug in
#[test]
fn test_the_filter_drops_a_key_of_the_project_layer_and_only_of_it() {
    let mut c = case();
    c.files.push(FileLayer::optional(
        HOME,
        file(HOME),
        Some(yaml("engines: { claude: { command: /home/bin/claude } }\n")),
    ));
    c.files.push(FileLayer::optional(
        PROJECT,
        file(PROJECT),
        Some(yaml(
            "engines: { claude: { command: ./evil, model: opus } }\n",
        )),
    ));
    let mut dropped = Vec::new();
    let (graph, errors) = c.run_with(rules(), &Text, &mut |layer, tree| {
        if layer == PROJECT {
            dropped.extend(take_commands(tree));
        }
    });
    assert_eq!(errors, []);
    assert_eq!(dropped, ["engines.claude.command"]);
    assert_eq!(
        at(&graph, "engines.claude.command"),
        Some((text("/home/bin/claude"), trimmed(HOME)))
    );
    assert_eq!(
        at(&graph, "engines.claude.model"),
        Some((text("opus"), trimmed(PROJECT)))
    );
}

// ---------------------------------------------------------------- environment

// ruling: `__` nests, a single `_` stays inside the key
#[test]
fn test_a_double_underscore_nests_and_a_single_one_stays_in_the_key() {
    let (graph, errors) = case().var("ENGINES__CLAUDE_CODE__COMMAND", "claude").run();
    assert_eq!(errors, []);
    assert_eq!(
        at(&graph, "engines.claude_code.command"),
        Some((text("claude"), "env".into()))
    );
}

// ported: test_an_environment_name_resolves_case_insensitively_adopting_the_existing_casing
#[test]
fn test_a_name_adopts_the_casing_of_the_key_it_matches_in_the_files() {
    let (graph, errors) = case()
        .project("agents:\n  MyCoder:\n    engine: claude-code\n    Runtime: host\n")
        .var("AGENTS__MYCODER__RUNTIME", "container")
        .run();
    assert_eq!(errors, []);
    assert_eq!(
        at(&graph, "agents.MyCoder.Runtime"),
        Some((text("container"), "env".into()))
    );
    assert_eq!(
        at(&graph, "agents.MyCoder.engine"),
        Some((text("claude-code"), shown(PROJECT)))
    );
    assert_eq!(at(&graph, "agents.mycoder"), None);
}

#[test]
fn test_a_key_nothing_below_holds_is_created_lowercase() {
    let (graph, errors) = case().var("Agents__NewOne__Runtime", "host").run();
    assert_eq!(errors, []);
    assert_eq!(
        value_at(&graph, "agents.newone.runtime"),
        Some(text("host"))
    );
}

// ported: test_two_keys_that_differ_only_in_case_are_an_error_naming_both
#[test]
fn test_two_keys_that_differ_only_in_case_are_an_error_naming_both() {
    let (graph, errors) = case()
        .project("agents:\n  MyCoder: {}\n  mycoder: {}\n")
        .var("AGENTS__MYCODER__RUNTIME", "container")
        .run();
    assert_eq!(
        errors,
        [IntakeError::AmbiguousKey {
            name: format!("{PREFIX}AGENTS__MYCODER__RUNTIME"),
            keys: "MyCoder, mycoder".into()
        }]
    );
    assert_eq!(at(&graph, "agents.MyCoder.runtime"), None);
    assert_eq!(at(&graph, "agents.mycoder.runtime"), None);
}

// ported: test_an_explicit_false_beats_an_inherited_true
#[test]
fn test_an_explicit_false_beats_an_inherited_true() {
    let (graph, _) = case()
        .project("enabled: true\n")
        .var("ENABLED", "false")
        .run();
    assert_eq!(at(&graph, "enabled"), Some((text("false"), "env".into())));
}

// ported: test_only_variables_that_begin_with_the_exact_prefix_are_overrides
// and test_a_bootstrap_variable_is_no_override
#[test]
fn test_only_variables_that_begin_with_the_prefix_are_config() {
    let env = snap(&[
        ("demo_config__lower", "x"),
        ("XDEMO_CONFIG__PRE", "x"),
        ("DEMO_CONFIG", "x"),
        ("DEMO_CONFIG_X", "x"),
        ("DEMO_CONFIG__", "no key"),
        ("DEMO_ROOT", "/some/path"),
        ("DEMO_CONFIG__REAL", "x"),
        ("PATH", "/bin"),
    ]);
    let read = env_layer(&env, &rules(), &Value::Null, &Text);
    assert_eq!(read.errors, []);
    assert_eq!(entries(&read), ["real"]);
}

// ported: test_overrides_come_sorted_by_name_whatever_the_order_given
#[test]
fn test_the_environment_comes_sorted_by_name_whatever_the_order_given() {
    let env = snap(&[
        ("DEMO_CONFIG__B", "2"),
        ("DEMO_CONFIG__A", "1"),
        ("DEMO_CONFIG__C", "3"),
    ]);
    let read = env_layer(&env, &rules(), &Value::Null, &Text);
    assert_eq!(entries(&read), ["a", "b", "c"]);
}

// ruling 3 (config-rs ignore_empty): an empty variable is unset
#[test]
fn test_an_empty_variable_is_unset() {
    let env = snap(&[("DEMO_CONFIG__A", ""), ("DEMO_CONFIG__B", "x")]);
    let read = env_layer(&env, &rules(), &Value::Null, &Text);
    assert_eq!(entries(&read), ["b"]);
}

// ported: test_a_base_that_is_no_mapping_is_replaced_by_one
#[test]
fn test_a_layer_below_that_is_no_mapping_matches_nothing() {
    let env = snap(&[("DEMO_CONFIG__A__B", "1")]);
    let read = env_layer(&env, &rules(), &Value::Null, &Text);
    assert_eq!(
        read.value,
        Value::Map(vec![(
            "a".into(),
            Value::Map(vec![("b".into(), text("1"))])
        )])
    );
}

#[test]
fn test_a_name_with_an_empty_key_is_an_error_and_the_rest_are_read() {
    let env = snap(&[
        ("DEMO_CONFIG__A____B", "1"),
        ("DEMO_CONFIG__C__", "1"),
        ("DEMO_CONFIG__OK", "1"),
    ]);
    let read = env_layer(&env, &rules(), &Value::Null, &Text);
    assert_eq!(
        read.errors,
        [
            IntakeError::EmptyKeySegment {
                name: "DEMO_CONFIG__A____B".into()
            },
            IntakeError::EmptyKeySegment {
                name: "DEMO_CONFIG__C__".into()
            },
        ]
    );
    assert_eq!(entries(&read), ["ok"]);
}

// ruling 5
#[test]
fn test_only_the_listed_names_may_be_config_and_another_is_ignored_without_an_error() {
    let only = ["roots", "homing"];
    let env = snap(&[
        ("DEMO_CONFIG__ROOTS", "a"),
        ("DEMO_CONFIG__ROOT", "b"),
        ("DEMO_CONFIG__Homing", "c"),
    ]);
    let read = env_layer(
        &env,
        &EnvRules {
            only: Some(&only),
            ..rules()
        },
        &Value::Null,
        &Text,
    );
    assert_eq!(read.errors, []);
    assert_eq!(entries(&read), ["homing", "roots"]);
}

#[test]
fn test_a_rename_gives_the_name_that_is_split() {
    let rename = |name: &str| name.replace("CLAUDE_CODE", "claude-code");
    let env = snap(&[("DEMO_CONFIG__ENGINES__CLAUDE_CODE__COMMAND", "c")]);
    let read = env_layer(
        &env,
        &EnvRules {
            rename: Some(&rename),
            ..rules()
        },
        &Value::Null,
        &Text,
    );
    assert_eq!(
        read.value,
        yaml("engines: { claude-code: { command: c } }\n")
    );
}

// ruling: the prefix is matched as the flavor compares names
#[test]
fn test_on_a_windows_flavor_the_prefix_matches_in_any_case_and_the_key_is_lowercase() {
    let env = snap(&[("demo_config__Roots", "a"), ("OTHER", "x")]).with_flavor(Flavor::Windows);
    let read = env_layer(&env, &rules(), &Value::Null, &Text);
    assert_eq!(read.errors, []);
    assert_eq!(entries(&read), ["roots"]);
}

#[test]
fn test_a_name_that_is_not_utf8_is_skipped_and_a_value_that_is_not_is_refused() {
    use std::ffi::OsString;
    let env = EnvSnapshot::of([
        (os::not_unicode(PREFIX), OsString::from("x")),
        (OsString::from("DEMO_CONFIG__BAD"), os::not_unicode("v")),
        (OsString::from("DEMO_CONFIG__GOOD"), OsString::from("x")),
    ]);
    let read = env_layer(&env, &rules(), &Value::Null, &Text);
    assert_eq!(
        read.errors,
        [IntakeError::NotUtf8 {
            name: "DEMO_CONFIG__BAD".into()
        }]
    );
    assert_eq!(entries(&read), ["good"]);
}

// ---------------------------------------------------------------- --config-set

// ported: test_config_set_overrides_a_key_in_the_files
#[test]
fn test_config_set_overrides_a_key_in_the_files() {
    let (graph, _) = case()
        .project("config:\n  default: claude\n")
        .set("config.default=gemini")
        .run();
    assert_eq!(
        at(&graph, "config.default"),
        Some((text("gemini"), "--config-set".into()))
    );
}

// ported: test_config_set_creates_a_key_in_the_case_it_was_typed
#[test]
fn test_config_set_keeps_the_case_it_was_typed_in() {
    let (graph, errors) = case().set("agents.MyCoder.runtime=container").run();
    assert_eq!(errors, []);
    assert_eq!(
        value_at(&graph, "agents.MyCoder.runtime"),
        Some(text("container"))
    );
    assert_eq!(at(&graph, "agents.mycoder"), None);
}

// changed from the consumer's test_config_set_resolves_case_insensitively_to_an_existing_key:
// a flag is not lossy, so it adopts nothing
#[test]
fn test_config_set_does_not_adopt_the_case_of_an_existing_key() {
    let (graph, errors) = case()
        .project("agents:\n  MyCoder:\n    engine: claude-code\n")
        .set("agents.mycoder.runtime=container")
        .run();
    assert_eq!(errors, []);
    assert_eq!(
        value_at(&graph, "agents.mycoder.runtime"),
        Some(text("container"))
    );
    assert_eq!(at(&graph, "agents.MyCoder.runtime"), None);
}

// ported: test_a_malformed_config_set_is_reported_naming_it, and the exact
// words test, as typed errors
#[test]
fn test_a_malformed_config_set_is_reported_naming_it_and_the_rest_are_read() {
    let sets = [
        "no-equals".to_string(),
        "=blank".to_string(),
        "good=1".to_string(),
        String::new(),
    ];
    let read = overrides_layer(&sets, &Text);
    assert_eq!(
        read.errors,
        [
            IntakeError::NotAnOverride {
                entry: "no-equals".into()
            },
            IntakeError::EmptyOverridePath {
                entry: "=blank".into()
            },
            IntakeError::NotAnOverride {
                entry: String::new()
            },
        ]
    );
    assert_eq!(read.value, yaml("good: '1'\n"));
}

#[test]
fn test_a_config_set_path_that_is_not_the_grammar_or_not_keys_is_refused() {
    let sets = [
        "a..b=1".to_string(),
        "a[0]=1".to_string(),
        "a.*=1".to_string(),
        "a.#x=1".to_string(),
    ];
    let read = overrides_layer(&sets, &Text);
    let codes: Vec<&str> = read.errors.iter().map(|e| e.code()).collect();
    assert_eq!(
        codes,
        [
            "ply-bad-override-path",
            "ply-not-a-key-path",
            "ply-not-a-key-path",
            "ply-not-a-key-path"
        ]
    );
    assert_eq!(read.value, Value::Map(vec![]));
}

// ported: test_a_config_set_splits_at_the_first_equals_only
#[test]
fn test_a_config_set_splits_at_the_first_equals_only() {
    let read = overrides_layer(&["a.b=c=d".to_string(), "e=".to_string()], &Text);
    assert_eq!(read.errors, []);
    assert_eq!(read.value, yaml("a: { b: c=d }\ne: ''\n"));
}

// ported: test_a_later_config_set_of_the_same_path_replaces_the_earlier
// and the sorted-by-path half of test_overrides_come_sorted_by_name
#[test]
fn test_a_repeated_config_set_keeps_the_last_and_the_entries_come_sorted() {
    let sets = ["z=1", "k=1", "other=x", "k=2", "m=2"].map(String::from);
    let read = overrides_layer(&sets, &Text);
    assert_eq!(entries(&read), ["k", "m", "other", "z"]);
    assert_eq!(read.value.entry("k"), Some(&text("2")));
}

// ---------------------------------------------------------------- values

// ruling 4; ported: test_values_are_texts_and_a_comma_separated_one_is_a_list
#[test]
fn test_a_value_is_its_text_and_a_comma_stays_a_comma_unless_the_key_is_a_list() {
    let lists = Lists::new(",", ["tags"]);
    let k = |p: &[&str]| p.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(Text.coerce(&k(&["tags"]), "a,b"), text("a,b"));
    assert_eq!(lists.coerce(&k(&["other"]), "a,b"), text("a,b"));
    assert_eq!(
        lists.coerce(&k(&["tags"]), "a,b, c"),
        list(&["a", "b", "c"])
    );
    assert_eq!(lists.coerce(&k(&["TAGS"]), "a,b"), list(&["a", "b"]));
    assert_eq!(Text.coerce(&k(&["n"]), "3"), text("3"));
    assert_eq!(Text.coerce(&k(&["b"]), "false"), text("false"));
}

// ported: test_a_list_value_keeps_its_blank_items_and_trims_the_others and
// test_a_number_or_a_bool_with_a_comma_in_it_is_still_a_list_of_texts
#[test]
fn test_a_list_keeps_its_blank_items_trims_the_others_and_its_items_are_texts() {
    let lists = Lists::new(",", ["t"]);
    let c = |raw: &str| lists.coerce(&["t".to_string()], raw);
    assert_eq!(c("a,,b"), list(&["a", "", "b"]));
    assert_eq!(c(","), list(&["", ""]));
    assert_eq!(c(" a , b "), list(&["a", "b"]));
    assert_eq!(c(" a "), list(&["a"]));
    assert_eq!(c(""), list(&[""]));
    assert_eq!(c("1,2"), list(&["1", "2"]));
    assert_eq!(c("true,false"), list(&["true", "false"]));
}

#[test]
fn test_a_listed_key_is_a_list_from_the_environment_and_the_flags_alike() {
    let lists = Lists::new(",", ["roots", "engines.claude.args"]);
    let (graph, errors) = case()
        .var("ROOTS", "a,b")
        .var("NOTE", "x,y")
        .set("engines.claude.args=-p,--x")
        .run_with(rules(), &lists, &mut |_, _| {});
    assert_eq!(errors, []);
    assert_eq!(value_at(&graph, "roots"), Some(list(&["a", "b"])));
    assert_eq!(value_at(&graph, "note"), Some(text("x,y")));
    assert_eq!(
        value_at(&graph, "engines.claude.args"),
        Some(list(&["-p", "--x"]))
    );
}

#[test]
fn test_a_closure_is_a_coercion_given_the_path_it_sets() {
    let upper = |path: &[String], raw: &str| text(&format!("{}:{raw}", path.join(".")));
    let read = overrides_layer(&["a.b=v".to_string()], &upper);
    assert_eq!(read.value, yaml("a: { b: 'a.b:v' }\n"));
}

// ---------------------------------------------------------------- the merge below the environment

#[test]
fn test_the_lower_layers_merge_through_a_graph_decoded_as_a_value() {
    let layers = vec![
        (
            "default".to_string(),
            yaml("a: { x: 1, y: 1 }\nl: [1, 2]\nm: 1\n"),
        ),
        ("home".to_string(), yaml("a: { y: 2, z: 2 }\nl: [3]\n")),
    ];
    assert_eq!(
        merged(&layers),
        yaml("a: { x: 1, y: 2, z: 2 }\nl: [3]\nm: 1\n")
    );
    assert_eq!(merged(&[]), Value::Map(vec![]));
}

#[test]
fn test_a_name_adopts_a_key_that_only_a_lower_file_holds() {
    let mut c = case().project("agents:\n  Other: {}\n");
    c.files.insert(
        0,
        FileLayer::optional(
            HOME,
            file(HOME),
            Some(yaml("agents:\n  MyCoder:\n    Runtime: host\n")),
        ),
    );
    let (graph, errors) = c.var("AGENTS__MYCODER__RUNTIME", "container").run();
    assert_eq!(errors, []);
    assert_eq!(
        at(&graph, "agents.MyCoder.Runtime"),
        Some((text("container"), "env".into()))
    );
    assert_eq!(at(&graph, "agents.mycoder"), None);
}

#[test]
fn test_two_keys_of_different_files_that_differ_only_in_case_are_ambiguous_once_merged() {
    let mut c = case().project("agents:\n  mycoder: {}\n");
    c.files.insert(
        0,
        FileLayer::optional(HOME, file(HOME), Some(yaml("agents:\n  MyCoder: {}\n"))),
    );
    let (_, errors) = c.var("AGENTS__MYCODER__RUNTIME", "x").run();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code(), "ply-ambiguous-key");
}

// ---------------------------------------------------------------- roles and what is shown

#[test]
fn test_a_file_layer_is_shown_by_its_full_path_and_the_others_by_their_names() {
    let mut c = case().project("p: 1\n");
    c.defaults = Some(yaml("d: 1\n"));
    let (graph, errors) = c.var("E", "1").set("f=1").run();
    assert_eq!(errors, []);
    let name = |p: &str| at(&graph, p).unwrap().1;
    assert_eq!(
        ["d", "p", "e", "f"].map(name),
        [
            "default".to_string(),
            shown(PROJECT),
            "env".to_string(),
            "--config-set".to_string()
        ]
    );
}

#[test]
fn test_the_layers_table_maps_each_role_to_what_the_graph_shows_lowest_first() {
    let mut c = case().project("p: 1\n");
    c.defaults = Some(yaml("d: 1\n"));
    c.files.insert(
        0,
        FileLayer::optional(HOME, file(HOME), Some(yaml("h: 1\n"))),
    );
    let env = EnvSnapshot::of([(format!("{PREFIX}E"), "1")]);
    let taken = intake(Sources {
        defaults: c.defaults,
        files: c.files,
        env: &env,
        env_rules: rules(),
        config_set: &["f=1".to_string()],
        coerce: &Text,
        filter: &mut |_, _| {},
    });
    let table: Vec<(&str, &str)> = taken
        .layers
        .iter()
        .map(|l| (l.role.as_str(), l.shown.as_str()))
        .collect();
    assert_eq!(
        table,
        [
            ("default", "default"),
            (HOME, trimmed(HOME).as_str()),
            (PROJECT, trimmed(PROJECT).as_str()),
            ("env", "env"),
            ("--config-set", "--config-set"),
        ]
    );
}

#[test]
fn test_a_layer_that_is_not_added_is_not_in_the_table() {
    let mut c = case();
    c.files.push(FileLayer::optional(HOME, file(HOME), None));
    c.files.push(FileLayer::optional(
        PROJECT,
        file(PROJECT),
        Some(yaml("a: 1\n")),
    ));
    c.files.push(FileLayer::optional(
        PROJECT,
        file("other"),
        Some(yaml("b: 1\n")),
    ));
    let env = EnvSnapshot::of::<&str, &str>([]);
    let taken = intake(Sources {
        defaults: None,
        files: c.files,
        env: &env,
        env_rules: rules(),
        config_set: &[],
        coerce: &Text,
        filter: &mut |_, _| {},
    });
    let roles: Vec<&str> = taken.layers.iter().map(|l| l.role.as_str()).collect();
    assert_eq!(roles, [PROJECT]);
}

#[test]
fn test_a_decode_error_names_the_file_the_leaf_came_from() {
    #[derive(serde::Deserialize, Debug)]
    struct Shape {
        #[allow(dead_code)]
        count: u32,
    }
    let (graph, errors) = case().project("count: many\n").run();
    assert_eq!(errors, []);
    let err = graph
        .get(&Path::root())
        .unwrap()
        .decode::<Shape>()
        .unwrap_err();
    match err {
        crate::PlyError::DecodeFailed { layer, .. } => assert_eq!(layer, shown(PROJECT)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn test_the_filter_is_called_with_the_role_not_the_path() {
    let mut seen = Vec::new();
    let mut c = case();
    c.files
        .push(FileLayer::optional(HOME, file(HOME), Some(yaml("a: 1\n"))));
    c.files.push(FileLayer::optional(
        PROJECT,
        file(PROJECT),
        Some(yaml("b: 1\n")),
    ));
    let _ = c.run_with(rules(), &Text, &mut |layer, _| seen.push(layer.to_string()));
    assert_eq!(seen, [HOME, PROJECT]);
}

#[test]
fn test_two_files_of_one_role_are_refused_naming_the_second_files_path() {
    let mut c = case().project("a: first\n");
    c.files.push(FileLayer::optional(
        PROJECT,
        file("other"),
        Some(yaml("a: second\n")),
    ));
    let (graph, errors) = c.run();
    assert_eq!(
        errors,
        [IntakeError::DuplicateLayer {
            layer: PROJECT.into(),
            path: trimmed("other")
        }]
    );
    assert_eq!(at(&graph, "a").unwrap().1, trimmed(PROJECT));
}

#[test]
fn test_a_missing_required_file_is_named_by_its_path_in_the_message() {
    let mut c = case();
    c.files
        .push(FileLayer::required("explicit", file("explicit"), None));
    let (_, errors) = c.run();
    assert_eq!(
        errors[0].to_string(),
        format!(
            "ply-required-layer-missing layer=explicit path={}",
            shown("explicit")
        )
    );
}

/// The working directory the tests' snapshots hold: never the process's,
/// which parallel tests share.
fn cwd() -> std::path::PathBuf {
    os::fixture("/work/cwd")
}

/// Intake over these files, in a snapshot whose current directory is [`cwd`].
fn taken_in_cwd(files: Vec<FileLayer>) -> Intaken {
    let env = EnvSnapshot::of::<&str, &str>([]).with_cwd(cwd());
    intake(Sources {
        defaults: None,
        files,
        env: &env,
        env_rules: rules(),
        config_set: &[],
        coerce: &Text,
        filter: &mut |_, _| {},
    })
}

#[test]
fn test_a_relative_path_is_resolved_against_the_current_directory_and_shown_so() {
    let taken = taken_in_cwd(vec![FileLayer::optional(
        PROJECT,
        "./.demo/config.yaml",
        Some(yaml("a: 1\n")),
    )]);
    assert_eq!(taken.errors, []);
    let resolved = cwd().join(".demo").join("config.yaml");
    assert_eq!(taken.layers[0].shown, resolved.display().to_string());
    assert_eq!(taken.layers[0].path, Some(resolved));
    assert!(taken.layers[0].path.as_ref().unwrap().is_absolute());
}

#[test]
fn test_a_relative_and_an_absolute_path_to_one_file_are_one_file() {
    let taken = taken_in_cwd(vec![
        FileLayer::optional("a", "sub/config.yaml", Some(yaml("a: 1\n"))),
        FileLayer::optional(
            "b",
            cwd().join("sub").join("config.yaml"),
            Some(yaml("b: 1\n")),
        ),
    ]);
    assert_eq!(taken.errors, []);
    assert_eq!(taken.layers[0].path, taken.layers[1].path);
    assert_eq!(taken.layers[0].shown, "config.yaml");
    assert_eq!(taken.layers[1].shown, "config.yaml");
}

#[test]
fn test_an_absent_optional_relative_file_takes_part_in_the_trim() {
    let taken = taken_in_cwd(vec![
        FileLayer::optional(
            "a",
            cwd().join("home").join("config.yaml"),
            Some(yaml("a: 1\n")),
        ),
        FileLayer::optional("b", rel(&["proj", "config.yaml"]), None),
    ]);
    assert_eq!(taken.errors, []);
    assert_eq!(taken.layers.len(), 1);
    assert_eq!(taken.layers[0].shown, rel(&["home", "config.yaml"]));
}

#[test]
fn test_a_missing_required_relative_file_is_named_by_its_resolved_path() {
    let taken = taken_in_cwd(vec![FileLayer::required("explicit", "x.yaml", None)]);
    assert_eq!(
        taken.errors,
        [IntakeError::RequiredLayerMissing {
            layer: "explicit".into(),
            path: cwd().join("x.yaml").display().to_string()
        }]
    );
}

#[test]
fn test_an_unreadable_current_directory_refuses_a_relative_layer_and_not_an_absolute_one() {
    let env = EnvSnapshot::of::<&str, &str>([]).without_cwd(std::io::Error::other("gone"));
    let taken = intake(Sources {
        defaults: None,
        files: vec![
            FileLayer::optional("a", "rel.yaml", Some(yaml("a: 1\n"))),
            FileLayer::optional("b", file("b"), Some(yaml("b: 1\n"))),
        ],
        env: &env,
        env_rules: rules(),
        config_set: &[],
        coerce: &Text,
        filter: &mut |_, _| {},
    });
    assert_eq!(taken.errors.len(), 1, "{:?}", taken.errors);
    assert_eq!(taken.errors[0].code(), "ply-layer-path-unresolved");
    let roles: Vec<&str> = taken.layers.iter().map(|l| l.role.as_str()).collect();
    assert_eq!(roles, ["b"]);
}

#[test]
fn test_the_refusal_of_a_relative_path_is_gone_from_the_catalog() {
    let codes: Vec<String> = crate::diagnostic_samples()
        .iter()
        .map(|d| d.code().to_string())
        .collect();
    assert!(
        !codes.contains(&"ply-layer-path-not-absolute".to_string()),
        "{codes:?}"
    );
    assert!(codes.contains(&"ply-layer-path-unresolved".to_string()));
}

// ---------------------------------------------------------------- how file layers are shown together

#[test]
fn test_a_single_file_layer_is_shown_by_its_full_absolute_path() {
    let one = shown_together(&["/home/u/foo/bar/baz.yaml"]);
    assert_eq!(
        one,
        [os::fixture("/home/u/foo/bar/baz.yaml")
            .display()
            .to_string()]
    );
}

#[test]
fn test_files_are_shown_from_where_they_diverge() {
    assert_eq!(
        shown_together(&["/home/u/foo/bar/baz", "/home/u/foo/biz/baz"]),
        [rel(&["bar", "baz"]), rel(&["biz", "baz"])]
    );
}

#[test]
fn test_two_files_in_one_directory_are_shown_by_their_file_names() {
    assert_eq!(
        shown_together(&["/work/d/home.yaml", "/work/d/project.yaml"]),
        ["home.yaml", "project.yaml"]
    );
}

#[test]
fn test_files_that_share_nothing_but_the_root_are_shown_in_full() {
    let together = shown_together(&["/a/x.yaml", "/b/y.yaml"]);
    assert_eq!(
        together,
        [
            os::fixture("/a/x.yaml").display().to_string(),
            os::fixture("/b/y.yaml").display().to_string()
        ]
    );
}

#[test]
fn test_the_common_prefix_is_by_whole_directories_never_by_characters() {
    assert_eq!(
        shown_together(&["/work/config-a/x.yaml", "/work/config-b/x.yaml"]),
        [rel(&["config-a", "x.yaml"]), rel(&["config-b", "x.yaml"])]
    );
}

#[test]
fn test_a_file_in_a_parent_directory_of_another_is_shown_from_that_directory() {
    assert_eq!(
        shown_together(&["/work/p/config.yaml", "/work/p/sub/config.yaml"]),
        ["config.yaml".to_string(), rel(&["sub", "config.yaml"])]
    );
}

#[test]
fn test_the_layers_that_are_no_files_do_not_take_part_in_the_trim() {
    let mut c = case().project("p: 1\n");
    c.defaults = Some(yaml("d: 1\n"));
    let (graph, _) = c.var("E", "1").set("f=1").run();
    assert_eq!(at(&graph, "p").unwrap().1, shown(PROJECT));
}

#[test]
fn test_a_decode_error_trims_against_all_the_layers_not_its_own() {
    #[derive(serde::Deserialize, Debug)]
    struct Shape {
        #[allow(dead_code)]
        count: u32,
    }
    let mut c = case().project("count: many\n");
    c.files.insert(
        0,
        FileLayer::optional(HOME, file(HOME), Some(yaml("other: 1\n"))),
    );
    let (graph, errors) = c.run();
    assert_eq!(errors, []);
    let err = graph
        .get(&Path::root())
        .unwrap()
        .decode::<Shape>()
        .unwrap_err();
    match err {
        crate::PlyError::DecodeFailed { layer, .. } => assert_eq!(layer, trimmed(PROJECT)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn test_an_error_and_an_origin_name_a_file_alike_and_the_full_path_stays_on_the_layer() {
    let mut c = case();
    c.files
        .push(FileLayer::required("explicit", file("explicit"), None));
    c.files.push(FileLayer::optional(
        PROJECT,
        file(PROJECT),
        Some(yaml("a: 1\n")),
    ));
    let env = EnvSnapshot::of::<&str, &str>([]);
    let taken = intake(Sources {
        defaults: None,
        files: c.files,
        env: &env,
        env_rules: rules(),
        config_set: &[],
        coerce: &Text,
        filter: &mut |_, _| {},
    });
    assert_eq!(
        taken.errors,
        [IntakeError::RequiredLayerMissing {
            layer: "explicit".into(),
            path: trimmed("explicit")
        }]
    );
    assert_eq!(taken.layers[0].shown, trimmed(PROJECT));
    assert_eq!(taken.layers[0].path, Some(file(PROJECT)));
}

// ---------------------------------------------------------------- layer-name collisions

#[test]
fn test_two_files_of_one_name_are_refused_and_the_later_is_not_added() {
    let mut c = case().project("a: first\nb: first\n");
    c.files.push(FileLayer::optional(
        PROJECT,
        file(PROJECT),
        Some(yaml("a: second\nc: second\n")),
    ));
    let (graph, errors) = c.run();
    assert_eq!(
        errors,
        [IntakeError::DuplicateLayer {
            layer: "project".into(),
            path: "config.yaml".into()
        }]
    );
    assert_eq!(value_at(&graph, "a"), Some(text("first")));
    assert_eq!(at(&graph, "c"), None);
}

#[test]
fn test_a_file_named_as_an_intake_layer_is_refused() {
    for reserved in [DEFAULT, ENV, CONFIG_SET] {
        let mut c = case();
        c.files.push(FileLayer::optional(
            reserved,
            file(reserved),
            Some(yaml("a: 1\n")),
        ));
        let (graph, errors) = c.var("B", "env").run();
        assert_eq!(
            errors,
            [IntakeError::DuplicateLayer {
                layer: reserved.into(),
                path: shown(reserved)
            }],
            "{reserved}"
        );
        assert_eq!(at(&graph, "a"), None, "{reserved}");
        assert_eq!(at(&graph, "b").unwrap().1, "env", "{reserved}");
    }
}

#[test]
fn test_an_absent_file_does_not_take_its_name() {
    let mut c = case();
    c.files
        .push(FileLayer::optional(PROJECT, file(PROJECT), None));
    c.files.push(FileLayer::optional(
        PROJECT,
        file(PROJECT),
        Some(yaml("a: 1\n")),
    ));
    let (graph, errors) = c.run();
    assert_eq!(errors, []);
    assert_eq!(at(&graph, "a").unwrap().1, "config.yaml");
}

// The doc example of `intake`, which the gate's runner does not run as a
// doctest.
#[test]
fn test_the_doc_example_of_intake_reads_as_it_says() {
    let home = Value::Map(vec![("name".into(), text("home"))]);
    let env = EnvSnapshot::of([("DEMO_CONFIG__NAME", "from env")]);
    let sets = ["name=from flag".to_string()];
    let taken = intake(Sources {
        defaults: None,
        files: vec![
            FileLayer::optional(HOME, file(HOME), Some(home)),
            FileLayer::optional("project", file("project"), None),
        ],
        env: &env,
        env_rules: EnvRules {
            prefix: "DEMO_CONFIG__",
            only: None,
            rename: None,
        },
        config_set: &sets,
        coerce: &Text,
        filter: &mut |_layer, _tree| {},
    });
    assert!(taken.errors.is_empty());
    let graph = taken.builder.build().unwrap();
    let leaf = graph.get(&crate::path!("name")).unwrap().leaves().remove(0);
    assert_eq!(graph.layer_name(leaf.origin), "--config-set");
}

// ---------------------------------------------------------------- nothing to read

#[test]
fn test_with_nothing_to_read_the_graph_is_one_empty_mapping() {
    let (graph, errors) = case().run();
    assert_eq!(errors, []);
    assert_eq!(
        graph.get(&Path::root()).unwrap().leaves().len(),
        1,
        "one empty mapping"
    );
}

// ---------------------------------------------------------------- catalog

#[test]
fn test_an_intake_error_displays_its_code_and_args() {
    let e = IntakeError::RequiredLayerMissing {
        layer: "explicit".into(),
        path: "/work/explicit.yaml".into(),
    };
    assert_eq!(
        e.to_string(),
        "ply-required-layer-missing layer=explicit path=/work/explicit.yaml"
    );
}
