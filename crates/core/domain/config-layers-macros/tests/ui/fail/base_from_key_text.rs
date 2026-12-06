use config_layers::{path, Graph, Overlay};

const ENGINE: Overlay = Overlay::new("engine");

fn main() {
    // A key and a sibling block are paths, never bare text.
    let _ = Graph::builder()
        .overlay(ENGINE)
        .at(path!("agents.*"))
        .base_from_key("engine", "engines");
}
