#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
PREFIX=${PREFIX:-"$HOME/.local"}
BINDIR=${BINDIR:-"$PREFIX/bin"}
DATADIR=${DATADIR:-"$PREFIX/share"}
DOCDIR=${DOCDIR:-"$DATADIR/doc/overglot"}
BINARY=${BINARY:-"$ROOT/target/release/overglot"}

if [ ! -x "$BINARY" ]; then
    echo "error: $BINARY not found; run 'cargo build --release --locked -p overglot-app' first" >&2
    exit 1
fi

install -Dm755 "$BINARY" "$BINDIR/overglot"
install -Dm644 "$ROOT/packaging/overglot.desktop" "$DATADIR/applications/overglot.desktop"
install -Dm644 "$ROOT/packaging/icons/hicolor/scalable/apps/overglot.svg" \
    "$DATADIR/icons/hicolor/scalable/apps/overglot.svg"
install -Dm644 "$ROOT/README.md" "$DOCDIR/README.md"
install -Dm644 "$ROOT/NOTICE.md" "$DOCDIR/NOTICE.md"
install -Dm644 "$ROOT/LICENSE-MIT" "$DOCDIR/LICENSE-MIT"
install -Dm644 "$ROOT/LICENSE-APACHE" "$DOCDIR/LICENSE-APACHE"
# A user-local hicolor tree needs the theme index for icon caches to pick up
# newly installed application icons.
if [ -f /usr/share/icons/hicolor/index.theme ]; then
    install -Dm644 /usr/share/icons/hicolor/index.theme "$DATADIR/icons/hicolor/index.theme"
fi

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$DATADIR/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t -q "$DATADIR/icons/hicolor" >/dev/null 2>&1 || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
fi

cat <<MSG
Installed overglot to $BINDIR/overglot
Desktop entry: $DATADIR/applications/overglot.desktop
Icon: $DATADIR/icons/hicolor/scalable/apps/overglot.svg
Docs and licenses: $DOCDIR

Runtime data:
  config: \${XDG_CONFIG_HOME:-$HOME/.config}/overglot/config.toml
  models: \${XDG_DATA_HOME:-$HOME/.local/share}/overglot/models
MSG
