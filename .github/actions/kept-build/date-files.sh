#!/usr/bin/env bash
# Cargo builds a crate again when one of its files is newer than its last build, and a checkout makes every file new.
# `target/file-dates` keeps when each file last changed, with the hash of what it held. This gives a file its kept date
# while it holds the same, and the present time once it does not.
set -euo pipefail

dates=target/file-dates
mkdir -p target
touch "$dates"
git -c core.quotepath=off ls-files --stage | awk -F '\t' -v now="$(date +%s)" -v dates="$dates" '
  BEGIN {
    while ((getline line < dates) > 0) {
      at = index(line, "\t")
      kept[substr(line, at + 1)] = substr(line, 1, at - 1)
    }
  }
  {
    split($1, entry, " ")
    file = entry[2] "\t" $2
    print (file in kept ? kept[file] : now) "\t" file
  }' > "$dates.new"
mv "$dates.new" "$dates"

cut -f 1 "$dates" | sort -u | while read -r at; do
  awk -F '\t' -v at="$at" '$1 == at { print $3 }' "$dates" | tr '\n' '\0' | xargs -0 touch --no-dereference --date="@$at"
  echo "$(date --date="@$at" --utc +%FT%TZ): $(cut -f 1 "$dates" | grep -cx "$at") files"
done
