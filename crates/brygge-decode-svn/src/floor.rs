//! The Subversion decoder's floor (RFC 006 D-4, CF-03): the owner-ratified list of features refused
//! rather than approximated. **One declared list** — every refusal site names its feature from here,
//! never a duplicated string literal — and the same list is what `decode()` records into provenance as
//! `params["floor"]`, so a reviewer reads from the artifact which floor applied (PR-5). Changing this
//! list is a reviewed code change, not a runtime knob: no caller can turn a floor item off.

/// `svn:externals` on any node: it references other repositories, which brygge does not follow. The
/// identifier is deliberately not the property's own name (`svn:externals`, see
/// [`crate::props::SVN_EXTERNALS`]): a floor feature is a lowercase kebab-case identifier.
pub(crate) const EXTERNALS: &str = "svn-externals";
/// A URL or other remote source: brygge dumps only a local repository. Spelled identically in the CVS
/// decoder, since it is the same concept.
pub(crate) const REMOTE_SOURCE: &str = "remote-source";

/// Every refused feature, in the order this module declares them. This is the list recorded into
/// provenance (`params["floor"]`) and the list an architect review changes to change the floor.
pub(crate) const ALL: &[&str] = &[EXTERNALS, REMOTE_SOURCE];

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
