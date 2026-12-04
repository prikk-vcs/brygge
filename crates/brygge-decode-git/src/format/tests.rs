//! Level 1 (RFC 024 D-7): the gate is a function of the `config` bytes alone (plus the promisor-pack
//! flag), so every row of D-2's table, and D-1's version rule, is a test with no `git` process.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::io::Write as _;

use super::{
    R_COMPAT, R_NOVALUE, R_OBJECTFORMAT, R_OBJECTSTORAGE, R_REFSTORAGE, R_UNKNOWN, R_V1_UNDER_V0,
    R_VERSION, check, read,
};
use crate::Error;
use crate::floor;

fn ok(config: &str) -> bool {
    check(Some(config.as_bytes()), false).is_ok()
}

fn promisor(config: &str) -> bool {
    check(Some(config.as_bytes()), false)
        .expect("expected Ok")
        .promisor
}

fn unsupported(config: &str) -> (String, String) {
    match check(Some(config.as_bytes()), false) {
        Err(Error::UnsupportedFormat { what, reason }) => (what, reason),
        other => panic!("expected Err(UnsupportedFormat {{ .. }}), got {other:?}"),
    }
}

fn assert_unsupported(config: &str, want_what: &str, want_reason: &str) {
    let (what, reason) = unsupported(config);
    assert_eq!(what, want_what, "config: {config:?}");
    assert_eq!(reason, want_reason, "config: {config:?}");
}

fn assert_floor_refusal(config: &str, want_feature: &str) {
    match check(Some(config.as_bytes()), false) {
        Err(Error::FloorRefusal { feature, .. }) => assert_eq!(feature, want_feature),
        other => panic!("expected Err(FloorRefusal {{ .. }}), got {other:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// Always-honoured extensions (any version, any value or none).

#[test]
fn noop_is_read_at_any_version() {
    assert!(ok(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tnoop = true\n"
    ));
    assert!(ok(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tnoop = true\n"
    ));
    assert!(ok(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tnoop\n"
    ));
}

#[test]
fn precious_objects_is_read_at_any_version() {
    assert!(ok(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tpreciousObjects = true\n"
    ));
    assert!(ok(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tpreciousObjects\n"
    ));
}

#[test]
fn worktree_config_is_read_at_any_version() {
    assert!(ok(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tworktreeConfig = true\n"
    ));
    assert!(ok(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tworktreeConfig\n"
    ));
}

// ---------------------------------------------------------------------------------------------
// partialClone: any version, any value (including empty) is read and sets promisor; no value refuses.

#[test]
fn partial_clone_with_a_value_is_read_and_sets_promisor() {
    assert!(promisor(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tpartialClone = origin\n"
    ));
}

#[test]
fn partial_clone_with_an_empty_value_is_read_and_sets_promisor() {
    assert!(promisor(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tpartialClone =\n"
    ));
}

#[test]
fn partial_clone_with_no_value_is_refused() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tpartialClone\n",
        "extensions.partialClone",
        R_NOVALUE,
    );
}

// ---------------------------------------------------------------------------------------------
// Version-1-only names, read at version 1, refused at version 0.

#[test]
fn version_1_only_names_are_read_at_version_1() {
    for name in ["noop-v1", "relativeWorktrees", "submodulePathConfig"] {
        let config = format!("[core]\n\trepositoryformatversion = 1\n[extensions]\n\t{name} = x\n");
        assert!(ok(&config), "{name} at version 1");
        let config = format!("[core]\n\trepositoryformatversion = 1\n[extensions]\n\t{name}\n");
        assert!(ok(&config), "{name} at version 1, no value");
    }
}

#[test]
fn version_1_only_names_are_refused_at_version_0() {
    for name in ["noop-v1", "relativeWorktrees", "submodulePathConfig"] {
        let config = format!("[core]\n\trepositoryformatversion = 0\n[extensions]\n\t{name} = x\n");
        assert_unsupported(&config, &format!("extensions.{name} = x"), R_V1_UNDER_V0);
    }
}

// ---------------------------------------------------------------------------------------------
// objectFormat: version 1 only.

#[test]
fn object_format_sha1_is_read_at_version_1() {
    assert!(ok(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectFormat = sha1\n"
    ));
    assert!(ok(
        "[Extensions]\n\tobjectFormat = SHA1\n[core]\n\trepositoryformatversion = 1\n"
    ));
}

#[test]
fn object_format_sha256_is_a_floor_refusal_at_version_1() {
    assert_floor_refusal(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectFormat = sha256\n",
        floor::SHA256_OBJECT_FORMAT,
    );
}

#[test]
fn object_format_other_value_is_refused_at_version_1() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectFormat = blake3\n",
        "extensions.objectFormat = blake3",
        R_OBJECTFORMAT,
    );
}

