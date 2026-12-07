//! brygge's intermediate representation — the light core (RFC 001/002/003, under RFC 009).
//!
//! This crate is the durable product boundary of brygge (requirement PU-3): decoders write an [`Ir`],
//! `inspect`/`verify` read it, encoders consume it, and a foreign encoder for another target depends on
//! this crate and nothing heavier. It **links no source-decoder dependency** (RFC 009 D-1): the whole
//! honesty and verification path runs here, so a target can check a brygge import on its own surface.
//!
//! The one idea it turns on (RFC 001): **faithfulness-with-provenance, not neutrality.** The IR records
//! what each source *literally guaranteed*, plus a *marked* place for what a decoder or encoder
//! *derived* — and it carries **evidence for** identity (stated and inferred renames), never identity
//! itself, leaving a node-identity encoder to author identity visibly. Honesty is a property of the
//! model, not a convention: an inference has no representation except a [`status::Derived`] record, and
//! there is no field in which to store target identity.
//!
//! Modules: [`version`] the IR contract version + read gate · [`canon`] the hand-rolled canonical codec ·
//! [`content`] the content-addressed blob store · [`status`] the epistemic-status type + taxonomy ·
//! [`model`] the IR types · [`builder`] deterministic construction · [`artifact`] the single-file,
//! digested, versioned container · [`honesty`] the loss boundary + the recoverable fidelity report ·
//! [`progress`] the opt-in, additive progress-reporting types (RFC 022 D-5a) · [`lfs`] the Git LFS
//! pointer grammar (RFC 023 D-2).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod artifact;
pub mod builder;
pub(crate) mod canon;
pub mod content;
pub mod honesty;
pub mod lfs;
pub mod model;
pub mod parallel;
pub mod progress;
pub mod restamp;
pub mod status;
pub mod transform;
pub mod version;

pub use artifact::{Decoded, digest_of, from_bytes, from_file, read_from, to_bytes};
pub use builder::{AtomDraft, IrBuilder};
pub use content::{BlobId, ContentStore, Storage};
pub use honesty::{FidelityReport, summary};
pub use model::{
    Annotation, AtomId, ChangeAtom, ChangedPart, Content, CopyRecord, DropRecord, Extra, Flag,
    FlagKind, Identity, ImportProvenance, Ir, LossBoundary, LossClass, MetadataClaims, PathOp,
    RefKind, RefRecord, Signature, SourceIdentity, SourceKind, Text, Time, TransformRecord,
};
pub use progress::{Event, Phase, Sink, Tick};
pub use status::{Derivation, DerivationKind, EpistemicStatus};
pub use version::ContractVersion;

/// The result type for fallible `brygge-ir` operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything `brygge-ir` can fail with. Reading an artifact never panics on malformed bytes — a bad
/// input is a typed error (brygge parses untrusted history; the core must be unshakeable).
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The artifact's bytes ended or were malformed while decoding (a truncation, an invalid UTF-8
    /// byte in a `text` field, a declared length exceeding the input).
    Decode(String),
    /// The artifact's integrity digest did not match its contents (tamper or truncation — RFC 003 D-3).
    DigestMismatch,
    /// The artifact's container format byte is `1` (`PreReleaseArtifact`): a pre-contract-0.2.0
    /// artifact, from before RFC 011. Its metadata is never parsed — the wire shape underneath changed
    /// too much to read safely. Re-decode the source.
    PreReleaseArtifact,
    /// The artifact declares an IR-contract version this build does not read (RFC 011 D-3's "0.y"
    /// rule, widened by RFC 018 D-7's [`version::READABLE`]): while major 0, a reader accepts only the
    /// minors it lists (any patch); from major 1, it accepts its own major with any minor.
    UnsupportedContract {
        /// The contract version found in the artifact.
        found: version::ContractVersion,
        /// The contract version this build writes.
        supported: version::ContractVersion,
    },
    /// A record carried a field with an unrecognized id and its critical bit set (RFC 011 §2.2 rule
    /// 9): this build cannot safely ignore it, since the field may change the record's meaning.
    UnknownCriticalField {
        /// The record type the field was found in (e.g. `"PathOp::Add"`).
        record: &'static str,
        /// The unrecognized field's id (not the raw tag — the critical bit already stripped).
        tag: u64,
    },
    /// The bytes decode but violate a canonical-form rule (RFC 011 §2.2): an out-of-order or
    /// duplicate tag, a non-minimal varint, an omittable field encoded anyway, an unsorted list or
    /// map, or trailing bytes. Accepting non-canonical input would let two different byte strings mean
    /// the same value, defeating content-addressing and the integrity digest.
    NonCanonical(String),
    /// A structural invariant was violated while building or writing (e.g. a ref targets an unknown
    /// atom). Signals a bug in a caller, never malformed *input*.
    Invariant(String),
    /// [`artifact::write_to`] could not write to, or seek on, its destination (RFC 015 D-2); or a
    /// file-backed [`content::ContentStore`] (RFC 015 D-3) could not create, write, or read its spill
    /// file — a disk-full condition included. Never a panic: the caller's own I/O failed, not
    /// brygge-ir's encoding.
    Io(String),
    /// A blob read from an artifact-backed [`content::ContentStore`] (RFC 015 D-4), after the streaming
    /// reader's own pass verified it, no longer matches its content address: something modified the
    /// artifact while it was open. The caller is never handed the changed bytes.
    ArtifactChanged(String),
    /// A declared resource ceiling was reached while building an [`Ir`] (0.8.1, the amplification-bounds
    /// patch): [`builder::IrBuilder::add_atom`]'s running count of every atom's `ops` crossed
    /// `max_ir_ops` before the atom that crossed it was stored. Holds for every decoder and every
    /// `Edit`-based transform, since both build through [`builder::IrBuilder`].
    ResourceLimit {
        /// What was being counted (e.g. `"the path-operation total in this artifact"`).
        what: String,
        /// The ceiling that was reached, already formatted for a message (e.g. `"200000000 operations"`).
        ceiling: String,
    },
}

impl Error {
    /// Wrap an [`std::io::Error`] as [`Error::Io`].
    pub(crate) fn io(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }

    /// Build [`Error::Io`] from a message directly (no [`std::io::Error`] in hand).
    pub(crate) fn io_msg(m: impl Into<String>) -> Self {
        Self::Io(m.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decode(m) => write!(f, "malformed brygge-ir artifact: {m}"),
            Self::DigestMismatch => {
                write!(
                    f,
                    "brygge-ir integrity digest mismatch (tampered or truncated)"
                )
            }
            Self::PreReleaseArtifact => write!(
                f,
                "this artifact predates brygge-ir contract 0.2.0 (a pre-release format); re-decode the \
                 source"
            ),
            Self::UnsupportedContract { found, .. } => write!(
                f,
                "artifact contract {found} is not supported by this build (reads {})",
                version::readable_summary()
            ),
            Self::UnknownCriticalField { record, tag } => write!(
                f,
                "{record}: unrecognized critical field {tag}; this build cannot safely ignore it"
            ),
            Self::NonCanonical(m) => write!(f, "brygge-ir artifact is not in canonical form: {m}"),
            Self::Invariant(m) => write!(f, "brygge-ir invariant violated: {m}"),
            Self::Io(m) => write!(f, "writing a brygge-ir artifact failed: {m}"),
            Self::ArtifactChanged(m) => {
                write!(f, "the artifact changed while it was being read: {m}")
            }
            Self::ResourceLimit { what, ceiling } => {
                write!(f, "refused: {what} exceeds brygge's ceiling ({ceiling})")
            }
        }
    }
}

impl std::error::Error for Error {}
