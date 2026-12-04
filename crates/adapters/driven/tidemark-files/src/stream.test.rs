use std::io::{self, Read, Write};

use super::{read_text, write_text};
use crate::FilesError;

struct Broken;

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("cut"))
    }
}

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("full"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_stream_is_read_to_its_end_as_text() {
    assert_eq!(read_text(&mut "a: 1\n".as_bytes()), Ok("a: 1\n".into()));
    assert_eq!(read_text(&mut "".as_bytes()), Ok(String::new()));
}

#[test]
fn a_stream_that_is_not_text_is_a_typed_error() {
    assert!(matches!(
        read_text(&mut [0xff_u8, 0xfe].as_slice()),
        Err(FilesError::NotUtf8 { .. })
    ));
}

#[test]
fn a_stream_that_fails_is_a_typed_error() {
    assert_eq!(
        read_text(&mut Broken),
        Err(FilesError::Input {
            ext_err_txt: "cut".into()
        })
    );
}

#[test]
fn text_is_written_whole_and_a_failing_stream_is_a_typed_error() {
    let mut out = Vec::new();
    write_text(&mut out, "a = 1\n").unwrap();
    assert_eq!(out, b"a = 1\n");
    assert_eq!(
        write_text(&mut Broken, "x"),
        Err(FilesError::Output {
            ext_err_txt: "full".into()
        })
    );
}
