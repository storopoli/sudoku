#!/bin/sh
set -eu

file=.github/workflows/gh-pages.yml
expected='--data "{\"hosts\":[\"${SITE_HOST}\"]}"'

if grep -q purge_everything "$file"; then
  echo "error: Purge hosts for SITE_HOST. purge_everything clears every site on the zone." >&2
  exit 1
fi

if ! grep -F -q -e "$expected" "$file"; then
  echo "error: The purge request must send {\"hosts\":[\"\${SITE_HOST}\"]}." >&2
  exit 1
fi
