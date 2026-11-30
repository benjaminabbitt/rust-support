//! Choosing a format.

use super::Format;

crate::english_for!(&[crate::EN_US.1]);

#[test]
fn test_json_wins_then_the_format_asked_then_the_terminal() {
    use Format::{Json, Text};
    for (json, asked, terminal, chosen) in [
        (true, Some(Text), true, Json),
        (true, None, true, Json),
        (false, Some(Json), true, Json),
        (false, Some(Text), false, Text),
        (false, None, true, Text),
        (false, None, false, Json),
    ] {
        assert_eq!(
            Format::choose(json, asked, terminal),
            chosen,
            "json {json}, asked {asked:?}, terminal {terminal}"
        );
    }
}

#[test]
fn test_a_format_is_named_text_or_json() {
    assert_eq!("text".parse(), Ok(Format::Text));
    assert_eq!("json".parse(), Ok(Format::Json));
    let unknown = "xml".parse::<Format>().unwrap_err();
    assert_eq!(unknown.value, "xml");
    #[cfg(not(feature = "yaml"))]
    assert_eq!(
        unknown.english(),
        "the format xml is not one of text or json"
    );
    #[cfg(feature = "yaml")]
    assert_eq!(
        unknown.english(),
        "the format xml is not one of text, json or yaml"
    );
}

#[cfg(not(feature = "yaml"))]
#[test]
fn test_without_the_yaml_feature_yaml_is_not_a_format() {
    assert!("yaml".parse::<Format>().is_err());
    assert_eq!(Format::names(), ["text", "json"]);
}

#[cfg(feature = "yaml")]
#[test]
fn test_with_the_yaml_feature_yaml_is_a_structured_format() {
    assert_eq!("yaml".parse(), Ok(Format::Yaml));
    assert_eq!(Format::names(), ["text", "json", "yaml"]);
    assert!(Format::Yaml.structured());
}

#[test]
fn test_every_format_but_text_is_structured() {
    assert!(!Format::Text.structured());
    assert!(Format::Json.structured());
}

#[test]
fn test_every_listed_name_parses_to_a_format_that_names_itself() {
    for name in Format::names() {
        let format = name.parse::<Format>().expect("a format");
        assert_eq!(format.name(), *name);
    }
}

fn sniffed(args: &[&str], tty: bool) -> Format {
    Format::sniff(args, "--format", tty)
}

#[test]
fn test_sniff_reads_the_flag_with_a_space_or_an_equals_sign() {
    assert_eq!(sniffed(&["p", "--format", "text"], false), Format::Text);
    assert_eq!(sniffed(&["p", "--format=json"], true), Format::Json);
}

#[test]
fn test_sniff_takes_the_last_flag_that_names_a_format() {
    assert_eq!(
        sniffed(&["p", "--format=json", "--format", "text"], false),
        Format::Text
    );
    // The last one is not a format: the one before it is.
    assert_eq!(
        sniffed(&["p", "--format", "text", "--format=nonsense"], false),
        Format::Text
    );
}

#[test]
fn test_sniff_falls_back_to_the_terminal_choice() {
    assert_eq!(sniffed(&["p", "run"], true), Format::Text);
    assert_eq!(sniffed(&["p", "run"], false), Format::Json);
    assert_eq!(sniffed(&["p", "--format"], true), Format::Text);
    assert_eq!(sniffed(&[] as &[&str], false), Format::Json);
}

#[test]
fn test_sniff_ignores_what_follows_a_bare_double_dash() {
    assert_eq!(sniffed(&["p", "--", "--format=text"], false), Format::Json);
    assert_eq!(
        sniffed(&["p", "--format=text", "--", "--format=json"], false),
        Format::Text
    );
}

#[test]
fn test_sniff_reads_the_flag_it_is_given() {
    let args = ["p", "--output=text", "--format=json"];
    assert_eq!(Format::sniff(&args, "--output", false), Format::Text);
}

#[test]
fn test_sniff_takes_os_strings() {
    let args = [std::ffi::OsString::from("p"), "--format=text".into()];
    assert_eq!(Format::sniff(&args, "--format", false), Format::Text);
}
