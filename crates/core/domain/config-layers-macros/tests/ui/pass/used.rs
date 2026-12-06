use config_layers::path;

fn main() {
    let used = path!("engines.claude.auth.#used.env");
    assert_eq!(used.to_string(), "engines.claude.auth.#used.env");
    let name = "claude";
    let chained = path!("engines.{name}.auth.#used");
    assert_eq!(chained.to_string(), "engines.claude.auth.#used");
}