#[test]
fn object_format_no_value_is_refused_at_version_1() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectFormat\n",
        "extensions.objectFormat",
        R_NOVALUE,
    );
}

#[test]
fn object_format_is_refused_under_version_0_whatever_its_value() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tobjectFormat = sha256\n",
        "extensions.objectFormat = sha256",
        R_V1_UNDER_V0,
    );
}

// ---------------------------------------------------------------------------------------------
// refStorage / objectStorage: version 1 only, exactly `files` is read.

#[test]
fn ref_storage_files_is_read_at_version_1() {
    assert!(ok(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\trefStorage = files\n"
    ));
}

#[test]
fn ref_storage_other_value_is_refused_at_version_1() {
    assert_unsupported(
        "[Extensions]\n\tRefStorage = reftable\n[core]\n\trepositoryformatversion = 1\n",
        "extensions.RefStorage = reftable",
        R_REFSTORAGE,
    );
}

#[test]
fn ref_storage_is_refused_under_version_0() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\trefStorage = files\n",
        "extensions.refStorage = files",
        R_V1_UNDER_V0,
    );
}

#[test]
fn object_storage_files_is_read_at_version_1() {
    assert!(ok(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectStorage = files\n"
    ));
}

#[test]
fn object_storage_other_value_is_refused_at_version_1() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectStorage = reftable\n",
        "extensions.objectStorage = reftable",
        R_OBJECTSTORAGE,
    );
}

// ---------------------------------------------------------------------------------------------
// compatObjectFormat: version 1 only, any value is refused.

#[test]
fn compat_object_format_any_value_is_refused_at_version_1() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tcompatObjectFormat = sha256\n",
        "extensions.compatObjectFormat = sha256",
        R_COMPAT,
    );
}

#[test]
fn compat_object_format_no_value_is_refused_at_version_1() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tcompatObjectFormat\n",
        "extensions.compatObjectFormat",
        R_NOVALUE,
    );
}

#[test]
fn compat_object_format_is_refused_under_version_0() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tcompatObjectFormat = sha256\n",
        "extensions.compatObjectFormat = sha256",
        R_V1_UNDER_V0,
    );
}

// ---------------------------------------------------------------------------------------------
// Unknown extensions.

#[test]
fn unknown_extension_is_refused_at_version_1() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tbryggeTestUnknown = true\n",
        "extensions.bryggeTestUnknown = true",
        R_UNKNOWN,
    );
}

#[test]
fn unknown_extension_is_read_at_version_0() {
    assert!(ok(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tbryggeTestUnknown = true\n"
    ));
}

#[test]
fn a_subsection_is_unknown_at_version_1() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions \"refstorage\"]\n\tfiles = x\n",
        "extensions.refstorage.files = x",
        R_UNKNOWN,
    );
}

#[test]
fn a_subsection_is_read_at_version_0() {
    assert!(ok(
        "[core]\n\trepositoryformatversion = 0\n[extensions \"refstorage\"]\n\tfiles = x\n"
    ));
}

// ---------------------------------------------------------------------------------------------
// Two occurrences of the same key.

