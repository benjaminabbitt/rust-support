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

/// What a visitor is told of the length ahead, before and after one item.
#[derive(Debug, PartialEq)]
struct Hints(Vec<Option<usize>>);

struct Listing;
impl<'de> serde::de::Visitor<'de> for Listing {
    type Value = Hints;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a list")
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Hints, A::Error> {
        let mut hints = vec![seq.size_hint()];
        seq.next_element::<serde::de::IgnoredAny>()?;
        hints.push(seq.size_hint());
        Ok(Hints(hints))
    }
}

struct Mapping;
impl<'de> serde::de::Visitor<'de> for Mapping {
    type Value = Hints;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a map")
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Hints, A::Error> {
        let mut hints = vec![map.size_hint()];
        map.next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?;
        hints.push(map.size_hint());
        Ok(Hints(hints))
    }
}

struct AsList(Hints);
impl<'de> Deserialize<'de> for AsList {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<AsList, D::Error> {
        d.deserialize_seq(Listing).map(AsList)
    }
}

struct AsMap(Hints);
impl<'de> Deserialize<'de> for AsMap {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<AsMap, D::Error> {
        d.deserialize_map(Mapping).map(AsMap)
    }
}

#[test]
fn a_visitor_is_told_how_many_items_and_entries_are_left() {
    let graph = one("l: [a, b, c]\nm: { x: 1, y: 2, z: 3, w: 4 }\n");
    let list = graph.get(&path!("l")).unwrap().decode::<AsList>().unwrap();
    assert_eq!(list.0, Hints(vec![Some(3), Some(2)]));
    let map = graph.get(&path!("m")).unwrap().decode::<AsMap>().unwrap();
    assert_eq!(map.0, Hints(vec![Some(4), Some(3)]));
}

#[test]
fn sourced_equality_is_by_value_whatever_the_layer() {
    let graph = scenario();
    let name = "batch";
    let env = graph
        .get(&path!("agents.{name}.#env"))
        .unwrap()
        .decode::<Env>()
        .unwrap();
    assert_ne!(env.dir.origin(), env.key.origin());
    assert_ne!(env.dir, env.key);
    let again = graph
        .get(&path!("agents.{name}.#env"))
        .unwrap()
        .decode::<Env>()
        .unwrap();
    assert_eq!(env.dir, again.dir);
    let other_layer = Graph::builder()
        .layer("a", tree("k: v\n"))
        .layer("b", tree("j: v\n"))
        .build()
        .unwrap();
    let k = other_layer
        .get(&path!("k"))
        .unwrap()
        .decode::<Sourced<String>>()
        .unwrap();
    let j = other_layer
        .get(&path!("j"))
        .unwrap()
        .decode::<Sourced<String>>()
        .unwrap();
    assert_ne!(k.origin(), j.origin());
    assert_eq!(k, j);
}

#[test]
fn a_sourced_read_by_a_plain_deserializer_says_what_it_expected() {
    use serde::de::value::{Error, StrDeserializer};
    let err = Sourced::<String>::deserialize(StrDeserializer::<Error>::new("x")).unwrap_err();
    assert_eq!(
        err.to_string(),
        "invalid type: string \"x\", expected a value read from a ply graph"
    );
}

#[test]
fn a_sourced_pseudo_struct_must_name_its_fields_in_order() {
    use serde::de::value::{Error, MapDeserializer};
    let right = MapDeserializer::<_, Error>::new(
        [
            ("___ply_sourced_layer", 3u64),
            ("___ply_sourced_value", 9u64),
        ]
        .into_iter(),
    );
    let ok = Sourced::<u64>::deserialize(right).unwrap();
    assert_eq!((*ok, ok.origin()), (9, Origin { layer: 3 }));
    let wrong = MapDeserializer::<_, Error>::new(
        [("layer", 3u64), ("___ply_sourced_value", 9u64)].into_iter(),
    );
    assert!(Sourced::<u64>::deserialize(wrong).is_err());
    let swapped = MapDeserializer::<_, Error>::new(
        [("___ply_sourced_layer", 3u64), ("value", 9u64)].into_iter(),
    );
    assert!(Sourced::<u64>::deserialize(swapped).is_err());
}

#[test]
fn an_enum_is_a_string_or_a_mapping_of_exactly_one_variant() {
    let graph = one("two: { Circle: 1, Rect: { w: 1, h: 2 } }\nunit_with_content: { fast: 3 }\nunit: { fast: ~ }\n");
    let two = graph
        .get(&path!("two"))
        .unwrap()
        .decode::<Shape>()
        .unwrap_err();
    assert!(matches!(&two, PlyError::DecodeFailedAtMapping { path, .. } if path == "two"));
    let content = graph
        .get(&path!("unit_with_content"))
        .unwrap()
        .decode::<Mode>()
        .unwrap_err();
    assert_eq!(content.code(), code!("decode-failed"));
    assert!(
        matches!(&content, PlyError::DecodeFailed { path, .. } if path == "unit_with_content.fast")
    );
    let unit = graph.get(&path!("unit")).unwrap().decode::<Mode>().unwrap();
    assert_eq!(unit, Mode::Fast);
}

#[test]
fn the_deserializers_own_errors_read_as_the_reason_that_is_reported() {
    use crate::decode::NodeDe;
    let graph = one("words: [a]\nmap: { k: v }\n");
    let words = graph.get(&path!("words")).unwrap();
    let err = Vec::<i64>::deserialize(NodeDe::new(words.view, words.path.clone())).unwrap_err();
    assert_eq!(err.to_string(), "expected i64, found a string");
    let map = graph.get(&path!("map")).unwrap();
    let err = Sourced::<String>::deserialize(NodeDe::new(map.view, map.path.clone())).unwrap_err();
    assert_eq!(err.to_string(), "map is a mapping, which has no one layer");
}
