use std::path::Path as FilePath;

use serde::{Deserialize, Serialize};
use tidemark_files::comment::CommentSyntax;
use tidemark_files::form_check::{
    a_rename_or_a_move_keeps_unmodelled_siblings, an_edit_leaves_unmodelled_neighbours,
    an_unchanged_object_writes_the_same_bytes, creates_a_current_document_that_loads_back,
    creates_an_unversioned_document_that_loads_back, loads_and_migrates_in_memory, put, read,
    temp_fs, writes_back_with_a_backup_first, TextLoader, TextWriter,
};
use tidemark_files::mapping::Path;
use tidemark_files::{
    load, save, DocPath, Edit, FilesError, Layout, Loader, Saved, SchemaVersion, Value,
};

use super::{
    CommentMarker, ComposeExtension, K8sAnnotation, OpenApiExtension, Yaml, YamlComment, YamlSyntax,
};

const V1: &str = "# the demo's settings\ntidemark: 1\n# the a\na: 5 # five\nextra: kept\nserver:\n  port: 80\n  host: example # not ours\n";
const V3: &str = "# the demo's settings\ntidemark: 3\n# the a\nc: 5 # five\nextra: kept\nserver:\n  port: 80\n  host: example # not ours\ntags:\n  - migrated\n";

#[test]
fn yaml_loads_into_its_versions_object_and_migrates_in_memory() {
    loads_and_migrates_in_memory(Yaml::default(), V1, "/c.yaml");
}

#[test]
fn yaml_is_written_back_after_a_backup_its_comments_kept() {
    writes_back_with_a_backup_first(Yaml::default(), V1, "/c.yaml", V3);
}

const PACKAGE: &str = "# Chart.yaml-like\nname: demo\nversion: '1.0.0'   # the release\nnotes: kept\nsettings:\n  port: 80\n  host: example\nkeywords: [a, b]\n";

#[test]
fn an_unchanged_document_is_the_same_bytes() {
    an_unchanged_object_writes_the_same_bytes(Yaml::default(), PACKAGE, "/p.yaml");
}

#[test]
fn an_edit_leaves_the_unmodelled_neighbours_and_the_quotes() {
    let expected = PACKAGE
        .replace("'1.0.0'", "'2.0.0'")
        .replace("port: 80", "port: 8080");
    an_edit_leaves_unmodelled_neighbours(Yaml::default(), PACKAGE, "/p.yaml", &expected);
}

const MOVABLE: &str = "settings:\n  port: 80 # the port\n  host: h\nother:\n  keep: 1\n";

#[test]
fn a_rename_or_a_move_keeps_the_siblings() {
    a_rename_or_a_move_keeps_unmodelled_siblings(
        Yaml::default(),
        MOVABLE,
        "settings:\n  listen: 80 # the port\n  host: h\nother:\n  keep: 1\n",
        "settings:\n  host: h\nother:\n  keep: 1\n  port: 80\n",
    );
}

fn p(text: &str) -> DocPath {
    DocPath::parse(text).unwrap()
}

fn set(path: &str, value: Value) -> Edit {
    Edit::Set {
        path: p(path),
        value,
    }
}

fn s(text: &str) -> Value {
    Value::Str(text.into())
}

#[test]
fn norway_strings_stay_strings_and_quotes_follow_the_value() {
    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct Norway {
        country: String,
        version: String,
        mode: String,
        on: String,
    }
    let text = "country: no\nversion: 1.10\nmode: 0755\non: yes\n";
    let read: Norway = Yaml::default().typed_text(text).unwrap();
    assert_eq!(
        read,
        Norway {
            country: "no".into(),
            version: "1.10".into(),
            mode: "0755".into(),
            on: "yes".into()
        }
    );
    assert_eq!(Yaml::default().write_back_text(text, &read).unwrap(), text);
    let tree = Yaml::default().tree_of_text(text).unwrap();
    assert_eq!(tree.entry("country"), Some(&s("no")));
    assert_eq!(tree.entry("mode"), Some(&s("0755")));
    let apply = |edits: &[Edit]| Yaml::default().apply_text(text, edits).unwrap();
    // A plain string that would read as something else is quoted.
    assert_eq!(
        apply(&[set("country", s("off"))]),
        text.replace("no\n", "'off'\n")
    );
    assert_eq!(
        apply(&[set("version", s("1.20"))]),
        text.replace("1.10", "'1.20'")
    );
    assert_eq!(
        apply(&[set("country", s("se"))]),
        text.replace("no\n", "se\n")
    );
    let quoted = "a: \"x\" # c\nb: 'y'\nc: |\n  one\n  two\n";
    let apply = |edits: &[Edit]| Yaml::default().apply_text(quoted, edits).unwrap();
    assert_eq!(apply(&[set("a", s("z"))]), quoted.replace("\"x\"", "\"z\""));
    assert_eq!(apply(&[set("b", s("z"))]), quoted.replace("'y'", "'z'"));
    assert_eq!(
        apply(&[set("c", s("1\n2\n"))]),
        quoted.replace("one\n  two", "1\n  2")
    );
    assert!(Yaml::default()
        .no_schema()
        .typed_text::<Norway>(text)
        .is_err());
}

