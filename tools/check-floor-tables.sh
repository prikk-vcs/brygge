#!/usr/bin/env bash
# Check that each decoder's user guide floor table lists exactly the same identifiers, in the same order, as
# the decoder crate's own README floor table (batch B §2, G-2). G-1 (a #[cfg(test)] beside each crate's
# floor::ALL) already checks the README against the code; this checks the guide against the README, by the
# same extraction rule: the table directly after the header line
#   | Identifier | What is refused | What you can do |
# up to the first following line that does not start with `|` (the `|---|` separator row is skipped).
#
# Usage: tools/check-floor-tables.sh [<repository-root>]     (the root defaults to this script's repository;
#                                                             an argument is for the script's own tests)
set -euo pipefail

if [ $# -gt 1 ]; then
    echo "usage: tools/check-floor-tables.sh [<repository-root>]" >&2
    exit 2
fi
if [ $# -eq 1 ]; then
    cd "$1"
else
    cd "$(dirname "${BASH_SOURCE[0]}")/.."
fi

header='| Identifier | What is refused | What you can do |'

# table_identifiers <file>: the first-column backticked identifiers of the floor table in <file>, one per
# line, in row order.
table_identifiers() {
    local file=$1
    awk -v header="$header" '
        $0 == header { found = 1; next }
        found && /^\|---/ { next }
        found && /^\|/ {
            split($0, cols, "|")
            col = cols[2]
            gsub(/^[ \t]+|[ \t]+$/, "", col)
            gsub(/^`|`$/, "", col)
            print col
            next
        }
        found { exit }
    ' "$file"
}

fail=0

header_count() {
    grep -Fxc -- "$header" "$1" || true
}

check_one() {
    local name=$1 readme=$2 guide=$3
    if [ ! -f "$readme" ]; then
        echo "MISSING: $readme" >&2
        fail=1
        return
    fi
    if [ ! -f "$guide" ]; then
        echo "MISSING: $guide" >&2
        fail=1
        return
    fi
    local readme_headers guide_headers
    readme_headers=$(header_count "$readme")
    guide_headers=$(header_count "$guide")
    if [ "$readme_headers" -ne 1 ] || [ "$guide_headers" -ne 1 ]; then
        echo "MISMATCH: $name — expected exactly one floor-table header line in each of $readme ($readme_headers found) and $guide ($guide_headers found)" >&2
        fail=1
        return
    fi
    local readme_ids guide_ids
    readme_ids=$(table_identifiers "$readme")
    guide_ids=$(table_identifiers "$guide")
    if [ "$readme_ids" = "$guide_ids" ]; then
        echo "ok   $name: $guide matches $readme"
    else
        echo "MISMATCH: $name — $guide does not match $readme" >&2
        echo "  $readme: $(printf '%s' "$readme_ids" | tr '\n' ' ')" >&2
        echo "  $guide:  $(printf '%s' "$guide_ids" | tr '\n' ' ')" >&2
        fail=1
    fi
}

check_one git crates/brygge-decode-git/README.md docs/src/guide/git.md
check_one hg  crates/brygge-decode-hg/README.md  docs/src/guide/hg.md
check_one svn crates/brygge-decode-svn/README.md docs/src/guide/svn.md
check_one cvs crates/brygge-decode-cvs/README.md docs/src/guide/cvs.md

if [ "$fail" -eq 0 ]; then
    echo "OK: every decoder guide's floor table matches its crate README."
else
    echo "FAILED: one or more guide floor tables do not match their crate README (see above)."
    exit 1
fi
