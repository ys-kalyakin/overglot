#!/usr/bin/env sh
# Generate the normalized ESDB/SCOWL size-35 English word list used by the
# OCR gibberish filter and install it at crates/overglot-ocr/data/en-35.txt.
#
# The list is NOT stored in the repository. This script clones the upstream
# ESDB repository at the tag pinned in data/lexicon.toml, builds the SQLite
# database, generates the word list, normalizes it (alphabetic tokens,
# lowercased, de-duplicated, sorted), verifies the byte size and SHA-256
# recorded in the manifest, and atomically replaces the destination file.
#
# The script is idempotent: when the installed file already matches the
# manifest hash it exits successfully without touching the network.
#
# Overrides (used by tests and CI):
#   OVERGLOT_LEXICON_MANIFEST  manifest path (default: data/lexicon.toml
#                              next to the fetched list)
#   OVERGLOT_LEXICON_DEST      destination word-list path
#   OVERGLOT_LEXICON_CACHE     work directory for the upstream checkout
#
# Requirements: git, python3 (with its sqlite3 module), sha256sum, make.

set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
DATA_DIR="$ROOT/crates/overglot-ocr/data"
MANIFEST=${OVERGLOT_LEXICON_MANIFEST:-"$DATA_DIR/lexicon.toml"}
DEST=${OVERGLOT_LEXICON_DEST:-"$DATA_DIR/en-35.txt"}

manifest_field() {
    key=$1
    sed -n "s/^[[:space:]]*$key[[:space:]]*=[[:space:]]*\"\{0,1\}\([^\"]*\)\"\{0,1\}[[:space:]]*\$/\1/p" "$MANIFEST" | head -n 1
}

REPOSITORY=$(manifest_field source_repository)
TAG=$(manifest_field source_tag)
SCOWL_SIZE=$(manifest_field scowl_size)
SPELLINGS=$(manifest_field spellings)
VARIANT_LEVEL=$(manifest_field variant_level)
EXPECTED_SIZE=$(manifest_field size)
EXPECTED_SHA=$(manifest_field sha256)

for value in "$REPOSITORY" "$TAG" "$SCOWL_SIZE" "$SPELLINGS" "$VARIANT_LEVEL" \
    "$EXPECTED_SIZE" "$EXPECTED_SHA"; do
    if [ -z "$value" ]; then
        echo "fetch-lexicon: missing or unparsable field in $MANIFEST" >&2
        exit 1
    fi
done

if ! command -v sha256sum >/dev/null 2>&1; then
    echo "fetch-lexicon: sha256sum is required" >&2
    exit 1
fi

# Idempotency: a destination whose hash already matches is left untouched.
if [ -f "$DEST" ]; then
    CURRENT_SHA=$(sha256sum "$DEST" | cut -d' ' -f1)
    if [ "$CURRENT_SHA" = "$EXPECTED_SHA" ]; then
        echo "fetch-lexicon: $DEST already matches the manifest; skipping"
        exit 0
    fi
fi

for tool in git python3 make; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "fetch-lexicon: $tool is required to generate the word list" >&2
        exit 1
    fi
done

CACHE=${OVERGLOT_LEXICON_CACHE:-"${XDG_CACHE_HOME:-$HOME/.cache}/overglot/lexicon"}
CHECKOUT="$CACHE/wordlist"

# Reuse the cached checkout only when it carries the pinned tag.
if [ -f "$CHECKOUT/.overglot-tag" ]; then
    CACHED_TAG=$(cat "$CHECKOUT/.overglot-tag")
    if [ "$CACHED_TAG" != "$TAG" ]; then
        rm -rf "$CHECKOUT"
    fi
elif [ -e "$CHECKOUT" ]; then
    rm -rf "$CHECKOUT"
fi

if [ ! -d "$CHECKOUT" ]; then
    mkdir -p "$CACHE"
    echo "fetch-lexicon: cloning $REPOSITORY at $TAG"
    git clone --depth 1 --branch "$TAG" "$REPOSITORY" "$CHECKOUT"
    printf '%s\n' "$TAG" > "$CHECKOUT/.overglot-tag"
fi

if [ ! -f "$CHECKOUT/scowl.db" ]; then
    echo "fetch-lexicon: building the ESDB database (a few minutes)"
    make -C "$CHECKOUT" scowl.db
fi

RAW="$CACHE/en-35.raw.txt"
(cd "$CHECKOUT" && ./scowl --db scowl.db word-list "$SCOWL_SIZE" "$SPELLINGS" "$VARIANT_LEVEL") > "$RAW"

NORMALIZED="$CACHE/en-35.normalized.txt"
python3 - "$RAW" "$NORMALIZED" <<'EOF'
import re
import sys

raw_path, out_path = sys.argv[1], sys.argv[2]
tokens = set()
with open(raw_path, encoding="utf-8") as raw:
    for line in raw:
        for token in re.findall(r"[^\W\d_]+", line, re.UNICODE):
            tokens.add(token.lower())
with open(out_path, "w", encoding="utf-8", newline="\n") as out:
    for token in sorted(tokens):
        out.write(token + "\n")
EOF

ACTUAL_SIZE=$(wc -c < "$NORMALIZED" | tr -d ' ')
ACTUAL_SHA=$(sha256sum "$NORMALIZED" | cut -d' ' -f1)

if [ "$ACTUAL_SIZE" != "$EXPECTED_SIZE" ] || [ "$ACTUAL_SHA" != "$EXPECTED_SHA" ]; then
    echo "fetch-lexicon: generated word list does not match the manifest" >&2
    echo "  size:   expected $EXPECTED_SIZE, got $ACTUAL_SIZE" >&2
    echo "  sha256: expected $EXPECTED_SHA, got $ACTUAL_SHA" >&2
    echo "  the pinned upstream tag, generation parameters, or normalization" >&2
    echo "  may have drifted; update data/lexicon.toml intentionally" >&2
    exit 1
fi

mkdir -p "$(dirname -- "$DEST")"
TMP="$DEST.tmp.$$"
cp "$NORMALIZED" "$TMP"
mv -f "$TMP" "$DEST"
echo "fetch-lexicon: installed $DEST ($ACTUAL_SIZE bytes, $ACTUAL_SHA)"