#[test]
fn two_occurrences_files_then_reftable_are_refused() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\trefStorage = files\n\trefStorage = reftable\n",
        "extensions.refStorage = reftable",
        R_REFSTORAGE,
    );
}

#[test]
fn two_occurrences_reftable_then_files_are_refused() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\trefStorage = reftable\n\trefStorage = files\n",
        "extensions.refStorage = reftable",
        R_REFSTORAGE,
    );
}

// ---------------------------------------------------------------------------------------------
// Review 243 R-1: no value is judged per occurrence, and occurrences are judged in true file order.

#[test]
fn an_implicit_occurrence_then_a_valued_one_of_the_same_key_is_refused_by_the_first() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tpartialClone\n\tpartialClone = origin\n",
        "extensions.partialClone",
        R_NOVALUE,
    );
}

#[test]
fn an_implicit_version_then_a_valued_one_is_refused_by_the_first() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion\n\trepositoryformatversion = 0\n",
        "core.repositoryFormatVersion",
        R_VERSION,
    );
}

#[test]
fn an_unknown_key_between_two_refstorage_occurrences_is_named_first() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\trefStorage = files\n\tbryggeX = 1\n\
         \trefStorage = reftable\n",
        "extensions.bryggeX = 1",
        R_UNKNOWN,
    );
}

#[test]
fn a_quoted_ref_storage_value_is_read_at_version_1() {
    assert!(ok(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\trefStorage = \"files\"\n"
    ));
}

#[test]
fn a_line_continued_ref_storage_value_is_read_at_version_1() {
    assert!(ok(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\trefStorage = fi\\\nles\n"
    ));
}

#[test]
fn ref_storage_with_no_value_is_refused_at_version_1() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\trefStorage\n",
        "extensions.refStorage",
        R_NOVALUE,
    );
}

#[test]
fn object_storage_with_no_value_is_refused_at_version_1() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectStorage\n",
        "extensions.objectStorage",
        R_NOVALUE,
    );
}

#[test]
fn object_format_with_an_empty_value_is_refused_at_version_1() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectFormat =\n",
        "extensions.objectFormat = ",
        R_OBJECTFORMAT,
    );
}

// ---------------------------------------------------------------------------------------------
// The version.

#[test]
fn version_0_1_and_absent_are_read() {
    assert!(ok("[core]\n\trepositoryformatversion = 0\n"));
    assert!(ok("[core]\n\trepositoryformatversion = 1\n"));
    assert!(ok("[core]\n\tbare = false\n"));
    assert!(ok(""));
}

#[test]
fn every_other_version_string_is_refused() {
    for bad in ["2", "-1", "0x1", "1k", ""] {
        let config = format!("[core]\n\trepositoryformatversion = {bad}\n");
        assert_unsupported(
            &config,
            &format!("core.repositoryFormatVersion = {bad}"),
            R_VERSION,
        );
    }
}

#[test]
fn a_version_key_with_no_value_is_refused() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion\n",
        "core.repositoryFormatVersion",
        R_VERSION,
    );
}

#[test]
fn one_then_zero_the_effective_version_is_zero() {
    assert_unsupported(
        "[core]\n\trepositoryformatversion = 1\n\trepositoryformatversion = 0\n\
         [extensions]\n\trefStorage = files\n",
        "extensions.refStorage = files",
        R_V1_UNDER_V0,
    );
}

// ---------------------------------------------------------------------------------------------
// Promisor.

#[test]
fn promisor_pack_flag_alone_sets_promisor() {
    assert!(
        check(Some(b"[core]\n\trepositoryformatversion = 0\n"), true)
            .expect("ok")
            .promisor
    );
}

#[test]
fn partial_clone_extension_alone_sets_promisor() {
    assert!(promisor(
        "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tpartialClone = origin\n"
    ));
}

#[test]
fn remote_promisor_true_alone_sets_promisor() {
    assert!(promisor(
        "[core]\n\trepositoryformatversion = 0\n[remote \"origin\"]\n\tpromisor = true\n"
    ));
}

