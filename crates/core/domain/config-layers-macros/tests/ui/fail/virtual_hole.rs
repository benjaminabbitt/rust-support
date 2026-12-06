use config_layers::path;

fn main() {
    let name = "env";
    // An overlay is named in the code, never captured.
    let _ = path!("agents.batch.#{name}");
    let _ = name;
}
