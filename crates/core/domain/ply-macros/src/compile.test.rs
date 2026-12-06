//! The cases `path!` is held to by the compiler itself: what must compile
//! and run (`tests/ui/pass`), and what must not, with the error rustc
//! gives (`tests/ui/fail`, each beside its `.stderr`).

#[test]
fn the_cases_compile_or_are_refused_as_written() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/pass/*.rs");
    cases.compile_fail("tests/ui/fail/*.rs");
}
