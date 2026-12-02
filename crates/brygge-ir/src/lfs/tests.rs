//! RFC 023 D-7's level-1 grammar table, one named test per row, plus the spec's own example byte for
//! byte.

use super::is_pointer;

#[test]
fn accepts_the_spec_example_byte_for_byte() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\n\
oid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\n\
size 12345\n";
    assert!(is_pointer(pointer));
}

#[test]
fn accepts_the_hawser_version_line() {
    let pointer = b"version https://hawser.github.com/spec/v1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 1\n";
    assert!(is_pointer(pointer));
}

#[test]
fn accepts_an_extension_key_before_oid_and_one_after_size() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\na-pre value1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 1\nz-post value2\n";
    assert!(is_pointer(pointer));
}

#[test]
fn accepts_a_pointer_of_exactly_1023_bytes() {
    let header = format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 12345\n",
        "a".repeat(64)
    );
    let (prefix, suffix) = ("zpad ", "\n");
    let pad_len = 1023 - header.len() - prefix.len() - suffix.len();
    let pointer = format!("{header}{prefix}{}{suffix}", "x".repeat(pad_len));
    assert_eq!(pointer.len(), 1023);
    assert!(is_pointer(pointer.as_bytes()));
}

#[test]
fn accepts_size_0() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 0\n";
    assert!(is_pointer(pointer));
}

#[test]
fn refuses_an_empty_blob() {
    assert!(!is_pointer(b""));
}

#[test]
fn refuses_a_pointer_of_1024_bytes() {
    let header = format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 12345\n",
        "a".repeat(64)
    );
    let (prefix, suffix) = ("zpad ", "\n");
    let pad_len = 1024 - header.len() - prefix.len() - suffix.len();
    let pointer = format!("{header}{prefix}{}{suffix}", "x".repeat(pad_len));
    assert_eq!(pointer.len(), 1024);
    assert!(!is_pointer(pointer.as_bytes()));
}

#[test]
fn refuses_crlf_line_endings() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\r\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\r\nsize 1\r\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_a_missing_final_newline() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 1";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_an_empty_line() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\n\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 1\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_two_spaces_between_key_and_value() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid  sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 1\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_an_uppercase_key() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\nOid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 1\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_unsorted_keys() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\nsize 1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_a_duplicate_key() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\noid sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\nsize 1\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_a_missing_oid() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\nsize 1\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_a_missing_size() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_uppercase_hex_in_oid() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\nsize 1\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_63_hex_characters() {
    let pointer = format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 1\n",
        "a".repeat(63)
    );
    assert!(!is_pointer(pointer.as_bytes()));
}

#[test]
fn refuses_65_hex_characters() {
    let pointer = format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 1\n",
        "a".repeat(65)
    );
    assert!(!is_pointer(pointer.as_bytes()));
}

#[test]
fn refuses_sha1() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha1:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 1\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_a_leading_zero_in_size() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 01\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_a_size_over_u64() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 99999999999999999999\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn refuses_non_utf8_bytes() {
    let mut pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:".to_vec();
    pointer.push(0xFF);
    pointer.extend_from_slice(b"\nsize 1\n");
    assert!(!is_pointer(&pointer));
}

#[test]
fn refuses_any_other_version_line() {
    let pointer = b"version https://example.com/other/spec/v1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 1\n";
    assert!(!is_pointer(pointer));
}

#[test]
fn a_second_version_key_is_refused() {
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 1\nversion extra\n";
    assert!(!is_pointer(pointer));
}
