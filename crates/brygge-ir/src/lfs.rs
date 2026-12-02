//! The Git LFS pointer grammar (RFC 023 D-2): recognizing a blob, by its bytes alone, as a Git LFS
//! pointer. brygge never reads `.gitattributes` for this, never fetches the file a pointer names, and
//! never evaluates anything but the format of the bytes already in hand.

/// True if, and only if, `bytes` is a Git LFS pointer in the specification's own format (RFC 023 D-2,
/// git-lfs `docs/spec.md` v1). No allocation, no indexing by a value taken from `bytes`, and no
/// `unwrap`/`expect`: this parses untrusted blob content, and every slice comes from `split`,
/// `strip_prefix` or `get`.
#[must_use]
pub fn is_pointer(bytes: &[u8]) -> bool {
    // 1. Size and encoding.
    if bytes.is_empty() || bytes.len() > 1023 {
        return false;
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };

    // 2. Lines: no `\r` anywhere, the last byte is `\n`, and no line (once split on `\n`) is empty.
    if text.contains('\r') || !text.ends_with('\n') {
        return false;
    }
    // `text` ends in `\n`, so splitting on it yields one trailing empty element after the last real
    // line; `strip_suffix` removes exactly that terminator, never a line's own content.
    let Some(body) = text.strip_suffix('\n') else {
        return false;
    };
    let mut lines = body.split('\n');

    // 3. The first line is exactly one of the two accepted version lines.
    let Some(first) = lines.next() else {
        return false;
    };
    if first != "version https://git-lfs.github.com/spec/v1"
        && first != "version https://hawser.github.com/spec/v1"
    {
        return false;
    }

    // 4./5./6. Every later line is `<key> <value>`, keys strictly ascending, `oid` and `size` present
    // and well formed.
    let mut last_key: Option<&str> = None;
    let mut saw_oid = false;
    let mut saw_size = false;
    for line in lines {
        if line.is_empty() {
            return false;
        }
        let Some((key, value)) = line.split_once(' ') else {
            return false;
        };
        // `split_once` already excludes the separating space from both halves; a second space right
        // after it would show up as a leading space in `value`, which the spec's "exactly one space"
        // rule refuses.
        if value.is_empty() || value.starts_with(' ') || value.contains('\r') {
            return false;
        }
        if !is_valid_key(key) {
            return false;
        }
        // The first line already is the pointer's one `version` key (RFC 023 D-2.3); a later line
        // repeating it as an ordinary `<key> <value>` pair would duplicate a key already present,
        // which D-2.5 refuses.
        if key == "version" {
            return false;
        }
        if last_key.is_some_and(|last| key <= last) {
            return false;
        }
        last_key = Some(key);
        match key {
            "oid" => {
                if !is_valid_oid(value) {
                    return false;
                }
                saw_oid = true;
            }
            "size" => {
                if !is_valid_size(value) {
                    return false;
                }
                saw_size = true;
            }
            _ => {}
        }
    }
    saw_oid && saw_size
}

/// `key` matches `[a-z0-9.-]+` (RFC 023 D-2.4).
fn is_valid_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
}

/// `oid`'s value is `sha256:` followed by exactly 64 lowercase hex characters (RFC 023 D-2.6).
fn is_valid_oid(value: &str) -> bool {
    let Some(hex) = value.strip_prefix("sha256:") else {
        return false;
    };
    hex.len() == 64
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `size`'s value is `0`, or a digit `1`-`9` followed by digits, and fits a `u64` (RFC 023 D-2.6).
/// `str::parse` never panics on overflow — it is the checked arithmetic this rule asks for.
fn is_valid_size(value: &str) -> bool {
    if value == "0" {
        return true;
    }
    let bytes = value.as_bytes();
    match bytes.first() {
        Some(b'1'..=b'9') => {}
        _ => return false,
    }
    if !bytes.iter().all(u8::is_ascii_digit) {
        return false;
    }
    value.parse::<u64>().is_ok()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod mutation;
