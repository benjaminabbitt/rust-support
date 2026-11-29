use super::OccurrenceId;
use crate::OccurrenceError;

const MS: u64 = 0x0123_4567_89ab;

#[test]
fn test_v7_parts_lay_out_time_version_rand_a_variant_rand_b() {
    let id = OccurrenceId::from_v7_parts(MS, 0xabc, 0x2bcd_ef01_2345_6789).unwrap();
    assert_eq!(
        id.as_bytes(),
        &[
            0x01, 0x23, 0x45, 0x67, 0x89, 0xab, // unix_ts_ms
            0x7a, 0xbc, // version 7, rand_a
            0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, // variant 10, rand_b
        ]
    );
}

#[test]
fn test_v7_parts_read_back_their_time() {
    let id = OccurrenceId::from_v7_parts(MS, 1, 2).unwrap();
    assert_eq!(id.unix_ms(), MS);
}

#[test]
fn test_v7_parts_refuse_a_time_wider_than_48_bits() {
    let err = OccurrenceId::from_v7_parts(1 << 48, 0, 0).unwrap_err();
    assert!(matches!(
        err,
        OccurrenceError::FieldOutOfRange {
            field: "unix_ms",
            bits: 48,
            ..
        }
    ));
    assert!(OccurrenceId::from_v7_parts((1 << 48) - 1, 0, 0).is_ok());
}

#[test]
fn test_v7_parts_refuse_rand_a_wider_than_12_bits() {
    let err = OccurrenceId::from_v7_parts(0, 1 << 12, 0).unwrap_err();
    assert!(matches!(
        err,
        OccurrenceError::FieldOutOfRange {
            field: "rand_a",
            bits: 12,
            ..
        }
    ));
    assert!(OccurrenceId::from_v7_parts(0, (1 << 12) - 1, 0).is_ok());
}

#[test]
fn test_v7_parts_refuse_rand_b_wider_than_62_bits() {
    let err = OccurrenceId::from_v7_parts(0, 0, 1 << 62).unwrap_err();
    assert!(matches!(
        err,
        OccurrenceError::FieldOutOfRange {
            field: "rand_b",
            bits: 62,
            ..
        }
    ));
    assert!(OccurrenceId::from_v7_parts(0, 0, (1 << 62) - 1).is_ok());
}

#[test]
fn test_display_is_lowercase_8_4_4_4_12() {
    let id = OccurrenceId::from_v7_parts(MS, 0xabc, 0x2bcd_ef01_2345_6789).unwrap();
    assert_eq!(id.to_string(), "01234567-89ab-7abc-abcd-ef0123456789");
}

#[test]
fn test_display_then_parse_is_the_same_id() {
    let id = OccurrenceId::from_v7_parts(MS, 0x123, 0x0123_4567_89ab_cdef).unwrap();
    assert_eq!(id.to_string().parse::<OccurrenceId>().unwrap(), id);
}

#[test]
fn test_parse_reads_upper_case_and_displays_lower() {
    let id: OccurrenceId = "01234567-89AB-7ABC-ABCD-EF0123456789".parse().unwrap();
    assert_eq!(id.to_string(), "01234567-89ab-7abc-abcd-ef0123456789");
}

#[test]
fn test_from_bytes_refuses_a_version_that_is_not_7() {
    let mut bytes = *OccurrenceId::from_v7_parts(MS, 0, 0).unwrap().as_bytes();
    bytes[6] = 0x40 | (bytes[6] & 0x0f);
    let err = OccurrenceId::from_bytes(bytes).unwrap_err();
    assert!(matches!(
        err,
        OccurrenceError::NotV7 {
            version: 4,
            ref variant,
            ..
        } if variant == "10"
    ));
}

#[test]
fn test_from_bytes_refuses_a_variant_that_is_not_10() {
    let mut bytes = *OccurrenceId::from_v7_parts(MS, 0, 0).unwrap().as_bytes();
    bytes[8] = 0xc0 | (bytes[8] & 0x3f);
    let err = OccurrenceId::from_bytes(bytes).unwrap_err();
    assert!(matches!(
        err,
        OccurrenceError::NotV7 {
            version: 7,
            ref variant,
            ..
        } if variant == "11"
    ));
}

#[test]
fn test_from_bytes_accepts_what_from_v7_parts_made() {
    let id = OccurrenceId::from_v7_parts(MS, 5, 6).unwrap();
    assert_eq!(OccurrenceId::from_bytes(*id.as_bytes()).unwrap(), id);
}

#[test]
fn test_parse_refuses_a_uuid_of_another_version() {
    let err = "f81d4fae-7dec-11d0-a765-00a0c91e6bf6"
        .parse::<OccurrenceId>()
        .unwrap_err();
    assert!(matches!(err, OccurrenceError::NotV7 { version: 1, .. }));
}

#[test]
fn test_parse_refuses_text_that_is_not_8_4_4_4_12_hex() {
    for text in [
        "",
        "01234567-89ab-7abc-abcd-ef012345678",
        "01234567-89ab-7abc-abcd-ef01234567890",
        "0123456789ab-7abc-abcd-ef0123456789-",
        "01234567-89ab-7abc-abcd-ef01234567zz",
        "01234567_89ab_7abc_abcd_ef0123456789",
        "{01234567-89ab-7abc-abcd-ef0123456789}",
    ] {
        let err = text.parse::<OccurrenceId>().unwrap_err();
        assert!(
            matches!(err, OccurrenceError::BadUuid { text: ref t } if t == text),
            "{text}: {err:?}"
        );
    }
}

#[test]
fn test_ids_made_in_time_order_sort_in_that_order() {
    let a = OccurrenceId::from_v7_parts(MS, 0, 0).unwrap();
    let b = OccurrenceId::from_v7_parts(MS, 0, 1).unwrap();
    let c = OccurrenceId::from_v7_parts(MS + 1, 0, 0).unwrap();
    assert!(a < b && b < c);
}
