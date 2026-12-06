use coded_diagnostic::{code, Diagnostic};
use tidemark_files::Value;

use crate::{path, Graph, Overlay, PlyError};

const ENGINE: Overlay = Overlay::new("engine");
const ENV: Overlay = Overlay::new("env");

fn empty() -> Value {
    Value::Map(Vec::new())
}

fn refused(builder: crate::GraphBuilder) -> PlyError {
    match builder.build() {
        Ok(_) => panic!("the graph was built"),
        Err(e) => e,
    }
}

#[test]
fn a_stack_naming_an_unregistered_overlay_is_refused_by_code() {
    let err = refused(
        Graph::builder()
            .layer("only", empty())
            .overlay(ENV)
            .at(path!("agents.*"))
            .stack([path!("#engine.env")]),
    );
    assert_eq!(err.code(), code!("unregistered-overlay"));
    assert_eq!(
        err,
        PlyError::UnregisteredOverlay {
            overlay: "env".into(),
            named: "engine".into()
        }
    );
}

#[test]
fn a_stack_may_name_the_built_in_used_and_a_registered_overlay() {
    let built = Graph::builder()
        .layer("only", empty())
        .overlay(ENGINE)
        .at(path!("agents.*"))
        .base_from_key(path!("engine"), path!("engines"))
        .overlay(ENV)
        .at(path!("agents.*"))
        .stack([path!("#engine.env"), path!("#engine.auth.#used.env")])
        .build();
    assert!(built.is_ok());
}

#[test]
fn an_overlay_registered_twice_is_refused_by_code() {
    let err = refused(
        Graph::builder()
            .layer("only", empty())
            .overlay(ENGINE)
            .at(path!("agents.*"))
            .base_from_key(path!("engine"), path!("engines"))
            .overlay(ENGINE)
            .at(path!("jobs.*"))
            .base_from_key(path!("engine"), path!("engines")),
    );
    assert_eq!(err.code(), code!("duplicate-overlay"));
    assert_eq!(
        err,
        PlyError::DuplicateOverlay {
            overlay: "engine".into()
        }
    );
}

#[test]
fn a_placement_with_an_index_or_a_virtual_segment_is_refused_by_code() {
    for at in [path!("agents[0]"), path!("agents.#engine")] {
        let err = refused(
            Graph::builder()
                .layer("only", empty())
                .overlay(ENV)
                .at(at)
                .stack([path!("env")]),
        );
        assert_eq!(err.code(), code!("bad-at"));
    }
}

#[test]
fn the_built_in_used_cannot_be_registered_again() {
    let err = refused(
        Graph::builder()
            .layer("only", empty())
            .overlay(crate::USED)
            .at(path!("agents.*"))
            .stack([path!("env")]),
    );
    assert_eq!(err.code(), code!("duplicate-overlay"));
}

#[test]
fn a_stack_naming_an_overlay_registered_after_it_is_refused_by_code() {
    let err = refused(
        Graph::builder()
            .layer("only", empty())
            .overlay(ENV)
            .at(path!("agents.*"))
            .stack([path!("#engine.env")])
            .overlay(ENGINE)
            .at(path!("agents.*"))
            .base_from_key(path!("engine"), path!("engines")),
    );
    assert_eq!(err.code(), code!("overlay-registered-later"));
    assert_eq!(
        err,
        PlyError::OverlayRegisteredLater {
            overlay: "env".into(),
            named: "engine".into()
        }
    );
}

#[test]
fn a_stack_naming_its_own_overlay_is_refused_by_the_same_code() {
    let err = refused(
        Graph::builder()
            .layer("only", empty())
            .overlay(ENV)
            .at(path!("agents.*"))
            .stack([path!("#env.k")]),
    );
    assert_eq!(err.code(), code!("overlay-registered-later"));
}