#[test]
fn line_ends_are_kept() {
    let text = "a: 1\r\nb:\r\n  c: x # c\r\n";
    let out = Yaml::default()
        .apply_text(
            text,
            &[
                set("b.c", s("y")),
                Edit::Insert {
                    path: p("d"),
                    value: Value::Int(2),
                },
            ],
        )
        .unwrap();
    assert_eq!(out, "a: 1\r\nb:\r\n  c: y # c\r\nd: 2\r\n");
}

#[test]
fn each_kind_of_edit_is_made_or_refused() {
    let text = "list:\n  - one\n  - two # c2\nmap: {x: 1, y: 2}\nn: 1\n";
    let apply = |edits: &[Edit]| Yaml::default().apply_text(text, edits);
    assert_eq!(apply(&[]).unwrap(), text);
    assert_eq!(
        apply(&[Edit::Remove { path: p("list[0]") }]).unwrap(),
        text.replace("  - one\n", "")
    );
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("list[0]"),
            value: s("zero")
        }])
        .unwrap(),
        text.replace("  - one\n", "  - zero\n  - one\n")
    );
    assert_eq!(
        apply(&[set("list[1]", Value::Int(2))]).unwrap(),
        text.replace("two", "2")
    );
    assert_eq!(
        apply(&[set("n", Value::Float(0.5))]).unwrap(),
        text.replace("n: 1", "n: 0.5")
    );
    assert_eq!(
        apply(&[set("n", Value::Bool(true))]).unwrap(),
        text.replace("n: 1", "n: true")
    );
    assert_eq!(
        apply(&[set("n", Value::Null)]).unwrap(),
        text.replace("n: 1", "n: null")
    );
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("map.z"),
            value: Value::Int(3)
        }])
        .unwrap(),
        text.replace("y: 2}", "y: 2, z: 3}")
    );
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("nested"),
            value: Value::Map(vec![("k".into(), Value::Seq(vec![Value::Int(1), s("no")]))])
        }])
        .unwrap(),
        format!("{text}nested:\n  k:\n    - 1\n    - \"no\"\n")
    );
    assert_eq!(
        apply(&[Edit::Move {
            from: p("n"),
            to: p("list[2]")
        }])
        .unwrap(),
        "list:\n  - one\n  - two # c2\n  - 1\nmap: {x: 1, y: 2}\n"
    );
}

#[test]
fn an_edit_of_what_the_text_lacks_or_holds_is_refused() {
    let text = "list:\n  - one\n  - two # c2\nmap: {x: 1, y: 2}\nn: 1\n";
    let apply = |edits: &[Edit]| Yaml::default().apply_text(text, edits);
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("n"),
            value: Value::Int(2)
        }]),
        Err(FilesError::PathTaken {
            edit: "insert".into(),
            path: "n".into()
        })
    );
    assert_eq!(
        apply(&[set("", Value::Null)]),
        Err(FilesError::Unsupported {
            format: "yaml".into(),
            edit: "set".into(),
            path: "".into()
        })
    );
    for edit in [
        set("absent", Value::Int(1)),
        set("list[5]", Value::Int(1)),
        Edit::Remove { path: p("absent") },
        Edit::Remove { path: p("list.k") },
        Edit::Insert {
            path: p("absent.k"),
            value: Value::Int(1),
        },
        Edit::Insert {
            path: p("list[9]"),
            value: Value::Int(1),
        },
        Edit::Rename {
            from: p("absent"),
            to: "b".into(),
        },
        Edit::Rename {
            from: p("list[0]"),
            to: "b".into(),
        },
        Edit::Move {
            from: p("absent"),
            to: p("b"),
        },
    ] {
        assert!(
            matches!(
                apply(std::slice::from_ref(&edit)),
                Err(FilesError::NoSuchPath { .. })
            ),
            "{edit:?}"
        );
    }
}

