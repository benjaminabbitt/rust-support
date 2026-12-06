use config_layers::{path, Graph, Overlay};

const ENGINE: Overlay = Overlay::new("engine");
const ENV: Overlay = Overlay::new("env");

fn main() {
    let name = "batch";
    let wildcard = path!("agents.*");
    assert_eq!(wildcard.to_string(), "agents.*");
    // A quoted star is the key `*`, not the wildcard.
    let key = path!("agents.\"*\"");
    assert_ne!(wildcard, key);
    assert_eq!(path!("agents.{name}.#env").to_string(), "agents.batch.#env");
    let _ = || {
        Graph::builder()
            .overlay(ENGINE)
            .at(path!("agents.*"))
            .base_from_key(path!("engine"), path!("engines"))
            .overlay(ENV)
            .at(path!("agents.*"))
            .stack([path!("#engine.env"), path!("#engine.auth.#used.env")])
            .build()
    };
}
