#!/bin/sh
# Finish a web bundle produced by `dx bundle --web --release`.
# Usage: scripts/finish-bundle.sh [dist/public]
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
dir=${1:-dist/public}

# dx re-encodes every PNG it copies from public/, which makes the already
# optimised icons several times larger. Put the originals back.
cp "$root"/public/*.png "$dir"/

cd "$dir"

# Write the build version and the precache list into the service worker.
files=$(find . -type f ! -name sw.js ! -name CNAME ! -name '*.br' ! -name '*.gz' | LC_ALL=C sort)
version=$(echo "$files" | xargs sha256sum | sha256sum | cut -c1-16)
list=$(echo "$files" | sed 's|^\./index\.html$|/|; s|^\./|/|; s|.*|"&"|' | paste -sd, -)

# dx minifies public/*.js, so match the string tokens rather than whole lines
sed -i \
  -e "s|__SW_VERSION__|$version|" \
  -e "s|\\[\"__SW_PRECACHE__\"\\]|[$list]|" \
  sw.js
grep -q "$version" sw.js && ! grep -q '\["__SW_PRECACHE__"\]' sw.js || {
  echo "finish-bundle: failed to inject into $dir/sw.js" >&2
  exit 1
}

echo "sw.js: version $version, $(echo "$files" | wc -l) files precached"
