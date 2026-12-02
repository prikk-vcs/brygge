//! The CVS decoder's floor (RFC 007 D-4, CF-03): the owner-ratified list of features refused rather than
//! approximated. **One declared list** — every refusal site names its feature from here, never a
//! duplicated string literal — and the same list is what `decode()` records into provenance as
//! `params["floor"]`, so a reviewer reads from the artifact which floor applied (PR-5). Changing this
//! list is a reviewed code change, not a runtime knob: no caller can turn a floor item off.

pub(crate) const REMOTE_SOURCE: &str = "remote-source";
pub(crate) const WHOLE_IMPORT_UNDER_CONFIDENCE_FLOOR: &str = "whole-import-under-confidence-floor";
/// The same repo-relative path exists as both `dir/f,v` (live) and `dir/Attic/f,v` (mainline-deleted) —
/// an inconsistent repository (corrections handoff §2.4/CR-08.3).
pub(crate) const PATH_IN_ATTIC_AND_LIVE: &str = "path-in-attic-and-live";
/// A symlink anywhere under the repository root, file or directory (corrections handoff §2.4/CR-08.4):
/// brygge reads only the repository it is given.
pub(crate) const SYMLINK_IN_REPOSITORY: &str = "symlink-in-repository";
/// A path component that is not valid UTF-8 (corrections handoff §2.4/CR-03): no lossy conversion
/// anywhere on a path.
pub(crate) const NON_UTF8_PATH: &str = "non-utf8-path";
/// A symbol (tag or branch) name that is not valid UTF-8 (corrections handoff §2.4, review 008 R-4): no
/// lossy conversion anywhere identity- or reference-bearing.
pub(crate) const NON_UTF8_SYMBOL_NAME: &str = "non-utf8-symbol-name";
/// A file whose default (vendor) `branch` is set, but which also has trunk revisions after that branch's
/// branch point (`cvs admin -b`) — its main line is ambiguous, and brygge refuses to guess (corrections
/// handoff §2.4, review 008 R-5).
pub(crate) const DEFAULT_BRANCH_WITH_LATER_TRUNK: &str = "default-branch-with-later-trunk";
/// With `--reconstruct-refs`, `trunk` is the reserved name for the main line's own ref (RFC 019
/// refinement, review 136 F-3). A CVS symbol also named `trunk` would collide with it; brygge refuses
/// rather than picking a loser silently.
pub(crate) const RECONSTRUCT_REFS_TRUNK_COLLISION: &str = "reconstruct-refs-trunk-collision";

/// Every refused feature, in the order this module declares them. This is the list recorded into
/// provenance (`params["floor"]`) and the list an architect review changes to change the floor.
pub(crate) const ALL: &[&str] = &[
    REMOTE_SOURCE,
    WHOLE_IMPORT_UNDER_CONFIDENCE_FLOOR,
    PATH_IN_ATTIC_AND_LIVE,
    SYMLINK_IN_REPOSITORY,
    NON_UTF8_PATH,
    NON_UTF8_SYMBOL_NAME,
    DEFAULT_BRANCH_WITH_LATER_TRUNK,
    RECONSTRUCT_REFS_TRUNK_COLLISION,
];

/// The floor as a single comma-joined string, for `params["floor"]` (PR-5).
pub(crate) fn joined() -> String {
    ALL.join(",")
}

#[cfg(test)]
mod readme {
    //! Batch B §2, G-1: the README's floor table lists exactly [`super::ALL`], in order — the code is the
    //! floor, and the README is checked against it, never the other way round.

    use super::ALL;

    const HEADER: &str = "| Identifier | What is refused | What you can do |";

    /// The table's first-column identifiers, in row order, reading from directly after `HEADER` until the
    /// first line that is not a table row.
    fn table_identifiers(readme: &str) -> Vec<String> {
        let start = readme
            .lines()
            .position(|line| line == HEADER)
            .unwrap_or_else(|| panic!("README has no floor-table header line {HEADER:?}"));
        readme
            .lines()
            .skip(start + 1)
            .take_while(|line| line.starts_with('|'))
            .filter(|line| !line.starts_with("|---"))
            .map(|line| {
                let first_column = line
                    .trim_start_matches('|')
                    .split('|')
                    .next()
                    .unwrap_or("")
                    .trim();
                first_column
                    .strip_prefix('`')
                    .and_then(|s| s.strip_suffix('`'))
                    .unwrap_or(first_column)
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn readme_floor_table_matches_floor_all_in_order() {
        let readme = include_str!("../README.md");
        assert_eq!(
            readme.lines().filter(|line| *line == HEADER).count(),
            1,
            "README must have exactly one floor-table header line {HEADER:?}"
        );
        let found = table_identifiers(readme);
        let expected: Vec<String> = ALL.iter().map(|s| s.to_string()).collect();
        assert_eq!(
            found, expected,
            "README floor table {found:?} does not match floor::ALL {expected:?}"
        );
    }
}

#[cfg(test)]
mod tests;
