use std::collections::BTreeMap;

use serde::Deserialize;
use tidemark_files::{Loader, Value};
use tidemark_yaml::Yaml;

use crate::{path, Graph, Origin, Overlay, Path};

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

/// The document as tidemark-yaml reads it, every key kept.
fn tree(text: &str) -> Value {
    Yaml::default()
        .read(&mut text.as_bytes())
        .unwrap()
        .tree()
        .clone()
}

/// The scenario's graph: the user's layer, the project's over it, `#engine`
/// and `#env` registered for every agent.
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

#[derive(Deserialize, Debug, PartialEq)]
struct Block {
    env: BTreeMap<String, String>,
}

#[derive(Deserialize, Debug)]
struct Auth {
    #[serde(rename = "use")]
    selected: String,
}

#[derive(Deserialize, Debug)]
struct Engine {
    env: BTreeMap<String, String>,
    auth: Auth,
}

/// The layer the one leaf of `node` came from.
fn layer_of(graph: &Graph, node: &crate::NodeRef<'_>) -> String {
    let leaves = node.leaves();
    assert_eq!(leaves.len(), 1, "not a leaf: {}", node.path());
    graph.layer_name(leaves[0].origin).to_string()
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

#[test]
fn used_is_the_sibling_block_the_use_key_selects() {
    let graph = scenario();
    let engine = "claude";
    let used = graph
        .get(&path!("engines.{engine}.auth.#used"))
        .unwrap()
        .decode::<Block>()
        .unwrap();
    assert_eq!(
        used,
        Block {
            env: map(&[("CLAUDE_CODE_OAUTH_TOKEN", "${file:~/.secrets/claude-token}")])
        }
    );
}

#[test]
fn used_finds_nothing_on_a_mapping_with_no_use_key() {
    let graph = scenario();
    let engine = "claude";
    assert!(graph.get(&path!("engines.{engine}.env.#used")).is_none());
    assert!(graph.get(&path!("engines.{engine}.#used")).is_none());
}

#[test]
fn an_agent_over_its_engine_is_per_key_so_the_engines_env_stays() {
    let graph = scenario();
    let name = "batch";
    let engine = graph
        .get(&path!("agents.{name}.#engine"))
        .unwrap()
        .decode::<Engine>()
        .unwrap();
    assert_eq!(engine.auth.selected, "api-key");
    assert_eq!(
        engine.env,
        map(&[("CLAUDE_CONFIG_DIR", "/home/me/.claude")])
    );
}

#[test]
fn the_selected_block_of_an_agents_engine_carries_the_projects_key_with_its_origin() {
    let graph = scenario();
    let name = "batch";
    let used = graph
        .get(&path!("agents.{name}.#engine.auth.#used"))
        .unwrap();
    assert_eq!(
        used.decode::<Block>().unwrap(),
        Block {
            env: map(&[("ANTHROPIC_API_KEY", "${file:/run/secrets/team-key}")])
        }
    );
    let key = used.get(&path!("env.ANTHROPIC_API_KEY")).unwrap();
    assert_eq!(layer_of(&graph, &key), "project");
}

#[test]
fn the_env_overlay_is_the_engines_env_then_the_selected_blocks_each_with_its_layer() {
    let graph = scenario();
    let name = "batch";
    let env = graph.get(&path!("agents.{name}.#env")).unwrap();
    assert_eq!(
        env.decode::<BTreeMap<String, String>>().unwrap(),
        map(&[
            ("CLAUDE_CONFIG_DIR", "/home/me/.claude"),
            ("ANTHROPIC_API_KEY", "${file:/run/secrets/team-key}"),
        ])
    );
    let origin = |key: &str| layer_of(&graph, &env.get(&Path::root().key(key)).unwrap());
    assert_eq!(origin("CLAUDE_CONFIG_DIR"), "user");
    assert_eq!(origin("ANTHROPIC_API_KEY"), "project");
}

#[test]
fn a_graph_get_and_a_node_get_chain_to_the_same_node() {
    let graph = scenario();
    let name = "batch";
    let whole = graph
        .get(&path!("agents.{name}.#engine.auth.#used.env"))
        .unwrap();
    let chained = graph
        .get(&path!("agents.{name}"))
        .unwrap()
        .get(&path!("#engine.auth"))
        .unwrap()
        .get(&path!("#used.env"))
        .unwrap();
    assert_eq!(chained.path(), whole.path());
    assert_eq!(chained.leaves(), whole.leaves());
    assert_eq!(
        chained.decode::<BTreeMap<String, String>>().unwrap(),
        whole.decode::<BTreeMap<String, String>>().unwrap()
    );
}

#[test]
fn a_node_has_the_path_it_was_reached_by() {
    let graph = scenario();
    let name = "batch";
    let node = graph.get(&path!("agents.{name}.#engine.auth")).unwrap();
    assert_eq!(node.path().to_string(), "agents.batch.#engine.auth");
}

#[test]
fn a_name_holding_a_dot_is_one_key_in_a_path() {
    let layer = tree("agents:\n  \"a.b\": { env: { K: v } }\n");
    let graph = Graph::builder().layer("only", layer).build().unwrap();
    let name = "a.b";
    let found = graph.get(&path!("agents.{name}.env.K")).unwrap();
    assert_eq!(found.decode::<String>().unwrap(), "v");
    let split = "a";
    assert!(graph.get(&path!("agents.{split}.b")).is_none());
}

#[test]
fn a_higher_layers_list_replaces_the_lower_one_whole() {
    let low = tree("a: { list: [1, 2, 3], keep: x }\n");
    let high = tree("a: { list: [9] }\n");
    let graph = Graph::builder()
        .layer("low", low)
        .layer("high", high)
        .build()
        .unwrap();
    let list = graph.get(&path!("a.list")).unwrap();
    assert_eq!(list.decode::<Vec<i64>>().unwrap(), [9]);
    assert_eq!(layer_of(&graph, &list), "high");
    let keep = graph.get(&path!("a.keep")).unwrap();
    assert_eq!(layer_of(&graph, &keep), "low");
}

#[test]
fn a_node_decodes_ignoring_keys_the_type_does_not_name() {
    let graph = scenario();
    let engine = "claude";
    #[derive(Deserialize)]
    struct OnlyUse {
        #[serde(rename = "use")]
        selected: String,
    }
    let auth = graph
        .get(&path!("engines.{engine}.auth"))
        .unwrap()
        .decode::<OnlyUse>()
        .unwrap();
    assert_eq!(auth.selected, "subscription");
}

#[test]
fn leaves_walk_a_node_with_the_layer_of_each() {
    let graph = scenario();
    let name = "batch";
    let env = graph.get(&path!("agents.{name}.#env")).unwrap();
    let leaves: Vec<(String, Value, String)> = env
        .leaves()
        .into_iter()
        .map(|l| {
            (
                l.path.to_string(),
                l.value.clone(),
                graph.layer_name(l.origin).to_string(),
            )
        })
        .collect();
    assert_eq!(
        leaves,
        [
            (
                "CLAUDE_CONFIG_DIR".to_string(),
                Value::Str("/home/me/.claude".into()),
                "user".to_string()
            ),
            (
                "ANTHROPIC_API_KEY".to_string(),
                Value::Str("${file:/run/secrets/team-key}".into()),
                "project".to_string()
            ),
        ]
    );
}

#[test]
fn a_list_is_one_leaf_and_a_leaf_of_a_leaf_is_itself() {
    let layer = tree("a: { list: [1, 2], one: x }\n");
    let graph = Graph::builder().layer("only", layer).build().unwrap();
    let leaves = graph.get(&path!("a")).unwrap().leaves();
    let listed: Vec<_> = leaves.iter().map(|l| l.path.to_string()).collect();
    assert_eq!(listed, ["list", "one"]);
    assert_eq!(
        leaves[0].value,
        &Value::Seq(vec![Value::Int(1), Value::Int(2)])
    );
    let one = graph.get(&path!("a.one")).unwrap().leaves();
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].path, Path::root());
    assert_eq!(one[0].origin, Origin { layer: 0 });
}

