#!/usr/bin/env bash
# check-design.sh PART: checks one part of the design, and fails on a finding that
# known-design-failures.tsv does not list. Each row there is a code, the first
# element the finding names, and the ticket that settles it.
set -uo pipefail

here=$(cd "$(dirname "$0")" && pwd)
fairbanks=${FAIRBANKS:-./target/debug/fairbanks}
said=$(mktemp)
err=$(mktemp)
trap 'rm -f "$said" "$err"' EXIT

"$fairbanks" check --part "$1" design > "$said" 2> "$err"
code=$?
cat "$err"
grep -E '^(design: |Read [0-9]+ \.fair files\.|[0-9]+ errors, [0-9]+ warnings and [0-9]+ gaps\.)' "$said"
if [ "$code" -gt 1 ]; then
  echo "the check itself failed with exit code $code"
  exit "$code"
fi

awk -F'\t' '
  NR == FNR { if ($0 !~ /^#/ && NF == 3) ticket[$1 "\t" $2] = $3; next }
  /^[0-9]+ errors, [0-9]+ warnings and [0-9]+ gaps\./ { split($0, count, " "); told = count[1] + count[3]; summed = 1 }
  /^(error|warning)\[/ {
    of = $0
    sub(/^[^ ]+ [^ ]+ /, "", of)
    of = match(of, /[A-Za-z0-9_]+(\.[A-Za-z0-9_]+)+/) ? substr(of, RSTART, RLENGTH) : ""
    match($0, /\[[^]]+\]/)
    row = substr($0, RSTART + 1, RLENGTH - 2) "\t" of
    if (row in ticket) { known++; print "known, " ticket[row] ": " row }
    else { fresh++; print "NEW: " $0 }
  }
  END {
    printf "%d known, %d new\n", known, fresh
    if (!summed || known + fresh != told) { print "the summary counts " told; exit 1 }
    exit fresh > 0
  }' "$here/known-design-failures.tsv" "$said"
