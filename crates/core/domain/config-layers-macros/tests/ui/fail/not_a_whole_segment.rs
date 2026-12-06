use config_layers::path;

fn main() {
    let name = "batch";
    // A capture is a whole key, not a piece of one.
    let _ = path!("agents.x{name}");
}