#[test]
fn malformed_text_is_refused_before_any_edit() {
    for text in [
        "a: [1\n",
        "a: 1\na: 2\n",
        "a:\n\tb: 1\n",
        "a: 1\n---\nb: 2\n",
    ] {
        assert!(
            matches!(
                Yaml::default().apply_text(text, &[set("a", Value::Int(3))]),
                Err(FilesError::Parse { .. })
            ),
            "{text}"
        );
        assert!(Yaml::default().tree_of_text(text).is_err(), "{text}");
    }
}

#[test]
fn an_empty_or_comment_only_file_is_an_empty_mapping() {
    assert_eq!(
        Yaml::default().tree_of_text("").unwrap(),
        Value::Map(Vec::new())
    );
    assert_eq!(
        Yaml::default().tree_of_text("\u{feff}# only\n\n").unwrap(),
        Value::Map(Vec::new())
    );
    #[derive(Deserialize, PartialEq, Debug, Default)]
    #[serde(default)]
    struct Defaults {
        n: u8,
    }
    assert_eq!(
        Yaml::default().typed_text::<Defaults>(""),
        Ok(Defaults::default())
    );
    let out = Yaml::default()
        .apply_text(
            "# only",
            &[Edit::Insert {
                path: p("k"),
                value: s("v"),
            }],
        )
        .unwrap();
    assert_eq!(out, "# only\nk: v\n");
    let out = Yaml::default()
        .stream()
        .apply_text(
            "",
            &[Edit::Insert {
                path: p("[0]"),
                value: Value::Map(vec![("k".into(), Value::Int(1))]),
            }],
        )
        .unwrap();
    assert_eq!(
        Yaml::default().stream().tree_of_text(&out).unwrap(),
        Value::Seq(vec![Value::Map(vec![("k".into(), Value::Int(1))])])
    );
}

const VALUES: &str = r#"# Default values for demo.
replicaCount: 1

image:
  repository: ghcr.io/acme/demo
  # Overrides the image tag whose default is the chart appVersion.
  tag: "1.4.2"
  pullPolicy: IfNotPresent

defaults: &defaults
  timeout: 30s # per request
  retries: 3

ingress:
  <<: *defaults
  enabled: false
  className: nginx

