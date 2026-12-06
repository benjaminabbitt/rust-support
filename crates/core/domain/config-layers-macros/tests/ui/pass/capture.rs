use config_layers::{path, Overlay};

const ENV: Overlay = Overlay::new("env");

fn main() {
    let name = "batch";
    let plain = path!("agents.{name}.#env");
    assert_eq!(plain.to_string(), "agents.batch.#env");

    // A name holding a dot is one whole key: it cannot split the path.
    let dotted = "a.b";
    let whole = path!("agents.{dotted}.#env");
    assert_eq!(whole.to_string(), "agents.\"a.b\".#env");
    assert_eq!(whole.as_doc_path().segments().len(), 3);
}
