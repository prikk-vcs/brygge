//! brygge's **Git source decoder** (RFC 004): read a local Git object database and produce a
//! [`brygge_ir::Ir`] — content, ancestry, and messages carried faithfully **as claims**, entirely
//! *Stated* except opt-in, explicitly-marked *Derived* rename hints (which never replace the literal
//! delete+create Git recorded).
//!
//! This is the **only** crate that links `gix` (RFC 009 D-1): [`brygge_ir`], the encoders, and the
//! internal-verify path link none of it, so a target checks a brygge import on its own surface. gix is
//! used with **no network feature** (INV-3) and the decoder executes **no source-provided code** — no
//! hooks, filters/smudge, or submodule fetch (RFC 009 D-4). Output is byte-deterministic for the same
//! repository + brygge version + options (`VF-1`), independent of physical packing.
//!
//! ```no_run
//! let ir = brygge_decode_git::decode(
//!     std::path::Path::new("/path/to/repo/.git"),
//!     &brygge_decode_git::Options::default(),
//! )?;
//! println!("{}", brygge_ir::honesty::summary(&ir).render_human());
//! # Ok::<(), brygge_decode_git::Error>(())
//! ```
//!
//! **Public API (CR-20, minimal by design):** [`decode`], [`Options`], [`Error`], and
//! [`decoder_version`] — everything a caller needs and nothing else; the `gix`-facing internals stay
//! crate-private.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod decode;
mod floor;
mod format;
mod open;
mod options;

pub use decode::{decode, decode_with_progress, decode_with_storage};
pub use options::Options;

/// The decoder id and version recorded into IR provenance (`PR-6`) and every derivation (`HO-1`).
#[must_use]
pub fn decoder_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Everything the Git decoder can fail with. A refused source feature is a **typed outcome**
/// ([`Error::FloorRefusal`]), not a panic and not an approximation (`FA-3`).
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The path is not a readable Git repository.
    Open(String),
    /// An object could not be read or decoded (a malformed or unreadable repository).
    Read(String),
    /// A source feature below the floor was hit; it is refused with a named reason (RFC 004 D-4, `FA-3`).
    FloorRefusal {
        /// The refused feature (e.g. `"submodule"`, `"shallow-clone"`).
        feature: String,
        /// Why it is refused rather than approximated.
        reason: String,
    },
    /// A resource ceiling was hit (a malformed or hostile repository); refused rather than exhausting
    /// the host (RFC 010, `brygge-03` T-8/C-2d).
    ResourceLimit {
        /// A noun phrase for what exceeded its ceiling (e.g. `"a blob"`, `"the commit count"`).
        what: String,
        /// The ceiling's value, with its unit (e.g. `"1073741824 bytes"`, `"256 levels"`).
        ceiling: String,
    },
    /// The assembled IR violated a `brygge-ir` invariant (signals a decoder bug, not bad input).
    Ir(brygge_ir::Error),
    /// An [`Options`] field was given a value that cannot mean anything — refused before the repository
    /// is even opened, rather than silently matching nothing (review 147/148, `carry_extra_namespaces`).
    InvalidOptions(String),
    /// The repository declares a format this build does not read (RFC 024): refused rather than misread.
    UnsupportedFormat {
        /// The declaration, as the repository's `config` wrote it (e.g. `extensions.refStorage =
        /// reftable`), or `partial clone`, or `config`.
        what: String,
        /// Why, and what the user can do.
        reason: String,
    },
    /// An object the history needs is not in the repository (RFC 024 D-4).
    MissingObject {
        /// The missing object's id, in hex.
        id: String,
    },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open(m) => write!(f, "cannot open Git repository: {m}"),
            Self::Read(m) => write!(f, "cannot read Git repository: {m}"),
            Self::FloorRefusal { feature, reason } => {
                write!(
                    f,
                    "refused Git feature '{feature}' below the floor: {reason}"
                )
            }
            Self::ResourceLimit { what, ceiling } => {
                write!(f, "refused: {what} exceeds brygge's ceiling ({ceiling})")
            }
            Self::Ir(e) => write!(f, "IR assembly failed: {e}"),
            Self::InvalidOptions(m) => write!(f, "invalid options: {m}"),
            Self::UnsupportedFormat { what, reason } => {
                write!(f, "unsupported Git repository format '{what}': {reason}")
            }
            Self::MissingObject { id } => write!(
                f,
                "the repository is missing object {id}, which its history needs: it is incomplete or \
                 damaged (`git fsck` names what is missing)"
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Ir(e) => Some(e),
            _ => None,
        }
    }
}

impl From<brygge_ir::Error> for Error {
    fn from(e: brygge_ir::Error) -> Self {
        Self::Ir(e)
    }
}
