use config_layers::{path, Overlay};

const ENV: Overlay = Overlay::new("env");

fn main() {
    // `#evn` is a misspelling of `#env`: there is no const EVN in scope.
    let _ = path!("agents.batch.#evn");
    let _ = ENV;
}