#[test]
fn a_composite_has_no_layer_only_its_leaves_do() {
    let graph = scenario();
    let name = "batch";
    let engine = graph.get(&path!("agents.{name}.#engine")).unwrap();
    let layers: std::collections::BTreeSet<&str> = engine
        .leaves()
        .iter()
        .map(|l| graph.layer_name(l.origin))
        .collect();
    assert_eq!(layers, ["project", "user"].into());
}

#[test]
fn a_wildcard_is_for_placing_and_a_read_through_one_finds_nothing() {
    let graph = scenario();
    assert!(graph.get(&path!("agents.*")).is_none());
    let quoted = Graph::builder()
        .layer("only", tree("\"*\": { k: v }\n\"#x\": 1\n"))
        .build()
        .unwrap();
    assert!(quoted.get(&Path::parse("\"*\".k").unwrap()).is_some());
    assert!(quoted.get(&Path::parse("\"#x\"").unwrap()).is_some());
}

#[test]
fn a_list_item_is_read_by_its_index_with_its_lists_layer() {
    let graph = Graph::builder()
        .layer("low", tree("a: { list: [1, 2, 3] }\n"))
        .layer("high", tree("a: { list: [7, 8] }\n"))
        .build()
        .unwrap();
    let item = graph.get(&path!("a.list[1]")).unwrap();
    assert_eq!(item.decode::<i64>().unwrap(), 8);
    assert_eq!(layer_of(&graph, &item), "high");
    assert!(graph.get(&path!("a.list[2]")).is_none());
}

