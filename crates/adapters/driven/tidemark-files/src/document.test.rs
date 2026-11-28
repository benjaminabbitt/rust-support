use std::path::Path;

use file_system::Fs;

use super::{open, save, Saved};
use crate::form_check::{put, read, temp_fs, Package};
use crate::json_form::Json;
use crate::FilesError;

const TEXT: &str = "{\n  \"version\": \"1.0.0\",\n  \"settings\": {\n    \"port\": 80,\n    \"host\": \"h\"\n  },\n  \"notes\": \"kept\"\n}\n";

#[test]
fn a_file_is_opened_as_a_type_and_saved_with_only_its_change() {
    let fs = temp_fs();
    put(&fs, "/p.json", TEXT);
    let mut opened = open::<_, Package>(&fs, &Json, Path::new("/p.json")).unwrap();
    assert_eq!(opened.path(), Path::new("/p.json"));
    assert_eq!(opened.original(), TEXT);
    assert_eq!(opened.object.notes, None);
    assert_eq!(save(&fs, &Json, &opened), Ok(Saved::Unchanged));
    opened.object.version = "1.1.0".into();
    assert_eq!(save(&fs, &Json, &opened), Ok(Saved::Replaced));
    assert_eq!(read(&fs, "/p.json"), TEXT.replace("1.0.0", "1.1.0"));
    assert!(!fs.exists(Path::new("/p.json.pre-1")).unwrap());
}

#[test]
fn a_save_refuses_a_file_changed_since_it_was_read() {
    let fs = temp_fs();
    put(&fs, "/p.json", TEXT);
    let mut opened = open::<_, Package>(&fs, &Json, Path::new("/p.json")).unwrap();
    put(&fs, "/p.json", &TEXT.replace("80", "81"));
    opened.object.version = "2".into();
    assert_eq!(
        save(&fs, &Json, &opened),
        Err(FilesError::ChangedSinceRead {
            path: "/p.json".into()
        })
    );
}

#[test]
fn an_object_that_would_not_read_back_is_not_saved() {
    let fs = temp_fs();
    put(&fs, "/p.json", TEXT);
    let mut opened = open::<_, Package>(&fs, &Json, Path::new("/p.json")).unwrap();
    opened.object.notes = Some("only in memory".into());
    opened.object.version = "2".into();
    assert_eq!(
        save(&fs, &Json, &opened),
        Err(FilesError::NotRoundTrip {
            format: "json".into()
        })
    );
    assert_eq!(read(&fs, "/p.json"), TEXT);
}

#[test]
fn open_says_why_a_file_does_not_open() {
    let fs = temp_fs();
    assert!(matches!(
        open::<_, Package>(&fs, &Json, Path::new("/missing")),
        Err(FilesError::Read { .. })
    ));
    fs.write_atomic(
        Path::new("/bad"),
        &[0xff, 0xfe],
        file_system::Perms::Exact(os::Mode::PRIVATE_FILE),
    )
    .unwrap();
    assert!(matches!(
        open::<_, Package>(&fs, &Json, Path::new("/bad")),
        Err(FilesError::Read { .. })
    ));
    put(&fs, "/p.json", "{}");
    assert!(matches!(
        open::<_, Package>(&fs, &Json, Path::new("/p.json")),
        Err(FilesError::Parse { .. })
    ));
}
