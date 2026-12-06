use std::collections::BTreeMap;

use coded_diagnostic::{code, Diagnostic};
use serde::Deserialize;
use tidemark_files::{Loader, Value};
use tidemark_yaml::Yaml;

use crate::{path, Graph, Origin, Overlay, PlyError, Sourced};

const ENGINE: Overlay = Overlay::new("engine");
const ENV: Overlay = Overlay::new("env");

const USER: &str = r#"
engines:
  claude:
    env: { CLAUDE_CONFIG_DIR: /home/me/.claude }
    auth:
      use: subscription
      subscription: { env: { CLAUDE_CODE_OAUTH_TOKEN: "${file:~/.secrets/claude-token}" } }
      api-key:      { env: { ANTHROPIC_API_KEY: "${env:ANTHROPIC_API_KEY}" } }
agents:
  batch: { engine: claude, auth: { use: api-key } }
"#;

const PROJECT: &str = r#"
agents:
  batch:
    auth:
      api-key: { env: { ANTHROPIC_API_KEY: "${file:/run/secrets/team-key}" } }
"#;

fn tree(text: &str) -> Value {
    Yaml::default()
        .read(&mut text.as_bytes())
        .unwrap()
        .tree()
        .clone()
}

fn scenario() -> Graph {
    Graph::builder()
        .layer("user", tree(USER))
        .layer("project", tree(PROJECT))
        .overlay(ENGINE)
        .at(path!("agents.*"))
        .base_from_key(path!("engine"), path!("engines"))
        .overlay(ENV)
        .at(path!("agents.*"))
        .stack([path!("#engine.env"), path!("#engine.auth.#used.env")])
        .build()
        .unwrap()
}

fn one(text: &str) -> Graph {
    Graph::builder().layer("only", tree(text)).build().unwrap()
}

#[test]
fn a_decode_error_names_the_leaf_through_engine_and_used_and_its_layer() {
    let graph = scenario();
    let name = "batch";
    let err = graph
        .get(&path!("agents.{name}.#engine.auth.#used"))
        .unwrap()
        .decode::<BTreeMap<String, BTreeMap<String, Vec<String>>>>()
        .unwrap_err();
    assert_eq!(err.code(), code!("decode-failed"));
    assert_eq!(
        err,
        PlyError::DecodeFailed {
            path: "agents.batch.#engine.auth.#used.env.ANTHROPIC_API_KEY".into(),
            layer: "project".into(),
            reason: "expected a sequence, found a string".into(),
        }
    );
}

#[test]
fn a_decode_error_through_an_overlay_leaf_names_its_user_layer() {
    let graph = scenario();
    let name = "batch";
    let err = graph
        .get(&path!("agents.{name}.#env"))
        .unwrap()
        .decode::<BTreeMap<String, BTreeMap<String, String>>>()
        .unwrap_err();
    // CLAUDE_CONFIG_DIR comes first, from the user layer.
    assert_eq!(
        err,
        PlyError::DecodeFailed {
            path: "agents.batch.#env.CLAUDE_CONFIG_DIR".into(),
            layer: "user".into(),
            reason: "expected a map, found a string".into(),
        }
    );
}

#[test]
fn a_missing_field_is_named_at_its_mapping_which_has_no_layer() {
    #[derive(Deserialize, Debug)]
    struct Agent {
        nope: String,
    }
    let present = one("agent: { nope: here }\n");
    let agent = present
        .get(&path!("agent"))
        .unwrap()
        .decode::<Agent>()
        .unwrap();
    assert_eq!(agent.nope, "here");
    let graph = scenario();
    let name = "batch";
    let err = graph
        .get(&path!("agents.{name}"))
        .unwrap()
        .decode::<Agent>()
        .unwrap_err();
    assert_eq!(err.code(), code!("decode-failed-at-mapping"));
    assert_eq!(
        err,
        PlyError::DecodeFailedAtMapping {
            path: "agents.batch".into(),
            reason: "missing field `nope`".into(),
        }
    );
}

#[derive(Deserialize, Debug)]
struct Env {
    #[serde(rename = "CLAUDE_CONFIG_DIR")]
    dir: Sourced<String>,
    #[serde(rename = "ANTHROPIC_API_KEY")]
    key: Sourced<String>,
}

#[test]
fn sourced_fields_carry_the_layer_each_value_came_from() {
    let graph = scenario();
    let name = "batch";
    let env = graph
        .get(&path!("agents.{name}.#env"))
        .unwrap()
        .decode::<Env>()
        .unwrap();
    assert_eq!(*env.dir, "/home/me/.claude");
    assert_eq!(graph.layer_name(env.dir.origin()), "user");
    assert_eq!(&*env.key, "${file:/run/secrets/team-key}");
    assert_eq!(graph.layer_name(env.key.origin()), "project");
    assert_eq!(
        env.key.clone().into_inner(),
        "${file:/run/secrets/team-key}"
    );
}

