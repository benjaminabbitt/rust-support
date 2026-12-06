use config_layers::path;

fn main() {
    // Two `{}`, one expression.
    let _ = path!("agents.{}.{}", "batch");
}
