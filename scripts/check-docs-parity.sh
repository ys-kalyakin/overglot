#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
en_summary="$root/docs/book/en/src/SUMMARY.md"
ru_summary="$root/docs/book/ru/src/SUMMARY.md"

list_pages() {
  sed -n 's/.*](\([^)]*\.md\)).*/\1/p' "$1"
}

for summary in "$en_summary" "$ru_summary"; do
  if [[ ! -f "$summary" ]]; then
    echo "Missing summary: $summary" >&2
    exit 1
  fi
done

en_pages="$(list_pages "$en_summary")"
ru_pages="$(list_pages "$ru_summary")"

if [[ -z "$en_pages" ]]; then
  echo "No pages listed in $en_summary" >&2
  exit 1
fi

if ! diff -u <(printf '%s\n' "$en_pages") <(printf '%s\n' "$ru_pages"); then
  echo "English and Russian summaries list different pages or order." >&2
  exit 1
fi

while IFS= read -r page; do
  if [[ ! -f "$root/docs/book/en/src/$page" ]]; then
    echo "Missing English page: docs/book/en/src/$page" >&2
    exit 1
  fi
  if [[ ! -f "$root/docs/book/ru/src/$page" ]]; then
    echo "Missing Russian page: docs/book/ru/src/$page" >&2
    exit 1
  fi
done <<< "$en_pages"

duplicates="$(printf '%s\n' "$en_pages" | sort | uniq -d)"
if [[ -n "$duplicates" ]]; then
  echo "Duplicate pages in SUMMARY.md:" >&2
  printf '%s\n' "$duplicates" >&2
  exit 1
fi

if ! cmp -s "$root/docs/book/en/lang-switch.js" "$root/docs/book/ru/lang-switch.js"; then
  echo "docs/book/en/lang-switch.js and docs/book/ru/lang-switch.js differ." >&2
  exit 1
fi

echo "Documentation parity check passed ($(printf '%s\n' "$en_pages" | wc -l | tr -d ' ') pages)."
