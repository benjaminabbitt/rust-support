use config_layers::path;

fn main() {
    let name = "batch";
    // The fault is at byte 14 of the literal, whatever `{name}` holds.
    let _ = path!("agents.{name}..env");
    let _ = name;
}