nodeSelector: {}
"#;

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Helm {
    image: Image,
    ingress: Ingress,
    defaults: Defaults,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Image {
    tag: String,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Ingress {
    enabled: bool,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Defaults {
    retries: u8,
}

#[test]
fn helm_values_are_edited_in_place_and_an_aliased_anchor_is_refused() {
    let yaml = Yaml::default();
    let mut values: Helm = yaml.typed_text(VALUES).unwrap();
    assert_eq!(yaml.write_back_text(VALUES, &values).unwrap(), VALUES);
    values.image.tag = "1.5.0".into();
    values.ingress.enabled = true;
    assert_eq!(
        yaml.write_back_text(VALUES, &values).unwrap(),
        VALUES
            .replace("\"1.4.2\"", "\"1.5.0\"")
            .replace("enabled: false", "enabled: true")
    );
    values.defaults.retries = 5;
    assert_eq!(
        yaml.write_back_text(VALUES, &values),
        Err(FilesError::AliasedAnchor {
            format: "yaml".into(),
            path: "defaults.retries".into(),
            anchor: "defaults".into()
        })
    );
    let refused = |edit: Edit| {
        matches!(
            yaml.apply_text(VALUES, &[edit]),
            Err(FilesError::AliasedAnchor { .. })
        )
    };
    assert!(refused(Edit::Remove {
        path: p("defaults")
    }));
    assert!(refused(Edit::Insert {
        path: p("defaults.extra"),
        value: Value::Int(1)
    }));
    assert!(refused(Edit::Rename {
        from: p("defaults.retries"),
        to: "tries".into()
    }));
    assert!(refused(Edit::Move {
        from: p("defaults.retries"),
        to: p("image.retries")
    }));
    assert!(!refused(Edit::Rename {
        from: p("defaults"),
        to: "base".into()
    }));
    assert!(!refused(set("ingress.className", s("traefik"))));
    // An anchor no alias repeats is any node.
    let lone = "a: &x\n  b: 1\n";
    assert_eq!(
        yaml.apply_text(lone, &[set("a.b", Value::Int(2))]).unwrap(),
        "a: &x\n  b: 2\n"
    );
    // A merged-in value is not the mapping's own.
    assert!(matches!(
        yaml.apply_text(VALUES, &[set("ingress.timeout", s("1s"))]),
        Err(FilesError::NoSuchPath { .. })
    ));
}

const MANIFEST: &str = r#"# The demo service.
apiVersion: v1
kind: Service
metadata:
  name: demo
spec:
  type: ClusterIP
---
apiVersion: apps/v1
kind: Deployment
metadata:
  name: demo
spec:
  replicas: 2 # scaled by hand
  template:
    spec:
      containers:
        - name: demo
          image: ghcr.io/acme/demo:1.4.2
"#;

#[test]
fn a_k8s_stream_is_edited_document_by_document() {
    let yaml = Yaml::default().stream();
    let tree = yaml.tree_of_text(MANIFEST).unwrap();
    assert_eq!(tree.get(&p("[1].spec.replicas")), Some(&Value::Int(2)));
    let out = yaml
        .apply_text(
            MANIFEST,
            &[
                set(
                    "[1].spec.template.spec.containers[0].image",
                    s("ghcr.io/acme/demo:1.5.0"),
                ),
                set("[1].spec.replicas", Value::Int(3)),
                Edit::Rename {
                    from: p("[0].spec.type"),
                    to: "kind".into(),
                },
            ],
        )
        .unwrap();
    assert_eq!(
        out,
        MANIFEST
            .replace("demo:1.4.2", "demo:1.5.0")
            .replace("replicas: 2", "replicas: 3")
            .replace("  type: ClusterIP", "  kind: ClusterIP")
    );
    #[derive(Deserialize, PartialEq, Debug)]
    struct Object {
        kind: String,
    }
    let objects: Vec<Object> = yaml.typed_text(MANIFEST).unwrap();
    assert_eq!(objects.len(), 2);
    assert!(matches!(
        yaml.apply_text(MANIFEST, &[set("spec", Value::Null)]),
        Err(FilesError::NoSuchPath { .. })
    ));
    assert!(matches!(
        yaml.apply_text(MANIFEST, &[set("[7].spec", Value::Null)]),
        Err(FilesError::NoSuchPath { .. })
    ));
    assert_eq!(
        YamlSyntax::stream()
            .key_offset(MANIFEST, &p("[1].spec.replicas"))
            .unwrap()
            .map(|n| &MANIFEST[n..n + 8]),
        Some("replicas")
    );
}

/// Schema 1 of a tool's settings kept in a file: `engine`, which schema 2
/// calls `runtime`; an application's own `version` is data, carried as it
/// is.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Settings {
    engine: String,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct SettingsV2 {
    runtime: String,
}

impl From<Settings> for SettingsV2 {
    fn from(old: Settings) -> SettingsV2 {
        SettingsV2 {
            runtime: old.engine,
        }
    }
}

fn registry(base: tidemark::Version) -> tidemark::Registry<SettingsV2> {
    tidemark::Registry::builder(base, base + 1)
        .forward::<Settings, SettingsV2>(base)
        .build()
        .unwrap()
}

fn migrated(at: impl SchemaVersion + 'static, text: &str) -> String {
    migrated_from(1, at, text)
}

/// `text` with no stamp (or the stamp 0), which is version 0, migrated to 1.
fn migrated_unstamped(at: impl SchemaVersion + 'static, text: &str) -> String {
    migrated_from(tidemark::UNSTAMPED, at, text)
}

fn migrated_from(base: tidemark::Version, at: impl SchemaVersion + 'static, text: &str) -> String {
    let fs = temp_fs();
    put(&fs, "/f.yaml", text);
    let layout = Layout::new(Yaml::default())
        .version_at(at)
        .at::<Settings>(base)
        .at::<SettingsV2>(base + 1)
        .step_edits(
            base,
            vec![Edit::Rename {
                from: DocPath::key("engine"),
                to: "runtime".into(),
            }],
        );
    let loaded = load(&fs, FilePath::new("/f.yaml"), &layout, &registry(base)).unwrap();
    save(
        &fs,
        loaded.path().unwrap(),
        &layout,
        &loaded,
        &registry(base),
    )
    .unwrap();
    let written = read(&fs, "/f.yaml");
    assert_eq!(layout.detect(&mut written.as_bytes()), Ok(base + 1));
    written
}

const COMPOSE: &str = "# The demo stack.\nengine: docker\nservices:\n  web:\n    image: nginx:1.25 # pinned\n    ports:\n      - \"8080:80\"\n";

#[test]
fn the_compose_and_openapi_presets_are_an_extension_key() {
    let stamped = format!("x-tidemark: 1\n{COMPOSE}");
    assert_eq!(
        migrated(ComposeExtension, &stamped),
        stamped
            .replace("engine", "runtime")
            .replace("x-tidemark: 1", "x-tidemark: 2")
    );
    assert_eq!(
        migrated_unstamped(ComposeExtension, COMPOSE),
        format!("{}x-tidemark: 1\n", COMPOSE.replace("engine", "runtime"))
    );
    let api = "openapi: 3.1.0\nengine: x\ninfo:\n  title: Demo\n  version: 1.2.3\nx-tidemark: 1\n";
    let out = migrated(OpenApiExtension, api);
    assert_eq!(
        out,
        api.replace("engine", "runtime")
            .replace("x-tidemark: 1", "x-tidemark: 2")
    );
    assert!(out.contains("version: 1.2.3"));
    assert_eq!(ComposeExtension.key(), "x-tidemark");
}

#[test]
fn the_k8s_preset_is_an_annotation_written_as_a_string() {
    let object = "apiVersion: v1\nkind: ConfigMap\nengine: x\nmetadata:\n  name: demo\n  annotations:\n    owner: me\n";
    let out = migrated_unstamped(K8sAnnotation, object);
    assert_eq!(
        out,
        object
            .replace("engine", "runtime")
            .replace("owner: me\n", "owner: me\n    tidemark.dev/schema: '1'\n")
    );
    assert_eq!(
        migrated_unstamped(
            K8sAnnotation,
            &out.replace("'1'", "'0'").replace("runtime", "engine")
        ),
        out
    );
    assert_eq!(
        K8sAnnotation.key(),
        "metadata.annotations.\"tidemark.dev/schema\""
    );
}

#[test]
fn the_comment_preset_stamps_only_its_bytes() {
    let text = "%YAML 1.2\n---\n# settings\nengine: x # which\nurl: 'http://h/#frag'\n";
    let written = migrated_unstamped(YamlComment, text);
    assert_eq!(
        written,
        format!("# tidemark: 1\n{}", text.replace("engine", "runtime"))
    );
    let next = CommentMarker::top(YamlSyntax::default()).next_to(p("url"));
    assert_eq!(
        next.restamp_text(text, 3).unwrap(),
        text.replace("#frag'", "#frag' # tidemark: 3")
    );
    assert_eq!(
        YamlSyntax::default().comments(text).unwrap(),
        [14..24, 35..42]
    );
    assert_eq!(
        YamlSyntax::default().key_offset("- a\n- b\n", &p("[1]")),
        Ok(Some(6))
    );
    assert_eq!(
        YamlSyntax::default().key_offset("a: 1\n", &p("b.c")),
        Ok(None)
    );
    assert_eq!(YamlSyntax::default().key_offset("", &p("a")), Ok(None));
    assert_eq!(YamlSyntax::stream().key_offset("a: 1\n", &p("a")), Ok(None));
}

/// A plain path edit of an application's version.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Chart {
    version: String,
}

#[test]
fn an_unstamped_chart_is_a_plain_path_edit() {
    let fs = temp_fs();
    let chart = "apiVersion: v2\nname: demo\n# bumped by the release\nversion: 0.4.1\nappVersion: \"1.4.2\"\n";
    put(&fs, "/Chart.yaml", chart);
    let (layout, registry) = Layout::unversioned::<Chart>(Yaml::default());
    let mut opened = load(&fs, FilePath::new("/Chart.yaml"), &layout, &registry).unwrap();
    opened.object.version = "0.5.0".into();
    assert!(matches!(
        save(
            &fs,
            FilePath::new("/Chart.yaml"),
            &layout,
            &opened,
            &registry
        ),
        Ok(Saved::Replaced { backup: None, .. })
    ));
    assert_eq!(read(&fs, "/Chart.yaml"), chart.replace("0.4.1", "0.5.0"));
    let _ = Path::stamp();
}

#[test]
fn a_replaced_strings_style_is_kept_only_where_it_reads_the_same() {
    let text = "a: 'y'\nb: |\n  one\n  two\nc: >\n  folded\n  text\nl:\n  - x\n";
    let apply = |path: &str, v: &str| {
        Yaml::default()
            .apply_text(text, &[set(path, s(v))])
            .unwrap()
    };
    let read = |out: &str, path: &str| {
        Yaml::default()
            .tree_of_text(out)
            .unwrap()
            .get(&p(path))
            .cloned()
    };
    let multi = apply("a", "1\n2");
    assert!(!multi.contains("a: '1"), "{multi}");
    assert_eq!(read(&multi, "a"), Some(s("1\n2")));
    assert_eq!(apply("b", "z"), text.replace("|\n  one\n  two", "z"));
    let folded = apply("c", "p\nq\n");
    assert!(folded.contains("c: >"), "{folded}");
    assert_eq!(read(&folded, "c"), Some(s("p\nq\n")));
    assert_eq!(apply("l[0]", "w"), text.replace("- x", "- w"));
    assert_eq!(Yaml::default().name(), "yaml");
    // A scalar whose text is an anchor's name is no alias of it.
    let lone = "a: &x\n  b: 1\nc: x\n";
    assert_eq!(
        Yaml::default()
            .apply_text(lone, &[set("a.b", Value::Int(2))])
            .unwrap(),
        "a: &x\n  b: 2\nc: x\n"
    );
    assert!(matches!(
        Yaml::default().apply_text("", &[set("", Value::Seq(Vec::new()))]),
        Err(FilesError::Unsupported { .. })
    ));
    let stream = Yaml::default().stream();
    let out = stream
        .apply_text(
            "# c\n",
            &[
                Edit::Insert {
                    path: p("[0]"),
                    value: Value::Map(vec![("k".into(), Value::Int(1))]),
                },
                Edit::Insert {
                    path: p("[1]"),
                    value: Value::Map(vec![("j".into(), Value::Int(2))]),
                },
            ],
        )
        .unwrap();
    assert_eq!(
        stream.tree_of_text(&out).unwrap().get(&p("[1].j")),
        Some(&Value::Int(2))
    );
}

#[test]
fn yaml_creates_a_current_document_that_loads_back() {
    creates_a_current_document_that_loads_back(
        Yaml::default(),
        "/c.yaml",
        "tidemark: 3\nc: 5\nserver:\n  port: 80\ntags:\n  - x\n  - \"y\"\n",
    );
}

#[test]
fn yaml_creates_a_file_with_no_stamp() {
    creates_an_unversioned_document_that_loads_back(
        Yaml::default(),
        "/p.yaml",
        "version: \"1.0.0\"\nsettings:\n  port: 80\n",
    );
}

/// What a layered configuration reads: keys nobody's type names, nested at
/// every depth, and a key that starts with `#`.
const UNMODELLED: &str = "engines:\n  claude:\n    env: { CLAUDE_CONFIG_DIR: /home/me/.claude }\n    auth:\n      use: subscription\n      subscription: { env: { TOKEN: \"${file:~/.secrets/t}\" } }\n      made-up-block: { deep: { deeper: [1, two, { three: 3 }] } }\nagents:\n  batch: { engine: claude, \"#odd\": kept }\n";

#[test]
fn the_tree_read_keeps_every_key_including_those_no_type_names() {
    use tidemark_files::Loader;
    #[derive(Deserialize)]
    struct OnlyEngines {
        engines: Value,
    }
    let source = Yaml::default().read(&mut UNMODELLED.as_bytes()).unwrap();
    let tree = source.tree();
    let at = |p: &str| tree.get(&DocPath::parse(p).unwrap()).cloned();
    assert_eq!(
        at("engines.claude.auth.made-up-block.deep.deeper"),
        Some(Value::Seq(vec![
            Value::Int(1),
            Value::Str("two".into()),
            Value::Map(vec![("three".into(), Value::Int(3))]),
        ]))
    );
    assert_eq!(
        at("engines.claude.auth.subscription.env.TOKEN"),
        Some(Value::Str("${file:~/.secrets/t}".into()))
    );
    assert_eq!(at("agents.batch.\"#odd\""), Some(Value::Str("kept".into())));
    let keys = |v: &Value| match v {
        Value::Map(entries) => entries.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>(),
        other => panic!("not a mapping: {other:?}"),
    };
    assert_eq!(
        keys(&at("engines.claude.auth").unwrap()),
        ["use", "subscription", "made-up-block"]
    );
    // A type that models one key does not shrink the tree the loader holds.
    let typed: OnlyEngines = Yaml::default().typed(&source).unwrap();
    assert_eq!(&typed.engines, tree.entry("engines").unwrap());
    assert!(tree.entry("agents").is_some());
}
