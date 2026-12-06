use super::{Overlay, Path, USED};

const ENV: Overlay = Overlay::new("env");

#[test]
fn a_key_is_one_whole_key_whatever_it_holds() {
    let name = "a.b";
    let path = Path::root().key("agents").key(name).overlay(ENV);
    assert_eq!(path.to_string(), "agents.\"a.b\".#env");
    assert_eq!(path.as_doc_path().segments().len(), 3);
}

#[test]
fn a_path_built_is_the_path_parsed_from_its_text() {
    let built = Path::root()
        .key("agents")
        .key("batch")
        .overlay(ENV)
        .index(0);
    assert_eq!(Path::parse("agents.batch.#env[0]").unwrap(), built);
    assert_eq!(built.to_string(), "agents.batch.#env[0]");
}

#[test]
fn a_key_that_starts_with_a_hash_is_not_a_virtual_segment() {
    let key = Path::root().key("#env");
    assert_eq!(key.to_string(), "\"#env\"");
    assert_ne!(key, Path::root().overlay(ENV));
}

#[test]
fn the_built_in_overlay_is_named_used() {
    assert_eq!(USED.name(), "used");
    assert_eq!(Path::root().overlay(USED).to_string(), "#used");
}

#[test]
fn text_that_is_not_a_path_is_refused_by_doc_path() {
    assert_eq!(
        Path::parse("a.#").unwrap_err().to_string(),
        "doc-path-empty-virtual path=a.# at=2"
    );
}
