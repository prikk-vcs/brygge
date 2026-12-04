//! The Git repository format gate (RFC 024): before `gix::open`, brygge reads the repository's own
//! `<git_dir>/config` and applies Git's own repository-format rule (`setup.c`'s `check_repo_format`),
//! so brygge refuses exactly what Git would refuse, and reads exactly what Git would read. This
//! replaces the single-purpose SHA-256 scan that `open.rs` used to run on its own.

use std::io::Read as _;
use std::path::Path;

use gix::bstr::{BStr, BString, ByteSlice};
use gix::config::AsBStr;

use crate::{Error, floor};

/// The largest git `config` file this gate reads (bytes), before it refuses rather than let an
/// unbounded read run (RFC 010 posture: bounded before allocation). A real git `config` file naming a
/// handful of extensions is a few hundred bytes; this is generous headroom, not a realistic ceiling on
/// a legitimate repository.
pub(crate) const MAX_CONFIG_PROBE_BYTES: u64 = 1024 * 1024;

/// What the gate learned that the decode needs later (RFC 024 D-4).
#[derive(Debug)]
pub(crate) struct RepositoryFormat {
    /// The repository is a promisor repository (D-4's three tests).
    pub(crate) promisor: bool,
}

const R_PARSE_REASON_PREFIX: &str = "the repository's config file cannot be parsed (";
const R_PARSE_REASON_SUFFIX: &str = "); Git refuses it too";
const R_VERSION: &str =
    "brygge reads repository format versions 0 and 1, as Git does; refused rather than misread";
const R_V1_UNDER_V0: &str = "this extension needs repository format version 1, and the repository \
    declares version 0; Git refuses it too";
const R_UNKNOWN: &str =
    "an extension this build does not know; refused rather than misread (Git refuses it too)";
const R_NOVALUE: &str = "this extension needs a value, and has none; Git refuses it too";
const R_OBJECTFORMAT: &str = "an object format Git does not define; refused rather than misread";
const R_COMPAT: &str = "an incomplete Git feature that Git documents as not for end users; refused rather than misread";
const R_REFSTORAGE: &str = "the refs are not stored where brygge reads them (refs/ and packed-refs). \
    Make a copy with `git clone --mirror --ref-format=files <repository> <copy>`, which rewrites no \
    commit, then decode the copy";
const R_OBJECTSTORAGE: &str = "the objects are not stored where brygge reads them (objects/). Make a \
    copy with `git clone --mirror --ref-format=files <repository> <copy>`, which rewrites no commit, \
    then decode the copy";

/// The SHA-256 floor refusal's reason, unchanged from `open.rs`'s own text before this gate replaced it
/// (RFC 024 D-2: "only its detection moves into the gate").
const SHA256_REASON: &str = "the repository's object database is content-addressed with SHA-256 \
    (`extensions.objectFormat = sha256`); this build reads SHA-1 repositories only";

fn unsupported(what: String, reason: &str) -> Error {
    Error::UnsupportedFormat {
        what,
        reason: reason.to_string(),
    }
}

/// `what` for an `extensions.<label>` key, with or without its value, "as the file wrote them" (RFC
/// 024): neither `label` nor `value` is lowercased here.
fn extension_what(label: &str, value: Option<&BStr>) -> String {
    match value {
        Some(v) => format!("extensions.{label} = {v}"),
        None => format!("extensions.{label}"),
    }
}

