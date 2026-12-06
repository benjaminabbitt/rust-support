use config_layers::path;

fn main() {
    let literal = path!("agents.batch[0]");
    assert_eq!(literal.to_string(), "agents.batch[0]");
    let root = path!("");
    assert_eq!(root.to_string(), "");
    let braces = path!("a{{b}}");
    assert_eq!(braces.to_string(), "\"a{b}\"");
}