#[test]
fn remote_promisor_with_no_value_sets_promisor() {
    assert!(promisor(
        "[core]\n\trepositoryformatversion = 0\n[remote \"origin\"]\n\tpromisor\n"
    ));
}

#[test]
fn remote_promisor_false_does_not_set_promisor() {
    assert!(!promisor(
        "[core]\n\trepositoryformatversion = 0\n[remote \"origin\"]\n\tpromisor = false\n"
    ));
}

#[test]
fn remote_promisor_not_a_boolean_does_not_set_promisor() {
    assert!(!promisor(
        "[core]\n\trepositoryformatversion = 0\n[remote \"origin\"]\n\tpromisor = maybe\n"
    ));
}

#[test]
fn a_remote_section_with_no_subsection_does_not_set_promisor() {
    assert!(!promisor(
        "[core]\n\trepositoryformatversion = 0\n[remote]\n\tpromisor = true\n"
    ));
}

// ---------------------------------------------------------------------------------------------
// Includes and unparseable config.

#[test]
fn an_include_is_not_followed() {
    assert!(ok("[include]\n\tpath = /nonexistent\n"));
}

#[test]
fn an_unparseable_config_is_refused() {
    let (what, reason) = unsupported("[extensions");
    assert_eq!(what, "config");
    assert!(
        reason.starts_with("the repository's config file cannot be parsed (")
            && reason.ends_with("); Git refuses it too"),
        "reason: {reason:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// `read`: the filesystem-facing half.

#[test]
fn read_at_exactly_the_size_ceiling_is_read() {
    let dir = std::env::temp_dir().join(format!(
        "brygge-decode-git-format-read-ceiling-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config");
    let header = b"[core]\n\trepositoryformatversion = 0\n";
    let padding_comment = b"\n#"; // a comment line, padded to the exact ceiling below
    let mut bytes = header.to_vec();
    bytes.extend_from_slice(padding_comment);
    bytes.resize(super::MAX_CONFIG_PROBE_BYTES as usize, b'#');
    let mut file = std::fs::File::create(&config_path).unwrap();
    file.write_all(&bytes).unwrap();
    drop(file);
    assert_eq!(
        std::fs::metadata(&config_path).unwrap().len(),
        super::MAX_CONFIG_PROBE_BYTES
    );
    assert!(read(&dir).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn read_one_byte_over_the_size_ceiling_is_a_resource_limit() {
    let dir = std::env::temp_dir().join(format!(
        "brygge-decode-git-format-read-over-ceiling-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config");
    let mut bytes = vec![b'#'; super::MAX_CONFIG_PROBE_BYTES as usize + 1];
    bytes[0] = b'\n';
    let mut file = std::fs::File::create(&config_path).unwrap();
    file.write_all(&bytes).unwrap();
    drop(file);
    match read(&dir) {
        Err(Error::ResourceLimit { what, ceiling }) => {
            assert_eq!(what, "the repository's config file");
            assert_eq!(ceiling, "1048576 bytes");
        }
        other => panic!("expected Err(ResourceLimit {{ .. }}), got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn read_with_a_missing_config_is_version_0_with_no_extension() {
    let dir = std::env::temp_dir().join(format!(
        "brygge-decode-git-format-read-missing-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let format = read(&dir).unwrap();
    assert!(!format.promisor);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn read_with_a_promisor_pack_file_sets_promisor() {
    let dir = std::env::temp_dir().join(format!(
        "brygge-decode-git-format-read-promisor-pack-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let pack_dir = dir.join("objects").join("pack");
    std::fs::create_dir_all(&pack_dir).unwrap();
    std::fs::write(pack_dir.join("pack-abc.promisor"), b"").unwrap();
    let format = read(&dir).unwrap();
    assert!(format.promisor);
    let _ = std::fs::remove_dir_all(&dir);
}