/// RFC 024 D-3: reads `<git_dir>/config` (bounded), and scans `objects/pack/` for `*.promisor`, then
/// calls [`check`].
pub(crate) fn read(git_dir: &Path) -> Result<RepositoryFormat, Error> {
    let config_path = git_dir.join("config");
    let open_err = |e: std::io::Error| Error::Open(format!("{}: {e}", config_path.display()));
    let config = match std::fs::metadata(&config_path) {
        Ok(meta) => {
            if meta.len() > MAX_CONFIG_PROBE_BYTES {
                return Err(Error::ResourceLimit {
                    what: "the repository's config file".to_string(),
                    ceiling: "1048576 bytes".to_string(),
                });
            }
            let mut file = std::fs::File::open(&config_path).map_err(open_err)?;
            let mut buf = Vec::new();
            file.by_ref()
                .take(MAX_CONFIG_PROBE_BYTES + 1)
                .read_to_end(&mut buf)
                .map_err(open_err)?;
            if buf.len() as u64 > MAX_CONFIG_PROBE_BYTES {
                return Err(Error::ResourceLimit {
                    what: "the repository's config file".to_string(),
                    ceiling: "1048576 bytes".to_string(),
                });
            }
            Some(buf)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(open_err(e)),
    };

    let pack_dir = git_dir.join("objects").join("pack");
    let promisor_pack = std::fs::read_dir(&pack_dir)
        .map(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "promisor")
            })
        })
        .unwrap_or(false);

    check(config.as_deref(), promisor_pack)
}

/// RFC 024 D-1/D-2: the decision from the `config` bytes alone. `config` is `None` when the file does
/// not exist. `promisor_pack` is whether any `objects/pack/*.promisor` file exists.
pub(crate) fn check(config: Option<&[u8]>, promisor_pack: bool) -> Result<RepositoryFormat, Error> {
    let Some(bytes) = config else {
        return Ok(RepositoryFormat {
            promisor: promisor_pack,
        });
    };

    let events = gix::config::parse::Events::from_bytes(bytes, None)
        .map_err(|e| unsupported("config".to_string(), &parse_reason(&e)))?;
    let occurrences = collect_occurrences(&events);

    let version = effective_version(&occurrences)?;
    let partial_clone_read = check_extensions(&occurrences, version)?;
    let promisor = promisor_pack || partial_clone_read || remote_declares_promisor(&occurrences);

    Ok(RepositoryFormat { promisor })
}

fn parse_reason(e: &gix::config::parse::Error) -> String {
    format!("{R_PARSE_REASON_PREFIX}{e}{R_PARSE_REASON_SUFFIX}")
}

/// One occurrence of a key: either it has a value (normalized as gix-config's own `values()` would —
/// quotes removed, escapes resolved), or it has no `=` at all.
enum OccurrenceValue {
    Value(BString),
    Implicit,
}

impl OccurrenceValue {
    fn value(&self) -> Option<&BStr> {
        match self {
            OccurrenceValue::Implicit => None,
            OccurrenceValue::Value(v) => Some(v.as_bstr()),
        }
    }
}

/// One occurrence of a key, in the section it was found in (review 243 R-1: this walks the parser's own
/// event stream directly, rather than `gix::config::File`'s higher-level view, which groups occurrences
/// by key — losing true file order when keys interleave — and can only tell an implicit occurrence from
/// a valued one for a key's *last* occurrence).
struct Occurrence<'a> {
    section_name: &'a BStr,
    subsection_name: Option<&'a BStr>,
    key: &'a BStr,
    value: OccurrenceValue,
}

/// Every key/value occurrence in `events`, across every section, in true file order (RFC 024 D-1/D-2).
///
/// A key starts at `SectionValueName` and ends at the next `SectionValueName` or the section's end.
/// `KeyValueSeparator` marks that it has an `=`; without one, it is implicit and the parser's own fake
/// empty `Value` event for it is ignored. With one, `Value`/`ValueNotDone`/`ValueDone` pieces are joined
/// in order (a continued value's intervening `Newline` carries no bytes of its own), then normalized with
/// [`gix::config::value::normalize`] — the same normalization `File::values()` applies, so a quoted value
/// reads as Git reads it.
fn collect_occurrences(events: &gix::config::parse::Events) -> Vec<Occurrence<'_>> {
    let mut out = Vec::new();
    for section in events.sections() {
        let gix::config::parse::EventRef::SectionHeader {
            name: section_name,
            subsection_name,
            ..
        } = section.header()
        else {
            unreachable!("a section's header event is always SectionHeader");
        };

        let mut key: Option<&BStr> = None;
        let mut has_separator = false;
        let mut pieces: Vec<u8> = Vec::new();

        for event in section.body() {
            match event {
                gix::config::parse::EventRef::SectionValueName(k) => {
                    if let Some(k) = key.take() {
                        out.push(Occurrence {
                            section_name,
                            subsection_name,
                            key: k,
                            value: finish_occurrence(has_separator, &pieces),
                        });
                    }
                    key = Some(k);
                    has_separator = false;
                    pieces.clear();
                }
                gix::config::parse::EventRef::KeyValueSeparator => has_separator = true,
                gix::config::parse::EventRef::Value(v)
                | gix::config::parse::EventRef::ValueNotDone(v)
                | gix::config::parse::EventRef::ValueDone(v) => pieces.extend_from_slice(v),
                _ => {}
            }
        }
        if let Some(k) = key {
            out.push(Occurrence {
                section_name,
                subsection_name,
                key: k,
                value: finish_occurrence(has_separator, &pieces),
            });
        }
    }
    out
}

