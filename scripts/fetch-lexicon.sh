#!/usr/bin/env sh
# Download the pinned upstream Hunspell en_US dictionary archive used by the
# OCR gibberish filter and install it at
# crates/overglot-ocr/data/hunspell-en_US.zip.
#
# The application performs the same download, verification, and unpack on
# first start (see crates/overglot-ocr/src/lexicon_install.rs). This script
# exists for tests and CI so the archive is available without the runtime.
#
# The script is idempotent: when the installed archive already matches the
# manifest hash it exits successfully without touching the network.
#
# Overrides (used by tests and CI):
#   OVERGLOT_LEXICON_MANIFEST  manifest path (default: data/lexicon.toml
#                              next to the installed archive)
#   OVERGLOT_LEXICON_DEST      destination archive path
#
# Requirements: curl (or wget), sha256sum.

set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
DATA_DIR="$ROOT/crates/overglot-ocr/data"
MANIFEST=${OVERGLOT_LEXICON_MANIFEST:-"$DATA_DIR/lexicon.toml"}
DEST=${OVERGLOT_LEXICON_DEST:-"$DATA_DIR/hunspell-en_US.zip"}

manifest_field() {
    key=$1
    sed -n "s/^[[:space:]]*$key[[:space:]]*=[[:space:]]*\"\{0,1\}\([^\"]*\)\"\{0,1\}[[:space:]]*\$/\1/p" "$MANIFEST" | head -n 1
}

URL=$(manifest_field artifact_url)
EXPECTED_SIZE=$(manifest_field size)
EXPECTED_SHA=$(manifest_field sha256)

for value in "$URL" "$EXPECTED_SIZE" "$EXPECTED_SHA"; do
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

if command -v curl >/dev/null 2>&1; then
    FETCH="curl -fsSL -o"
elif command -v wget >/dev/null 2>&1; then
    FETCH="wget -q -O"
else
    echo "fetch-lexicon: curl or wget is required" >&2
    exit 1
fi

mkdir -p "$(dirname -- "$DEST")"
TMP="$DEST.tmp.$$"
# shellcheck disable=SC2086
$FETCH "$TMP" "$URL"

ACTUAL_SIZE=$(wc -c < "$TMP" | tr -d ' ')
ACTUAL_SHA=$(sha256sum "$TMP" | cut -d' ' -f1)

if [ "$ACTUAL_SIZE" != "$EXPECTED_SIZE" ] || [ "$ACTUAL_SHA" != "$EXPECTED_SHA" ]; then
    echo "fetch-lexicon: downloaded archive does not match the manifest" >&2
    echo "  size:   expected $EXPECTED_SIZE, got $ACTUAL_SIZE" >&2
    echo "  sha256: expected $EXPECTED_SHA, got $ACTUAL_SHA" >&2
    echo "  the pinned upstream tag or URL may have drifted; update" >&2
    echo "  data/lexicon.toml intentionally" >&2
    rm -f "$TMP"
    exit 1
fi

mv -f "$TMP" "$DEST"
echo "fetch-lexicon: installed $DEST ($ACTUAL_SIZE bytes, $ACTUAL_SHA)"
