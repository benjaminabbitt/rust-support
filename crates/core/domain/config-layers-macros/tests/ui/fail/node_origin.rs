use config_layers::{path, Graph};

fn main() {
    let graph = Graph::builder().build().unwrap();
    let node = graph.get(&path!("agents")).unwrap();
    // A mapping has no one layer: only a leaf has an origin.
    let _ = node.origin();
}
