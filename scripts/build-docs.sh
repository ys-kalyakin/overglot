#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

"$root/scripts/check-docs-parity.sh"

mdbook="${MDBOOK:-mdbook}"
if ! command -v "$mdbook" >/dev/null 2>&1; then
  echo "mdBook 0.5.4 is required. Install it from https://github.com/rust-lang/mdBook/releases/tag/v0.5.4" >&2
  exit 1
fi
echo "Building with $("$mdbook" --version)"

rm -rf "$root/docs/book/site"
"$mdbook" build "$root/docs/book/en"
"$mdbook" build "$root/docs/book/ru"

mkdir -p "$root/docs/book/site/en" "$root/docs/book/site/ru"
cp -a "$root/docs/book/en/book/." "$root/docs/book/site/en/"
cp -a "$root/docs/book/ru/book/." "$root/docs/book/site/ru/"
cp "$root/docs/book/landing/index.html" "$root/docs/book/site/index.html"
touch "$root/docs/book/site/.nojekyll"

echo "Documentation site assembled at docs/book/site/"
