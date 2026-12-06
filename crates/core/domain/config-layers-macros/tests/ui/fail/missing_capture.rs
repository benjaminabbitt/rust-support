use config_layers::path;

fn main() {
    let name = "batch";
    // `missing` is no variable in scope.
    let _ = path!("agents.{missing}.env");
    let _ = name;
}
