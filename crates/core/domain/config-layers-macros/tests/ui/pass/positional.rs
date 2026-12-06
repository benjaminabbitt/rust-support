use config_layers::{path, Overlay};

const ENGINE: Overlay = Overlay::new("engine");

fn main() {
    let names = ["batch", "web"];
    let first = path!("agents.{}.#engine", names[0]);
    assert_eq!(first.to_string(), "agents.batch.#engine");
    let both = path!("{}.{}", names[0], String::from(names[1]));
    assert_eq!(both.to_string(), "batch.web");
}
