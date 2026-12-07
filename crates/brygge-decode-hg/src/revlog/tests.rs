//! Tests for the revlog reader (RFC 005), validated against **ground truth**: a real Mercurial repo
//! built with the `hg` CLI, then every reconstructed revision compared byte-for-byte against
//! `hg debugdata` and every node against `hg log`. Skips if `hg` is not on `PATH`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Limits, Revlog, decompress_calls};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn hg_available() -> bool {
    Command::new("hg")
        .arg("--version")
        .env("HGRCPATH", "/dev/null")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

struct Repo {
    dir: PathBuf,
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Repo {
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("brygge-hg-test-{}-{nanos}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let r = Self { dir };
        r.run(&["init", r.dir.to_str().unwrap()]);
        r
    }

    fn store(&self) -> PathBuf {
        self.dir.join(".hg").join("store")
    }

    fn run(&self, args: &[&str]) -> Vec<u8> {
        let out = Command::new("hg")
            .env("HGRCPATH", "/dev/null")
            .arg("--cwd")
            .arg(&self.dir)
            .arg("-R")
            .arg(&self.dir)
            .arg("--config")
            .arg("ui.username=A U Thor <a@example.com>")
            .args(args)
            .output()
            .expect("run hg");
        assert!(
            out.status.success(),
            "hg {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    }

    fn write(&self, rel: &str, contents: &str) {
        std::fs::write(self.dir.join(rel), contents).unwrap();
    }

    fn commit(&self, epoch: &str, msg: &str) {
        self.run(&["add"]);
        self.run(&["commit", "-d", &format!("{epoch} 0"), "-m", msg]);
    }
}

fn hex20(node: &[u8; 20]) -> String {
    crate::util::hex(node)
}

/// A repo exercising every reader path: a small ('u') file, a large compressible (zstd) file, a delta
/// (append), a modification, and a rename (`hg mv`, filelog copy metadata).
fn build_repo() -> Repo {
    let r = Repo::new();
    r.write("readme.txt", "hello\n");
    r.write("big.txt", &"abcdefgh\n".repeat(4000)); // large + compressible -> zstd chunk
    r.commit("1136239445", "initial");

    r.write("readme.txt", "hello world\n"); // modify
    r.write("big.txt", &("abcdefgh\n".repeat(4000) + "one more line\n")); // append -> delta
    r.commit("1136239446", "grow");

    r.run(&["mv", "readme.txt", "docs.txt"]); // rename -> filelog copy metadata
    r.commit("1136239447", "rename readme");
    r
}

/// Compare every revision of one revlog against `hg debugdata`.
fn assert_revlog_matches(
    r: &Repo,
    index_path: &Path,
    debugdata_args: &dyn Fn(usize) -> Vec<String>,
) {
    let rl = Revlog::open(index_path).expect("open revlog");
    assert!(!rl.is_empty(), "revlog {index_path:?} has no revisions");
    for rev in 0..rl.len() {
        let mine = rl.revision(rev).expect("reconstruct revision");
        let args: Vec<String> = debugdata_args(rev);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let truth = r.run(&refs);
        assert_eq!(
            mine, truth,
            "revision {rev} of {index_path:?} does not match hg debugdata"
        );
    }
}

#[test]
fn changelog_manifest_and_filelogs_match_hg_debugdata() {
    if !hg_available() {
        eprintln!("skipping: hg not on PATH");
        return;
    }
    let r = build_repo();
    let store = r.store();

    // Changelog (split: 00changelog.i + .d) — full snapshots and any deltas.
    assert_revlog_matches(&r, &store.join("00changelog.i"), &|rev| {
        vec!["debugdata".into(), "-c".into(), rev.to_string()]
    });

    // Manifest (inline).
    assert_revlog_matches(&r, &store.join("00manifest.i"), &|rev| {
        vec!["debugdata".into(), "-m".into(), rev.to_string()]
    });

    // Filelogs: big.txt exercises a zstd snapshot (rev0) + a delta (rev1); readme/docs exercise the
    // rename's copy-metadata header (returned verbatim in the revision text).
    for (path, store_name) in [
        ("big.txt", "data/big.txt.i"),
        ("readme.txt", "data/readme.txt.i"),
        ("docs.txt", "data/docs.txt.i"),
    ] {
        assert_revlog_matches(&r, &store.join(store_name), &move |rev| {
            vec!["debugdata".into(), path.to_string(), rev.to_string()]
        });
    }
}

#[test]
fn nodes_and_parents_match_hg_log() {
    if !hg_available() {
        eprintln!("skipping: hg not on PATH");
        return;
    }
    let r = build_repo();
    let rl = Revlog::open(&r.store().join("00changelog.i")).expect("open changelog");
    assert_eq!(rl.len(), 3, "three changesets");
    for rev in 0..rl.len() {
        let entry = rl.entry(rev).expect("entry");
        let truth =
            String::from_utf8(r.run(&["log", "-r", &rev.to_string(), "-T", "{node}"])).unwrap();
        assert_eq!(hex20(&entry.node), truth.trim(), "changelog node {rev}");
    }
    // The first changeset is a root (both parents null); the second's p1 is rev 0.
    assert_eq!(rl.entry(0).unwrap().p1, super::NULL_REV);
    assert_eq!(rl.entry(1).unwrap().p1, 0);
}

#[test]
fn a_big_file_uses_zstd_and_a_delta_that_reconstruct() {
    if !hg_available() {
        eprintln!("skipping: hg not on PATH");
        return;
    }
    let r = build_repo();
    let rl = Revlog::open(&r.store().join("data/big.txt.i")).expect("open big.txt filelog");
    assert_eq!(rl.len(), 2, "two file revisions");
    // rev1 is a delta on rev0; reconstructing it must reproduce the appended content exactly.
    let rev1 = rl.revision(1).expect("reconstruct delta revision");
    let expected = "abcdefgh\n".repeat(4000) + "one more line\n";
    assert_eq!(
        rev1,
        expected.as_bytes(),
        "delta+zstd reconstruction is exact"
    );
}

// ---- RFC 010 CR-17: decompression and mpatch ceilings, and the index length check -----------------

fn unique_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "brygge-hg-revlog-{label}-{}-{n}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Hand-build a minimal split (non-inline) revlog holding one full-snapshot revision, with a chosen
/// stored chunk and a chosen (possibly wrong) recorded uncompressed length — so a ceiling or a
/// length-mismatch can be exercised directly, without needing `hg` to produce a malformed store.
fn write_single_rev_revlog(dir: &Path, name: &str, chunk: &[u8], uncomp_len: u32) -> PathBuf {
    let mut entry = vec![0u8; 64];
    entry[0..4].copy_from_slice(&1u32.to_be_bytes()); // format version 1, not inline
    entry[8..12].copy_from_slice(&u32::try_from(chunk.len()).unwrap().to_be_bytes()); // comp_len
    entry[12..16].copy_from_slice(&uncomp_len.to_be_bytes());
    // base_rev (bytes 16..20) left at 0 == rev 0 -> a full snapshot.
    entry[24..28].copy_from_slice(&(-1i32).to_be_bytes()); // p1 = NULL_REV
    entry[28..32].copy_from_slice(&(-1i32).to_be_bytes()); // p2 = NULL_REV
    let index_path = dir.join(format!("{name}.i"));
    std::fs::write(&index_path, &entry).unwrap();
    std::fs::write(dir.join(format!("{name}.d")), chunk).unwrap();
    index_path
}

#[test]
fn a_zlib_chunk_that_inflates_past_the_limit_is_refused() {
    use std::io::Write as _;
    let payload = vec![0u8; 200_000]; // highly compressible
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(&payload).unwrap();
    let chunk = enc.finish().unwrap();
    assert_eq!(
        chunk.first(),
        Some(&b'x'),
        "a zlib stream's first byte is the 'x' marker"
    );

    let dir = unique_dir("zlib-bomb");
    let index_path = write_single_rev_revlog(&dir, "rev", &chunk, payload.len() as u32);
    let rl = Revlog::open(&index_path).expect("open revlog");
    let limits = Limits {
        max_revision_bytes: 1024,
    };
    let result = rl.revision_with(0, &limits);
    let _ = std::fs::remove_dir_all(&dir);
    match result {
        Err(crate::Error::ResourceLimit { .. }) => {}
        other => panic!("expected a resource-limit refusal, got {other:?}"),
    }
}

fn zstd_available() -> bool {
    Command::new("zstd")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn a_zstd_chunk_that_inflates_past_the_limit_is_refused() {
    if !zstd_available() {
        eprintln!("skipping: zstd not available");
        return;
    }
    use std::io::Write as _;
    let payload = vec![1u8; 200_000]; // highly compressible
    let mut child = Command::new("zstd")
        .args(["-q", "-c"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("spawn zstd");
    child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(&payload)
        .unwrap();
    let output = child.wait_with_output().expect("zstd output");
    assert!(output.status.success(), "zstd compression failed");
    let chunk = output.stdout;
    assert_eq!(
        chunk.first(),
        Some(&0x28),
        "a zstd frame's first byte is the 0x28 marker"
    );

    let dir = unique_dir("zstd-bomb");
    let index_path = write_single_rev_revlog(&dir, "rev", &chunk, payload.len() as u32);
    let rl = Revlog::open(&index_path).expect("open revlog");
    let limits = Limits {
        max_revision_bytes: 1024,
    };
    let result = rl.revision_with(0, &limits);
    let _ = std::fs::remove_dir_all(&dir);
    match result {
        Err(crate::Error::ResourceLimit { .. }) => {}
        other => panic!("expected a resource-limit refusal, got {other:?}"),
    }
}

// ---- RUSTSEC-2026-0344: a single zstd block over the spec's own 128 KiB cap -----------------------
//
// No upstream fixture exists for this advisory (the fix commit, `d3907c960c`, carries none): a real
// encoder never produces an out-of-spec block, so the frame below is hand-built, bit by bit, against
// RFC 8878 and checked against `ruzstd` 0.9.1's own decoder (not copied from anywhere). It is a
// 22-byte zstd frame with one block: one literal byte, then one RLE-mode sequence whose match length
// (code 52, the maximum, plus 16 extra bits all set) decodes to 131,074 bytes — 3 bytes over the
// 128 KiB (131,072-byte) cap RFC 8878 §3.1.1.2.4 puts on every block. Before `ruzstd` 0.9.1 this was
// never checked per block (only brygge's own outer ceiling checked the *total*, and only after a whole
// `read()` call returned — too late for a bomb that grows unbounded inside one call); 0.9.1 checks it
// as the block decodes and refuses it immediately, which is what these two tests prove.

/// One base-128 "varint" is not used here (the tag/sequence header fields below are literal bytes), but
/// the 3-byte little-endian block header is: bit 0 `Last_Block`, bits 2:1 `Block_Type`, bits 23:3
/// `Block_Size` (21 bits).
fn zstd_block_header(last: bool, block_type: u8, size21: u32) -> [u8; 3] {
    [
        u8::from(last) | (block_type << 1) | (((size21 & 0x1f) as u8) << 3),
        ((size21 >> 5) & 0xff) as u8,
        ((size21 >> 13) & 0xff) as u8,
    ]
}

/// The 22-byte frame described above.
fn zstd_single_block_over_the_cap() -> Vec<u8> {
    // regenerated_size = 1 literal + (65539 + 65535) match = 131,075 decoded bytes total, 3 over the cap.
    let mut block = vec![
        0x08,        // literals header: Raw, size_format=0, regenerated_size=1 (5 bits)
        b'A',        // the one literal byte
        0x01,        // Number_of_Sequences = 1
        0b0101_0100, // ll/of/ml Symbol_Compression_Modes, all RLE (bits 7:6, 5:4, 3:2)
        1,           // ll RLE symbol: code 1 -> literal-length value 1, 0 extra bits
        0,           // of RLE symbol: code 0 -> offset 1 (a one-byte-back repeat), 0 extra bits
        52,          // ml RLE symbol: code 52 -> base 65,539, 16 extra bits
    ];
    // The reversed sequences bitstream: read from the end backward, MSB-first within each byte. Byte
    // 0x01 (read first) is 7 zero pad bits then the end-of-stream sentinel `1`; the following 16 bits
    // (0xFF, 0xFF) are the match length's 16 extra bits, all set -> ml = 65,539 + 65,535 = 131,074.
    block.extend_from_slice(&[0xFF, 0xFF, 0x01]);

    let mut f = Vec::new();
    f.extend_from_slice(&0xFD2F_B528u32.to_le_bytes()); // magic
    f.push((2 << 6) | (1 << 5)); // frame descriptor: Frame_Content_Size is 4 bytes, Single_Segment set
    f.extend_from_slice(&131_075u32.to_le_bytes()); // Frame_Content_Size
    f.extend_from_slice(&zstd_block_header(true, 2, block.len() as u32)); // Compressed, last block
    f.extend_from_slice(&block);
    f
}

#[test]
fn a_zstd_block_over_the_128kib_cap_is_refused_not_allocated() {
    let chunk = zstd_single_block_over_the_cap();
    assert_eq!(chunk.first(), Some(&0x28), "zstd frame magic's first byte");

    let dir = unique_dir("zstd-rustsec-2026-0344");
    // The default ceiling (1 GiB) is nowhere near 131 KiB: this must be refused on the block's own
    // merits, not because of brygge's application-level ceiling.
    let index_path = write_single_rev_revlog(&dir, "rev", &chunk, 131_075);
    let rl = Revlog::open(&index_path).expect("open revlog");
    let result = rl.revision(0);
    let _ = std::fs::remove_dir_all(&dir);
    match result {
        Err(crate::Error::Read(msg)) => {
            assert!(
                msg.contains("zstd"),
                "the zstd decoder's own refusal, not brygge's outer ceiling: {msg}"
            );
        }
        other => panic!("expected a typed Read error (refused, not allocated), got {other:?}"),
    }
}

#[test]
fn a_zstd_frame_declaring_an_enormous_window_is_a_resource_limit_before_any_allocation() {
    // A non-single-segment frame whose Window_Descriptor declares a 1 GiB window (exponent 20,
    // mantissa 0: window_log = 30, window_size = 2^30), with no blocks at all (the point here is the
    // window check at `init`, before any block is even read).
    let mut f = Vec::new();
    f.extend_from_slice(&0xFD2F_B528u32.to_le_bytes());
    f.push(0); // frame descriptor: no FCS, not single-segment, no checksum, no dict id
    f.push(20 << 3); // window descriptor: exponent 20, mantissa 0 -> 1 GiB
    f.extend_from_slice(&zstd_block_header(true, 0, 0)); // one empty Raw block, last

    let dir = unique_dir("zstd-huge-window");
    let index_path = write_single_rev_revlog(&dir, "rev", &f, 0);
    let rl = Revlog::open(&index_path).expect("open revlog");
    // Far below the declared 1 GiB window: the refusal must come from the window check, not from ever
    // trying to decode a (nonexistent) oversized revision.
    let limits = Limits {
        max_revision_bytes: 4096,
    };
    let result = rl.revision_with(0, &limits);
    let _ = std::fs::remove_dir_all(&dir);
    match result {
        Err(crate::Error::ResourceLimit { what, .. }) => {
            assert!(what.contains("window"), "{what}");
        }
        other => panic!("expected a resource-limit refusal, got {other:?}"),
    }
}

#[test]
fn a_snapshot_length_mismatch_against_the_index_is_a_read_error() {
    // Marker 0x00 is raw (byte 0 included), so the reconstructed text is exactly this chunk.
    let mut chunk = vec![0x00];
    chunk.extend_from_slice(b"hello world");
    let claimed_uncomp_len = 999; // deliberately wrong: the real length is chunk.len() == 12

    let dir = unique_dir("length-mismatch");
    let index_path = write_single_rev_revlog(&dir, "rev", &chunk, claimed_uncomp_len);
    let rl = Revlog::open(&index_path).expect("open revlog");
    let result = rl.revision(0);
    let _ = std::fs::remove_dir_all(&dir);
    match result {
        Err(crate::Error::Read(msg)) => {
            assert!(
                msg.contains("does not match the index"),
                "unexpected message: {msg}"
            );
        }
        other => panic!("expected Error::Read, got {other:?}"),
    }
}

// ---- release-prep §1: every revision is verified against its node ---------------------------------------

/// Mercurial's revision hash, written out independently of the reader under test:
/// `sha1(min(p1,p2) ‖ max(p1,p2) ‖ text)` with the null parent as 20 zero bytes
/// (`utils/storageutil.py` `hashrevisionsha1`).
fn hg_node(text: &[u8], p1: [u8; 20], p2: [u8; 20]) -> [u8; 20] {
    use sha1_checked::{Digest, Sha1};
    let (a, b) = if p1 < p2 { (p1, p2) } else { (p2, p1) };
    let mut h = Sha1::new();
    Digest::update(&mut h, a);
    Digest::update(&mut h, b);
    Digest::update(&mut h, text);
    h.finalize().into()
}

/// One hand-built revision: the text it is *stored* with, the text its node is *computed* from, its
/// parents (revision numbers within the same revlog, `-1` for null) and flags.
struct HandRev<'a> {
    stored: &'a [u8],
    hashed: &'a [u8],
    p1: i32,
    p2: i32,
    flags: u16,
}

impl<'a> HandRev<'a> {
    fn honest(text: &'a [u8], p1: i32, p2: i32) -> Self {
        Self {
            stored: text,
            hashed: text,
            p1,
            p2,
            flags: 0,
        }
    }
}

/// Hand-build a split revlog of full-snapshot revisions with **correct** nodes (except where a `HandRev`
/// stores different text than it hashed). Returns the index path and every revision's node.
fn write_revlog(dir: &Path, name: &str, revs: &[HandRev<'_>]) -> (PathBuf, Vec<[u8; 20]>) {
    let mut nodes: Vec<[u8; 20]> = Vec::new();
    let mut index = Vec::new();
    let mut data = Vec::new();
    for (i, r) in revs.iter().enumerate() {
        let node_of = |p: i32| -> [u8; 20] {
            if p < 0 {
                [0u8; 20]
            } else {
                nodes[usize::try_from(p).unwrap()]
            }
        };
        let node = hg_node(r.hashed, node_of(r.p1), node_of(r.p2));
        let mut chunk = vec![b'u'];
        chunk.extend_from_slice(r.stored);
        let mut entry = vec![0u8; 64];
        if i == 0 {
            entry[0..4].copy_from_slice(&1u32.to_be_bytes()); // format version 1, not inline
        }
        entry[6..8].copy_from_slice(&r.flags.to_be_bytes());
        entry[8..12].copy_from_slice(&u32::try_from(chunk.len()).unwrap().to_be_bytes());
        entry[12..16].copy_from_slice(&u32::try_from(r.stored.len()).unwrap().to_be_bytes());
        entry[16..20].copy_from_slice(&i32::try_from(i).unwrap().to_be_bytes()); // full snapshot
        entry[20..24].copy_from_slice(&i32::try_from(i).unwrap().to_be_bytes()); // link_rev
        entry[24..28].copy_from_slice(&r.p1.to_be_bytes());
        entry[28..32].copy_from_slice(&r.p2.to_be_bytes());
        entry[32..52].copy_from_slice(&node);
        index.extend_from_slice(&entry);
        data.extend_from_slice(&chunk);
        nodes.push(node);
    }
    let index_path = dir.join(format!("{name}.i"));
    std::fs::write(&index_path, &index).unwrap();
    std::fs::write(dir.join(format!("{name}.d")), &data).unwrap();
    (index_path, nodes)
}

fn hex(node: &[u8; 20]) -> String {
    crate::util::hex(node)
}

#[test]
fn honest_revisions_verify_including_a_merge_and_either_parent_order() {
    let dir = unique_dir("verify-ok");
    let (path, _) = write_revlog(
        &dir,
        "ok",
        &[
            HandRev::honest(b"root\n", -1, -1),
            HandRev::honest(b"child\n", 0, -1),
            // Mercurial's filelog stores a has-meta revision as (null, p) as well as (p, null): the hash
            // is symmetric in its parents, and both orders must verify.
            HandRev::honest(b"swapped\n", -1, 1),
            HandRev::honest(b"merge\n", 1, 2),
            HandRev::honest(b"merge, other order\n", 2, 1),
        ],
    );
    let rl = Revlog::open(&path).unwrap();
    for rev in 0..rl.len() {
        rl.revision(rev)
            .unwrap_or_else(|e| panic!("rev {rev} should verify: {e:?}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn text_altered_without_updating_the_node_is_refused_naming_the_node() {
    let dir = unique_dir("verify-altered");
    let (path, nodes) = write_revlog(
        &dir,
        "bad",
        &[
            HandRev::honest(b"root\n", -1, -1),
            HandRev {
                stored: b"tampered\n",
                hashed: b"original\n",
                p1: 0,
                p2: -1,
                flags: 0,
            },
        ],
    );
    let rl = Revlog::open(&path).unwrap();
    rl.revision(0)
        .expect("the untouched revision still verifies");
    match rl.revision(1) {
        Err(crate::Error::Read(msg)) => {
            assert_eq!(
                msg,
                format!(
                    "revision {} does not match its content (corrupt or crafted store)",
                    hex(&nodes[1])
                )
            );
        }
        other => panic!("expected the exact mismatch Read error, got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_wrong_parent_changes_the_hash_and_is_refused() {
    // The node commits to the parents too: the same text under a different parent does not verify.
    let dir = unique_dir("verify-parent");
    let (path, _) = write_revlog(&dir, "p", &[HandRev::honest(b"a\n", -1, -1)]);
    let mut index = std::fs::read(&path).unwrap();
    // Append a second revision whose node was computed with the root as p1, but whose index entry (copied
    // from the root's) claims null parents.
    let mut second = index[..64].to_vec();
    second[0..4].copy_from_slice(&[0, 0, 0, 0]);
    let root_node: [u8; 20] = index[32..52].try_into().unwrap();
    second[32..52].copy_from_slice(&hg_node(b"a\n", root_node, [0u8; 20]));
    second[16..20].copy_from_slice(&1i32.to_be_bytes());
    index.extend_from_slice(&second); // p1/p2 stay -1 (copied from the root entry)
    std::fs::write(&path, &index).unwrap();
    let mut data = std::fs::read(dir.join("p.d")).unwrap();
    data.extend_from_slice(b"ua\n");
    std::fs::write(dir.join("p.d"), &data).unwrap();
    let rl = Revlog::open(&path).unwrap();
    rl.revision(0).unwrap();
    match rl.revision(1) {
        Err(crate::Error::Read(msg)) => {
            assert!(msg.contains("does not match its content"), "{msg}")
        }
        other => panic!("expected a mismatch, got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_parent_revision_out_of_range_is_a_read_error_not_a_panic() {
    let dir = unique_dir("verify-oob");
    let (path, _) = write_revlog(&dir, "oob", &[HandRev::honest(b"a\n", -1, -1)]);
    let mut index = std::fs::read(&path).unwrap();
    index[24..28].copy_from_slice(&7i32.to_be_bytes()); // p1 = rev 7, which does not exist
    std::fs::write(&path, &index).unwrap();
    let rl = Revlog::open(&path).unwrap();
    assert!(matches!(rl.revision(0), Err(crate::Error::Read(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_filelog_revision_with_copy_metadata_verifies_because_the_header_is_hashed() {
    // A filelog revision's raw text starts with `\1\ncopy: …\ncopyrev: …\n\1\n`; the node hashes all of it.
    let dir = unique_dir("verify-meta");
    let with_header: &[u8] =
        b"\x01\ncopy: old.txt\ncopyrev: 0123456789abcdef0123456789abcdef01234567\n\x01\ncontent\n";
    let (path, nodes) = write_revlog(&dir, "meta", &[HandRev::honest(with_header, -1, -1)]);
    let rl = Revlog::open(&path).unwrap();
    assert_eq!(rl.revision(0).unwrap(), with_header);

    // ... and a node computed over the header-stripped text does NOT verify the stored header'd text.
    let stripped: &[u8] = b"content\n";
    assert_ne!(nodes[0], hg_node(stripped, [0; 20], [0; 20]));
    let dir2 = unique_dir("verify-meta-stripped");
    let (path2, _) = write_revlog(
        &dir2,
        "meta",
        &[HandRev {
            stored: with_header,
            hashed: stripped,
            p1: -1,
            p2: -1,
            flags: 0,
        }],
    );
    let rl2 = Revlog::open(&path2).unwrap();
    assert!(matches!(rl2.revision(0), Err(crate::Error::Read(_))));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

// The revision-flag table (release-prep §1): which flags still verify, which are refused.

fn flagged(flags: u16) -> Result<Vec<u8>, crate::Error> {
    let dir = unique_dir("flags");
    let (path, _) = write_revlog(
        &dir,
        "f",
        &[HandRev {
            stored: b"text\n",
            hashed: b"text\n",
            p1: -1,
            p2: -1,
            flags,
        }],
    );
    let rl = Revlog::open(&path).unwrap();
    let r = rl.revision(0);
    let _ = std::fs::remove_dir_all(&dir);
    r
}

#[test]
fn the_hash_neutral_flags_verify_as_normal() {
    for (name, flag) in [
        ("has-copies-info", 1u16 << 12),
        ("has-meta", 1 << 11),
        ("delta-is-snapshot", 1 << 10),
        ("delta-has-quality", 1 << 9),
        ("delta-is-good", 1 << 8),
        ("delta-p1-small", 1 << 7),
        ("delta-p2-small", 1 << 6),
    ] {
        assert_eq!(
            flagged(flag).unwrap(),
            b"text\n",
            "flag {name} should verify"
        );
    }
    assert_eq!(
        flagged((1 << 12) | (1 << 11) | (1 << 10)).unwrap(),
        b"text\n"
    );
}

fn assert_refused(flags: u16, feature: &str) {
    match flagged(flags) {
        Err(crate::Error::FloorRefusal { feature: f, .. }) => assert_eq!(f, feature),
        other => panic!("flags {flags:#06x}: expected FloorRefusal({feature}), got {other:?}"),
    }
}

#[test]
fn flags_whose_stored_text_is_not_the_hashed_text_are_refused_by_name() {
    assert_refused(1 << 15, "censored-revision");
    assert_refused(1 << 14, "ellipsis-revision");
    assert_refused(1 << 13, "external-storage-revision");
    // A neutral flag does not rescue a refused one.
    assert_refused((1 << 14) | (1 << 11), "ellipsis-revision");
}

#[test]
fn a_flag_bit_mercurial_does_not_define_is_refused() {
    for bit in 0..6u16 {
        assert_refused(1 << bit, "unknown-revision-flag");
    }
}

// ---- review 012 F-2: the collision path and the ordinary path through the same helper ----------------

const SHAMBLES: &[u8] = include_bytes!("testdata/sha-mbles-1.bin");

fn arr20(b: &[u8]) -> [u8; 20] {
    b.try_into().unwrap()
}

#[test]
fn a_sha1_collision_input_is_refused_with_the_exact_collision_error() {
    // The SHAmbles vector, split so it is fed to the hash as `lo ‖ hi ‖ text` (the real chosen-prefix
    // collision block), exactly as a crafted revision would present it.
    assert_eq!(SHAMBLES.len(), 640);
    let lo = arr20(&SHAMBLES[0..20]);
    let hi = arr20(&SHAMBLES[20..40]);
    let text = &SHAMBLES[40..];
    let node = [0xabu8; 20];
    let err = super::check_revision_hash(&node, &lo, &hi, text).unwrap_err();
    let expected = format!(
        "revision {} triggers SHA-1 collision detection (crafted store)",
        crate::util::hex(&node)
    );
    assert!(
        matches!(&err, crate::Error::Read(m) if *m == expected),
        "expected the exact collision error, got {err:?}"
    );
}

#[test]
fn an_ordinary_input_passes_through_the_same_helper_and_a_wrong_node_does_not() {
    use sha1_checked::{Digest, Sha1};
    let lo = [1u8; 20];
    let hi = [2u8; 20];
    let text = b"ordinary revision text";
    let mut h = Sha1::new();
    Digest::update(&mut h, lo);
    Digest::update(&mut h, hi);
    Digest::update(&mut h, text);
    let node: [u8; 20] = h.finalize().into();
    super::check_revision_hash(&node, &lo, &hi, text).unwrap();

    let wrong = [0u8; 20];
    let err = super::check_revision_hash(&wrong, &lo, &hi, text).unwrap_err();
    let expected = format!(
        "revision {} does not match its content (corrupt or crafted store)",
        crate::util::hex(&wrong)
    );
    assert!(matches!(&err, crate::Error::Read(m) if *m == expected));
}

// ---- RFC 013 D-1: an absent file is an error only when the revlog needs it -----------------------------------

#[test]
fn an_absent_data_file_is_a_read_error_when_the_index_stores_data() {
    let dir = unique_dir("absent-d-needed");
    let index = write_single_rev_revlog(&dir, "f", b"u hello", 6);
    std::fs::remove_file(dir.join("f.d")).unwrap();
    match Revlog::open_with_data(&index, &dir.join("f.d"), None, "the data file of f") {
        Err(crate::Error::Read(m)) => {
            assert!(m.contains("the data file of f not found at"), "{m}");
            assert!(m.contains("f.d"), "names the file: {m}");
        }
        other => panic!("expected a Read error, got {:?}", other.map(|_| ())),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_absent_data_file_is_nothing_to_read_when_every_entry_is_empty() {
    let dir = unique_dir("absent-d-empty");
    // one revision whose stored chunk is empty (comp_len 0): the index says everything there is to say.
    let index = write_single_rev_revlog(&dir, "f", b"", 0);
    std::fs::remove_file(dir.join("f.d")).unwrap();
    let rl = Revlog::open_with_data(&index, &dir.join("f.d"), None, "the data file").unwrap();
    assert_eq!(rl.len(), 1, "the revlog reads as its index says");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_a_real_not_found_of_the_index_says_not_found() {
    let dir = unique_dir("absent-i");
    let missing = dir.join("nope.i");
    match Revlog::open_with_data(
        &missing,
        &dir.join("nope.d"),
        Some("filelog for x not found at y"),
        "d",
    ) {
        Err(crate::Error::Read(m)) => assert_eq!(m, "filelog for x not found at y"),
        other => panic!(
            "expected the not-found message, got {:?}",
            other.map(|_| ())
        ),
    }
    // Any other I/O error keeps its own text: an unreadable index is not reported as "not found".
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let unreadable = dir.join("locked.i");
        std::fs::write(&unreadable, [0u8; 64]).unwrap();
        std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&unreadable).is_err() {
            match Revlog::open_with_data(
                &unreadable,
                &dir.join("locked.d"),
                Some("filelog for x not found at y"),
                "d",
            ) {
                Err(crate::Error::Read(m)) => {
                    assert!(
                        !m.contains("not found at y"),
                        "a permission error is not 'not found': {m}"
                    );
                    assert!(m.contains("locked.i"), "{m}");
                }
                other => panic!("expected a Read error, got {:?}", other.map(|_| ())),
            }
        } else {
            eprintln!("skipping the permission half: this user can read a mode-000 file (root)");
        }
        std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- RFC 025 D-4: the revision cache (`keep_last_revision`) ---------------------------------------
//
// These tests build a real Mercurial repository with a long delta chain (400 one-line changes to a
// 2,000-line file), so `keep_last_revision` has chains worth skipping through, and compare a cached
// revlog's behavior against a fresh one with no cache at all.

/// A tiny, deterministic, dependency-free PRNG (xorshift64) — used only to build test fixtures.
struct Xorshift64(u64);

impl Xorshift64 {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

/// One line of fixed pseudo-random content (same seed, same bytes, every run) — long and incompressible
/// enough that 2,000 of them push the filelog this builds past Mercurial's inline-to-split threshold
/// (confirmed empirically: short or highly-repetitive filler compresses too well to do so).
fn noisy_line(rng: &mut Xorshift64, i: usize) -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut s = format!("line {i:04} ");
    for _ in 0..100 {
        let idx = usize::try_from(rng.next_u64() % ALPHABET.len() as u64).unwrap();
        s.push(char::from(ALPHABET[idx]));
    }
    s.push('\n');
    s
}

/// A deterministic shuffle of `0..n` (Fisher-Yates over [`Xorshift64`]) — reproducible across runs.
fn shuffled_order(n: usize, seed: u64) -> Vec<usize> {
    let mut rng = Xorshift64::new(seed);
    let mut order: Vec<usize> = (0..n).collect();
    for i in (1..n.max(1)).rev() {
        let j = usize::try_from(rng.next_u64() % (i as u64 + 1)).unwrap();
        order.swap(i, j);
    }
    order
}

/// RFC 025 D-4: a repository whose `big.txt` filelog, and whose manifest log, both build a long p1
/// delta chain under the default store (generaldelta, sparse-revlog) — the shape the revision cache is
/// for — and whose `big.txt` filelog is specifically a **split** store (not inline), needed by the
/// corruption test below. 199 untouched decoy files make the manifest itself large enough that
/// Mercurial prefers deltas over repeated full snapshots for it, exactly as real repositories with many
/// tracked files do (RFC 025's own evidence, tortoisehg-thg's manifest log). An initial commit writes
/// every decoy file plus `big.txt` (2,000 lines of fixed pseudo-random content, long and incompressible
/// enough to push its filelog past the inline-to-split threshold); 400 more commits each change exactly
/// one line of `big.txt`, relative to the commit before it.
fn build_long_chain_repo() -> Repo {
    let r = Repo::new();
    for i in 0..199usize {
        r.write(&format!("f{i:03}.txt"), &format!("file {i} initial\n"));
    }
    let mut rng = Xorshift64::new(0x5EED_1234_0000_0001);
    let mut lines: Vec<String> = (0..2000).map(|i| noisy_line(&mut rng, i)).collect();
    r.write("big.txt", &lines.concat());
    r.commit(
        "1136239445",
        "initial: 199 decoy files, and big.txt's 2000 lines",
    );
    for i in 0..400usize {
        lines[i % 2000] = noisy_line(&mut rng, i);
        r.write("big.txt", &lines.concat());
        r.commit(&(1136239446 + i as u64).to_string(), &format!("change {i}"));
    }
    r
}

/// Whether the revlog at `index_path` is inline (data interleaved in the `.i`) or split (a separate
/// `.d`), read the same way [`Revlog::from_bytes`] does: the inline flag bit of the first index word.
fn is_inline(index_path: &Path) -> bool {
    let buf = std::fs::read(index_path).unwrap();
    if buf.len() < 4 {
        return false;
    }
    let word = u32::from_be_bytes(buf[0..4].try_into().unwrap());
    word & (1 << 16) != 0
}

#[test]
fn keeping_the_last_revision_gives_the_same_texts_and_does_less_work() {
    if !hg_available() {
        eprintln!("skipping: hg not on PATH");
        return;
    }
    let r = build_long_chain_repo();
    let store = r.store();
    let manifest_path = store.join("00manifest.i");
    let filelog_path = store.join("data/big.txt.i");
    assert!(
        !is_inline(&filelog_path),
        "the filelog must be a split store for the corruption test below to be meaningful"
    );

    for path in [&manifest_path, &filelog_path] {
        let fresh = Revlog::open(path).expect("open fresh");
        let cached = Revlog::open(path)
            .expect("open cached")
            .keep_last_revision();
        let n = fresh.len();
        assert!(
            n > 400,
            "{path:?}: expected a long chain, got {n} revisions"
        );

        let orders: Vec<Vec<usize>> = vec![
            (0..n).collect(),
            (0..n).rev().collect(),
            shuffled_order(n, 0x1357_9bdf),
        ];
        for order in &orders {
            for &rev in order {
                let want = fresh.revision(rev).expect("fresh reconstruct");
                let got = cached.revision(rev).expect("cached reconstruct");
                assert_eq!(got, want, "{path:?}: revision {rev} differs in this order");
            }
        }
    }

    // The work is less: reading the manifest log's revisions in order, a cached revlog decompresses at
    // most 2x its revision count, and strictly fewer times than a revlog with no cache at all.
    let n = Revlog::open(&manifest_path).unwrap().len();

    let fresh = Revlog::open(&manifest_path).unwrap();
    let before = decompress_calls();
    for rev in 0..n {
        fresh.revision(rev).unwrap();
    }
    let without_cache = decompress_calls() - before;

    let cached = Revlog::open(&manifest_path).unwrap().keep_last_revision();
    let before = decompress_calls();
    for rev in 0..n {
        cached.revision(rev).unwrap();
    }
    let with_cache = decompress_calls() - before;

    eprintln!(
        "manifest decompress calls over {n} revisions, in order: without the cache {without_cache}, \
         with it {with_cache}"
    );
    assert!(
        with_cache <= 2 * n as u64,
        "at most 2 decompress calls per revision reading in order, got {with_cache} over {n} revisions"
    );
    assert!(
        with_cache < without_cache,
        "the cache must do less work: {with_cache} is not less than {without_cache}"
    );
}

/// The first error met reading `order` through `rl`, as text (its [`crate::Error`]'s `Debug` form
/// carries both its kind and its message) — `None` if every read in `order` succeeds.
fn first_error(rl: &Revlog, order: &[usize]) -> Option<String> {
    for &rev in order {
        if let Err(e) = rl.revision(rev) {
            return Some(format!("{e:?}"));
        }
    }
    None
}

#[test]
fn keeping_the_last_revision_fails_the_same_way_as_a_fresh_revlog() {
    if !hg_available() {
        eprintln!("skipping: hg not on PATH");
        return;
    }
    let r = build_long_chain_repo();
    let store = r.store();
    let filelog_path = store.join("data/big.txt.i");
    assert!(!is_inline(&filelog_path), "the filelog must be split");

    // Corrupt one byte near the middle of a delta chunk at revision j, near the middle of the whole
    // revlog, in a throwaway copy — the original repository is left alone for the ceiling check below.
    let dir = unique_dir("h-revision-cache-corrupt");
    let corrupt_i = dir.join("big.txt.i");
    let corrupt_d = dir.join("big.txt.d");
    std::fs::copy(&filelog_path, &corrupt_i).unwrap();
    std::fs::copy(store.join("data/big.txt.d"), &corrupt_d).unwrap();

    let n = Revlog::open(&corrupt_i).unwrap().len();
    let j = n / 2;
    let (data_pos, comp_len) = {
        let rl = Revlog::open(&corrupt_i).unwrap();
        let e = rl.entry(j).unwrap();
        (e.data_pos, e.comp_len)
    };
    assert!(
        comp_len > 2,
        "revision {j}'s stored chunk is too small to corrupt meaningfully"
    );
    let mut data = std::fs::read(&corrupt_d).unwrap();
    let at = data_pos + comp_len / 2;
    data[at] ^= 0xFF;
    std::fs::write(&corrupt_d, &data).unwrap();

    for order in [
        (0..n).collect::<Vec<usize>>(),
        (0..n).rev().collect::<Vec<usize>>(),
    ] {
        let fresh = Revlog::open(&corrupt_i).unwrap();
        let cached = Revlog::open(&corrupt_i).unwrap().keep_last_revision();
        let want = first_error(&fresh, &order);
        let got = first_error(&cached, &order);
        assert!(
            want.is_some(),
            "corrupting revision {j} must make some read in this order fail"
        );
        assert_eq!(
            got, want,
            "the first error met must be the same with or without the cache"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);

    // Another ceiling never uses the kept text: on the pristine (uncorrupted) repository, keep
    // revision k under the default ceiling, then read k+1 under a ceiling too small for it. It must
    // fail with the same `ResourceLimit` as a revlog that never kept anything.
    let k = n / 2;
    let small = Limits {
        max_revision_bytes: 1024,
    };
    let cached = Revlog::open(&filelog_path).unwrap().keep_last_revision();
    cached
        .revision_with(k, &Limits::default())
        .expect("keep revision k under the default ceiling");
    let cached_err = cached
        .revision_with(k + 1, &small)
        .expect_err("k+1's full text is far over 1024 bytes");
    let fresh = Revlog::open(&filelog_path).unwrap();
    let fresh_err = fresh
        .revision_with(k + 1, &small)
        .expect_err("the same ceiling refuses a fresh revlog identically");
    match (&cached_err, &fresh_err) {
        (
            crate::Error::ResourceLimit {
                what: w1,
                ceiling: c1,
            },
            crate::Error::ResourceLimit {
                what: w2,
                ceiling: c2,
            },
        ) => {
            assert_eq!(w1, w2);
            assert_eq!(c1, c2);
        }
        other => panic!("expected matching ResourceLimit errors, got {other:?}"),
    }
}

#[test]
fn a_node_check_failure_is_never_kept_and_does_not_poison_the_next_read() {
    // Two revisions whose stored text decompresses cleanly (so neither a decompression error nor a
    // CR-17 length mismatch gets in the way) but whose node does not match it — isolating the "failed
    // its node check" case from the general "same failure" case above, which corrupts the stored bytes
    // themselves.
    let dir = unique_dir("node-check-never-kept");
    let (path, _) = write_revlog(
        &dir,
        "bad",
        &[
            HandRev::honest(b"root\n", -1, -1),
            HandRev {
                stored: b"tampered one\n",
                hashed: b"original one\n",
                p1: 0,
                p2: -1,
                flags: 0,
            },
            HandRev {
                stored: b"tampered two\n",
                hashed: b"original two\n",
                p1: 1,
                p2: -1,
                flags: 0,
            },
        ],
    );
    let cached = Revlog::open(&path).unwrap().keep_last_revision();
    let fresh = Revlog::open(&path).unwrap();

    let j = 1;
    let cached_err = cached
        .revision(j)
        .expect_err("revision j's node does not match");
    let fresh_err = fresh
        .revision(j)
        .expect_err("the same mismatch on a fresh revlog");
    assert_eq!(
        format!("{cached_err:?}"),
        format!("{fresh_err:?}"),
        "reading j fails the same way with or without the cache"
    );

    let cached_err = cached
        .revision(j + 1)
        .expect_err("revision j+1's node does not match either");
    let fresh_err = fresh
        .revision(j + 1)
        .expect_err("the same mismatch on a fresh revlog");
    assert_eq!(
        format!("{cached_err:?}"),
        format!("{fresh_err:?}"),
        "reading j+1 afterwards fails exactly as it does on a fresh revlog — j's failed node check kept \
         nothing that could have changed this"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