#[test]
fn a_sourced_list_is_the_whole_list_with_the_layer_that_replaced_it() {
    let graph = Graph::builder()
        .layer("low", tree("a: { list: [1, 2, 3] }\n"))
        .layer("high", tree("a: { list: [9] }\n"))
        .build()
        .unwrap();
    #[derive(Deserialize)]
    struct A {
        list: Sourced<Vec<i64>>,
    }
    let a = graph.get(&path!("a")).unwrap().decode::<A>().unwrap();
    assert_eq!(*a.list, [9]);
    assert_eq!(a.list.origin(), Origin { layer: 1 });
}

#[test]
fn a_sourced_mapping_is_refused_by_code_for_it_has_no_one_layer() {
    let graph = scenario();
    let name = "batch";
    let err = graph
        .get(&path!("agents.{name}.#engine"))
        .unwrap()
        .decode::<BTreeMap<String, Sourced<BTreeMap<String, Value>>>>()
        .unwrap_err();
    assert_eq!(err.code(), code!("sourced-needs-leaf"));
    assert_eq!(
        err,
        PlyError::SourcedNeedsLeaf {
            path: "agents.batch.#engine.env".into()
        }
    );
}

#[test]
fn sourced_through_a_plain_deserializer_fails_clearly_rather_than_inventing_an_origin() {
    use serde::de::value::{Error, StrDeserializer};
    let plain = StrDeserializer::<Error>::new("x");
    assert!(Sourced::<String>::deserialize(plain).is_err());
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum Mode {
    Fast,
    Careful,
}

#[derive(Deserialize, Debug, PartialEq)]
enum Shape {
    Circle(i64),
    Rect { w: i64, h: i64 },
}

#[derive(Deserialize, Debug, PartialEq)]
struct Inner {
    n: i64,
    ratio: f64,
}

#[derive(Deserialize, Debug, PartialEq)]
struct Everything {
    name: String,
    on: bool,
    count: u8,
    maybe: Option<String>,
    absent: Option<String>,
    list: Vec<String>,
    inner: Inner,
    mode: Mode,
    shape: Shape,
    other: Shape,
    pairs: BTreeMap<String, i64>,
}

#[test]
fn scalars_options_lists_structs_enums_and_maps_decode_and_unknown_keys_are_ignored() {
    let graph = one(r#"
everything:
  name: demo
  on: true
  count: 7
  maybe: here
  absent: ~
  list: [a, b]
  inner: { n: 3, ratio: 2, extra: ignored }
  mode: careful
  shape: { Rect: { w: 2, h: 3 } }
  other: { Circle: 4 }
  pairs: { x: 1, y: 2 }
  not-in-the-type: [1, 2]
"#);
    let all = graph
        .get(&path!("everything"))
        .unwrap()
        .decode::<Everything>()
        .unwrap();
    assert_eq!(
        all,
        Everything {
            name: "demo".into(),
            on: true,
            count: 7,
            maybe: Some("here".into()),
            absent: None,
            list: vec!["a".into(), "b".into()],
            inner: Inner { n: 3, ratio: 2.0 },
            mode: Mode::Careful,
            shape: Shape::Rect { w: 2, h: 3 },
            other: Shape::Circle(4),
            pairs: [("x".to_string(), 1), ("y".to_string(), 2)].into(),
        }
    );
    let fast = one("mode: fast\n")
        .get(&path!("mode"))
        .unwrap()
        .decode::<Mode>()
        .unwrap();
    assert_eq!(fast, Mode::Fast);
}

#[test]
fn an_unknown_variant_and_an_out_of_range_number_are_refused_at_their_leaf() {
    let graph = one("mode: sloppy\ncount: 300\n");
    let mode = graph
        .get(&path!("mode"))
        .unwrap()
        .decode::<Mode>()
        .unwrap_err();
    assert_eq!(mode.code(), code!("decode-failed"));
    assert!(
        matches!(&mode, PlyError::DecodeFailed { path, layer, .. } if path == "mode" && layer == "only")
    );
    let count = graph
        .get(&path!("count"))
        .unwrap()
        .decode::<u8>()
        .unwrap_err();
    assert!(matches!(&count, PlyError::DecodeFailed { path, .. } if path == "count"));
}

#[test]
fn a_list_item_error_names_its_index() {
    let graph = one("a: { list: [1, two, 3] }\n");
    let err = graph
        .get(&path!("a.list"))
        .unwrap()
        .decode::<Vec<i64>>()
        .unwrap_err();
    assert!(matches!(&err, PlyError::DecodeFailed { path, .. } if path == "a.list[1]"));
}