#[test]
fn an_overlay_with_no_base_is_the_nodes_own_and_one_off_its_placement_is_absent() {
    let graph = scenario();
    let ghost = "ghost";
    assert!(graph.get(&path!("agents.{ghost}.#engine")).is_none());
    let lone = Graph::builder()
        .layer("only", tree("agents:\n  a: { engine: nowhere, k: v }\n"))
        .overlay(ENGINE)
        .at(path!("agents.*"))
        .base_from_key(path!("engine"), path!("engines"))
        .build()
        .unwrap();
    let name = "a";
    let own = lone.get(&path!("agents.{name}.#engine.k")).unwrap();
    assert_eq!(own.decode::<String>().unwrap(), "v");
}

#[test]
fn a_stack_that_finds_nothing_is_no_node() {
    let graph = Graph::builder()
        .layer("only", tree("agents:\n  a: { k: v }\n"))
        .overlay(ENV)
        .at(path!("agents.*"))
        .stack([path!("#used.env"), path!("nothing")])
        .build()
        .unwrap();
    let name = "a";
    assert!(graph.get(&path!("agents.{name}.#env")).is_none());
}

#[test]
fn a_resolve_overlay_is_what_the_closure_computes_at_the_layer_of_its_node() {
    let graph = Graph::builder()
        .layer("low", tree("jobs:\n  a: { n: 1 }\n"))
        .layer("high", tree("jobs:\n  a: { m: 2 }\n"))
        .overlay(ENV)
        .at(path!("jobs.*"))
        .resolve(|node| {
            let n: i64 = node.get(&path!("n"))?.decode().ok()?;
            Some(Value::Map(vec![("double".into(), Value::Int(n * 2))]))
        })
        .build()
        .unwrap();
    let name = "a";
    let double = graph.get(&path!("jobs.{name}.#env.double")).unwrap();
    assert_eq!(double.decode::<i64>().unwrap(), 2);
    assert_eq!(layer_of(&graph, &double), "high");
}

#[test]
fn an_index_reads_a_list_in_a_list_and_nothing_else() {
    let graph = Graph::builder()
        .layer(
            "only",
            tree("a: { grid: [[1, 2], [3]], word: x, map: { k: v } }\n"),
        )
        .build()
        .unwrap();
    let cell = graph.get(&path!("a.grid[0][1]")).unwrap();
    assert_eq!(cell.decode::<i64>().unwrap(), 2);
    assert_eq!(
        graph
            .get(&path!("a.grid[1][0]"))
            .unwrap()
            .decode::<i64>()
            .unwrap(),
        3
    );
    assert!(graph.get(&path!("a.grid[1][1]")).is_none());
    assert!(graph.get(&path!("a.word[0]")).is_none());
    assert!(graph.get(&path!("a.map[0]")).is_none());
}

#[test]
fn a_mapping_inside_a_list_is_read_by_key_and_walked_by_its_leaves() {
    let graph = Graph::builder()
        .layer("only", tree("a: { items: [{ x: 1, y: 2 }, {}] }\n"))
        .build()
        .unwrap();
    let y = graph.get(&path!("a.items[0].y")).unwrap();
    assert_eq!(y.decode::<i64>().unwrap(), 2);
    assert!(graph.get(&path!("a.items[0].zz")).is_none());
    assert!(graph.get(&path!("a.items[0].x.deeper")).is_none());
    let item = graph.get(&path!("a.items[0]")).unwrap().leaves();
    let listed: Vec<_> = item.iter().map(|l| l.path.to_string()).collect();
    assert_eq!(listed, ["x", "y"]);
    let empty = graph.get(&path!("a.items[1]")).unwrap().leaves();
    assert_eq!(empty.len(), 1);
    assert_eq!(empty[0].value, &Value::Map(Vec::new()));
    assert_eq!(empty[0].path, Path::root());
}

#[test]
fn an_empty_mapping_is_one_leaf_and_a_full_one_is_its_keys() {
    let graph = Graph::builder()
        .layer("only", tree("a: { empty: {}, full: { k: v } }\n"))
        .build()
        .unwrap();
    let empty = graph.get(&path!("a.empty")).unwrap().leaves();
    assert_eq!(empty.len(), 1);
    assert_eq!(empty[0].value, &Value::Map(Vec::new()));
    let all = graph.get(&path!("a")).unwrap().leaves();
    let listed: Vec<_> = all.iter().map(|l| l.path.to_string()).collect();
    assert_eq!(listed, ["empty", "full.k"]);
}