fn finish_occurrence(has_separator: bool, pieces: &[u8]) -> OccurrenceValue {
    if has_separator {
        OccurrenceValue::Value(gix::config::value::normalize(pieces).into_owned())
    } else {
        OccurrenceValue::Implicit
    }
}

/// `label` (as the file wrote it) and `full_name` (lowercased, `<subsection>.<key>` with a subsection,
/// matching no known extension, as in Git) for one occurrence's key.
fn names(key: &BStr, subsection_name: Option<&BStr>) -> (String, String) {
    let lower_key = key.to_str_lossy().to_ascii_lowercase();
    match subsection_name {
        Some(s) => (
            format!("{s}.{key}"),
            format!("{}.{lower_key}", s.to_str_lossy().to_ascii_lowercase()),
        ),
        None => (key.to_string(), lower_key),
    }
}

/// Every occurrence of `core.repositoryFormatVersion`, across every section named `core` with no
/// subsection, in file order (RFC 024 D-1): each occurrence's value must be exactly `0` or `1`, and a
/// key with no value is refused; the effective version is the last occurrence's, or 0 if there is none.
fn effective_version(occurrences: &[Occurrence<'_>]) -> Result<u8, Error> {
    let mut last_value: Option<BString> = None;
    for occ in occurrences {
        if !occ.section_name.eq_ignore_ascii_case(b"core") || occ.subsection_name.is_some() {
            continue;
        }
        if !occ.key.eq_ignore_ascii_case(b"repositoryformatversion") {
            continue;
        }
        match &occ.value {
            OccurrenceValue::Implicit => {
                return Err(unsupported(
                    "core.repositoryFormatVersion".to_string(),
                    R_VERSION,
                ));
            }
            OccurrenceValue::Value(value) => {
                if !is_version_0_or_1(value.trim()) {
                    return Err(unsupported(
                        format!("core.repositoryFormatVersion = {value}"),
                        R_VERSION,
                    ));
                }
                last_value = Some(value.clone());
            }
        }
    }

    match last_value {
        Some(v) if v.trim() == b"1" => Ok(1),
        Some(_) | None => Ok(0),
    }
}

fn is_version_0_or_1(trimmed: &[u8]) -> bool {
    trimmed == b"0" || trimmed == b"1"
}

/// Every extension occurrence, across every section named `extensions` (case-insensitive, with or
/// without a subsection), in true file order (RFC 024 D-2): the first refused occurrence returns.
/// Returns whether `partialClone` was read (never refused), which feeds the promisor determination.
fn check_extensions(occurrences: &[Occurrence<'_>], version: u8) -> Result<bool, Error> {
    let mut partial_clone_read = false;
    for occ in occurrences {
        if !occ.section_name.eq_ignore_ascii_case(b"extensions") {
            continue;
        }
        let (label, full_name) = names(occ.key, occ.subsection_name);
        if let Some(read) = check_one_extension(&full_name, &label, version, &occ.value)? {
            partial_clone_read |= read;
        }
    }
    Ok(partial_clone_read)
}

/// One extension occurrence's outcome (RFC 024 D-2's table), already resolved to a single `full_name`
/// (lowercased, `<subsection>.<key>` when there is a subsection — matching no known extension, as in
/// Git). Returns `Some(true)` when this was `partialClone` and it was read (never on refusal).
fn check_one_extension(
    full_name: &str,
    label: &str,
    version: u8,
    value: &OccurrenceValue,
) -> Result<Option<bool>, Error> {
    match full_name {
        "noop" | "preciousobjects" | "worktreeconfig" => Ok(None),
        "partialclone" => match value {
            OccurrenceValue::Implicit => Err(unsupported(extension_what(label, None), R_NOVALUE)),
            OccurrenceValue::Value(_) => Ok(Some(true)),
        },
        "noop-v1" | "relativeworktrees" | "submodulepathconfig" => {
            if version == 0 {
                return Err(unsupported(
                    extension_what(label, value.value()),
                    R_V1_UNDER_V0,
                ));
            }
            Ok(None)
        }
        "objectformat" => {
            if version == 0 {
                return Err(unsupported(
                    extension_what(label, value.value()),
                    R_V1_UNDER_V0,
                ));
            }
            let value = match value {
                OccurrenceValue::Implicit => {
                    return Err(unsupported(extension_what(label, None), R_NOVALUE));
                }
                OccurrenceValue::Value(v) => v,
            };
            if value.eq_ignore_ascii_case(b"sha1") {
                return Ok(None);
            }
            if value.eq_ignore_ascii_case(b"sha256") {
                return Err(Error::FloorRefusal {
                    feature: floor::SHA256_OBJECT_FORMAT.to_string(),
                    reason: SHA256_REASON.to_string(),
                });
            }
            Err(unsupported(
                extension_what(label, Some(value.as_bstr())),
                R_OBJECTFORMAT,
            ))
        }
        "compatobjectformat" => {
            if version == 0 {
                return Err(unsupported(
                    extension_what(label, value.value()),
                    R_V1_UNDER_V0,
                ));
            }
            match value {
                OccurrenceValue::Implicit => {
                    Err(unsupported(extension_what(label, None), R_NOVALUE))
                }
                OccurrenceValue::Value(v) => Err(unsupported(
                    extension_what(label, Some(v.as_bstr())),
                    R_COMPAT,
                )),
            }
        }
        "refstorage" => check_files_only(label, version, value, R_REFSTORAGE),
        "objectstorage" => check_files_only(label, version, value, R_OBJECTSTORAGE),
        _ => {
            if version == 1 {
                return Err(unsupported(extension_what(label, value.value()), R_UNKNOWN));
            }
            Ok(None)
        }
    }
}

/// `refStorage`/`objectStorage`: version-1-only, exactly `files` is read, anything else is refused.
fn check_files_only(
    label: &str,
    version: u8,
    value: &OccurrenceValue,
    reason: &str,
) -> Result<Option<bool>, Error> {
    if version == 0 {
        return Err(unsupported(
            extension_what(label, value.value()),
            R_V1_UNDER_V0,
        ));
    }
    match value {
        OccurrenceValue::Implicit => Err(unsupported(extension_what(label, None), R_NOVALUE)),
        OccurrenceValue::Value(v) => {
            if v.as_bstr() == BStr::new(b"files") {
                Ok(None)
            } else {
                Err(unsupported(
                    extension_what(label, Some(v.as_bstr())),
                    reason,
                ))
            }
        }
    }
}

/// RFC 024 D-4: any `remote "<name>"` section with a `promisor` key whose value gix-config reads as
/// boolean true (a key with no value is true, as in Git; a non-boolean value is simply not true, never
/// an error).
fn remote_declares_promisor(occurrences: &[Occurrence<'_>]) -> bool {
    for occ in occurrences {
        if !occ.section_name.eq_ignore_ascii_case(b"remote") || occ.subsection_name.is_none() {
            continue;
        }
        if !occ.key.eq_ignore_ascii_case(b"promisor") {
            continue;
        }
        let is_true = match &occ.value {
            OccurrenceValue::Implicit => true,
            OccurrenceValue::Value(value) => gix::config::Boolean::try_from(value.as_bstr())
                .is_ok_and(gix::config::Boolean::is_true),
        };
        if is_true {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod mutation;
